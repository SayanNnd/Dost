//! A picture of the screen on which the user works, without Dost's own window.
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

use dost_core::Result;
use dost_desktop::{eyes::Shot, shots};
use tauri::AppHandle;
use tokio::time::sleep;

use crate::windows;

/// The screen needs this time until Dost's windows are out of the pictures.
const HIDE: Duration = Duration::from_millis(80);
/// They stay out for this time after a picture. In a game the next picture comes soon, and then it need not wait again.
const STAY: Duration = Duration::from_millis(700);

/// Since when the windows are out of the pictures, and the time of the last picture.
static OUT: Mutex<Option<(Instant, Instant)>> = Mutex::new(None);

/// Are Dost's windows out of the pictures now? A window that opens in the meantime must be out too.
pub fn is_hidden() -> bool {
    OUT.lock().is_ok_and(|out| out.is_some())
}

/// Takes Dost's windows out of the pictures. They come back by themselves.
async fn hide(app: &AppHandle) {
    let now = Instant::now();
    let since = OUT.lock().ok().and_then(|mut out| {
        let since = out.map(|(since, _)| since);
        *out = Some((since.unwrap_or(now), now));
        // Under the lock, so that the end of an older picture cannot come after this.
        if since.is_none() {
            windows::keep_out_of_pictures(app, true);
        }
        since
    });
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        sleep(STAY).await;
        if let Ok(mut out) = OUT.lock()
            && out.is_some_and(|(_, last)| last == now)
        {
            *out = None;
            windows::keep_out_of_pictures(&app, false);
        }
    });
    sleep(HIDE.saturating_sub(since.unwrap_or(now).elapsed())).await;
}

/// The size and place of every display, for the report of a problem.
pub fn displays(app: &AppHandle) -> String {
    let all = app.available_monitors().unwrap_or_default();
    let each = |m: &tauri::Monitor| {
        format!("{}x{} at {},{} scale {} %", m.size().width, m.size().height, m.position().x, m.position().y, (m.scale_factor() * 100.0).round())
    };
    all.iter().map(each).collect::<Vec<_>>().join("; ")
}

/// A data URL.
pub async fn picture(app: &AppHandle) -> Result<String> {
    // Dost's own window must not be in the picture.
    hide(app).await;
    let (x, y) = windows::pointer(app);
    shots::screen(x, y).await
}

/// The part of the screen where this window is. The area is in real pixels.
pub async fn window(app: &AppHandle, area: [i32; 4]) -> Result<Shot> {
    hide(app).await;
    shots::window(area).await
}
