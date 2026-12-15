//! The Fax page: a document to send, the number to send it to, the call as
//! it goes, and the pages that come in.

use eframe::egui::{self, RichText};

use super::theme::*;
use super::{App, Pick, Platform};
use crate::doc::Tone;
use crate::engine::Command;

pub fn page(app: &mut App, ui: &mut egui::Ui, platform: &mut Platform) {
    if let Some(i) = app.viewing {
        return view_received(app, ui, i, platform);
    }
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        egui::Frame::new().inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
            if let Some(f) = app.snap.fax.clone() {
                progress_card(ui, &f, app.snap.t38);
            }
            document_card(app, ui, platform);
            send_card(app, ui);
            received_card(app, ui);
            ui.add_space(20.0);
        });
    });
}

fn progress_card(ui: &mut egui::Ui, f: &crate::engine::FaxProgress, t38: bool) {
    card(ui, if f.sending { "SENDING" } else { "RECEIVING" }, |ui| {
        ui.label(RichText::new(f.phase).size(17.0).strong());
        if f.sheets > 0 {
            ui.label(RichText::new(format!("Page {} of {}", f.sheet.max(1), f.sheets)).color(TEXT_DIM));
        } else if f.received > 0 {
            ui.label(RichText::new(format!("{} page{} received", f.received, if f.received == 1 { "" } else { "s" })).color(TEXT_DIM));
        }
        if t38 {
            ui.label(RichText::new("Over T.38: the pages go as data, with no sound to hear.").small().color(ACCENT));
        }
        if f.rate > 0 {
            ui.label(RichText::new(format!("{} bit/s", f.rate)).color(TEXT_DIM));
        }
        if let Some(p) = f.progress {
            ui.add(egui::ProgressBar::new(p as f32).desired_height(10.0).fill(ACCENT));
        }
        if let Some(t) = &f.trouble {
            ui.label(RichText::new(t).color(BAD));
        }
    });
}

fn document_card(app: &mut App, ui: &mut egui::Ui, platform: &mut Platform) {
    card(ui, "DOCUMENT", |ui| {
        let w = (ui.available_width() - 10.0) / 2.0;
        ui.horizontal(|ui| {
            if big_button(ui, "\u{1F5BC}  Photos", RAISED, w, true).clicked() {
                platform.pick = Some(Pick::Photos);
            }
            if big_button(ui, "\u{1F4C1}  Files", RAISED, w, true).clicked() {
                platform.pick = Some(Pick::Files);
            }
        });
        if let Some(e) = &app.doc_error {
            ui.label(RichText::new(e).color(BAD));
        }
        let Some(doc) = app.doc.clone() else {
            ui.label(RichText::new("Pick a photo, a picture or a PDF to send.").color(TEXT_DIM));
            return;
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new(&doc.name).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Remove").clicked() {
                    app.doc = None;
                    app.doc_texture = None;
                }
            });
        });
        ui.label(RichText::new("Tone").small().color(TEXT_DIM));
        segments(ui, &mut app.settings.fax_tone, &[(Tone::Text, "Text"), (Tone::Photo, "Photo"), (Tone::Grey, "Grey"), (Tone::Colour, "Colour")]);
        ui.label(RichText::new("Resolution").small().color(TEXT_DIM));
        segments(ui, &mut app.settings.fax_fine, &[(false, "Standard"), (true, "Fine")]);
        if app.settings.fax_tone.jpeg() {
            ui.label(RichText::new("Grey and colour go as JPEG, with error correction, to a machine that reads it; others get black and white.").small().color(TEXT_DIM));
        }
        if app.doc.is_none() {
            return;
        }
        preview(app, ui, &doc);
    });
}

