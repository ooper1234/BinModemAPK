//! The app's own interface: a phone layout written for this app, drawing
//! nothing of BinModem's window. Five pages under a bar of tabs -- Call,
//! Terminal, Fax, Log, Settings -- and a strip at the top that always says
//! what the call is doing.

mod call;
mod fax;
mod log;
mod settings;
mod term;
pub mod theme;

use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui::{self, Color32, RichText};

use crate::doc::Document;
use crate::engine::{Command, LineKind, Received, Shared, Snapshot};
use crate::settings::Settings;
use theme::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    Call,
    Terminal,
    Fax,
    Log,
    Settings,
}

impl Page {
    const ALL: [(Page, &'static str, &'static str); 5] = [
        (Page::Call, "\u{260E}", "Call"),
        (Page::Terminal, "\u{2328}", "Terminal"),
        (Page::Fax, "\u{1F4C4}", "Fax"),
        (Page::Log, "\u{2630}", "Log"),
        (Page::Settings, "\u{2699}", "Settings"),
    ];
}

/// What kind of file the picker is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    /// Google Photos, the gallery: pictures.
    Photos,
    /// Files, Drive, Downloads: pictures and PDFs.
    Files,
}

/// What the interface wants of the phone around it this frame, and what the
/// phone has to tell it.
#[derive(Debug, Default)]
pub struct Platform {
    /// Points covered at the top and bottom by the system bars or keyboard.
    pub insets: (f32, f32),
    /// Raise (`Some(true)`) or drop the keyboard for the terminal.
    pub keyboard: Option<bool>,
    /// The terminal is on screen and takes the keys itself.
    pub terminal: bool,
    /// Open the phone's picker.
    pub pick: Option<Pick>,
    /// A file the picker gave back.
    pub picked: Option<PathBuf>,
    /// Where recordings and saved faxes go.
    pub files_dir: PathBuf,
}

/// A page received by fax, ready to draw.
struct ReceivedView {
    w: usize,
    h: usize,
    rgb: Vec<u8>,
    texture: Option<egui::TextureHandle>,
    /// How much taller a page is drawn than its rows: a scan line is two
    /// pels deep at standard resolution, one at fine, and one in a picture.
    stretch: f32,
}

pub struct App {
    shared: Arc<Shared>,
    settings: Settings,
    saved: Settings,
    account: sip::Account,
    page: Page,
    snap: Snapshot,
    term: terminal::Terminal,
    log: Vec<(String, String)>,
    started: std::time::Instant,
    doc: Option<Document>,
    doc_error: Option<String>,
    doc_page: usize,
    doc_texture: Option<(String, egui::TextureHandle)>,
    received: Vec<ReceivedView>,
    viewing: Option<usize>,
    toast: Option<(String, std::time::Instant)>,
    was_recording: bool,
    /// The sound settings last sent to the engine: on, output, volume.
    sound_sent: Option<(bool, String)>,
    volume_sent: Option<f32>,
    fax_sound_sent: Option<String>,
    /// The phone's sound devices, output and input, once looked for.
    devices: Option<(Vec<String>, Vec<String>)>,
    /// The spectrogram's rows, newest last, and its picture.
    waterfall: std::collections::VecDeque<Vec<f32>>,
    waterfall_texture: Option<egui::TextureHandle>,
    waterfall_dirty: bool,
    /// The constellation's picture.
    scatter_texture: Option<egui::TextureHandle>,
}

impl App {
    pub fn new(ctx: &egui::Context, shared: Arc<Shared>) -> Self {
        theme::apply(ctx);
        let settings = Settings::load();
        let account = crate::settings::load_account();
        let app = Self {
            shared,
            saved: settings.clone(),
            settings,
            account,
            page: Page::Call,
            snap: Snapshot::default(),
            term: terminal::Terminal::new(80, 24),
            log: Vec::new(),
            started: std::time::Instant::now(),
            doc: None,
            doc_error: None,
            doc_page: 0,
            doc_texture: None,
            received: Vec::new(),
            viewing: None,
            toast: None,
            was_recording: false,
            sound_sent: None,
            volume_sent: None,
            fax_sound_sent: None,
            devices: None,
            waterfall: std::collections::VecDeque::new(),
            waterfall_texture: None,
            waterfall_dirty: false,
            scatter_texture: None,
        };
        app.shared.send(Command::Drive(app.settings.drive));
        app.shared.send(Command::PcmUpstream(app.settings.pcm_upstream));
        app.shared.send(Command::AutoAnswer(app.settings.auto_answer));
        if app.settings.auto_open {
            app.open_line();
        }
        app
    }

