//! A picture of the screen on which the user works.
use std::{io::Cursor, time::Duration};

use base64::{Engine, prelude::BASE64_STANDARD};
use dost_core::{Error, Result};
use image::{
    DynamicImage,
    codecs::jpeg::JpegEncoder,
    imageops::{self, FilterType},
};
use tauri::AppHandle;
use tokio::time::sleep;

use crate::{eyes::Shot, windows};

const WIDTH: u32 = 1600;
const HEIGHT: u32 = 1000;

/// A data URL.
pub async fn picture(app: &AppHandle) -> Result<String> {
    // Dost's own window must not be in the picture.
    windows::keep_out_of_pictures(app, true);
    sleep(Duration::from_millis(80)).await;
    let (x, y) = windows::pointer(app);
    let taken = tokio::task::spawn_blocking(move || take(x, y)).await;
    windows::keep_out_of_pictures(app, false);
    taken.ok().flatten().ok_or_else(|| Error::new("The computer did not allow a picture of the screen."))
}

/// The part of the screen where this window is. The area is in real pixels.
pub async fn window(app: &AppHandle, area: [i32; 4]) -> Result<Shot> {
    windows::keep_out_of_pictures(app, true);
    sleep(Duration::from_millis(80)).await;
    let taken = tokio::task::spawn_blocking(move || take_window(area)).await;
    windows::keep_out_of_pictures(app, false);
    taken.ok().flatten().ok_or_else(|| Error::new("The computer did not allow a picture of the window."))
}

fn take_window([x, y, width, height]: [i32; 4]) -> Option<Shot> {
    let monitor = xcap::Monitor::from_point(x + width / 2, y + height / 2).ok()?;
    let (left, top) = (monitor.x().ok()?, monitor.y().ok()?);
    let picture = DynamicImage::from(monitor.capture_image().ok()?).to_rgb8();
    // A large window goes a little over the edge of its screen.
    let (from_x, from_y) = ((x - left).max(0), (y - top).max(0));
    let side = |to: i32, from: i32, all: u32| u32::try_from(to.min(all as i32) - from).ok();
    let (wide, high) = (side(x - left + width, from_x, picture.width())?, side(y - top + height, from_y, picture.height())?);
    let picture = imageops::crop_imm(&picture, from_x as u32, from_y as u32, wide, high).to_image();
    Some(Shot { picture, left: left + from_x, top: top + from_y })
}

pub fn data_url(picture: &DynamicImage) -> Result<String> {
    let mut jpeg = Cursor::new(Vec::new());
    picture.to_rgb8().write_with_encoder(JpegEncoder::new_with_quality(&mut jpeg, 80)).map_err(|e| Error::new(e.to_string()))?;
    Ok(format!("data:image/jpeg;base64,{}", BASE64_STANDARD.encode(jpeg.into_inner())))
}

/// Not larger than the model needs, as a data URL.
pub fn for_model(picture: DynamicImage) -> Result<String> {
    let large = picture.width() > WIDTH || picture.height() > HEIGHT;
    data_url(&if large { picture.resize(WIDTH, HEIGHT, FilterType::Triangle) } else { picture })
}

fn take(x: i32, y: i32) -> Option<String> {
    let monitor = xcap::Monitor::from_point(x, y).ok().or_else(|| xcap::Monitor::all().ok()?.into_iter().next())?;
    let picture = DynamicImage::from(monitor.capture_image().ok()?);
    if picture.width() == 0 || picture.height() == 0 {
        return None;
    }
    for_model(picture).ok()
}
