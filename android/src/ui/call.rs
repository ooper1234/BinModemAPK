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
            egui::ComboBox::from_id_salt("mode")
                .selected_text(RichText::new(app.settings.mode_name()).strong())
                .width(ui.available_width())
                .show_ui(ui, |ui| {
                    for (name, ms) in MODES {
                        ui.selectable_value(&mut app.settings.mode, ms.to_owned(), name);
                    }
                });
        });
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
        if s.points.len() > 8 {
            ui.add_space(6.0);
            scatter(ui, &s.points);
        }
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

/// The receiver's decisions, as dots.
fn scatter(ui: &mut egui::Ui, points: &[(f32, f32)]) {
    let side = ui.available_width().min(220.0);
    ui.vertical_centered(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::hover());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 12.0, Color32::from_rgb(12, 14, 18));
        p.line_segment([rect.center_top(), rect.center_bottom()], egui::Stroke::new(1.0, LINE));
        p.line_segment([rect.left_center(), rect.right_center()], egui::Stroke::new(1.0, LINE));
        let peak = points.iter().map(|(i, q)| i.abs().max(q.abs())).fold(0.0f32, f32::max).max(1e-3) * 1.1;
        let n = points.len();
        for (k, (i, q)) in points.iter().enumerate() {
            let x = rect.center().x + i / peak * rect.width() / 2.0;
            let y = rect.center().y - q / peak * rect.height() / 2.0;
            let a = 0.25 + 0.75 * k as f32 / n as f32;
            p.circle_filled(egui::pos2(x, y), 2.0, ACCENT.gamma_multiply(a));
        }
    });
}
