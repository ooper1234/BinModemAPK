//! BinModem on Android.
//!
//! BinModem's modem, written by CasualArclamp, with an interface of this
//! app's own: src/ui draws every screen, and src/engine runs the modem on a
//! thread of its own, on a SIP line or the phone's sound card. Of BinModem
//! only the modem and what it needs to reach a line are used (modem, sip,
//! line, fax, terminal); nothing of its desktop window.
//!
//! Around the interface, what a phone needs: a writable home for settings
//! and the SIP account, the microphone permission, Android's own file
//! picker (MainActivity.java), and the soft keyboard, kept up while a text
//! box has the focus.

#![allow(dead_code, clippy::all)]

pub mod doc;
pub mod engine;
mod settings;
mod ui;

use std::sync::Arc;

use eframe::egui;
#[cfg(target_os = "android")]
use winit::platform::android::activity::AndroidApp;

/// The narrowest a phone layout is drawn: a screen with fewer points across
/// than this is zoomed out until it has them.
const MIN_W: f32 = 380.0;

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(android_app: AndroidApp) {
    android_logger::init_once(
        android_logger::Config::default().with_max_level(log::LevelFilter::Info).with_tag("BinModem"),
    );
    ACTIVITY.store(android_app.activity_as_ptr(), std::sync::atomic::Ordering::Relaxed);
    if let Some(home) = android_app.internal_data_path() {
        let _ = std::fs::create_dir_all(&home);
        // SAFETY: nothing else is running yet; this is the first thing the
        // process does on the thread that owns it.
        unsafe {
            std::env::set_var("HOME", &home);
            std::env::set_var("XDG_CONFIG_HOME", &home);
            std::env::set_var("TMPDIR", &home);
        }
        let _ = std::env::set_current_dir(&home);
    }
    log_panics();
    if let Err(e) = request_permissions(&["android.permission.RECORD_AUDIO"]) {
        log::warn!("could not ask for the microphone: {e}");
    }
    if let Err(e) = run(android_app) {
        log::error!("BinModem stopped: {e}");
    }
}

#[cfg(target_os = "android")]
fn run(android_app: AndroidApp) -> Result<(), Box<dyn std::error::Error>> {
    let shared = Arc::new(engine::Shared::default());
    let modem = engine::spawn(Arc::clone(&shared));
    let files_dir = android_app.external_data_path().unwrap_or_else(|| std::path::PathBuf::from("."));
    let options = eframe::NativeOptions { android_app: Some(android_app.clone()), ..Default::default() };
    let for_ui = Arc::clone(&shared);
    eframe::run_native(
        "BinModem",
        options,
        Box::new(move |cc| {
            let app = ui::App::new(&cc.egui_ctx, for_ui);
            Ok(Box::new(Phone {
                app,
                platform: ui::Platform { files_dir, ..Default::default() },
                android_app,
                keyboard: false,
                fitted_for: 0.0,
                last_terminal: false,
                text_focus: None,
                waiting_pick: false,
            }))
        }),
    )?;
    shared.quit();
    let _ = modem.join();
    Ok(())
}

/// The interface, and the phone around it.
#[cfg(target_os = "android")]
struct Phone {
    app: ui::App,
    platform: ui::Platform,
    android_app: AndroidApp,
    /// Whether the soft keyboard was last asked up.
    keyboard: bool,
    /// The physical width the zoom was last chosen for.
    fitted_for: f32,
    last_terminal: bool,
    /// The text box that had the focus last frame.
    text_focus: Option<egui::Id>,
    /// The picker is out.
    waiting_pick: bool,
}

#[cfg(target_os = "android")]
impl eframe::App for Phone {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.fit(&ctx);
        self.platform.insets = self.insets(&ctx);
        self.keep_text_focus(&ctx);
        self.platform.keyboard = None;
        self.app.ui(ui, &mut self.platform);
        // The keyboard is this app's to raise and lower (set_keyboard):
        // egui-winit's IME handling turned it off and on around every edit,
        // which on Android lost the keyboard after a digit or two.
        ctx.output_mut(|o| o.ime = None);
        let focused = text_box_focused(&ctx);
        let tapped = ctx.input(|i| i.pointer.any_pressed());
        if focused.is_some() {
            self.text_focus = focused;
            if tapped {
                self.keyboard = false;
            }
        } else if ctx.input(|i| {
            i.pointer.any_pressed()
                || i.events.iter().any(|e| {
                    matches!(e, egui::Event::Touch { .. } | egui::Event::Key { key: egui::Key::Escape | egui::Key::Enter, pressed: true, .. })
                })
        }) {
            self.text_focus = None;
        }
        // The picker.
        if let Some(pick) = self.platform.pick.take() {
            match system_pick(pick) {
                Ok(()) => self.waiting_pick = true,
                Err(e) => log::warn!("could not open the file picker: {e}"),
            }
        }
        if self.waiting_pick {
            match take_picked() {
                Ok(Some(path)) => {
                    log::info!("picker: {path:?}");
                    self.waiting_pick = false;
                    if !path.is_empty() {
                        self.platform.picked = Some(path.into());
                    }
                }
                Ok(None) => ctx.request_repaint_after(std::time::Duration::from_millis(200)),
                Err(e) => {
                    self.waiting_pick = false;
                    log::warn!("could not hear from the file picker: {e}");
                }
            }
        }
        // The keyboard: on the terminal when it is tapped, elsewhere while a
        // text box has the focus.
        let terminal = self.platform.terminal;
        let wanted = if terminal {
            self.platform.keyboard
        } else if self.last_terminal {
            Some(false)
        } else {
            Some(text_box_focused(&ctx).is_some())
        };
        self.last_terminal = terminal;
        if self.platform.keyboard == Some(true) {
            self.keyboard = false;
        }
        if let Some(want) = wanted {
            self.set_keyboard(want);
        }
    }
}

