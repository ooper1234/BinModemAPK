//! The Call page: the line, the number and the mode, the keys a call is made
//! with, and what the call is doing once it is.

use eframe::egui::{self, Color32, RichText};

use super::theme::*;
use super::{App, rate};
use crate::engine::{Command, LineKind};
use crate::settings::MODES;

pub fn page(app: &mut App, ui: &mut egui::Ui) {
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        egui::Frame::new().inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
            if app.snap.ringing {
                incoming(app, ui);
            }
            line_card(app, ui);
            dial_card(app, ui);
            if app.snap.off_hook || app.snap.carrier {
                connection_card(app, ui);
            }
            if app.snap.line != LineKind::None {
                scopes_card(app, ui);
            }
            ui.add_space(20.0);
        });
    });
}

fn incoming(app: &mut App, ui: &mut egui::Ui) {
    egui::Frame::new().fill(WARN.gamma_multiply(0.16)).corner_radius(16.0).inner_margin(egui::Margin::same(14)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new("Incoming call").small().strong().color(WARN));
        let who = app.snap.peer.clone().unwrap_or_else(|| "unknown".to_owned());
        ui.label(RichText::new(who).size(18.0).strong());
        ui.add_space(6.0);
        let w = (ui.available_width() - 10.0) / 2.0;
        ui.horizontal(|ui| {
            if big_button(ui, "Answer", CALL, w, true).clicked() {
                app.answer();
            }
            if big_button(ui, "Decline", END, w, true).clicked() {
                app.hang_up();
            }
        });
    });
}

fn line_card(app: &mut App, ui: &mut egui::Ui) {
    card(ui, "LINE", |ui| {
        let s = &app.snap;
        let (title, detail, colour) = match &s.line {
            LineKind::Sip if s.registered => ("SIP", format!("Registered as {}", s.account), GOOD),
            // An account that does not register is ready as soon as it is open.
            LineKind::Sip if !app.account.register => ("SIP", format!("Ready; calls go to {}", app.account.registrar), GOOD),
            LineKind::Sip => ("SIP", format!("Registering {}\u{2026}", if s.account.is_empty() { &app.account.registrar } else { &s.account }), WARN),
            LineKind::SoundCard => ("Sound card", "The phone's microphone and speaker".to_owned(), GOOD),
            LineKind::None => ("Not connected", "Open a line to make or take calls".to_owned(), TEXT_DIM),
        };
        ui.horizontal(|ui| {
            dot(ui, colour);
            ui.label(RichText::new(title).size(18.0).strong());
        });
        ui.label(RichText::new(detail).color(TEXT_DIM));
        if let Some(e) = &s.line_error {
            ui.label(RichText::new(e).color(BAD));
        }
        ui.add_space(4.0);
        let open = s.line != LineKind::None;
        let w = ui.available_width();
        if open {
            if ui.add(egui::Button::new("Disconnect").min_size(egui::vec2(w, 42.0))).clicked() {
                app.shared.send(Command::CloseLine);
            }
        } else {
            let sip_ready = !app.account.registrar.trim().is_empty();
            let half = (w - 10.0) / 2.0;
            ui.horizontal(|ui| {
                if big_button(ui, "Connect SIP", ACCENT, half, sip_ready).clicked() {
                    app.settings.line = "sip".to_owned();
                    app.open_line();
                }
                if big_button(ui, "Sound card", RAISED, half, true).clicked() {
                    app.settings.line = "card".to_owned();
                    app.open_line();
                }
            });
            if !sip_ready {
                if ui.link("Set up a SIP account in Settings").clicked() {
                    app.page = super::Page::Settings;
                }
            }
        }
    });
}

fn dial_card(app: &mut App, ui: &mut egui::Ui) {
    card(ui, "CALL", |ui| {
        let busy = app.snap.off_hook;
        ui.add(
            egui::TextEdit::singleline(&mut app.settings.number)
                .hint_text("Number or sip:address")
                .font(egui::FontId::proportional(22.0))
                .desired_width(f32::INFINITY)
                .margin(egui::Margin::symmetric(12, 10)),
        );
        ui.horizontal(|ui| {
            ui.label(RichText::new("Mode").color(TEXT_DIM));
            // V.8, beside the mode it negotiates from: lit while on.
            let v8 = egui::Button::new(RichText::new("V.8").strong().color(if app.settings.v8 { egui::Color32::WHITE } else { TEXT_DIM }))
                .fill(if app.settings.v8 { ACCENT.gamma_multiply(0.7) } else { RAISED })
                .min_size(egui::vec2(56.0, 40.0));
            let mode_w = ui.available_width() - 66.0;
            egui::ComboBox::from_id_salt("mode")
                .selected_text(RichText::new(app.settings.mode_name()).strong())
                .width(mode_w)
                .show_ui(ui, |ui| {
                    for (name, ms) in MODES {
                        ui.selectable_value(&mut app.settings.mode, ms.to_owned(), name);
                    }
                });
            if ui.add(v8).clicked() {
                app.settings.v8 = !app.settings.v8;
            }
        });
        if !app.settings.v8 {
            ui.label(RichText::new(format!("V.8 off: {} only, with no negotiation.", app.settings.mode_name())).small().color(TEXT_DIM));
        }
        ui.add_space(4.0);
        let w = ui.available_width();
        if busy {
            if big_button(ui, "Hang up", END, w, true).clicked() {
                app.hang_up();
            }
        } else {
            let half = (w - 10.0) / 2.0;
            ui.horizontal(|ui| {
                let number = app.settings.number.clone();
                if big_button(ui, "\u{260E}  Call", CALL, half, true).clicked() {
                    app.dial(&number);
                }
                if big_button(ui, "Answer", RAISED, half, true).clicked() {
                    app.answer();
                }
            });
        }
    });
}

