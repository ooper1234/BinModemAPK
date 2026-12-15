//! The modem, on its own thread: BinModem's `Modem` and whichever line it is
//! on, stepped as BinModem's own headless `modem-sip` steps them.
//!
//! The interface never touches the modem. It puts [`Command`]s in, and reads
//! what comes out -- the terminal's bytes, the line's notes, received fax
//! pages and a [`Snapshot`] of the call -- from [`Shared`].

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use modem::{Modem, State};

/// The rate the modem runs at: what BinModem's window and `modem-sip` use.
pub const FS: f64 = 16_000.0;

/// What the interface can ask of the modem.
#[derive(Debug)]
pub enum Command {
    /// Open a SIP account as the line.
    OpenSip(sip::Account),
    /// Open the phone's own microphone and speaker as the line: these
    /// devices by name, or the default ones.
    OpenSoundCard { input: Option<String>, output: Option<String> },
    CloseLine,
    /// Bytes from the terminal, as typed.
    Type(Vec<u8>),
    /// AT command lines, sent one at a time, each after the last's answer.
    Commands(Vec<String>),
    /// Drop the call now, whatever the modem is doing.
    HangUp,
    /// The pages the next fax call sends, and the modem's fax settings.
    FaxPages { pages: Vec<fax::page::Page>, pictures: Vec<Option<fax::picture::Picture>>, ident: String, ecm: bool, v34: bool },
    /// How hard the modem drives the line, 0 to 1.
    Drive(f32),
    /// Play the call through an output device (by name, or the default),
    /// or stop.
    Sound { on: bool, device: Option<String> },
    /// How loud the call plays, 0 to 1.
    Volume(f32),
    /// What is heard of a fax call.
    FaxSound(FaxSound),
    /// A second of tone through the output, to hear which one it is.
    TestTone,
    /// Keep the call as a stereo WAV in this folder, or stop.
    Record(Option<std::path::PathBuf>),
    /// Answer every call that rings on SIP, as a modem with S0 set would:
    /// the ringing never reaches the modem's own ring count on a SIP line.
    AutoAnswer(bool),
    /// Ask a V.92 server for PCM upstream as well as down.
    PcmUpstream(bool),
}

/// What is heard of a fax call, as a fax machine's speaker setting has it
/// (Hayes ATM2, ATM1, ATM0).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FaxSound {
    /// All of it.
    On,
    /// The handshake, and then quiet once the first page goes (T.30 phase
    /// C) until the call ends.
    #[default]
    UntilPages,
    /// None of it.
    Off,
}

/// What the line is.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum LineKind {
    #[default]
    None,
    Sip,
    SoundCard,
}

/// The call, as the interface draws it.
#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub line: LineKind,
    /// A line could not be opened, and why.
    pub line_error: Option<String>,
    pub registered: bool,
    /// Who this end is on SIP: user@domain.
    pub account: String,
    /// The SIP call's state ("idle", "ringing here", "up" ...).
    pub call: String,
    /// The far end on SIP: who called, or was called.
    pub peer: Option<String>,
    pub ringing: bool,
    pub state: Option<State>,
    pub off_hook: bool,
    pub carrier: bool,
    pub standard: &'static str,
    pub phase: &'static str,
    pub receive: Option<u32>,
    pub transmit: Option<u32>,
    pub error_control: &'static str,
    pub compression: Option<&'static str>,
    pub retraining: bool,
    pub seconds: f64,
    /// Received level, dBFS.
    pub level_db: f32,
    /// The receiver's last decisions, for the scatter: one a symbol.
    pub points: Vec<(f32, f32)>,
    /// The last 20 ms of what arrived, for the oscilloscope.
    pub wave: Vec<f32>,
    pub fax: Option<FaxProgress>,
    pub fax_class: bool,
    /// The speaker is quiet for a fax call (see [`FaxSound`]).
    pub fax_quiet: bool,
    /// The call is T.38 fax: packets of data, and no sound to hear.
    pub t38: bool,
    /// The level of what the speaker is given, dBFS (silence when quiet).
    pub heard_db: f32,
    /// Seconds kept so far, while recording.
    pub recording: Option<f64>,
}

