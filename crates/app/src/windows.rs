//! The floating window, the frame around an item, and the app window.
use std::{
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicU32, Ordering},
    },
    time::Duration,
};

use serde_json::{Value, json};
use tauri::{
    AppHandle, LogicalSize, Manager, Monitor, PhysicalPosition, PhysicalSize, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent, Wry,
    webview::{NewWindowResponse, PageLoadEvent, PermissionKind, PermissionResponse},
};
use tauri_plugin_opener::OpenerExt;
use tokio::{
    sync::Notify,
    time::{sleep, timeout},
};

use crate::dost::{Ask, Mail};

/// The page of the floating window is never larger than this, in the units of the page: see ui/overlay.css.
const WIDTH: f64 = 276.0;
const HEIGHT: f64 = 480.0;

/// The switches of WebView2. All windows need the same ones.
/// A window that is behind others or has no cursor must still hear and speak at full speed.
const SWITCHES: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --autoplay-policy=no-user-gesture-required \
    --disable-background-timer-throttling --disable-renderer-backgrounding --disable-backgrounding-occluded-windows";
const TEST_SWITCHES: &str = " --use-fake-ui-for-media-stream --use-fake-device-for-media-stream";

/// Where the windows keep their data. In a test this is the folder of the test.
pub struct Place {
    test: Option<PathBuf>,
    /// Two tasks must not make the same window.
    making: Mutex<()>,
    page: Mutex<Page>,
}

/// What the floating window needs: the size of its page, and the choice of the user in the settings.
#[derive(Clone)]
struct Page {
    width: f64,
    height: f64,
    size: String,
}

impl Place {
    pub fn new(test: Option<PathBuf>) -> Self {
        Self { test, making: Mutex::new(()), page: Mutex::new(Page { width: WIDTH, height: 86.0, size: String::new() }) }
    }
}

type Builder<'a> = WebviewWindowBuilder<'a, Wry, AppHandle>;

fn window<'a>(app: &'a AppHandle, label: &str, page: &str) -> Builder<'a> {
    let test = app.state::<Place>().test.clone();
    let outside = app.clone();
    let switches = if test.is_some() { format!("{SWITCHES}{TEST_SWITCHES}") } else { SWITCHES.to_owned() };
    let mut builder = WebviewWindowBuilder::new(app, label, WebviewUrl::App(page.into()))
        .visible(false)
        .additional_browser_args(&switches)
        // Dost shows only its own pages. A link opens in the browser.
        .on_navigation(|url| url.scheme() == "tauri" || url.host_str() == Some("tauri.localhost") || url.as_str() == "about:blank")
        .on_new_window(move |url: Url, _| {
            if url.scheme() == "https" {
                let _ = outside.opener().open_url(url, None::<&str>);
            }
            NewWindowResponse::Deny
        })
        // Only the microphone.
        .on_permission_request(|_, kind| if kind == PermissionKind::Microphone { PermissionResponse::Allow } else { PermissionResponse::Deny });
    if let Some(folder) = test {
        builder = builder.data_directory(folder.join("webview"));
    }
    builder
}

/// A window that floats over the others and never takes the cursor.
fn floating<'a>(app: &'a AppHandle, label: &str, page: &str) -> Builder<'a> {
    window(app, label, page)
        .title("Dost")
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .focusable(false)
        .focused(false)
}

pub fn make_overlay(app: &AppHandle) -> tauri::Result<()> {
    let overlay = floating(app, "overlay", "overlay.html").inner_size(WIDTH, 86.0).visible_on_all_workspaces(true).build()?;
    #[cfg(target_os = "linux")]
    hear_on_linux(&overlay, app.state::<Place>().test.is_some())?;
    let window = overlay.clone();
    overlay.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            window.state::<Mail>().send(Ask::Hide);
        }
    });
    Ok(())
}