fn connection_card(app: &mut App, ui: &mut egui::Ui) {
    let s = app.snap.clone();
    card(ui, "CONNECTION", |ui| {
        ui.horizontal(|ui| {
            let (label, colour) = super::call_state(&s);
            pill(ui, label, colour);
            ui.label(RichText::new(s.standard).size(18.0).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let t = s.seconds as u64;
                ui.label(RichText::new(format!("{}:{:02}", t / 60, t % 60)).monospace().color(TEXT_DIM));
            });
        });
        if !s.phase.is_empty() {
            ui.label(RichText::new(s.phase).color(TEXT_DIM));
        }
        ui.add_space(4.0);
        ui.columns(2, |c| {
            stat(&mut c[0], "Receive", s.receive.map_or("\u{2014}".into(), |r| format!("{} bit/s", rate(r))));
            stat(&mut c[1], "Send", s.transmit.map_or("\u{2014}".into(), |r| format!("{} bit/s", rate(r))));
        });
        ui.columns(2, |c| {
            stat(&mut c[0], "Error control", if s.error_control.is_empty() { "\u{2014}".into() } else { s.error_control.to_owned() });
            stat(&mut c[1], "Compression", s.compression.unwrap_or("\u{2014}").to_owned());
        });
        ui.add_space(6.0);
        level_meter(ui, s.level_db);
    });
}

fn stat(ui: &mut egui::Ui, label: &str, value: String) {
    ui.label(RichText::new(label).small().color(TEXT_DIM));
    ui.label(RichText::new(value).strong());
}

/// The received level, -70 to 0 dBFS.
fn level_meter(ui: &mut egui::Ui, db: f32) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Level").small().color(TEXT_DIM));
        let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width() - 70.0, 10.0), egui::Sense::hover());
        ui.painter().rect_filled(rect, 5.0, RAISED);
        let f = ((db + 70.0) / 70.0).clamp(0.0, 1.0);
        let c = if db > -6.0 { BAD } else if db > -45.0 { GOOD } else { WARN };
        ui.painter().rect_filled(egui::Rect::from_min_size(rect.min, egui::vec2(rect.width() * f, rect.height())), 5.0, c);
        ui.label(RichText::new(format!("{db:.0} dB")).small().monospace().color(TEXT_DIM));
    });
}

/// Rows the spectrogram keeps: some five seconds.
pub const WATERFALL_ROWS: usize = 160;
const FLOOR_DB: f32 = -100.0;
const CEILING_DB: f32 = -10.0;

/// The spectrogram, the oscilloscope and the constellation.
fn scopes_card(app: &mut App, ui: &mut egui::Ui) {
    card(ui, "SCOPES", |ui| {
        ui.label(RichText::new("Spectrum, 0 \u{2013} 4000 Hz").small().color(TEXT_DIM));
        spectrum_line(ui, app.waterfall.back().map(Vec::as_slice).unwrap_or(&[]));
        waterfall(app, ui);
        ui.add_space(6.0);
        ui.label(RichText::new("Oscilloscope, 20 ms").small().color(TEXT_DIM));
        oscilloscope(ui, &app.snap.wave);
        if app.snap.points.len() > 8 {
            ui.add_space(6.0);
            ui.label(RichText::new(format!("Constellation, {} symbols", app.snap.points.len())).small().color(TEXT_DIM));
            scatter(ui, &app.snap.points);
        }
    });
}

/// dB onto 0..1 of the scale drawn.
fn scaled(db: f32) -> f32 {
    ((db - FLOOR_DB) / (CEILING_DB - FLOOR_DB)).clamp(0.0, 1.0)
}