    pub fn set_page(&mut self, page: Page) {
        self.page = page;
    }

    /// The SIP account as the line opens it: T.38 as the setting says.
    fn sip_account(&self) -> sip::Account {
        sip::Account { t38: self.settings.fax_t38, ..self.account.clone() }
    }

    fn open_line(&self) {
        match self.settings.line.as_str() {
            "card" => self.shared.send(Command::OpenSoundCard {
                input: (!self.settings.input.is_empty()).then(|| self.settings.input.clone()),
                output: (!self.settings.output.is_empty()).then(|| self.settings.output.clone()),
            }),
            _ if !self.account.registrar.trim().is_empty() => self.shared.send(Command::OpenSip(self.sip_account())),
            _ => {}
        }
    }

    fn flash(&mut self, text: impl Into<String>) {
        self.toast = Some((text.into(), std::time::Instant::now()));
    }

    /// What the engine has sent since last frame.
    fn poll(&mut self, platform: &Platform) {
        self.snap = self.shared.snapshot();
        let out = self.shared.take_terminal();
        if !out.is_empty() {
            self.term.feed_bytes(&out);
            let reply = self.term.take_reply();
            if !reply.is_empty() {
                self.shared.send(Command::Type(reply));
            }
        }
        let rows = self.shared.take_spectrum();
        if !rows.is_empty() {
            self.waterfall.extend(rows);
            while self.waterfall.len() > call::WATERFALL_ROWS {
                self.waterfall.pop_front();
            }
            self.waterfall_dirty = true;
        }
        for note in self.shared.take_notes() {
            let t = self.started.elapsed().as_secs();
            self.log.push((format!("{:02}:{:02}", t / 60, t % 60), note));
        }
        if self.log.len() > 2000 {
            self.log.drain(..500);
        }
        for r in self.shared.take_received() {
            let view = match r {
                Received::Page(page) => {
                    let (w, h, rgb) = crate::doc::page_rgb(&page);
                    let stretch = (::fax::page::PELS_PER_MM / page.resolution.lines_per_mm()) as f32;
                    ReceivedView { w, h, rgb, texture: None, stretch }
                }
                Received::Picture(p) => ReceivedView { w: p.width, h: p.height, rgb: p.rgb(), texture: None, stretch: 1.0 },
            };
            self.received.push(view);
            self.flash("A fax page arrived");
        }
        // Sound follows the setting; recording follows the call.
        let sound = (self.settings.sound, self.settings.output.clone());
        if self.sound_sent.as_ref() != Some(&sound) {
            let device = (!sound.1.is_empty()).then(|| sound.1.clone());
            self.shared.send(Command::Sound { on: sound.0, device });
            self.sound_sent = Some(sound);
        }
        if self.fax_sound_sent.as_deref() != Some(self.settings.fax_sound.as_str()) {
            self.fax_sound_sent = Some(self.settings.fax_sound.clone());
            self.shared.send(Command::FaxSound(self.settings.fax_sound()));
        }
        if self.volume_sent != Some(self.settings.volume) {
            self.volume_sent = Some(self.settings.volume);
            self.shared.send(Command::Volume(self.settings.volume));
        }
        let in_call = self.snap.off_hook;
        if self.settings.record && in_call && !self.was_recording {
            self.shared.send(Command::Record(Some(platform.files_dir.join("recordings"))));
            self.was_recording = true;
        } else if self.was_recording && !in_call {
            self.shared.send(Command::Record(None));
            self.was_recording = false;
        }
        if self.settings != self.saved {
            if self.settings.drive != self.saved.drive {
                self.shared.send(Command::Drive(self.settings.drive));
            }
            if self.settings.pcm_upstream != self.saved.pcm_upstream {
                self.shared.send(Command::PcmUpstream(self.settings.pcm_upstream));
            }
            if self.settings.auto_answer != self.saved.auto_answer {
                self.shared.send(Command::AutoAnswer(self.settings.auto_answer));
            }
            self.settings.save();
            self.saved = self.settings.clone();
        }
    }