/// WebKit keeps the microphone off until a program asks for it.
#[cfg(target_os = "linux")]
fn hear_on_linux(window: &WebviewWindow, imitate: bool) -> tauri::Result<()> {
    window.with_webview(move |view| {
        use webkit2gtk::{SettingsExt, WebViewExt};
        if let Some(settings) = view.inner().settings() {
            settings.set_enable_media_stream(true);
            settings.set_enable_mock_capture_devices(imitate);
        }
    })
}

fn overlay(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window("overlay")
}

/// The place of the mouse, in real pixels.
pub fn pointer(app: &AppHandle) -> (i32, i32) {
    app.cursor_position().map(|p| (p.x as i32, p.y as i32)).unwrap_or_default()
}

/// The screen on which the user works.
fn monitor(app: &AppHandle) -> Option<Monitor> {
    let (x, y) = pointer(app);
    app.monitor_from_point(f64::from(x), f64::from(y)).ok().flatten().or_else(|| app.primary_monitor().ok().flatten())
}

/// How large the floating window is drawn. All of it grows together: the bird, the branch, the words and the buttons.
/// `screen` and `area` are in units of 1/96 inch, so the scale of the display is in them already.
fn zoom(size: &str, screen: (f64, f64), area: (f64, f64)) -> f64 {
    let wish = match size {
        "small" => 0.9,
        "large" => 1.4,
        _ => 1.1,
    };
    // A screen with room for more gets a larger bird, but not twice as large when it has twice the room.
    let room = (screen.0.min(screen.1) / 1080.0).sqrt().clamp(0.9, 1.5);
    // The smallest button stays large enough to hit. A very small screen comes before that.
    (wish * room).max(0.86).min(area.0 / WIDTH).min((area.1 - 40.0) / HEIGHT).max(0.5)
}

/// The page says how big it needs to be.
pub fn place_overlay(app: &AppHandle, (width, height): (f64, f64)) {
    if let Ok(mut page) = app.state::<Place>().page.lock() {
        (page.width, page.height) = (width.clamp(1.0, WIDTH), height.max(1.0));
    }
    arrange_overlay(app);
}

/// The size from the settings: small, medium or large.
pub fn resize_overlay(app: &AppHandle, size: &str) {
    if let Ok(mut page) = app.state::<Place>().page.lock() {
        size.clone_into(&mut page.size);
    }
    arrange_overlay(app);
}

/// Puts the window at the top edge of the screen on which the user works, in the right size for that screen.
fn arrange_overlay(app: &AppHandle) {
    let Some(overlay) = overlay(app) else { return };
    let Ok(page) = app.state::<Place>().page.lock().map(|page| page.clone()) else { return };
    let Some(monitor) = monitor(app) else {
        let _ = overlay.set_size(LogicalSize::new(page.width, page.height));
        return;
    };
    let (area, scale) = (monitor.work_area(), monitor.scale_factor());
    let units = |size: PhysicalSize<u32>| (f64::from(size.width) / scale, f64::from(size.height) / scale);
    let zoom = zoom(&page.size, units(*monitor.size()), units(area.size));
    let pixels = |length: f64| (length * zoom * scale).ceil() as u32;
    let width = pixels(page.width).min(area.size.width);
    let height = pixels(page.height).min(area.size.height.saturating_sub((40.0 * scale) as u32));
    let left = area.position.x + (area.size.width as i32 - width as i32) / 2;
    let position = PhysicalPosition::new(left, area.position.y);
    let _ = overlay.set_zoom(zoom);
    // On the way to a screen with another scale the system changes the size, so the window goes there first.
    if overlay.scale_factor().is_ok_and(|now| now != scale) {
        let _ = overlay.set_position(position);
    }
    let _ = overlay.set_size(PhysicalSize::new(width, height));
    let _ = overlay.set_position(position);
}