#[cfg(target_os = "android")]
impl Phone {
    /// The screen's own density, unless that leaves fewer than [`MIN_W`]
    /// points across, in which case as many as it takes to have them.
    fn fit(&mut self, ctx: &egui::Context) {
        let native = ctx.input(|i| i.viewport().native_pixels_per_point);
        let physical = ctx.viewport_rect().width() * ctx.pixels_per_point();
        if physical <= 0.0 || (physical - self.fitted_for).abs() < 1.0 {
            return;
        }
        self.fitted_for = physical;
        let native = native.unwrap_or(2.0);
        ctx.set_pixels_per_point(native.min(physical / MIN_W).max(0.75));
    }

    /// Give a text box back the focus it lost as the keyboard came up.
    fn keep_text_focus(&mut self, ctx: &egui::Context) {
        let Some(id) = self.text_focus else { return };
        if ctx.memory(|m| m.focused()).is_some() {
            return;
        }
        ctx.memory_mut(|m| m.request_focus(id));
        self.keyboard = false;
    }

    /// How much of the window the system bars and the keyboard cover, top
    /// and bottom, in points.
    fn insets(&self, ctx: &egui::Context) -> (f32, f32) {
        let r = self.android_app.content_rect();
        if r.bottom <= r.top {
            return (0.0, 0.0);
        }
        let ppp = ctx.pixels_per_point();
        let window = ctx.content_rect().height() * ppp;
        let top = (r.top as f32 / ppp).max(0.0);
        let bottom = ((window - r.bottom as f32) / ppp).max(0.0);
        let half = window / ppp / 2.0;
        (top.min(half), bottom.min(half))
    }

    fn set_keyboard(&mut self, want: bool) {
        if want == self.keyboard {
            return;
        }
        self.keyboard = want;
        if want {
            self.android_app.show_soft_input(true);
        } else {
            self.android_app.hide_soft_input(false);
        }
    }
}

/// The text box with the focus, if it is one.
///
/// Not `egui_wants_keyboard_input`, which is true whenever any widget has the
/// focus -- and a button or a tab that was tapped has it. The keyboard came up
/// for a tap on the fax tab, the page jumped up under it, and the next tap
/// meant for the fax number landed below the box. A text box is the widget
/// with a `TextEditState` under its id.
fn text_box_focused(ctx: &egui::Context) -> Option<egui::Id> {
    ctx.memory(|m| m.focused()).filter(|&id| egui::text_edit::TextEditState::load(ctx, id).is_some())
}

/// Send panics to logcat as well as wherever the upstream hook puts them.
#[cfg(target_os = "android")]
fn log_panics() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log::error!("{info}");
        // And a file, for the next run to find.
        if let Some(home) = std::env::var_os("HOME") {
            let _ = std::fs::write(std::path::Path::new(&home).join("crash.txt"), format!("{info}"));
        }
        previous(info);
    }));
}

/// Ask for permissions not yet given: RECORD_AUDIO at start, which a
/// sound-card modem cannot hear without, and shared storage when the file
/// browser first opens.
///
/// `Activity.requestPermissions` through JNI; the answer comes back to the
/// activity, and what needed it simply works once it has been given.
#[cfg(target_os = "android")]
fn request_permissions(permissions: &[&str]) -> Result<(), Box<dyn std::error::Error>> {
    with_activity(|env, activity| {
        let mut missing = Vec::new();
        for permission in permissions {
            let name = env.new_string(permission)?;
            let granted = env
                .call_method(activity, "checkSelfPermission", "(Ljava/lang/String;)I", &[(&name).into()])?
                .i()?;
            if granted != 0 {
                missing.push(name);
            }
        }
        if missing.is_empty() {
            return Ok(());
        }
        let array = env.new_object_array(missing.len() as i32, "java/lang/String", &missing[0])?;
        for (i, name) in missing.iter().enumerate() {
            env.set_object_array_element(&array, i as i32, name)?;
        }
        env.call_method(
            activity,
            "requestPermissions",
            "([Ljava/lang/String;I)V",
            &[(&array).into(), jni::objects::JValue::Int(1)],
        )?;
        Ok(())
    })
}

/// The running Activity (MainActivity), as android-activity has it.
///
/// Not ndk-context's context: that is the Application, which has neither
/// `requestPermissions` nor `pickFile`, so every call made through it failed
/// -- the permission requests and the file picker alike.
#[cfg(target_os = "android")]
static ACTIVITY: std::sync::atomic::AtomicPtr<std::ffi::c_void> =
    std::sync::atomic::AtomicPtr::new(std::ptr::null_mut());

