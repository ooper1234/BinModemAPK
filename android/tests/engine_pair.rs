//! The app's engine at both ends of a call: two of them on one machine, each
//! with a SIP account that points at the other, as BinModem's own sip_pair
//! test has two `modem-sip`s. What the interface asks of the engine --
//! commands in, a snapshot and the terminal's bytes out -- and a call that
//! gets to data, carries text both ways, and a fax that delivers its page.
//!
//! ```text
//! cargo test --release --test engine_pair
//! ```

use std::net::UdpSocket;
use std::sync::Arc;
use std::time::{Duration, Instant};

use binmodem::engine::{Command, Received, Shared, spawn};

fn free_port() -> u16 {
    UdpSocket::bind("127.0.0.1:0").and_then(|s| s.local_addr()).expect("a UDP port").port()
}

fn account(me: u16, other: u16, name: &str) -> sip::Account {
    account_t38(me, other, name, true)
}

fn account_t38(me: u16, other: u16, name: &str, t38: bool) -> sip::Account {
    sip::Account {
        name: name.to_owned(),
        registrar: format!("127.0.0.1:{other}"),
        domain: "127.0.0.1".to_owned(),
        username: name.to_owned(),
        password: "unused".to_owned(),
        register: false,
        local_port: me,
        t38,
        ..sip::Account::default()
    }
}

struct End {
    shared: Arc<Shared>,
    thread: Option<std::thread::JoinHandle<()>>,
    terminal: Vec<u8>,
    notes: Vec<String>,
}

impl End {
    fn new(account: sip::Account) -> Self {
        let shared = Arc::new(Shared::default());
        let thread = Some(spawn(Arc::clone(&shared)));
        shared.send(Command::OpenSip(account));
        Self { shared, thread, terminal: Vec::new(), notes: Vec::new() }
    }

    fn poll(&mut self) {
        self.terminal.extend(self.shared.take_terminal());
        self.notes.extend(self.shared.take_notes());
    }

    fn said(&self) -> String {
        String::from_utf8_lossy(&self.terminal).into_owned()
    }
}