#[derive(Debug, Clone, Default)]
pub struct FaxProgress {
    pub phase: &'static str,
    pub sending: bool,
    pub sheet: usize,
    pub sheets: usize,
    pub progress: Option<f64>,
    pub received: usize,
    pub rate: u32,
    pub trouble: Option<String>,
}

/// A page that came in on a fax call.
#[derive(Debug, Clone)]
pub enum Received {
    Page(fax::page::Page),
    Picture(fax::picture::Picture),
}

/// Everything the two threads share.
#[derive(Default)]
pub struct Shared {
    commands: Mutex<VecDeque<Command>>,
    snapshot: Mutex<Snapshot>,
    terminal: Mutex<Vec<u8>>,
    notes: Mutex<Vec<String>>,
    received: Mutex<Vec<Received>>,
    /// Spectrogram rows not yet drawn: [`BINS`] levels in dB, 0 to 4 kHz.
    spectrum: Mutex<VecDeque<Vec<f32>>>,
    quit: AtomicBool,
}

impl Shared {
    pub fn send(&self, command: Command) {
        if let Ok(mut q) = self.commands.lock() {
            q.push_back(command);
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        self.snapshot.lock().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn take_terminal(&self) -> Vec<u8> {
        self.terminal.lock().map(|mut t| std::mem::take(&mut *t)).unwrap_or_default()
    }

    pub fn take_notes(&self) -> Vec<String> {
        self.notes.lock().map(|mut n| std::mem::take(&mut *n)).unwrap_or_default()
    }

    pub fn take_received(&self) -> Vec<Received> {
        self.received.lock().map(|mut r| std::mem::take(&mut *r)).unwrap_or_default()
    }

    pub fn take_spectrum(&self) -> Vec<Vec<f32>> {
        self.spectrum.lock().map(|mut s| s.drain(..).collect()).unwrap_or_default()
    }

    pub fn quit(&self) {
        self.quit.store(true, Ordering::Relaxed);
    }

    fn note(&self, text: impl Into<String>) {
        if let Ok(mut n) = self.notes.lock() {
            n.push(text.into());
        }
    }
}

/// Symbols kept for the constellation scatter.
pub const POINTS: usize = 16_384;
/// Samples kept for the oscilloscope: 20 ms.
pub const WAVE: usize = 320;

/// The spectrogram's FFT: 512 samples at the modem's 16 kHz, 31.25 Hz a bin.
pub const FFT: usize = 512;
/// The bins drawn: 0 to 4 kHz, the telephone band and a little over.
pub const BINS: usize = 128;

/// Levels in dB of a block of samples, Hann-windowed, 0 to 4 kHz.
fn spectrum(block: &[f32]) -> Vec<f32> {
    let n = block.len();
    let mut re: Vec<f32> = block
        .iter()
        .enumerate()
        .map(|(i, s)| s * (0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / n as f32).cos()))
        .collect();
    let mut im = vec![0.0f32; n];
    fft(&mut re, &mut im);
    // Full scale sine through the window: amplitude n/4.
    let scale = 4.0 / n as f32;
    (0..BINS).map(|k| 20.0 * ((re[k] * re[k] + im[k] * im[k]).sqrt() * scale).max(1e-7).log10()).collect()
}

/// An in-place radix-2 FFT; `re.len()` a power of two.
fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let angle = -std::f32::consts::TAU / len as f32;
        for start in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (s, c) = (angle * k as f32).sin_cos();
                let (a, b) = (start + k, start + k + len / 2);
                let tr = re[b] * c - im[b] * s;
                let ti = re[b] * s + im[b] * c;
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
            }
        }
        len <<= 1;
    }
}