/// The activity (MainActivity.java) and a JNI env for this thread.
#[cfg(target_os = "android")]
fn with_activity<R>(
    f: impl FnOnce(&mut jni::JNIEnv, &jni::objects::JObject) -> jni::errors::Result<R>,
) -> Result<R, Box<dyn std::error::Error>> {
    let ctx = ndk_context::android_context();
    let raw = ACTIVITY.load(std::sync::atomic::Ordering::Relaxed);
    if raw.is_null() {
        return Err("no activity yet".into());
    }
    // SAFETY: the VM is the process's own, via ndk-context; the activity is
    // android-activity's reference to the running Activity, borrowed, never
    // deleted (a JObject does not delete on drop).
    let vm = unsafe { jni::JavaVM::from_raw(ctx.vm().cast())? };
    let activity = unsafe { jni::objects::JObject::from_raw(raw.cast()) };
    let mut env = vm.attach_current_thread()?;
    let result = f(&mut *env, &activity);
    if result.is_err() {
        // The Java side's own account of what went wrong, to logcat.
        let _ = env.exception_describe();
        let _ = env.exception_clear();
    }
    Ok(result?)
}

/// Open Android's file picker: Google Photos, Drive, Downloads and the rest.
#[cfg(target_os = "android")]
fn system_pick(pick: ui::Pick) -> Result<(), Box<dyn std::error::Error>> {
    let (types, photos): (&[&str], bool) = match pick {
        ui::Pick::Photos => (&["image/*"], true),
        ui::Pick::Files => (&["application/pdf", "image/*"], false),
    };
    with_activity(|env, activity| {
        let first = env.new_string(types[0])?;
        let array = env.new_object_array(types.len() as i32, "java/lang/String", &first)?;
        for (i, t) in types.iter().enumerate() {
            let t = env.new_string(t)?;
            env.set_object_array_element(&array, i as i32, &t)?;
        }
        env.call_method(activity, "pickFile", "([Ljava/lang/String;Z)V", &[(&array).into(), jni::objects::JValue::Bool(u8::from(photos))])?;
        Ok(())
    })
}

/// The picker's answer, once it has one: a path, or "" for cancelled.
#[cfg(target_os = "android")]
fn take_picked() -> Result<Option<String>, Box<dyn std::error::Error>> {
    with_activity(|env, activity| {
        let value = env.call_method(activity, "takePicked", "()Ljava/lang/String;", &[])?.l()?;
        if value.is_null() {
            return Ok(None);
        }
        let s: String = env.get_string(&jni::objects::JString::from(value))?.into();
        Ok(Some(s))
    })
}


/// The phone layout in a desktop window the size of a phone, for working on
/// it without one. `BINMODEM_PAGE` picks the page it opens on,
/// `BINMODEM_SIZE=411x731` the size in points, `BINMODEM_PICK` a file the
/// picker hands back, and `BINMODEM_SOFT_KEYBOARD` draws as if a keyboard
/// came up for a text box.
#[cfg(not(target_os = "android"))]
pub fn preview() -> Result<(), Box<dyn std::error::Error>> {
    let shared = Arc::new(engine::Shared::default());
    let modem = engine::spawn(Arc::clone(&shared));
    let (w, h) = std::env::var("BINMODEM_SIZE")
        .ok()
        .and_then(|v| {
            let (w, h) = v.split_once('x')?;
            Some((w.parse().ok()?, h.parse().ok()?))
        })
        .unwrap_or((412.0f32, 915.0f32));
    struct Preview(ui::App, ui::Platform);
    impl eframe::App for Preview {
        fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
            if std::env::var_os("BINMODEM_SOFT_KEYBOARD").is_some() {
                let up = text_box_focused(ui.ctx()).is_some();
                self.1.insets = (0.0, if up { 303.0 } else { 48.0 });
            }
            if self.1.pick.take().is_some()
                && let Some(p) = std::env::var_os("BINMODEM_PICK")
            {
                self.1.picked = Some(p.into());
            }
            self.0.ui(ui, &mut self.1);
        }
    }
    let for_ui = Arc::clone(&shared);
    eframe::run_native(
        "BinModem phone preview",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default().with_inner_size([w, h]).with_decorations(false),
            ..Default::default()
        },
        Box::new(move |cc| {
            cc.egui_ctx.set_pixels_per_point(1.0);
            let mut app = ui::App::new(&cc.egui_ctx, for_ui);
            app.set_page(match std::env::var("BINMODEM_PAGE").as_deref() {
                Ok("terminal") => ui::Page::Terminal,
                Ok("fax") => ui::Page::Fax,
                Ok("log") => ui::Page::Log,
                Ok("settings") => ui::Page::Settings,
                _ => ui::Page::Call,
            });
            Ok(Box::new(Preview(app, ui::Platform { files_dir: std::env::temp_dir(), ..Default::default() })))
        }),
    )?;
    shared.quit();
    let _ = modem.join();
    Ok(())
}
