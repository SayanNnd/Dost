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

fn main() {
    // The same program is also the driver, in a process of its own.
    let args: Vec<_> = std::env::args().skip(1).collect();
    if dost_driver::main(&args) {
        return;
    }
    dost_desktop::reply::use_one_thread();

    let test = testing::Test::from_environment();
    let mut builder = tauri::Builder::<Wry>::new();
    if test.is_none() {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _, _| {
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
            let hotkey_failed = test.is_none() && app.global_shortcut().register(HOTKEY).is_err();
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