/// Start the modem's thread.
pub fn spawn(shared: Arc<Shared>) -> std::thread::JoinHandle<()> {
    std::thread::Builder::new()
        .name("modem".into())
        .spawn(move || Engine::new(shared).run())
        .expect("the modem thread")
}

enum Line {
    None,
    Sip(sip::Line),
    Card(line::Duplex),
}

/// A WAV being written: what arrived on the left, what was sent on the right.
struct Recording {
    path: std::path::PathBuf,
    samples: Vec<i16>,
}

struct Engine {
    shared: Arc<Shared>,
    modem: Modem,
    line: Line,
    drive: f32,
    /// Lines of AT commands still to send, and when the next may go.
    pending: VecDeque<String>,
    next_command: Instant,
    auto_answer: bool,
    /// This ringing call has been answered already.
    answered_ring: bool,
    /// The SIP call and the modem kept in step, as `modem-sip` does.
    call_active: bool,
    had_the_call: bool,
    asked_to_hang_up: bool,
    /// The speaker.
    sink: Arc<line::AudioSink>,
    monitor: Option<line::Monitor>,
    /// The output the call plays through; None for the default.
    monitor_device: Option<String>,
    fax_sound: FaxSound,
    /// This fax call has reached its pages.
    fax_paged: bool,
    fax_quiet: bool,
    /// The test tone still to play, and when it was last fed to the sink.
    tone: VecDeque<f32>,
    tone_fed: Instant,
    recording: Option<Recording>,
    level: f32,
    points: VecDeque<(f32, f32)>,
    /// Received samples waiting to make a spectrogram row.
    fft_in: Vec<f32>,
    /// The last [`WAVE`] samples received, for the oscilloscope.
    wave: VecDeque<f32>,
    last_snapshot: Instant,
    from_line: Vec<f32>,
    from_network: Vec<f32>,
    to_line: Vec<f32>,
    /// What the modem said, before the drive: what the speaker plays of
    /// this end's side.
    said: Vec<f32>,
    heard_db: f32,
}

impl Engine {
    fn new(shared: Arc<Shared>) -> Self {
        let mut modem = Modem::new(FS);
        modem.fax_identification = "BINMODEM".to_owned();
        modem.set_pcm_upstream(true);
        Self {
            shared,
            modem,
            line: Line::None,
            drive: 0.1,
            auto_answer: false,
            answered_ring: false,
            pending: VecDeque::new(),
            next_command: Instant::now(),
            call_active: false,
            had_the_call: false,
            asked_to_hang_up: false,
            sink: Arc::new(line::AudioSink::new((FS * 0.25) as usize)),
            monitor: None,
            monitor_device: None,
            tone: VecDeque::new(),
            fax_sound: FaxSound::default(),
            fax_paged: false,
            fax_quiet: false,
            tone_fed: Instant::now(),
            recording: None,
            level: -120.0,
            points: VecDeque::new(),
            fft_in: Vec::with_capacity(FFT),
            wave: VecDeque::with_capacity(WAVE),
            last_snapshot: Instant::now(),
            from_line: Vec::with_capacity(4096),
            from_network: Vec::with_capacity(2048),
            to_line: Vec::with_capacity(4096),
            said: Vec::with_capacity(4096),
            heard_db: -120.0,
        }
    }

    fn run(mut self) {
        while !self.shared.quit.load(Ordering::Relaxed) {
            self.commands();
            self.type_pending();
            let stepped = self.step_line();
            self.drain();
            self.feed_tone();
            if self.last_snapshot.elapsed() >= Duration::from_millis(50) {
                self.publish();
            }
            if !stepped {
                std::thread::sleep(Duration::from_millis(3));
            }
        }
        self.finish_recording();
        if let Line::Sip(line) = &self.line {
            line.hang_up();
        }
    }