/// Dark blue through cyan and yellow to red, for a level 0..1.
fn heat(v: f32) -> Color32 {
    let stops: [(f32, [f32; 3]); 5] = [
        (0.0, [8.0, 10.0, 24.0]),
        (0.3, [20.0, 40.0, 140.0]),
        (0.55, [20.0, 180.0, 200.0]),
        (0.8, [250.0, 220.0, 60.0]),
        (1.0, [250.0, 60.0, 40.0]),
    ];
    for w in stops.windows(2) {
        let ((a, ca), (b, cb)) = (w[0], w[1]);
        if v <= b {
            let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
            let c = |i: usize| (ca[i] + (cb[i] - ca[i]) * t) as u8;
            return Color32::from_rgb(c(0), c(1), c(2));
        }
    }
    Color32::from_rgb(250, 60, 40)
}

/// The latest spectrum as a filled line, with the frequencies marked.
fn spectrum_line(ui: &mut egui::Ui, row: &[f32]) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 80.0), egui::Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 8.0, Color32::from_rgb(12, 14, 18));
    for khz in 1..4 {
        let x = rect.left() + rect.width() * khz as f32 / 4.0;
        p.line_segment([egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())], egui::Stroke::new(1.0, LINE));
        p.text(egui::pos2(x + 3.0, rect.top() + 2.0), egui::Align2::LEFT_TOP, format!("{khz}k"), egui::FontId::proportional(10.0), TEXT_DIM);
    }
    if row.len() < 2 {
        return;
    }
    let pts: Vec<egui::Pos2> = row
        .iter()
        .enumerate()
        .map(|(k, db)| egui::pos2(rect.left() + rect.width() * k as f32 / (row.len() - 1) as f32, rect.bottom() - rect.height() * scaled(*db)))
        .collect();
    p.add(egui::Shape::line(pts, egui::Stroke::new(1.5, GOOD)));
}

/// The spectrogram: newest at the top, time running down.
fn waterfall(app: &mut App, ui: &mut egui::Ui) {
    let bins = crate::engine::BINS;
    if app.waterfall_dirty || app.waterfall_texture.is_none() {
        app.waterfall_dirty = false;
        let mut pixels = vec![heat(0.0); bins * WATERFALL_ROWS];
        for (age, row) in app.waterfall.iter().rev().enumerate() {
            for (k, db) in row.iter().enumerate().take(bins) {
                pixels[age * bins + k] = heat(scaled(*db));
            }
        }
        let image = egui::ColorImage { size: [bins, WATERFALL_ROWS], pixels, source_size: egui::vec2(bins as f32, WATERFALL_ROWS as f32) };
        match &mut app.waterfall_texture {
            Some(t) => t.set(image, egui::TextureOptions::LINEAR),
            None => app.waterfall_texture = Some(ui.ctx().load_texture("waterfall", image, egui::TextureOptions::LINEAR)),
        }
    }
    if let Some(t) = &app.waterfall_texture {
        let w = ui.available_width();
        ui.add(egui::Image::new(t).fit_to_exact_size(egui::vec2(w, 150.0)).maintain_aspect_ratio(false).corner_radius(8.0));
    }
}

/// The waveform that arrived, as an oscilloscope draws it.
fn oscilloscope(ui: &mut egui::Ui, wave: &[f32]) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 90.0), egui::Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 8.0, Color32::from_rgb(12, 14, 18));
    p.line_segment([rect.left_center(), rect.right_center()], egui::Stroke::new(1.0, LINE));
    if wave.len() < 2 {
        return;
    }
    // Scaled to what is there, so a quiet line still shows its shape.
    let peak = wave.iter().fold(0.0f32, |m, s| m.max(s.abs())).max(1e-4);
    let pts: Vec<egui::Pos2> = wave
        .iter()
        .enumerate()
        .map(|(k, s)| egui::pos2(rect.left() + rect.width() * k as f32 / (wave.len() - 1) as f32, rect.center().y - s / peak * rect.height() * 0.45))
        .collect();
    p.add(egui::Shape::line(pts, egui::Stroke::new(1.5, ACCENT)));
}

/// The receiver's decisions, a dot a symbol, the newest brightest.
fn scatter(ui: &mut egui::Ui, points: &[(f32, f32)]) {
    let side = ui.available_width().min(300.0);
    ui.vertical_centered(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::hover());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 12.0, Color32::from_rgb(12, 14, 18));
        p.line_segment([rect.center_top(), rect.center_bottom()], egui::Stroke::new(1.0, LINE));
        p.line_segment([rect.left_center(), rect.right_center()], egui::Stroke::new(1.0, LINE));
        let peak = points.iter().map(|(i, q)| i.abs().max(q.abs())).fold(0.0f32, f32::max).max(1e-3) * 1.08;
        let n = points.len();
        for (k, (i, q)) in points.iter().enumerate() {
            let x = rect.center().x + i / peak * rect.width() / 2.0;
            let y = rect.center().y - q / peak * rect.height() / 2.0;
            let a = 0.3 + 0.7 * k as f32 / n as f32;
            p.circle_filled(egui::pos2(x, y), 1.6, GOOD.gamma_multiply(a));
        }
    });
}