impl Drop for End {
    fn drop(&mut self) {
        self.shared.quit();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn run_until(ends: &mut [&mut End], seconds: u64, done: impl Fn(&[&mut End]) -> bool) -> bool {
    let until = Instant::now() + Duration::from_secs(seconds);
    while Instant::now() < until {
        std::thread::sleep(Duration::from_millis(50));
        for e in ends.iter_mut() {
            e.poll();
        }
        if done(ends) {
            return true;
        }
    }
    false
}

fn pair() -> (End, End) {
    let (h, c) = (free_port(), free_port());
    (End::new(account(h, c, "host")), End::new(account(c, h, "caller")))
}

#[test]
#[cfg_attr(debug_assertions, ignore = "two modems in real time: run it with --release")]
fn a_data_call_between_two_engines_connects_and_carries_text() {
    let (mut host, mut caller) = pair();
    std::thread::sleep(Duration::from_millis(500));
    host.shared.send(Command::Commands(vec!["AT+MS=V34".into()]));
    host.shared.send(Command::AutoAnswer(true));
    caller.shared.send(Command::Commands(vec!["AT+MS=V34".into(), "ATD5551234".into()]));
    let up = run_until(&mut [&mut host, &mut caller], 60, |e| e.iter().all(|e| e.said().contains("CONNECT")));
    let snap = caller.shared.snapshot();
    assert!(up, "no CONNECT\nhost: {}\n{}\ncaller: {}\n{}", host.said(), host.notes.join("\n"), caller.said(), caller.notes.join("\n"));
    assert_eq!(snap.standard, "V.34", "{snap:?}");
    assert!(snap.receive.is_some_and(|r| r >= 14_400), "{snap:?}");
    // Error control has to settle before text is sure to cross.
    std::thread::sleep(Duration::from_secs(3));
    caller.shared.send(Command::Type(b"hello from the caller\r".to_vec()));
    host.shared.send(Command::Type(b"hello from the host\r".to_vec()));
    let crossed = run_until(&mut [&mut host, &mut caller], 20, |e| {
        e[0].said().contains("hello from the caller") && e[1].said().contains("hello from the host")
    });
    assert!(crossed, "host: {:?}\ncaller: {:?}", host.said(), caller.said());
    // The scopes have something to draw: spectrogram rows, a waveform, and
    // a scatter of symbols rather than one symbol many times.
    let snap = caller.shared.snapshot();
    let rows = caller.shared.take_spectrum();
    assert!(!rows.is_empty() && rows[0].len() == binmodem::engine::BINS, "{} rows", rows.len());
    assert_eq!(snap.wave.len(), binmodem::engine::WAVE);
    let mut distinct = snap.points.clone();
    distinct.sort_by(|a, b| a.partial_cmp(b).unwrap());
    distinct.dedup();
    assert!(snap.points.len() > 1000 && distinct.len() > 100, "{} points, {} distinct", snap.points.len(), distinct.len());
    eprintln!("scopes: {} rows, {} points ({} distinct), {} wave samples", rows.len(), snap.points.len(), distinct.len(), snap.wave.len());
    eprintln!("connected: {} {:?}/{:?}", snap.standard, snap.receive, snap.transmit);
}

#[test]
#[cfg_attr(debug_assertions, ignore = "two modems in real time: run it with --release")]
fn a_fax_between_two_engines_delivers_its_page() {
    let (mut host, mut caller) = pair();
    std::thread::sleep(Duration::from_millis(500));
    // A page with something on it: bars across.
    let lines: Vec<Vec<bool>> = (0..300).map(|y| (0..fax::page::WIDTH).map(|x| (x / 40 + y / 40) % 2 == 0).collect()).collect();
    let page = fax::page::Page { lines, resolution: fax::page::Resolution::Standard };
    caller.shared.send(Command::FaxPages { pages: vec![page], pictures: Vec::new(), ident: "CALLER".into(), ecm: true, v34: false });
    host.shared.send(Command::FaxPages { pages: Vec::new(), pictures: Vec::new(), ident: "HOST".into(), ecm: true, v34: false });
    host.shared.send(Command::Commands(vec!["AT+FCLASS=1".into()]));
    host.shared.send(Command::AutoAnswer(true));
    caller.shared.send(Command::Commands(vec!["AT+FCLASS=1".into(), "ATD5551234".into()]));
    let mut got = Vec::new();
    let until = Instant::now() + Duration::from_secs(120);
    // The default fax sound: the handshake heard, quiet once the page goes.
    let (mut heard_handshake, mut quiet_for_page) = (false, false);
    while Instant::now() < until && got.is_empty() {
        std::thread::sleep(Duration::from_millis(100));
        host.poll();
        caller.poll();
        let snap = caller.shared.snapshot();
        if let Some(f) = &snap.fax {
            // Before the page, the call is heard.
            heard_handshake |= !snap.fax_quiet && !f.phase.contains("page");
            quiet_for_page |= snap.fax_quiet && f.phase.contains("page");
        }
        got.extend(host.shared.take_received());
    }
    assert!(heard_handshake && quiet_for_page, "handshake heard: {heard_handshake}, quiet for the page: {quiet_for_page}");
    assert!(!got.is_empty(), "no page arrived\nhost: {}\ncaller: {}", host.notes.join("\n"), caller.notes.join("\n"));
    match &got[0] {
        Received::Page(p) => assert!(p.lines.len() > 250, "{} lines", p.lines.len()),
        Received::Picture(_) => {}
    }
}

/// Both ends on one carrier, the host answering; what the caller connects at.
fn connects_on(carrier: &str) -> (String, Option<u32>, Option<u32>) {
    let (mut host, mut caller) = pair();
    std::thread::sleep(Duration::from_millis(500));
    host.shared.send(Command::Commands(vec![format!("AT+MS={carrier}")]));
    host.shared.send(Command::AutoAnswer(true));
    caller.shared.send(Command::Commands(vec![format!("AT+MS={carrier}"), "ATD5551234".into()]));
    let up = run_until(&mut [&mut host, &mut caller], 90, |e| e.iter().all(|e| e.said().contains("CONNECT")));
    let snap = caller.shared.snapshot();
    assert!(up, "{carrier}: no CONNECT\nhost: {}\n{}\ncaller: {}\n{}", host.said(), host.notes.join("\n"), caller.said(), caller.notes.join("\n"));
    eprintln!("{carrier}: {} {:?}/{:?}", snap.standard, snap.receive, snap.transmit);
    (snap.standard.to_owned(), snap.receive, snap.transmit)
}

#[test]
#[cfg_attr(debug_assertions, ignore = "two modems in real time: run it with --release")]
fn a_v92_call_between_two_engines_connects_on_pcm() {
    let (standard, receive, _) = connects_on("V92");
    assert_eq!(standard, "V.92", "PCM upstream");
    assert!(receive.is_some_and(|r| r > 33_600), "{receive:?}");
}

#[test]
#[cfg_attr(debug_assertions, ignore = "two modems in real time: run it with --release")]
fn an_x2_call_between_two_engines_connects_on_x2() {
    let (standard, receive, _) = connects_on("X2");
    assert_eq!(standard, "x2");
    assert!(receive.is_some_and(|r| r >= 32_000), "{receive:?}");
}

/// The lines the app sends before a call: every one is taken, none is an
/// ERROR -- V.8 on and off, V.8 bis, error control and compression.
#[test]
fn the_call_setup_commands_are_all_taken() {
    let shared = Arc::new(Shared::default());
    let thread = spawn(Arc::clone(&shared));
    let lines = ["AT+FCLASS=0;+MS=V92,1", "AT+FCLASS=0;+MS=V34,0", "AT+A8E=,,,1", "AT+A8E=,,,0", "AT\\N3%C1", "AT\\N0%C0", "AT+MS?"];
    shared.send(Command::Commands(lines.iter().map(|l| (*l).to_owned()).collect()));
    let mut out = Vec::new();
    let until = Instant::now() + Duration::from_secs(10);
    while Instant::now() < until {
        std::thread::sleep(Duration::from_millis(100));
        out.extend(shared.take_terminal());
        if String::from_utf8_lossy(&out).matches("OK").count() >= lines.len() {
            break;
        }
    }
    shared.quit();
    let _ = thread.join();
    let said = String::from_utf8_lossy(&out).into_owned();
    assert!(!said.contains("ERROR"), "{said}");
    assert_eq!(said.matches("OK").count(), lines.len(), "{said}");
    assert!(said.contains("+MS: V34,0"), "the last +MS should stand: {said}");
}

/// T.38 off at both ends and the fax heard whole: the page goes as sound on
/// the call, and the speaker is given it while it goes.
#[test]
#[cfg_attr(debug_assertions, ignore = "two modems in real time: run it with --release")]
fn a_fax_without_t38_is_heard_while_its_page_goes() {
    use binmodem::engine::FaxSound;
    let (h, c) = (free_port(), free_port());
    let mut host = End::new(account_t38(h, c, "host", false));
    let mut caller = End::new(account_t38(c, h, "caller", false));
    std::thread::sleep(Duration::from_millis(500));
    caller.shared.send(Command::FaxSound(FaxSound::On));
    let lines: Vec<Vec<bool>> = (0..300).map(|y| (0..fax::page::WIDTH).map(|x| (x / 40 + y / 40) % 2 == 0).collect()).collect();
    let page = fax::page::Page { lines, resolution: fax::page::Resolution::Standard };
    caller.shared.send(Command::FaxPages { pages: vec![page], pictures: Vec::new(), ident: "CALLER".into(), ecm: true, v34: false });
    host.shared.send(Command::FaxPages { pages: Vec::new(), pictures: Vec::new(), ident: "HOST".into(), ecm: true, v34: false });
    host.shared.send(Command::Commands(vec!["AT+FCLASS=1".into()]));
    host.shared.send(Command::AutoAnswer(true));
    caller.shared.send(Command::Commands(vec!["AT+FCLASS=1".into(), "ATD5551234".into()]));
    let (mut got, mut loudest_page, mut t38) = (Vec::new(), -200.0f32, false);
    let until = Instant::now() + Duration::from_secs(120);
    while Instant::now() < until && got.is_empty() {
        std::thread::sleep(Duration::from_millis(100));
        host.poll();
        caller.poll();
        let snap = caller.shared.snapshot();
        t38 |= snap.t38;
        if snap.fax.as_ref().is_some_and(|f| f.phase.contains("sending the page")) {
            loudest_page = loudest_page.max(snap.heard_db);
        }
        got.extend(host.shared.take_received());
    }
    assert!(!got.is_empty(), "no page arrived\n{}", caller.notes.join("\n"));
    assert!(!t38, "the call went to T.38 with T.38 off");
    assert!(loudest_page > -30.0, "the page went at {loudest_page:.1} dBFS to the speaker");
    eprintln!("the page was heard at {loudest_page:.1} dBFS");
}