/// The page in view, as it will go.
fn preview(app: &mut App, ui: &mut egui::Ui, doc: &crate::doc::Document) {
    let n = doc.sheets.len();
    app.doc_page = app.doc_page.min(n.saturating_sub(1));
    if n > 1 {
        ui.horizontal(|ui| {
            if ui.add_enabled(app.doc_page > 0, egui::Button::new("\u{25C0}")).clicked() {
                app.doc_page -= 1;
            }
            ui.label(format!("Page {} of {n}", app.doc_page + 1));
            if ui.add_enabled(app.doc_page + 1 < n, egui::Button::new("\u{25B6}")).clicked() {
                app.doc_page += 1;
            }
        });
    }
    let key = format!("{}-{}-{:?}-{}", doc.name, app.doc_page, app.settings.fax_tone, app.settings.fax_fine);
    if app.doc_texture.as_ref().is_none_or(|(k, _)| *k != key) {
        let sheet = &doc.sheets[app.doc_page];
        let (w, h, rgb) = match app.settings.fax_tone {
            Tone::Colour => (fax::page::WIDTH, sheet.height, sheet.rgb.clone()),
            Tone::Grey => {
                let g: Vec<u8> = sheet.rgb.chunks(3).flat_map(|p| {
                    let v = (0.299 * f32::from(p[0]) + 0.587 * f32::from(p[1]) + 0.114 * f32::from(p[2])) as u8;
                    [v, v, v]
                }).collect();
                (fax::page::WIDTH, sheet.height, g)
            }
            _ => {
                let resolution = if app.settings.fax_fine { fax::page::Resolution::Fine } else { fax::page::Resolution::Standard };
                let one = crate::doc::Document { name: doc.name.clone(), sheets: vec![sheet.clone()] };
                let (pages, _) = one.pages(resolution, app.settings.fax_tone);
                crate::doc::page_rgb(&pages[0])
            }
        };
        let image = egui::ColorImage::from_rgb([w, h], &rgb);
        let tex = ui.ctx().load_texture("fax-doc", image, egui::TextureOptions::LINEAR);
        app.doc_texture = Some((key, tex));
    }
    if let Some((_, tex)) = &app.doc_texture {
        let size = tex.size_vec2();
        let w = ui.available_width();
        // Square pels for the colour sheets; a bilevel page's lines are
        // stretched back to the paper's shape.
        let aspect = match app.settings.fax_tone {
            Tone::Colour | Tone::Grey => size.y / size.x,
            _ => size.y / size.x * if app.settings.fax_fine { 8.04 / 7.7 } else { 8.04 / 3.85 },
        };
        ui.add(egui::Image::new(tex).fit_to_exact_size(egui::vec2(w, w * aspect)).corner_radius(6.0));
    }
}

fn send_card(app: &mut App, ui: &mut egui::Ui) {
    card(ui, "SEND OR RECEIVE", |ui| {
        ui.add(
            egui::TextEdit::singleline(&mut app.settings.number)
                .hint_text("Fax number")
                .font(egui::FontId::proportional(20.0))
                .desired_width(f32::INFINITY)
                .margin(egui::Margin::symmetric(12, 10)),
        );
        let busy = app.snap.off_hook;
        let w = ui.available_width();
        if busy {
            if big_button(ui, "Stop", END, w, true).clicked() {
                app.hang_up();
            }
            return;
        }
        let half = (w - 10.0) / 2.0;
        ui.horizontal(|ui| {
            let ready = app.doc.is_some() && !app.settings.number.trim().is_empty();
            if big_button(ui, "Send fax", CALL, half, ready).clicked() {
                send(app);
            }
            if big_button(ui, "Receive", ACCENT, half, true).clicked() {
                receive(app);
            }
        });
        if app.doc.is_none() {
            ui.label(RichText::new("Pick a document above to send it.").small().color(TEXT_DIM));
        }
    });
}