    fn commands(&mut self) {
        let commands: Vec<Command> = self.shared.commands.lock().map(|mut q| q.drain(..).collect()).unwrap_or_default();
        for command in commands {
            match command {
                Command::OpenSip(account) => {
                    self.close_line();
                    let who = account.uri();
                    match sip::Line::open(account, FS) {
                        Ok(line) => {
                            self.shared.note(format!("line: SIP, {who}"));
                            self.line = Line::Sip(line);
                            self.set_error(None);
                        }
                        Err(e) => self.set_error(Some(format!("SIP: {e}"))),
                    }
                }
                Command::OpenSoundCard { input, output } => {
                    self.close_line();
                    match line::Duplex::open(input.as_deref(), output.as_deref(), FS) {
                        Ok(card) => {
                            self.shared.note("line: the phone's microphone and speaker");
                            self.line = Line::Card(card);
                            self.set_error(None);
                        }
                        Err(e) => self.set_error(Some(format!("sound: {e}"))),
                    }
                }
                Command::CloseLine => {
                    self.close_line();
                    self.shared.note("line: closed");
                }
                Command::Type(bytes) => {
                    for b in bytes {
                        self.modem.feed_dte(b);
                    }
                }
                Command::Commands(lines) => self.pending.extend(lines),
                Command::HangUp => {
                    self.pending.clear();
                    self.modem.hang_up();
                    if let Line::Sip(line) = &self.line {
                        line.hang_up();
                    }
                }
                Command::FaxPages { pages, pictures, ident, ecm, v34 } => {
                    self.modem.fax_pages = pages;
                    self.modem.fax_pictures = pictures;
                    self.modem.fax_identification = ident;
                    self.modem.fax_error_correction = ecm;
                    self.modem.fax_v34 = v34;
                }
                Command::Drive(d) => self.drive = d.clamp(0.01, 1.0),
                Command::Volume(v) => self.sink.set_volume(v.clamp(0.0, 1.0)),
                Command::FaxSound(f) => self.fax_sound = f,
                Command::TestTone => {
                    if self.monitor.is_none() {
                        self.open_monitor();
                    }
                    let tone: Vec<f32> = (0..FS as usize)
                        .map(|n| {
                            let t = n as f32 / FS as f32;
                            // A ring tone's two notes, faded in and out.
                            let fade = (t * 20.0).min(1.0).min((1.0 - t) * 20.0);
                            0.3 * fade * ((std::f32::consts::TAU * 440.0 * t).sin() + (std::f32::consts::TAU * 480.0 * t).sin()) / 2.0
                        })
                        .collect();
                    // Fed a little at a time (see `feed_tone`): the sink holds a
                    // quarter second, and a second pushed at once lost the rest.
                    self.tone.extend(tone);
                    self.tone_fed = Instant::now();
                }
                Command::Sound { on, device } => {
                    self.monitor_device = device;
                    // A device chosen anew: the monitor is opened again on it.
                    self.monitor = None;
                    self.sink.set_enabled(false);
                    if on {
                        self.open_monitor();
                    }
                }
                Command::Record(Some(dir)) => {
                    let _ = std::fs::create_dir_all(&dir);
                    let name = format!("call-{}.wav", unix_seconds());
                    self.recording = Some(Recording { path: dir.join(name), samples: Vec::new() });
                }
                Command::Record(None) => self.finish_recording(),
                Command::AutoAnswer(on) => self.auto_answer = on,
                Command::PcmUpstream(on) => self.modem.set_pcm_upstream(on),
            }
        }
    }

    /// AT command lines, one at a time: the next goes once the modem has
    /// answered the last or a second has gone, and none while it is busy
    /// with a call (a dial ends the queue's say).
    fn type_pending(&mut self) {
        if self.pending.is_empty() || Instant::now() < self.next_command {
            return;
        }
        if self.modem.state() == State::Handshaking {
            return;
        }
        if let Some(line) = self.pending.pop_front() {
            for b in line.bytes().chain(std::iter::once(b'\r')) {
                self.modem.feed_dte(b);
            }
            self.next_command = Instant::now() + Duration::from_millis(400);
        }
    }