/// Only for tests: where a window is, and the free part of its screen.
pub fn describe(app: &AppHandle, label: &str) -> Value {
    let Some(window) = app.get_webview_window(label) else { return Value::Null };
    let (at, size) = (window.outer_position().unwrap_or_default(), window.outer_size().unwrap_or_default());
    let area = window.current_monitor().ok().flatten().map(|m| *m.work_area()).unwrap_or_default();
    json!({
        "visible": window.is_visible().unwrap_or(false),
        "window": [at.x, at.y, size.width, size.height],
        "area": [area.position.x, area.position.y, area.size.width, area.size.height],
        "scale": window.scale_factor().unwrap_or(1.0),
    })
}

/// Light on the top edge of the screen while somebody talks. Clicks go through it. The page draws it: see ui/glow.js.
pub fn glow(app: &AppHandle, on: bool) {
    let place = app.state::<Place>();
    let _making = place.making.lock();
    let glow = match app.get_webview_window("glow") {
        Some(glow) => glow,
        None if !on => return,
        None => match floating(app, "glow", "glow.html").build() {
            Ok(glow) => glow,
            Err(error) => return eprintln!("The light did not open: {error}"),
        },
    };
    if !on {
        return quiet::hide(&glow);
    }
    #[cfg(windows)]
    let _ = glow.set_ignore_cursor_events(true);
    if let Some(monitor) = monitor(app) {
        let _ = glow.set_position(*monitor.position());
        let _ = glow.set_size(PhysicalSize::new(monitor.size().width, (40.0 * monitor.scale_factor()) as u32));
    }
    quiet::show(&glow);
    // GTK can let clicks through only a window that is on the screen.
    #[cfg(not(windows))]
    let _ = glow.set_ignore_cursor_events(true);
    // The bird stays in front of the light.
    if let Some(overlay) = overlay(app) {
        quiet::raise(&overlay);
    }
}

pub fn show_overlay(app: &AppHandle) {
    if let Some(overlay) = overlay(app).filter(|w| !w.is_visible().unwrap_or(false)) {
        arrange_overlay(app); // The user can be at another screen now.
        quiet::show(&overlay);
    }
}

pub fn hide_overlay(app: &AppHandle) {
    if let Some(overlay) = overlay(app) {
        quiet::hide(&overlay);
    }
}

pub fn let_type(app: &AppHandle, on: bool) {
    if let Some(overlay) = overlay(app) {
        quiet::set_focusable(&overlay, on);
        if on {
            let _ = overlay.set_focus();
        }
    }
}

/// Clicks go to the program behind the floating window.
pub fn let_through(app: &AppHandle, on: bool) {
    if let Some(overlay) = overlay(app) {
        let _ = overlay.set_ignore_cursor_events(on);
    }
}

pub fn is_typing(app: &AppHandle) -> bool {
    overlay(app).is_some_and(|w| w.is_focused().unwrap_or(false))
}

pub fn keep_out_of_pictures(app: &AppHandle, on: bool) {
    for window in ["overlay", "glow"].into_iter().filter_map(|label| app.get_webview_window(label)) {
        let _ = window.set_content_protected(on);
    }
}

/// An orange frame around the item that Dost is about to use, so the user can see it coming.
pub async fn show_ring(app: &AppHandle, area: &Value) {
    let ring = match app.get_webview_window("ring") {
        Some(ring) => ring,
        None => {
            let loaded = std::sync::Arc::new(Notify::new());
            let done = loaded.clone();
            let built = floating(app, "ring", "ring.html")
                .on_page_load(move |_, page| {
                    if page.event() == PageLoadEvent::Finished {
                        done.notify_one()
                    }
                })
                .build();
            let Ok(ring) = built else { return };
            #[cfg(windows)]
            let _ = ring.set_ignore_cursor_events(true);
            let _ = timeout(Duration::from_secs(2), loaded.notified()).await;
            ring
        }
    };
    let number = |key: &str| area[key].as_i64().unwrap_or(0) as i32;
    // The driver counts in real pixels.
    let edge = (6.0 * ring.scale_factor().unwrap_or(1.0)).round() as i32;
    let _ = ring.set_position(PhysicalPosition::new(number("x") - edge, number("y") - edge));
    let size = |key: &str| u32::try_from(number(key) + 2 * edge).unwrap_or(1);
    let _ = ring.set_size(PhysicalSize::new(size("width"), size("height")));
    quiet::show(&ring);
    // GTK can let clicks through only a window that is on the screen.
    #[cfg(not(windows))]
    let _ = ring.set_ignore_cursor_events(true);
    sleep(Duration::from_millis(260)).await;
    quiet::hide(&ring);
}

