//! The desktop app: a window with the dashboard, a chat and the settings, a bird that floats over the other programs, a hotkey and a tray icon.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod dost;
mod reader;
mod report;
mod screen;
mod testing;
mod windows;

use tauri::{
    AppHandle, Manager, RunEvent, Wry,
    menu::{MenuBuilder, MenuItemBuilder},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};
use tokio::sync::mpsc;

use dost::{Ask, Mail};

pub const HOTKEY: &str = "Control+Shift+Space";
/// Held down to dictate. The engine registers it, because a switch in the settings turns it off.
pub const DICTATE: &str = "Control+Shift+D";
/// The computer started Dost, so no window opens.
pub const QUIET: &str = "--quiet";
/// A second start with this is the same as the shortcut.
pub const TALK: &str = "--talk";

fn talk(app: &AppHandle) {
    app.state::<Mail>().send(Ask::Talk);
}

fn make_tray(app: &AppHandle) -> tauri::Result<()> {
    let menu = MenuBuilder::new(app)
        .text("open", "Open Dost")
        .separator()
        .item(&MenuItemBuilder::with_id("talk", "Talk").accelerator(HOTKEY).build(app)?)
        .text("type", "Type a request")
        .text("settings", "Settings")
        .separator()
        .text("quit", "Quit Dost")
        .build()?;
    TrayIconBuilder::new()
        .icon(tauri::image::Image::from_bytes(include_bytes!("../icons/48.png"))?)
        .tooltip("Dost")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "talk" => talk(app),
            "type" => app.state::<Mail>().send(Ask::Type),
            "open" => windows::open_app(app, "home"),
            "settings" => windows::open_app(app, "settings"),
            _ => app.exit(0),
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                talk(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

/// A window of Wayland cannot choose its place or stay in front, and the bird needs both. XWayland can do it, so Dost's own windows use that.
#[cfg(target_os = "linux")]
fn use_x_windows() {
    if dost_driver::is_wayland() && std::env::var_os("GDK_BACKEND").is_none() {
        // SAFETY: nothing else runs yet in this process.
        unsafe {
            std::env::set_var("GDK_BACKEND", "x11");
            std::env::set_var(dost_driver::outside::SET_BY_DOST, "1");
        }
    }
}

/// On Wayland the desktop hears the shortcuts, and tells Dost. Some desktops cannot do that yet.
#[cfg(target_os = "linux")]
fn hear_shortcuts(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let shortcuts = [("talk", "Talk to Dost", "CTRL+SHIFT+space"), ("dictate", "Hold to dictate", "CTRL+SHIFT+d")];
        let done = dost_driver::hear_shortcuts(&shortcuts, |name, down| {
            app.state::<Mail>().send(if name == "dictate" { Ask::DictateKey(down) } else { Ask::Key(down) });
        });
        if let Err(error) = done {
            eprintln!("No shortcut: {error}");
            app.state::<Mail>().send(Ask::NoShortcut);
        }
    });
}

fn main() {
    // The same program is also the driver, in a process of its own.
    let args: Vec<_> = std::env::args().skip(1).collect();
    if dost_driver::main(&args) {
        return;
    }
    #[cfg(target_os = "linux")]
    use_x_windows();
    dost_desktop::reply::use_one_thread();

    let test = testing::Test::from_environment();
    let mut builder = tauri::Builder::<Wry>::new();
    if test.is_none() {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, args, _| {
            // A shortcut in the settings of the system can start this.
            if args.iter().any(|arg| arg == TALK) {
                return talk(app);
            }
            // This can run on the main thread, where a new window can hang.
            let app = app.clone();
            std::thread::spawn(move || windows::open_app(&app, "home"));
        }));
    }
    let (sender, inbox) = mpsc::unbounded_channel();
    let app = builder
        .plugin(tauri_plugin_autostart::Builder::new().args([QUIET]).build())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    let down = event.state() == ShortcutState::Pressed;
                    let dictates = *shortcut == Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::KeyD);
                    app.state::<Mail>().send(if dictates { Ask::DictateKey(down) } else { Ask::Key(down) });
                })
                .build(),
        )
        .manage(Mail::new(sender))
        .invoke_handler(commands::handler())
        .setup(move |app| {
            let app = app.handle();
            let testing = test.is_some();
            app.manage(windows::Place::new(test.as_ref().map(|t| t.folder.clone())));
            windows::make_overlay(app)?;
            if let Err(error) = make_tray(app) {
                eprintln!("There is no tray icon: {error}"); // Some Linux desktops have no tray.
            }
            // Tests run many copies of the app, and only one of them can have the key.
            #[cfg(target_os = "linux")]
            let by_desktop = test.is_none() && dost_driver::is_wayland();
            #[cfg(not(target_os = "linux"))]
            let by_desktop = false;
            #[cfg(target_os = "linux")]
            if by_desktop {
                hear_shortcuts(app);
            }
            let hotkey_failed = test.is_none() && !by_desktop && app.global_shortcut().register(HOTKEY).is_err();
            dost::start(app.clone(), inbox, test, hotkey_failed);
            // The overlay and app state must exist before accepting test commands.
            if testing {
                testing::listen(app.clone());
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("Dost starts");

    app.run(|_, event| {
        // Dost stays in the tray when its windows close. A quit from the menu has a code.
        if let RunEvent::ExitRequested { api, code: None, .. } = event {
            api.prevent_exit();
        }
    });
}
