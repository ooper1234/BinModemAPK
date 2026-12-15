//! The Settings page: the line and the SIP account, the modem's options, the
//! fax machine's, and the terminal's.

use eframe::egui::{self, RichText};

use super::App;
use super::theme::*;
use crate::engine::Command;

pub fn page(app: &mut App, ui: &mut egui::Ui) {
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        egui::Frame::new().inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
            card(ui, "LINE", |ui| {
                let mut choice: &str = if app.settings.line == "card" { "card" } else { "sip" };
                if segments(ui, &mut choice, &[("sip", "SIP"), ("card", "Sound card")]) {
                    app.settings.line = choice.to_owned();
                }
                switch(ui, "Connect when the app opens", &mut app.settings.auto_open);
            });
            sip_card(app, ui);
            card(ui, "MODEM", |ui| {
                switch(ui, "V.8 (negotiate the mode)", &mut app.settings.v8);
                switch(ui, "V.8 bis before V.8", &mut app.settings.v8bis);
                switch(ui, "Error control (V.42, MNP)", &mut app.settings.error_control);
                switch(ui, "Compression (V.42bis, V.44)", &mut app.settings.compression);
                switch(ui, "V.92 PCM upstream", &mut app.settings.pcm_upstream);
                switch(ui, "Answer calls automatically", &mut app.settings.auto_answer);
                switch(ui, "Record calls", &mut app.settings.record);
                ui.label(RichText::new("Drive level").small().color(TEXT_DIM));
                ui.add(egui::Slider::new(&mut app.settings.drive, 0.02..=1.0).logarithmic(true).custom_formatter(|v, _| format!("{:.0} dB", 20.0 * v.log10())));
                ui.label(RichText::new("Extra AT commands before each call").small().color(TEXT_DIM));
                ui.add(egui::TextEdit::singleline(&mut app.settings.init).hint_text("e.g. ATS7=90").desired_width(f32::INFINITY).margin(egui::Margin::symmetric(10, 9)));
            });
            sound_card(app, ui);
            card(ui, "FAX", |ui| {
                ui.label(RichText::new("This machine's name (TSI/CSI)").small().color(TEXT_DIM));
                ui.add(egui::TextEdit::singleline(&mut app.settings.fax_ident).hint_text("+1 555 0100").desired_width(f32::INFINITY).margin(egui::Margin::symmetric(10, 9)));
                switch(ui, "Error correction (ECM)", &mut app.settings.fax_ecm);
                switch(ui, "V.34 fax (Super G3)", &mut app.settings.fax_v34);
                let was = app.settings.fax_t38;
                switch(ui, "Fax over T.38", &mut app.settings.fax_t38);
                ui.label(RichText::new("T.38 is surer over the internet, but its pages go as data and make no sound. Off, a fax stays sound on the call, and can be heard.").small().color(TEXT_DIM));
                if app.settings.fax_t38 != was && app.snap.line == crate::engine::LineKind::Sip {
                    app.shared.send(Command::OpenSip(app.sip_account()));
                    app.flash("Reconnecting with the new T.38 setting");
                }
            });
            card(ui, "TERMINAL", |ui| {
                let mut fit = app.settings.font == 0.0;
                if switch(ui, "Fit 80 columns to the screen", &mut fit) {
                    app.settings.font = if fit { 0.0 } else { 12.0 };
                }
                if !fit {
                    ui.add(egui::Slider::new(&mut app.settings.font, 6.0..=24.0).text("size"));
                }
            });
            card(ui, "ABOUT", |ui| {
                ui.label(RichText::new("BinModem for Android").strong());
                ui.label(RichText::new(concat!("App ", env!("CARGO_PKG_VERSION"), " \u{00B7} modem: BinModem by CasualArclamp")).small().color(TEXT_DIM));
            });
            ui.add_space(20.0);
        });
    });
}

