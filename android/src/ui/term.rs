//! The Terminal page: what the modem says, through a terminal emulator, and
//! what is typed back -- AT commands before a call, a board's menus during
//! one.

use eframe::egui::{self, Color32, RichText};

use super::theme::*;
use super::{App, Platform};
use crate::engine::Command;

/// The sixteen ANSI colours, as a PC drew them.
const PALETTE: [Color32; 16] = [
    Color32::from_rgb(0, 0, 0),
    Color32::from_rgb(170, 0, 0),
    Color32::from_rgb(0, 170, 0),
    Color32::from_rgb(170, 85, 0),
    Color32::from_rgb(0, 0, 170),
    Color32::from_rgb(170, 0, 170),
    Color32::from_rgb(0, 170, 170),
    Color32::from_rgb(200, 200, 200),
    Color32::from_rgb(85, 85, 85),
    Color32::from_rgb(255, 85, 85),
    Color32::from_rgb(85, 255, 85),
    Color32::from_rgb(255, 255, 85),
    Color32::from_rgb(85, 85, 255),
    Color32::from_rgb(255, 85, 255),
    Color32::from_rgb(85, 255, 255),
    Color32::from_rgb(255, 255, 255),
];

pub fn page(app: &mut App, ui: &mut egui::Ui, platform: &mut Platform) {
    let typed = keys_to_bytes(ui);
    if !typed.is_empty() {
        app.shared.send(Command::Type(typed));
    }
    let (cols, rows) = app.term.size();
    let probe = egui::FontId::monospace(10.0);
    let w10 = ui.ctx().fonts_mut(|f| f.glyph_width(&probe, 'M'));
    let fit = if app.settings.font > 0.0 { app.settings.font } else { (10.0 * (ui.available_width() - 8.0) / (cols as f32 * w10)).clamp(5.0, 24.0) };
    let font = egui::FontId::monospace(fit);
    let (cw, ch) = ui.ctx().fonts_mut(|f| (f.glyph_width(&font, 'M'), f.row_height(&font)));
    egui::ScrollArea::both().auto_shrink([false, false]).stick_to_bottom(true).show(ui, |ui| {
        let size = egui::vec2(cw * cols as f32 + 8.0, ch * rows as f32 + 8.0);
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
        if response.clicked() {
            platform.keyboard = Some(true);
        }
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 8.0, PALETTE[0]);
        let origin = rect.min + egui::vec2(4.0, 4.0);
        let (cur_row, cur_col) = app.term.cursor();
        for r in 0..rows {
            let cells = app.term.row_cells(r);
            let y = origin.y + r as f32 * ch;
            let mut job = egui::text::LayoutJob::default();
            for (c, cell) in cells.iter().enumerate() {
                let (fg, bg) = cell.attr.resolved();
                let bg_c = PALETTE[usize::from(bg) & 15];
                if bg != 0 {
                    p.rect_filled(egui::Rect::from_min_size(egui::pos2(origin.x + c as f32 * cw, y), egui::vec2(cw, ch)), 0.0, bg_c);
                }
                let mut buf = [0u8; 4];
                job.append(cell.ch.encode_utf8(&mut buf), 0.0, egui::TextFormat::simple(font.clone(), PALETTE[usize::from(fg) & 15]));
            }
            job.wrap.max_width = f32::INFINITY;
            let galley = ui.ctx().fonts_mut(|f| f.layout_job(job));
            p.galley(egui::pos2(origin.x, y), galley, Color32::WHITE);
        }
        // The cursor, blinking.
        let on = (ui.input(|i| i.time) * 2.0) as i64 % 2 == 0;
        if on {
            let at = egui::pos2(origin.x + cur_col as f32 * cw, origin.y + cur_row as f32 * ch);
            p.rect_filled(egui::Rect::from_min_size(at + egui::vec2(0.0, ch - 3.0), egui::vec2(cw, 3.0)), 0.0, GOOD);
        }
    });
}

/// The keys a phone keyboard does not have.
pub fn keys(app: &mut App, ui: &mut egui::Ui, platform: &mut Platform, typing: bool) {
    const KEYS: [(&str, &[u8]); 9] = [
        ("Esc", b"\x1b"),
        ("Tab", b"\t"),
        ("^C", b"\x03"),
        ("\u{23F4}", b"\x1b[D"),
        ("\u{23F6}", b"\x1b[A"),
        ("\u{23F7}", b"\x1b[B"),
        ("\u{23F5}", b"\x1b[C"),
        ("+++", b"+++"),
        ("Ent", b"\r"),
    ];
    let n = KEYS.len() as f32 + 1.0;
    let gap = 4.0;
    let w = ((ui.available_width() - gap * (n - 1.0)) / n).floor();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        ui.spacing_mut().button_padding.x = 2.0;
        for (label, bytes) in KEYS {
            if ui.add(egui::Button::new(RichText::new(label).size(15.0)).min_size(egui::vec2(w, 40.0))).clicked() {
                app.shared.send(Command::Type(bytes.to_vec()));
            }
        }
        let kb = if typing { "Hide" } else { "\u{2328}" };
        if ui.add(egui::Button::new(RichText::new(kb).size(15.0)).fill(ACCENT.gamma_multiply(0.5)).min_size(egui::vec2(w, 40.0))).clicked() {
            platform.keyboard = Some(!typing);
        }
    });
}

/// What was typed this frame, as the bytes a terminal sends.
fn keys_to_bytes(ui: &egui::Ui) -> Vec<u8> {
    use egui::{Event, Key};
    let mut out = Vec::new();
    ui.input(|i| {
        for event in &i.events {
            match event {
                Event::Text(t) => out.extend_from_slice(t.as_bytes()),
                Event::Paste(t) => out.extend(t.replace("\r\n", "\r").replace('\n', "\r").bytes()),
                Event::Key { key, pressed: true, modifiers, .. } => {
                    if modifiers.ctrl
                        && let Some(c) = key.name().chars().next().filter(|c| c.is_ascii_alphabetic())
                    {
                        out.push(c.to_ascii_uppercase() as u8 - b'A' + 1);
                        continue;
                    }
                    match key {
                        Key::Enter => out.push(b'\r'),
                        Key::Backspace => out.push(0x08),
                        Key::Tab => out.push(b'\t'),
                        Key::Escape => out.push(0x1b),
                        Key::Delete => out.push(0x7f),
                        Key::ArrowUp => out.extend_from_slice(b"\x1b[A"),
                        Key::ArrowDown => out.extend_from_slice(b"\x1b[B"),
                        Key::ArrowRight => out.extend_from_slice(b"\x1b[C"),
                        Key::ArrowLeft => out.extend_from_slice(b"\x1b[D"),
                        _ => {}
                    }
                }
                _ => {}
            }
        }
    });
    out
}
