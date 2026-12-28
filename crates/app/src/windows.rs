//! The floating window, the frame around an item, and the app window.
use std::{
    path::PathBuf,
    sync::Mutex,
    time::{Duration, Instant},
};

use dost_desktop::{
    draw::Drawing,
    glide::{Glide, Point},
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

use crate::{
    dost::{Ask, Mail},
    screen,
};

/// The page of the floating window is never larger than this, in the units of the page: see ui/overlay.css.
const WIDTH: f64 = 276.0;
const HEIGHT: f64 = 480.0;

/// The window of Dost's own cursor, in units of 1/96 inch. Its tip is in the middle.
const CURSOR: f64 = 60.0;
/// Between two moves of the cursor, where the system does not say when it shows a picture.
const FRAME: Duration = Duration::from_millis(12);
/// How long the user sees the cursor on its target before the action.
const DWELL: Duration = Duration::from_millis(60);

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
    /// Where Dost's own cursor is, while it shows.
    tip: Mutex<Option<Point>>,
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
        Self { test, making: Mutex::new(()), page: Mutex::new(Page { width: WIDTH, height: 86.0, size: String::new() }), tip: Mutex::new(None) }
    }
}

pub type Builder<'a> = WebviewWindowBuilder<'a, Wry, AppHandle>;

pub fn window<'a>(app: &'a AppHandle, label: &str, page: &str) -> Builder<'a> {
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
    for window in ["overlay", "glow", "ring", "cursor", "drawing"].into_iter().filter_map(|label| app.get_webview_window(label)) {
        #[cfg(not(target_os = "linux"))]
        let _ = window.set_content_protected(on);
        // X11 cannot keep a window out of pictures, so the window is not drawn for that moment.
        #[cfg(target_os = "linux")]
        let _ = window.clone().run_on_main_thread(move || {
            use gtk::prelude::WidgetExt;
            if let Ok(window) = window.gtk_window() {
                window.set_opacity(if on { 0.0 } else { 1.0 });
            }
        });
    }
}

/// Windows forgets this for a window that was not on the screen, so a mark needs it again each time that it shows.
fn keep_out_now(window: &WebviewWindow) {
    if screen::is_hidden() {
        let _ = window.set_content_protected(true);
    }
}

/// A small window for a mark on the screen. Clicks go through it.
async fn mark(app: &AppHandle, label: &str, page: &str) -> Option<WebviewWindow> {
    if let Some(mark) = app.get_webview_window(label) {
        return Some(mark);
    }
    let loaded = std::sync::Arc::new(Notify::new());
    let done = loaded.clone();
    let built = floating(app, label, page)
        .on_page_load(move |_, page| {
            if page.event() == PageLoadEvent::Finished {
                done.notify_one()
            }
        })
        .build();
    let mark = built.ok()?;
    #[cfg(windows)]
    let _ = mark.set_ignore_cursor_events(true);
    let _ = timeout(Duration::from_secs(2), loaded.notified()).await;
    Some(mark)
}

/// The scale of the display at this place. Displays can have different ones.
fn scale_at(app: &AppHandle, (x, y): Point) -> f64 {
    app.monitor_from_point(f64::from(x), f64::from(y)).ok().flatten().map_or(1.0, |m| m.scale_factor())
}

/// Moves Dost's own cursor to the tip, with a frame around the item, so the user can see it coming.
/// It moves only a window. The mouse of the user stays where it is.
pub async fn point_at(app: &AppHandle, area: &Value, tip: Point) {
    /// The frame goes away also when a stop drops this work.
    struct Frame(WebviewWindow);
    impl Drop for Frame {
        fn drop(&mut self) {
            quiet::hide(&self.0);
        }
    }
    let ring = mark(app, "ring", "ring.html").await;
    let _frame = ring.map(|ring| {
        let number = |key: &str| area[key].as_i64().unwrap_or(0) as i32;
        // The driver counts in real pixels.
        let edge = (6.0 * scale_at(app, tip)).round() as i32;
        quiet::place(&ring, (number("x") - edge, number("y") - edge), (number("width") + 2 * edge, number("height") + 2 * edge));
        keep_out_now(&ring);
        // GTK can let clicks through only a window that is on the screen.
        #[cfg(not(windows))]
        let _ = ring.set_ignore_cursor_events(true);
        Frame(ring)
    });
    let before = app.state::<Place>().tip.lock().ok().and_then(|tip| *tip);
    // The first time it comes from the bird.
    let from = before.or_else(|| {
        let bird = overlay(app)?;
        let (at, size) = (bird.outer_position().ok()?, bird.outer_size().ok()?);
        Some((at.x + size.width as i32 / 2, at.y + size.height as i32 / 2))
    });
    let from = from.unwrap_or(tip);
    let glide = Glide::new(from, tip);
    if let Some(cursor) = mark(app, "cursor", "cursor.html").await {
        let side = (CURSOR * scale_at(app, tip)).round() as i32;
        let place = |(x, y): Point| {
            quiet::place(&cursor, (x - side / 2, y - side / 2), (side, side));
            if let Ok(mut now) = app.state::<Place>().tip.lock() {
                *now = Some((x, y));
            }
        };
        place(from);
        keep_out_now(&cursor);
        if !quiet::less_motion() {
            let start = Instant::now();
            while start.elapsed() < glide.time {
                place(glide.at(start.elapsed()));
                #[cfg(not(windows))]
                let _ = cursor.set_ignore_cursor_events(true);
                quiet::next_frame().await;
            }
        }
        // Two times: on the way to a display with another scale the system changes the size of the window.
        place(tip);
        place(tip);
        #[cfg(not(windows))]
        let _ = cursor.set_ignore_cursor_events(true);
    }
    sleep(DWELL).await;
}