/// A frame around an item with a label under it, for "show me where". It goes away by itself.
pub async fn show_point(app: &AppHandle, area: &Value, label: &str) {
    static SHOWN: AtomicU32 = AtomicU32::new(0);
    let point = match app.get_webview_window("point") {
        Some(point) => point,
        None => {
            let loaded = std::sync::Arc::new(Notify::new());
            let done = loaded.clone();
            let built = floating(app, "point", "point.html")
                .on_page_load(move |_, page| {
                    if page.event() == PageLoadEvent::Finished {
                        done.notify_one()
                    }
                })
                .build();
            let Ok(point) = built else { return };
            #[cfg(windows)]
            let _ = point.set_ignore_cursor_events(true);
            let _ = timeout(Duration::from_secs(2), loaded.notified()).await;
            point
        }
    };
    let number = |key: &str| area[key].as_i64().unwrap_or(0) as i32;
    let scale = point.scale_factor().unwrap_or(1.0);
    let real = |size: f64| (size * scale).round() as i32;
    let (edge, below, least) = (real(6.0), real(34.0), real(260.0));
    let width = (number("width") + 2 * edge).max(least);
    let height = number("height") + 2 * edge + below;
    let _ = point.set_position(PhysicalPosition::new(number("x") - edge, number("y") - edge));
    let _ = point.set_size(PhysicalSize::new(u32::try_from(width).unwrap_or(1), u32::try_from(height).unwrap_or(1)));
    // The driver counts in real pixels, and the page does not.
    let css = |key: &str| f64::from(number(key) + 2 * edge) / scale;
    let _ = point.eval(format!(
        "const f = document.getElementById('frame'); f.style.width = '{}px'; f.style.height = '{}px'; document.getElementById('label').textContent = {};",
        css("width"),
        css("height"),
        Value::from(label),
    ));
    quiet::show(&point);
    #[cfg(not(windows))]
    let _ = point.set_ignore_cursor_events(true);
    let mine = SHOWN.fetch_add(1, Ordering::Relaxed) + 1;
    tauri::async_runtime::spawn(async move {
        sleep(Duration::from_secs(4)).await;
        // A newer label stays for its own time.
        if SHOWN.load(Ordering::Relaxed) == mine {
            quiet::hide(&point);
        }
    });
}

/// Opens the app window at a page: "home", "chat" or "settings". Its page draws the title bar, so the system draws none.
pub fn open_app(app: &AppHandle, page: &'static str) {
    let place = app.state::<Place>();
    let _making = place.making.lock();
    if let Some(main) = app.get_webview_window("app") {
        let _ = main.eval(format!("location.hash = '{page}'"));
        let _ = main.unminimize();
        let _ = main.set_focus();
        return;
    }
    let built = window(app, "app", &format!("app.html#{page}")).title("Dost").inner_size(1240.0, 820.0).min_inner_size(800.0, 600.0);
    // On a small screen the window is smaller, or its title bar would be above the screen.
    let built = built.prevent_overflow_with_margin(LogicalSize::new(24.0, 24.0)).center().decorations(false);
    if let Err(error) = built.visible(true).build() {
        eprintln!("The app window did not open: {error}");
    }
}

/// Makes room for a task.
pub fn step_aside(app: &AppHandle) {
    if let Some(main) = app.get_webview_window("app") {
        let _ = main.minimize();
    }
}

