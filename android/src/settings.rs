//! What the app remembers between runs: a few lines of `key=value` in its
//! private folder, and the SIP account in BinModem's own accounts file.

use std::path::PathBuf;

use crate::doc::Tone;

/// The modulations the mode picker offers: a name, and what `+MS` calls it.
pub const MODES: [(&str, &str); 17] = [
    ("V.92", "V92"),
    ("V.90", "V90"),
    ("V.91", "V91"),
    ("V.34", "V34"),
    ("x2", "X2"),
    ("K56flex", "K56"),
    ("V.32bis", "V32B"),
    ("V.32", "V32"),
    ("V.22bis", "V22B"),
    ("V.23", "V23C"),
    ("V.21", "V21"),
    ("Bell 212A", "B212"),
    ("Bell 103", "B103"),
    ("Bell 202", "B202"),
    ("HST", "HST"),
    ("V.33", "V33"),
    ("V.ARC", "VARC"),
];

#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    /// "sip" or "card".
    pub line: String,
    /// Open the line when the app starts.
    pub auto_open: bool,
    /// The `+MS` carrier, e.g. "V92".
    pub mode: String,
    /// V.8: negotiate the modulation with the far end (`+MS` automode).
    /// Off is the chosen mode and nothing else.
    pub v8: bool,
    /// V.8 bis in front of V.8 (`+A8E`'s `<v8b>`).
    pub v8bis: bool,
    pub number: String,
    pub error_control: bool,
    pub compression: bool,
    /// V.92: PCM upstream as well as down.
    pub pcm_upstream: bool,
    /// Answer data calls that ring, without a tap.
    pub auto_answer: bool,
    /// How hard the modem drives the line, 0 to 1.
    pub drive: f32,
    pub sound: bool,
    /// The output the call plays through, and the sound-card line's
    /// devices; empty for the phone's default.
    pub output: String,
    pub input: String,
    /// How loud the call plays, 0 to 1.
    pub volume: f32,
    /// What is heard of a fax call: "on", "pages" (until the pages) or "off".
    pub fax_sound: String,
    pub record: bool,
    /// AT commands sent before each call, after `+MS`.
    pub init: String,
    pub fax_ident: String,
    pub fax_fine: bool,
    pub fax_tone: Tone,
    pub fax_ecm: bool,
    pub fax_v34: bool,
    /// Let a fax call go over T.38: more sure over the internet, but its
    /// pages are packets and make no sound.
    pub fax_t38: bool,
    /// The terminal's font size, or 0 to fit 80 columns.
    pub font: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            line: "sip".to_owned(),
            auto_open: true,
            mode: "V92".to_owned(),
            v8: true,
            v8bis: false,
            number: String::new(),
            error_control: true,
            compression: true,
            pcm_upstream: true,
            auto_answer: false,
            drive: 0.1,
            sound: true,
            output: String::new(),
            input: String::new(),
            volume: 0.5,
            fax_sound: "pages".to_owned(),
            record: false,
            init: String::new(),
            fax_ident: String::new(),
            fax_fine: false,
            fax_tone: Tone::Text,
            fax_ecm: true,
            fax_v34: true,
            fax_t38: true,
            font: 0.0,
        }
    }
}

fn path() -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    home.join("binmodem-app.txt")
}