/// Keeps the cursor at the real mouse, while Dost draws with it.
pub async fn follow(app: &AppHandle) {
    loop {
        if let Some(cursor) = app.get_webview_window("cursor") {
            let tip = pointer(app);
            let side = (CURSOR * scale_at(app, tip)).round() as i32;
            quiet::place(&cursor, (tip.0 - side / 2, tip.1 - side / 2), (side, side));
            #[cfg(not(windows))]
            let _ = cursor.set_ignore_cursor_events(true);
            if let Ok(mut now) = app.state::<Place>().tip.lock() {
                *now = Some(tip);
            }
        }
        quiet::next_frame().await;
    }
}

/// The action worked. The page draws one short wave around the tip, and none when the user wants less motion.
pub fn pulse(app: &AppHandle) {
    if let Some(cursor) = app.get_webview_window("cursor") {
        let _ = cursor.eval("for (const a of document.getAnimations()) { a.cancel(); a.play(); }");
    }
}

pub fn hide_cursor(app: &AppHandle) {
    if let Some(cursor) = app.get_webview_window("cursor") {
        quiet::hide(&cursor);
    }
    if let Ok(mut tip) = app.state::<Place>().tip.lock() {
        *tip = None; // The next task begins at the bird again.
    }
}

/// Shows a drawing over one display. Clicks go through it. The page draws it: see ui/drawing.js. False when there is no window for it.
pub async fn draw(app: &AppHandle, drawing: &Drawing) -> bool {
    let Some(window) = mark(app, "drawing", "drawing.html").await else { return false };
    let number = |key: &str| drawing.area[key].as_i64().unwrap_or(0) as i32;
    // One row less than the display: Windows takes a window over all of it for a game and holds back messages.
    let (at, size) = ((number("x"), number("y")), (number("width"), number("height") - 1));
    // Two times: on the way to a display with another scale the system changes the size of the window.
    quiet::place(&window, at, size);
    quiet::place(&window, at, size);
    keep_out_now(&window);
    #[cfg(not(windows))]
    let _ = window.set_ignore_cursor_events(true);
    let _ = window.eval(format!("show({})", json!({ "area": drawing.area, "marks": drawing.marks, "keep": drawing.keep })));
    // The bird and its buttons stay in front.
    if let Some(overlay) = overlay(app) {
        quiet::raise(&overlay);
    }
    true
}

pub fn hide_drawing(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("drawing") {
        let _ = window.eval("show(null)");
        quiet::hide(&window);
    }
}

/// The settings changed without the app window. When it is open, its page reads them again.
pub fn show_settings(app: &AppHandle) {
    if let Some(main) = app.get_webview_window("app") {
        let _ = main.eval("dispatchEvent(new Event('settings'))");
    }
}

/// Opens the app window at a page: "welcome", "home", "chat" or "settings". Its page draws the title bar, so the system draws none.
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
    match built.visible(true).build() {
        // The test of the microphone in the settings needs it too.
        #[cfg(target_os = "linux")]
        Ok(main) => {
            let _ = hear_on_linux(&main, place.test.is_some());
        }
        #[cfg(not(target_os = "linux"))]
        Ok(_) => {}
        Err(error) => eprintln!("The app window did not open: {error}"),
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
    use windows::{
        Win32::{Foundation::HWND, Graphics::Dwm::DwmFlush, UI::WindowsAndMessaging::*},
        core::BOOL,
    };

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

    /// Moves and shows a window in one step, in real pixels of the whole desktop.
    pub fn place(window: &WebviewWindow, (x, y): (i32, i32), (width, height): (i32, i32)) {
        with(window, move |w| {
            let _ = unsafe { SetWindowPos(w, Some(HWND_TOPMOST), x, y, width.max(1), height.max(1), SWP_NOACTIVATE | SWP_SHOWWINDOW) };
        });
    }

    /// "Animation effects" in the settings of Windows is off.
    pub fn less_motion() -> bool {
        let mut on = BOOL(1);
        let asked = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut on).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
        asked.is_ok() && !on.as_bool()
    }

    /// Waits until Windows shows the next picture of the screen, so the cursor moves in each one. A timer of 12 ms ends after about 16 ms here:
    /// on a screen with 240 Hz the cursor stood still in three of four pictures.
    pub async fn next_frame() {
        let waited = tokio::task::spawn_blocking(|| unsafe { DwmFlush() }.is_ok()).await;
        if !matches!(waited, Ok(true)) {
            tokio::time::sleep(super::FRAME).await;
        }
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
    use tauri::{PhysicalPosition, PhysicalSize, WebviewWindow};

    pub fn show(window: &WebviewWindow) {
        let _ = window.show();
    }

    pub fn raise(window: &WebviewWindow) {
        if window.is_visible().unwrap_or(false) {
            let _ = window.show();
        }
    }

    pub fn place(window: &WebviewWindow, (x, y): (i32, i32), (width, height): (i32, i32)) {
        let _ = window.set_size(PhysicalSize::new(width.max(1), height.max(1)));
        let _ = window.set_position(PhysicalPosition::new(x, y));
        let _ = window.show();
    }

    pub fn less_motion() -> bool {
        false
    }

    pub async fn next_frame() {
        tokio::time::sleep(super::FRAME).await;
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