    /// The test tone into the sink at the rate it plays, a little ahead.
    fn feed_tone(&mut self) {
        if self.tone.is_empty() {
            return;
        }
        let due = (self.tone_fed.elapsed().as_secs_f64() * FS) as usize;
        // On the first feed, a cushion to start playing from.
        let n = if self.tone.len() == FS as usize { (FS * 0.15) as usize } else { due };
        if n == 0 {
            return;
        }
        self.tone_fed = Instant::now();
        let chunk: Vec<f32> = self.tone.drain(..n.min(self.tone.len())).collect();
        self.sink.push(&chunk);
    }

    fn open_monitor(&mut self) {
        // The sink starts switched off and drops everything pushed to it
        // until it is switched on: without this the speaker played silence.
        self.sink.set_enabled(true);
        match line::listen(Arc::clone(&self.sink), self.monitor_device.as_deref(), FS) {
            Ok(m) => {
                self.shared.note(format!("sound: playing through {}", self.monitor_device.as_deref().unwrap_or("the phone's default output")));
                if let Err(e) = m.play() {
                    self.shared.note(format!("sound: {e}"));
                }
                self.monitor = Some(m);
            }
            Err(e) => self.shared.note(format!("sound: {e}")),
        }
    }

    fn close_line(&mut self) {
        if let Line::Sip(line) = &self.line {
            line.hang_up();
        }
        if self.modem.state() != State::Command {
            self.modem.hang_up();
        }
        self.line = Line::None;
        self.call_active = false;
        self.had_the_call = false;
    }

    fn set_error(&self, error: Option<String>) {
        if let Some(e) = &error {
            self.shared.note(format!("line: {e}"));
        }
        if let Ok(mut s) = self.shared.snapshot.lock() {
            s.line_error = error;
        }
    }