impl Settings {
    pub fn load() -> Self {
        let mut s = Self::default();
        let Ok(text) = std::fs::read_to_string(path()) else { return s };
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            let on = v == "1" || v == "true";
            match k {
                "line" => s.line = v.to_owned(),
                "auto_open" => s.auto_open = on,
                "mode" => s.mode = v.to_owned(),
                "v8" => s.v8 = on,
                "v8bis" => s.v8bis = on,
                "number" => s.number = v.to_owned(),
                "error_control" => s.error_control = on,
                "compression" => s.compression = on,
                "pcm_upstream" => s.pcm_upstream = on,
                "auto_answer" => s.auto_answer = on,
                "drive" => s.drive = v.parse().unwrap_or(s.drive),
                "sound" => s.sound = on,
                "output" => s.output = v.to_owned(),
                "input" => s.input = v.to_owned(),
                "volume" => s.volume = v.parse().unwrap_or(s.volume),
                "fax_sound" => s.fax_sound = v.to_owned(),
                "record" => s.record = on,
                "init" => s.init = v.to_owned(),
                "fax_ident" => s.fax_ident = v.to_owned(),
                "fax_fine" => s.fax_fine = on,
                "fax_tone" => s.fax_tone = Tone::ALL.into_iter().find(|t| t.name() == v).unwrap_or_default(),
                "fax_ecm" => s.fax_ecm = on,
                "fax_v34" => s.fax_v34 = on,
                "fax_t38" => s.fax_t38 = on,
                "font" => s.font = v.parse().unwrap_or(0.0),
                _ => {}
            }
        }
        s
    }

    pub fn save(&self) {
        let b = |on: bool| if on { "1" } else { "0" };
        let text = format!(
            "line={}\nauto_open={}\nmode={}\nv8={}\nv8bis={}\nnumber={}\nerror_control={}\ncompression={}\npcm_upstream={}\nauto_answer={}\ndrive={}\nsound={}\noutput={}\ninput={}\nvolume={}\nfax_sound={}\nrecord={}\ninit={}\nfax_ident={}\nfax_fine={}\nfax_tone={}\nfax_ecm={}\nfax_v34={}\nfax_t38={}\nfont={}\n",
            self.line,
            b(self.auto_open),
            self.mode,
            b(self.v8),
            b(self.v8bis),
            self.number,
            b(self.error_control),
            b(self.compression),
            b(self.pcm_upstream),
            b(self.auto_answer),
            self.drive,
            b(self.sound),
            self.output,
            self.input,
            self.volume,
            self.fax_sound,
            b(self.record),
            self.init,
            self.fax_ident,
            b(self.fax_fine),
            self.fax_tone.name(),
            b(self.fax_ecm),
            b(self.fax_v34),
            b(self.fax_t38),
            self.font
        );
        let _ = std::fs::write(path(), text);
    }

    pub fn mode_name(&self) -> &'static str {
        MODES.iter().find(|m| m.1 == self.mode).map_or("V.92", |m| m.0)
    }

    /// The AT commands that set the modem up for the next call.
    pub fn call_setup(&self) -> Vec<String> {
        // +MS's second value is V.8 (automode); +A8E's fourth is V.8 bis.
        let mut lines = vec![
            format!("AT+FCLASS=0;+MS={},{}", self.mode, u8::from(self.v8)),
            format!("AT+A8E=,,,{}", u8::from(self.v8bis && self.v8)),
        ];
        // \N3: V.42, with MNP and then none as fallbacks; \N0: none.
        // %C1: compression where error control is up; %C0: none.
        lines.push(format!(
            "AT\\N{}%C{}",
            if self.error_control { 3 } else { 0 },
            if self.compression && self.error_control { 1 } else { 0 }
        ));
        if !self.init.trim().is_empty() {
            lines.push(self.init.trim().to_owned());
        }
        lines
    }
}

impl Settings {
    pub fn fax_sound(&self) -> crate::engine::FaxSound {
        match self.fax_sound.as_str() {
            "on" => crate::engine::FaxSound::On,
            "off" => crate::engine::FaxSound::Off,
            _ => crate::engine::FaxSound::UntilPages,
        }
    }
}

/// The SIP account: the first in BinModem's accounts file.
pub fn load_account() -> sip::Account {
    sip::Account::load_default()
        .ok()
        .and_then(|a| a.into_iter().next())
        .unwrap_or_else(|| sip::Account { name: "trunk".to_owned(), ..sip::Account::default() })
}

pub fn save_account(account: &sip::Account) -> Result<(), String> {
    sip::Account::save_default(std::slice::from_ref(account)).map_err(|e| e.to_string())
}