fn sip_card(app: &mut App, ui: &mut egui::Ui) {
    card(ui, "SIP ACCOUNT", |ui| {
        let a = &mut app.account;
        field(ui, "Server", &mut a.registrar, "sip.example.com", false);
        field(ui, "Username", &mut a.username, "", false);
        field(ui, "Password", &mut a.password, "", true);
        let mut auth = a.auth_username.clone().unwrap_or_default();
        field(ui, "Auth username (if different)", &mut auth, "", false);
        a.auth_username = (!auth.trim().is_empty()).then(|| auth.trim().to_owned());
        let mut domain = a.domain.clone();
        field(ui, "Domain (if not the server)", &mut domain, "", false);
        a.domain = domain;
        switch(ui, "Register", &mut a.register);
        ui.add_space(4.0);
        let w = ui.available_width();
        if big_button(ui, "Save and connect", ACCENT, w, !a.registrar.trim().is_empty()).clicked() {
            if a.domain.trim().is_empty() {
                a.domain = a.registrar.split(':').next().unwrap_or("").trim().to_owned();
            }
            if a.name.is_empty() {
                a.name = "trunk".to_owned();
            }
            match crate::settings::save_account(a) {
                Ok(()) => {
                    app.settings.line = "sip".to_owned();
                    let account = app.sip_account();
                    app.shared.send(Command::OpenSip(account));
                    app.flash("Saved; connecting");
                }
                Err(e) => app.flash(format!("Could not save: {e}")),
            }
        }
    });
}

/// Where the call is heard, and the sound-card line's devices.
fn sound_card(app: &mut App, ui: &mut egui::Ui) {
    if app.devices.is_none() {
        app.devices = Some((line::output_devices(), line::input_devices()));
    }
    card(ui, "SOUND", |ui| {
        switch(ui, "Hear the call", &mut app.settings.sound);
        let (outputs, inputs) = app.devices.clone().unwrap_or_default();
        ui.label(RichText::new("Output").small().color(TEXT_DIM));
        device_menu(ui, "output", &mut app.settings.output, &outputs);
        ui.label(RichText::new("Volume").small().color(TEXT_DIM));
        ui.add(egui::Slider::new(&mut app.settings.volume, 0.0..=1.0).custom_formatter(|v, _| format!("{:.0}%", v * 100.0)));
        ui.label(RichText::new("Fax calls").small().color(TEXT_DIM));
        let mut fax: &str = match app.settings.fax_sound.as_str() {
            "on" => "on",
            "off" => "off",
            _ => "pages",
        };
        if segments(ui, &mut fax, &[("on", "Hear all"), ("pages", "Until pages"), ("off", "Silent")]) {
            app.settings.fax_sound = fax.to_owned();
        }
        ui.label(RichText::new(match fax {
            "on" if app.settings.fax_t38 => "The whole fax call is heard -- unless it goes over T.38, whose pages make no sound (Settings > Fax).",
            "on" => "The whole fax call is heard.",
            "off" => "Fax calls are not heard at all.",
            _ => "The handshake is heard; quiet once the pages start, as a fax machine does.",
        }).small().color(TEXT_DIM));
        ui.label(RichText::new("Input (the sound-card line)").small().color(TEXT_DIM));
        device_menu(ui, "input", &mut app.settings.input, &inputs);
        ui.label(RichText::new("The sound-card line opens on these the next time it connects.").small().color(TEXT_DIM));
        let w = (ui.available_width() - 10.0) / 2.0;
        ui.horizontal(|ui| {
            if ui.add(egui::Button::new("\u{266A} Test sound").min_size(egui::vec2(w, 40.0))).clicked() {
                app.shared.send(Command::TestTone);
            }
            if ui.add(egui::Button::new("Refresh").min_size(egui::vec2(w, 40.0))).clicked() {
                app.devices = None;
            }
        });
    });
}

/// A device by name, or the phone's default.
fn device_menu(ui: &mut egui::Ui, id: &str, value: &mut String, names: &[String]) {
    let shown = if value.is_empty() { "Phone default".to_owned() } else { value.clone() };
    egui::ComboBox::from_id_salt(id)
        .selected_text(shown)
        .width(ui.available_width())
        .truncate()
        .show_ui(ui, |ui| {
            ui.selectable_value(value, String::new(), "Phone default");
            for name in names {
                ui.selectable_value(value, name.clone(), name);
            }
        });
}

fn field(ui: &mut egui::Ui, label: &str, value: &mut String, hint: &str, password: bool) {
    ui.label(RichText::new(label).small().color(TEXT_DIM));
    ui.add(egui::TextEdit::singleline(value).hint_text(hint).password(password).desired_width(f32::INFINITY).margin(egui::Margin::symmetric(10, 9)));
}