    /// Carry the line and the modem as far as the line has samples for.
    /// False when there was nothing to do.
    fn step_line(&mut self) -> bool {
        self.from_line.clear();
        self.from_network.clear();
        match &self.line {
            Line::None => {
                // Nothing to dial with; a request is dropped as a line with
                // no use for it drops it.
                let _ = self.modem.take_dial_request();
                let _ = self.modem.take_answer_request();
                return false;
            }
            Line::Card(card) => {
                let _ = self.modem.take_dial_request();
                let _ = self.modem.take_answer_request();
                card.receive(&mut self.from_line);
            }
            Line::Sip(line) => {
                for said in line.poll() {
                    self.shared.note(said);
                }
                if let Some(number) = self.modem.take_dial_request() {
                    line.dial(&number);
                }
                if self.modem.take_answer_request() {
                    line.answer();
                }
                self.modem.serve_t38(line);
                let ringing = line.status().call == sip::ua::state::RINGING_HERE;
                if ringing && self.auto_answer && !self.answered_ring && self.modem.state() == State::Command {
                    self.answered_ring = true;
                    self.shared.note("answering");
                    for b in b"ATA\r" {
                        self.modem.feed_dte(*b);
                    }
                }
                if !ringing && !sip::ua::state::is_a_call(&line.status().call) {
                    self.answered_ring = false;
                }
                let was_active = self.call_active;
                self.call_active = line.up() || sip::ua::state::is_a_call(&line.status().call);
                let busy = self.modem.state() != State::Command;
                if busy && self.call_active {
                    self.had_the_call = true;
                }
                if was_active && !self.call_active && busy {
                    self.modem.carrier_lost();
                } else if self.call_active && !busy && self.had_the_call && !self.asked_to_hang_up {
                    line.hang_up();
                    self.asked_to_hang_up = true;
                }
                if !self.call_active {
                    self.had_the_call = false;
                    self.asked_to_hang_up = false;
                }
                line.receive_both(&mut self.from_line, &mut self.from_network);
            }
        }
        if self.from_line.is_empty() {
            return false;
        }

        let levels: Vec<f64> = self.from_network.iter().map(|l| f64::from(*l)).collect();
        let network_levels = matches!(&self.line, Line::Sip(l) if l.carries_network_levels());
        if let Line::Sip(line) = &self.line {
            self.modem.set_network_a_law(line.a_law());
        }
        if network_levels {
            self.modem.give_network_levels(&levels);
        }
        self.to_line.clear();
        self.said.clear();
        let mut power = 0.0f32;
        for &s in &self.from_line {
            power += s * s;
            let said = self.modem.step(f64::from(s)) as f32;
            let drive = if self.modem.exact_levels() { 1.0 } else { self.drive };
            self.to_line.push(said * drive);
            self.said.push(said);
            // The receiver reports its last decision on every sample until
            // the next symbol: a point is kept once, when it changes, so the
            // scatter is symbols and not one symbol thirty times.
            if let Some((i, q)) = self.modem.constellation_point() {
                let p = (i as f32, q as f32);
                if self.points.back() != Some(&p) {
                    self.points.push_back(p);
                    if self.points.len() > POINTS {
                        self.points.pop_front();
                    }
                }
            }
        }
        // The spectrogram: a row for every FFT's worth of what arrived.
        for &s in &self.from_line {
            if self.wave.len() == WAVE {
                self.wave.pop_front();
            }
            self.wave.push_back(s);
            self.fft_in.push(s);
            if self.fft_in.len() == FFT {
                let row = spectrum(&self.fft_in);
                self.fft_in.clear();
                if let Ok(mut q) = self.shared.spectrum.lock() {
                    q.push_back(row);
                    // Nobody drawing: the last few seconds only.
                    while q.len() > 200 {
                        q.pop_front();
                    }
                }
            }
        }
        let mean = power / self.from_line.len() as f32;
        let db = 10.0 * (mean.max(1e-12)).log10();
        self.level = 0.9 * self.level + 0.1 * db;

        match &self.line {
            Line::Sip(line) => match self.modem.take_network_levels() {
                Some(levels) if network_levels => {
                    let levels: Vec<f32> = levels.iter().map(|l| *l as f32).collect();
                    line.transmit_exact(&levels);
                }
                _ => line.transmit(&self.to_line),
            },
            Line::Card(card) => {
                let _ = self.modem.take_network_levels();
                card.transmit(&self.to_line);
            }
            Line::None => {}
        }

        // A fax call is heard as the setting says: all of it, its handshake
        // alone, or none of it. What is not heard is silence, so the speaker
        // keeps its pace and the call picks up again cleanly after it.
        let fax_quiet = match self.modem.fax_call() {
            Some(f) => {
                if f.phase().letter() >= 'C' {
                    self.fax_paged = true;
                }
                match self.fax_sound {
                    FaxSound::On => false,
                    FaxSound::UntilPages => self.fax_paged,
                    FaxSound::Off => true,
                }
            }
            None => {
                self.fax_paged = false;
                false
            }
        };
        self.fax_quiet = fax_quiet;
        // The far end as it arrives, and this end's side at a level of its
        // own: what went down the line was driven at a tenth, which in the
        // speaker was too quiet to hear -- a fax page being sent is this
        // end's side alone.
        let heard: Vec<f32> = if fax_quiet {
            vec![0.0; self.from_line.len()]
        } else {
            self.from_line.iter().zip(&self.said).map(|(a, b)| 0.6 * a + 0.15 * b).collect()
        };
        let p = heard.iter().map(|s| s * s).sum::<f32>() / heard.len().max(1) as f32;
        self.heard_db = 0.8 * self.heard_db + 0.2 * 10.0 * p.max(1e-12).log10();
        if self.monitor.is_some() {
            self.sink.push(&heard);
        }
        if let Some(rec) = self.recording.as_mut() {
            for (heard, sent) in self.from_line.iter().zip(&self.to_line) {
                rec.samples.push((heard.clamp(-1.0, 1.0) * 32767.0) as i16);
                rec.samples.push((sent.clamp(-1.0, 1.0) * 32767.0) as i16);
            }
        }
        true
    }