/// Shows a window without taking the cursor from the program in which the user works.
/// The window library does this only the first time that it shows a window, so on Windows Dost does it itself.
#[cfg(windows)]
mod quiet {
    use tauri::WebviewWindow;
    use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};

    fn with(window: &WebviewWindow, work: impl FnOnce(HWND) + Send + 'static) {
        let Ok(handle) = window.hwnd() else { return };
        let handle = handle.0 as isize;
        let _ = window.run_on_main_thread(move || work(HWND(handle as *mut _)));
    }

    pub fn show(window: &WebviewWindow) {
        with(window, |w| {
            let _ = unsafe { SetWindowPos(w, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW) };
        });
    }

    /// Puts the window in front of the others, and never shows a hidden one: the user can close it at the same moment.
    pub fn raise(window: &WebviewWindow) {
        with(window, |w| {
            let _ = unsafe { SetWindowPos(w, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
        });
    }

    pub fn hide(window: &WebviewWindow) {
        with(window, |w| {
            let _ = unsafe { ShowWindow(w, SW_HIDE) };
        });
    }

    pub fn set_focusable(window: &WebviewWindow, on: bool) {
        with(window, move |w| unsafe {
            let style = GetWindowLongPtrW(w, GWL_EXSTYLE);
            let flag = WS_EX_NOACTIVATE.0 as isize;
            SetWindowLongPtrW(w, GWL_EXSTYLE, if on { style & !flag } else { style | flag });
        });
    }
}

#[cfg(not(windows))]
mod quiet {
    use tauri::WebviewWindow;

    pub fn show(window: &WebviewWindow) {
        let _ = window.show();
    }

    pub fn raise(window: &WebviewWindow) {
        if window.is_visible().unwrap_or(false) {
            let _ = window.show();
        }
    }

    pub fn hide(window: &WebviewWindow) {
        let _ = window.hide();
    }

    pub fn set_focusable(window: &WebviewWindow, on: bool) {
        let _ = window.set_focusable(on);
    }
}

#[cfg(test)]
mod tests {
    use super::{HEIGHT, WIDTH, zoom};

    /// The size on a screen without a scale, with a task bar of 48.
    fn on(size: &str, width: f64, height: f64) -> f64 {
        zoom(size, (width, height), (width, height - 48.0))
    }

    #[test]
    fn a_profile_without_a_size_gets_medium_and_the_sizes_differ_on_every_screen() {
        for (width, height) in [(1366.0, 768.0), (1920.0, 1080.0), (2560.0, 1440.0), (3840.0, 2160.0), (1080.0, 1920.0)] {
            let [small, medium, large] = ["small", "medium", "large"].map(|size| on(size, width, height));
            assert!(small < medium && medium < large, "{width}x{height}: {small} {medium} {large}");
            assert_eq!(on("", width, height), medium);
        }
        assert_eq!(on("medium", 1920.0, 1080.0), 1.1);
    }

    #[test]
    fn a_larger_screen_gets_a_larger_bird() {
        assert!(on("medium", 1366.0, 768.0) < on("medium", 1920.0, 1080.0));
        assert!(on("medium", 1920.0, 1080.0) < on("medium", 2560.0, 1440.0));
        assert!(on("medium", 2560.0, 1440.0) < on("medium", 3840.0, 2160.0));
        // Twice the pixels at a scale of 200 % is the same room, so it is the same size.
        assert_eq!(on("large", 3840.0 / 2.0, 2160.0 / 2.0), on("large", 1920.0, 1080.0));
    }

    #[test]
    fn the_largest_page_fits_on_a_small_screen() {
        for size in ["small", "medium", "large"] {
            for (width, height) in [(1280.0, 720.0), (1024.0, 600.0), (800.0, 600.0), (853.0, 480.0)] {
                let zoom = on(size, width, height);
                assert!(WIDTH * zoom <= width && HEIGHT * zoom <= height - 88.0, "{size} on {width}x{height}: {zoom}");
            }
        }
    }
}
