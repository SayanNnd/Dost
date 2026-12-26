//! A picture of the screen on which the user works, without Dost's own window.
use std::time::Duration;

use dost_core::Result;
use dost_desktop::{eyes::Shot, shots};
use tauri::AppHandle;
use tokio::time::sleep;

use crate::windows;

/// A data URL.
pub async fn picture(app: &AppHandle) -> Result<String> {
    // Dost's own window must not be in the picture.
    windows::keep_out_of_pictures(app, true);
    sleep(Duration::from_millis(80)).await;
    let (x, y) = windows::pointer(app);
    let taken = shots::screen(x, y).await;
    windows::keep_out_of_pictures(app, false);
    taken
}

/// The part of the screen where this window is. The area is in real pixels.
pub async fn window(app: &AppHandle, area: [i32; 4]) -> Result<Shot> {
    windows::keep_out_of_pictures(app, true);
    sleep(Duration::from_millis(80)).await;
    let taken = shots::window(area).await;
    windows::keep_out_of_pictures(app, false);
    taken
}