    /// What the modem has to say: to the terminal, to the log, and pages.
    fn drain(&mut self) {
        let out = self.modem.take_dte();
        if !out.is_empty()
            && let Ok(mut t) = self.shared.terminal.lock()
        {
            t.extend_from_slice(&out);
            // A terminal nobody is reading keeps the last of it.
            if t.len() > 1 << 20 {
                let cut = t.len() - (1 << 19);
                t.drain(..cut);
            }
        }
        for note in self.modem.take_line_notes() {
            self.shared.note(note);
        }
        while let Some((_, page)) = self.modem.take_received_page() {
            if let Ok(mut r) = self.shared.received.lock() {
                r.push(Received::Page(page));
            }
        }
        while let Some((_, picture)) = self.modem.take_received_picture() {
            if let Ok(mut r) = self.shared.received.lock() {
                r.push(Received::Picture(picture));
            }
        }
    }

    fn publish(&mut self) {
        self.last_snapshot = Instant::now();
        let m = &self.modem;
        let mut s = self.shared.snapshot.lock().map(|s| s.clone()).unwrap_or_default();
        s.line = match &self.line {
            Line::None => LineKind::None,
            Line::Sip(_) => LineKind::Sip,
            Line::Card(_) => LineKind::SoundCard,
        };
        if let Line::Sip(line) = &self.line {
            let status = line.status();
            s.registered = status.registered;
            s.account = status.account.clone();
            s.ringing = status.call == sip::ua::state::RINGING_HERE;
            s.peer = status.caller.clone().or(status.peer.clone());
            s.call = status.call;
        } else {
            s.registered = false;
            s.account.clear();
            s.ringing = false;
            s.peer = None;
            s.call.clear();
        }
        s.state = Some(m.state());
        s.off_hook = m.off_hook();
        s.carrier = m.carrier();
        s.standard = m.standard();
        s.phase = m.line_phase();
        s.receive = m.rate();
        s.transmit = m.transmit_rate();
        s.error_control = m.error_control_detail();
        s.compression = m.compression_name();
        s.retraining = m.retraining();
        s.seconds = m.call_seconds();
        s.level_db = if self.from_line.is_empty() && !matches!(self.line, Line::Card(_)) { s.level_db.min(self.level) } else { self.level };
        s.points = self.points.iter().copied().collect();
        s.wave = self.wave.iter().copied().collect();
        s.fax_class = m.is_fax_class();
        s.fax_quiet = self.fax_quiet && m.fax_call().is_some();
        s.t38 = matches!(&self.line, Line::Sip(l) if l.t38().is_some());
        s.heard_db = self.heard_db;
        s.fax = m.fax_call().map(|f| FaxProgress {
            phase: f.phase_name(),
            sending: matches!(f.role(), fax::call::Role::Caller),
            sheet: f.sheet(),
            sheets: f.sheets(),
            progress: f.progress(),
            received: f.pages_received(),
            rate: f.rate(),
            trouble: f.trouble().map(str::to_owned),
        });
        s.recording = self.recording.as_ref().map(|r| r.samples.len() as f64 / 2.0 / FS);
        if let Ok(mut shared) = self.shared.snapshot.lock() {
            let error = shared.line_error.take();
            *shared = s;
            if shared.line_error.is_none() {
                shared.line_error = error;
            }
        }
    }

    fn finish_recording(&mut self) {
        let Some(rec) = self.recording.take() else { return };
        match write_wav(&rec.path, &rec.samples) {
            Ok(()) => self.shared.note(format!("recorded {}", rec.path.display())),
            Err(e) => self.shared.note(format!("could not save the recording: {e}")),
        }
    }
}

fn unix_seconds() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// A 16-bit stereo WAV at the modem's rate.
fn write_wav(path: &std::path::Path, samples: &[i16]) -> std::io::Result<()> {
    let rate = FS as u32;
    let data = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 4).to_le_bytes());
    out.extend_from_slice(&4u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data.to_le_bytes());
    for s in samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    std::fs::write(path, out)
}