    /// Dial the number in the box, with the mode and the rest set first.
    fn dial(&mut self, number: &str) {
        let number = number.trim().to_owned();
        if number.is_empty() {
            self.flash("Type a number to dial");
            return;
        }
        // A fax that was waited for leaves auto-answer on; a call puts the
        // setting back.
        self.shared.send(Command::AutoAnswer(self.settings.auto_answer));
        let mut lines = self.settings.call_setup();
        lines.push(format!("ATD{number}"));
        self.shared.send(Command::Commands(lines));
    }

    fn answer(&mut self) {
        let mut lines = self.settings.call_setup();
        lines.push("ATA".to_owned());
        self.shared.send(Command::Commands(lines));
    }

    fn hang_up(&mut self) {
        self.shared.send(Command::HangUp);
    }

    /// The whole screen, once a frame.
    pub fn ui(&mut self, ui: &mut egui::Ui, platform: &mut Platform) {
        if let Some(path) = platform.picked.take() {
            self.open_document(&path);
        }
        self.poll(platform);
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));

        let (top, bottom) = platform.insets;
        let typing = bottom > 150.0;
        if top > 0.5 {
            egui::Panel::top("inset-top").exact_size(top).show_separator_line(false).frame(egui::Frame::new().fill(BG)).show(ui, |_| {});
        }
        if bottom > 0.5 {
            egui::Panel::bottom("inset-bottom").exact_size(bottom).show_separator_line(false).frame(egui::Frame::new().fill(Color32::BLACK)).show(ui, |_| {});
        }
        egui::Panel::top("status")
            .frame(egui::Frame::new().fill(SURFACE).inner_margin(egui::Margin::symmetric(12, 8)))
            .show_separator_line(false)
            .show(ui, |ui| self.status_bar(ui));
        // The tabs, except while the keyboard is up.
        if !typing {
            egui::Panel::bottom("tabs")
                .frame(egui::Frame::new().fill(SURFACE).inner_margin(egui::Margin::symmetric(4, 4)))
                .show_separator_line(false)
                .show(ui, |ui| self.tab_bar(ui));
        }

        platform.terminal = self.page == Page::Terminal;
        if self.page == Page::Terminal {
            egui::Panel::bottom("keys")
                .frame(egui::Frame::new().fill(BG).inner_margin(egui::Margin::symmetric(6, 6)))
                .show_separator_line(false)
                .show(ui, |ui| term::keys(self, ui, platform, typing));
        }
        egui::CentralPanel::default().frame(egui::Frame::new().fill(BG)).show(ui, |ui| {
            // The page under an id of its own, so the panels above coming and
            // going (the tabs step aside for the keyboard) do not make every
            // widget on it a different one -- which drops a text box's focus.
            ui.scope_builder(egui::UiBuilder::new().id(egui::Id::new("page")), |ui| match self.page {
                Page::Call => call::page(self, ui),
                Page::Terminal => term::page(self, ui, platform),
                Page::Fax => fax::page(self, ui, platform),
                Page::Log => log::page(self, ui),
                Page::Settings => settings::page(self, ui),
            });
        });
        self.toast_ui(ui.ctx());
    }

    fn status_bar(&self, ui: &mut egui::Ui) {
        let s = &self.snap;
        let (label, colour) = call_state(s);
        ui.horizontal(|ui| {
            pill(ui, label, colour);
            if s.carrier || s.off_hook {
                if !s.standard.is_empty() && s.standard != "-" {
                    ui.label(RichText::new(s.standard).strong().color(TEXT));
                }
                if let (Some(rx), tx) = (s.receive, s.transmit) {
                    ui.label(RichText::new(format!("\u{2193}{} \u{2191}{}", rate(rx), tx.map_or("-".into(), rate))).monospace().color(TEXT_DIM));
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (line, c) = match (&s.line, s.registered || !self.account.register) {
                    (LineKind::Sip, true) => ("SIP", GOOD),
                    (LineKind::Sip, false) => ("SIP \u{2026}", WARN),
                    (LineKind::SoundCard, _) => ("Sound", GOOD),
                    (LineKind::None, _) => ("No line", TEXT_DIM),
                };
                ui.label(RichText::new(line).small().color(c));
                dot(ui, c);
                if s.t38 {
                    ui.label(RichText::new("T.38").small().color(ACCENT));
                }
                if s.fax_quiet {
                    ui.label(RichText::new("fax: silent").small().color(TEXT_DIM));
                }
                if let Some(secs) = s.recording {
                    ui.label(RichText::new(format!("\u{25CF} {secs:.0}s")).small().color(BAD));
                }
            });
        });
    }

    fn tab_bar(&mut self, ui: &mut egui::Ui) {
        let n = Page::ALL.len() as f32;
        let w = (ui.available_width() / n).floor();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for (page, icon, label) in Page::ALL {
                let selected = self.page == page;
                let (rect, response) = ui.allocate_exact_size(egui::vec2(w, 54.0), egui::Sense::click());
                let colour = if selected { ACCENT } else { TEXT_DIM };
                let painter = ui.painter();
                if selected {
                    painter.rect_filled(egui::Rect::from_center_size(rect.center_top() + egui::vec2(0.0, 17.0), egui::vec2(56.0, 28.0)), 14.0, ACCENT.gamma_multiply(0.22));
                }
                painter.text(rect.center_top() + egui::vec2(0.0, 17.0), egui::Align2::CENTER_CENTER, icon, egui::FontId::proportional(19.0), colour);
                painter.text(rect.center_bottom() - egui::vec2(0.0, 6.0), egui::Align2::CENTER_BOTTOM, label, egui::FontId::proportional(12.0), colour);
                // A dot on a tab with something waiting.
                let badge = match page {
                    Page::Call => self.snap.ringing,
                    Page::Fax => self.snap.fax.is_some(),
                    _ => false,
                };
                if badge && !selected {
                    painter.circle_filled(rect.center_top() + egui::vec2(16.0, 7.0), 4.0, BAD);
                }
                if response.clicked() {
                    self.page = page;
                }
            }
        });
    }

    fn toast_ui(&mut self, ctx: &egui::Context) {
        let Some((text, at)) = &self.toast else { return };
        if at.elapsed().as_secs_f32() > 3.0 {
            self.toast = None;
            return;
        }
        egui::Area::new(egui::Id::new("toast"))
            .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -90.0))
            .show(ctx, |ui| {
                egui::Frame::new().fill(Color32::from_rgb(50, 56, 68)).corner_radius(18.0).inner_margin(egui::Margin::symmetric(16, 10)).show(ui, |ui| {
                    ui.label(RichText::new(text.as_str()).color(TEXT));
                });
            });
    }

    fn open_document(&mut self, path: &std::path::Path) {
        match Document::open(path) {
            Ok(doc) => {
                self.flash(format!("{}: {} page{}", doc.name, doc.sheets.len(), if doc.sheets.len() == 1 { "" } else { "s" }));
                self.doc = Some(doc);
                self.doc_error = None;
                self.doc_page = 0;
                self.doc_texture = None;
                self.page = Page::Fax;
            }
            Err(e) => self.doc_error = Some(e),
        }
    }
}

/// What the call is doing, in a word or two, and its colour.
fn call_state(s: &Snapshot) -> (&'static str, Color32) {
    use modem::State;
    if s.ringing {
        return ("Ringing", WARN);
    }
    if s.retraining {
        return ("Retraining", WARN);
    }
    match s.state {
        Some(State::Data) => ("Online", GOOD),
        Some(State::OnlineCommand) => ("Online (cmd)", GOOD),
        Some(State::Handshaking) if s.fax.is_some() => ("Faxing", ACCENT),
        Some(State::Handshaking) if !s.carrier && s.call != "up" && s.line == LineKind::Sip && s.off_hook => ("Dialling", WARN),
        Some(State::Handshaking) => ("Connecting", WARN),
        _ if s.fax.is_some() => ("Faxing", ACCENT),
        _ => ("Idle", TEXT_DIM),
    }
}

pub fn rate(bps: u32) -> String {
    if bps >= 1000 && bps % 1000 == 0 {
        format!("{}k", bps / 1000)
    } else if bps >= 1000 {
        format!("{:.1}k", bps as f64 / 1000.0)
    } else {
        bps.to_string()
    }
}
