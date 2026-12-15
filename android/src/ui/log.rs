//! The Log page: everything the line and the modem had to say, with the
//! time on it -- what to read when a call does not go through.

use eframe::egui::{self, RichText};

use super::App;
use super::theme::*;

pub fn page(app: &mut App, ui: &mut egui::Ui) {
    egui::Frame::new().inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{} lines", app.log.len())).color(TEXT_DIM));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Clear").clicked() {
                    app.log.clear();
                }
                if ui.button("Copy all").clicked() {
                    let text: String = app.log.iter().map(|(t, l)| format!("{t} {l}\n")).collect();
                    ui.ctx().copy_text(text);
                    app.flash("The log is on the clipboard");
                }
            });
        });
        egui::ScrollArea::vertical().auto_shrink([false, false]).stick_to_bottom(true).show(ui, |ui| {
            if app.log.is_empty() {
                ui.label(RichText::new("Nothing yet. Open a line and make a call: every step of it is written here.").color(TEXT_DIM));
            }
            for (t, line) in &app.log {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(t).monospace().small().color(TEXT_DIM));
                    let colour = if line.contains("fail") || line.contains("NO CARRIER") || line.contains("could not") { BAD } else { TEXT };
                    ui.label(RichText::new(line).small().color(colour));
                });
            }
        });
    });
}
