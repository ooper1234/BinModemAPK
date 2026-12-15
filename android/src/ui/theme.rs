//! Colours, the look of the widgets, and the few pieces every page is built
//! from: cards, pills and big buttons for a finger.

use eframe::egui::{self, Color32, CornerRadius, RichText, Stroke};

pub const BG: Color32 = Color32::from_rgb(16, 18, 23);
pub const SURFACE: Color32 = Color32::from_rgb(24, 27, 34);
pub const CARD: Color32 = Color32::from_rgb(30, 34, 43);
pub const RAISED: Color32 = Color32::from_rgb(42, 47, 59);
pub const LINE: Color32 = Color32::from_rgb(52, 58, 72);
pub const TEXT: Color32 = Color32::from_rgb(232, 235, 242);
pub const TEXT_DIM: Color32 = Color32::from_rgb(146, 154, 171);
pub const ACCENT: Color32 = Color32::from_rgb(96, 165, 250);
pub const GOOD: Color32 = Color32::from_rgb(74, 222, 128);
pub const WARN: Color32 = Color32::from_rgb(251, 191, 36);
pub const BAD: Color32 = Color32::from_rgb(248, 113, 113);
pub const CALL: Color32 = Color32::from_rgb(34, 160, 90);
pub const END: Color32 = Color32::from_rgb(214, 64, 64);

/// The style: dark, rounded, with room for a finger.
pub fn apply(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = CARD;
    v.extreme_bg_color = Color32::from_rgb(12, 14, 18);
    v.faint_bg_color = SURFACE;
    v.override_text_color = Some(TEXT);
    v.selection.bg_fill = ACCENT.gamma_multiply(0.45);
    v.selection.stroke = Stroke::new(1.0, ACCENT);
    v.hyperlink_color = ACCENT;
    let round = CornerRadius::same(10);
    for (w, fill) in [
        (&mut v.widgets.noninteractive, CARD),
        (&mut v.widgets.inactive, RAISED),
        (&mut v.widgets.hovered, Color32::from_rgb(54, 60, 75)),
        (&mut v.widgets.active, Color32::from_rgb(64, 72, 90)),
        (&mut v.widgets.open, RAISED),
    ] {
        w.corner_radius = round;
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    v.widgets.inactive.bg_stroke = Stroke::NONE;
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    ctx.set_visuals(v);
    ctx.all_styles_mut(|style| {
        style.spacing.interact_size = egui::vec2(44.0, 40.0);
        style.spacing.button_padding = egui::vec2(14.0, 9.0);
        style.spacing.item_spacing = egui::vec2(10.0, 10.0);
        style.spacing.slider_width = 180.0;
        style.spacing.combo_height = 420.0;
        style.spacing.scroll.bar_width = 6.0;
        style.interaction.tooltip_delay = f32::INFINITY;
        style.text_styles.insert(egui::TextStyle::Body, egui::FontId::proportional(16.0));
        style.text_styles.insert(egui::TextStyle::Button, egui::FontId::proportional(16.0));
        style.text_styles.insert(egui::TextStyle::Small, egui::FontId::proportional(13.0));
        style.text_styles.insert(egui::TextStyle::Monospace, egui::FontId::monospace(15.0));
        style.text_styles.insert(egui::TextStyle::Heading, egui::FontId::proportional(20.0));
    });
}

/// A card: a titled, rounded panel across the page.
pub fn card<R>(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::new()
        .fill(CARD)
        .corner_radius(16.0)
        .inner_margin(egui::Margin::same(14))
        .outer_margin(egui::Margin::symmetric(0, 4))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if !title.is_empty() {
                ui.label(RichText::new(title).small().strong().color(TEXT_DIM));
                ui.add_space(2.0);
            }
            add(ui)
        })
        .inner
}

/// A coloured label with a rounded background.
pub fn pill(ui: &mut egui::Ui, text: &str, colour: Color32) {
    egui::Frame::new()
        .fill(colour.gamma_multiply(0.18))
        .corner_radius(12.0)
        .inner_margin(egui::Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.label(RichText::new(text).strong().color(colour));
        });
}

pub fn dot(ui: &mut egui::Ui, colour: Color32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
    ui.painter().circle_filled(rect.center(), 4.5, colour);
}

/// A full-width button for a finger, in a colour.
pub fn big_button(ui: &mut egui::Ui, text: &str, fill: Color32, width: f32, enabled: bool) -> egui::Response {
    let b = egui::Button::new(RichText::new(text).size(17.0).strong().color(if enabled { Color32::WHITE } else { TEXT_DIM }))
        .fill(if enabled { fill } else { RAISED })
        .corner_radius(14.0)
        .min_size(egui::vec2(width, 52.0));
    ui.add_enabled(enabled, b)
}

/// One choice among a few, as a row of segments.
pub fn segments<T: PartialEq + Copy>(ui: &mut egui::Ui, value: &mut T, choices: &[(T, &str)]) -> bool {
    let mut changed = false;
    let gap = 4.0;
    let w = ((ui.available_width() - gap * (choices.len() as f32 - 1.0)) / choices.len() as f32).floor();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for (v, label) in choices {
            let on = *value == *v;
            let b = egui::Button::new(RichText::new(*label).color(if on { Color32::WHITE } else { TEXT }))
                .fill(if on { ACCENT.gamma_multiply(0.7) } else { RAISED })
                .corner_radius(10.0)
                .min_size(egui::vec2(w, 40.0));
            if ui.add(b).clicked() && !on {
                *value = *v;
                changed = true;
            }
        }
    });
    changed
}

/// A label on the left and a value or control on the right.
pub fn row(ui: &mut egui::Ui, label: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).color(TEXT_DIM));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), add);
    });
}

/// A switch, as a row: the label on the left, the toggle on the right.
pub fn switch(ui: &mut egui::Ui, label: &str, on: &mut bool) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(label);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let (rect, response) = ui.allocate_exact_size(egui::vec2(48.0, 28.0), egui::Sense::click());
            if response.clicked() {
                *on = !*on;
                changed = true;
            }
            let t = ui.ctx().animate_bool(response.id, *on);
            let fill = if *on { ACCENT } else { LINE };
            ui.painter().rect_filled(rect, 14.0, fill);
            let x = egui::lerp(rect.left() + 14.0..=rect.right() - 14.0, t);
            ui.painter().circle_filled(egui::pos2(x, rect.center().y), 11.0, Color32::WHITE);
        });
    });
    changed
}