fn send(app: &mut App) {
    let Some(doc) = &app.doc else { return };
    let resolution = if app.settings.fax_fine { fax::page::Resolution::Fine } else { fax::page::Resolution::Standard };
    let (pages, pictures) = doc.pages(resolution, app.settings.fax_tone);
    let ident = if app.settings.fax_ident.trim().is_empty() { "BINMODEM".to_owned() } else { app.settings.fax_ident.trim().to_owned() };
    app.shared.send(Command::FaxPages {
        pages,
        pictures,
        ident,
        ecm: app.settings.fax_ecm || app.settings.fax_tone.jpeg(),
        v34: app.settings.fax_v34,
    });
    let number = app.settings.number.trim().to_owned();
    app.shared.send(Command::AutoAnswer(app.settings.auto_answer));
    app.shared.send(Command::Commands(vec!["AT+FCLASS=1".to_owned(), format!("ATD{number}")]));
}

/// Take a call that is ringing as a fax; or, with none, answer the next one.
fn receive(app: &mut App) {
    let ident = if app.settings.fax_ident.trim().is_empty() { "BINMODEM".to_owned() } else { app.settings.fax_ident.trim().to_owned() };
    app.shared.send(Command::FaxPages { pages: Vec::new(), pictures: Vec::new(), ident, ecm: app.settings.fax_ecm, v34: app.settings.fax_v34 });
    if app.snap.ringing {
        app.shared.send(Command::Commands(vec!["AT+FCLASS=1".to_owned(), "ATA".to_owned()]));
    } else {
        app.shared.send(Command::Commands(vec!["AT+FCLASS=1".to_owned()]));
        app.shared.send(Command::AutoAnswer(true));
        app.flash("Waiting for a fax: the next call is answered as one");
    }
}

fn received_card(app: &mut App, ui: &mut egui::Ui) {
    if app.received.is_empty() {
        return;
    }
    card(ui, "RECEIVED", |ui| {
        let w = ((ui.available_width() - 20.0) / 3.0).floor();
        ui.horizontal_wrapped(|ui| {
            for i in 0..app.received.len() {
                let tex = texture(ui, &mut app.received[i], i);
                let r = &app.received[i];
                let aspect = r.h as f32 / r.w as f32 * r.stretch;
                let resp = ui.add(egui::Image::new(&tex).fit_to_exact_size(egui::vec2(w, (w * aspect).min(w * 1.6))).corner_radius(6.0).sense(egui::Sense::click()));
                if resp.clicked() {
                    app.viewing = Some(i);
                }
            }
        });
    });
}

fn texture(ui: &egui::Ui, r: &mut super::ReceivedView, i: usize) -> egui::TextureHandle {
    if r.texture.is_none() {
        let image = egui::ColorImage::from_rgb([r.w, r.h], &r.rgb);
        r.texture = Some(ui.ctx().load_texture(format!("rx-{i}"), image, egui::TextureOptions::LINEAR));
    }
    r.texture.clone().unwrap()
}

fn view_received(app: &mut App, ui: &mut egui::Ui, i: usize, platform: &mut Platform) {
    ui.horizontal(|ui| {
        if ui.button("\u{2190} Back").clicked() {
            app.viewing = None;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("Save").clicked() {
                let r = &app.received[i];
                let dir = platform.files_dir.join("faxes");
                let _ = std::fs::create_dir_all(&dir);
                let path = dir.join(format!("fax-{}-{}.png", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()), i + 1));
                match crate::doc::save_png(&path, r.w, r.h, r.rgb.clone()) {
                    Ok(()) => app.flash(format!("Saved {}", path.display())),
                    Err(e) => app.flash(format!("Could not save: {e}")),
                }
            }
        });
    });
    let Some(r) = app.received.get_mut(i) else {
        app.viewing = None;
        return;
    };
    let tex = texture(ui, r, i);
    let aspect = r.h as f32 / r.w as f32 * r.stretch;
    egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
        let w = ui.available_width();
        ui.add(egui::Image::new(&tex).fit_to_exact_size(egui::vec2(w, w * aspect)));
    });
}
