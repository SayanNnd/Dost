//! Pictures of the screen, for the app and for the evaluation. Who calls this keeps Dost's own windows out of them.
use std::{
    cell::RefCell,
    io::Cursor,
    time::{Duration, Instant},
};

use base64::{Engine, prelude::BASE64_STANDARD};
use dost_core::{Error, Result};
use image::{
    DynamicImage, RgbImage,
    codecs::jpeg::JpegEncoder,
    imageops::{self, FilterType},
};
#[cfg(not(target_os = "android"))]
use tokio::task::spawn_blocking;

use crate::eyes::Shot;

const WIDTH: u32 = 1600;
const HEIGHT: u32 = 1000;

/// The screen with this place, as a data URL.
#[cfg(not(target_os = "android"))]
pub async fn screen(x: i32, y: i32) -> Result<String> {
    let taken = spawn_blocking(move || take(x, y)).await;
    taken.ok().flatten().ok_or_else(|| Error::new("The computer did not allow a picture of the screen."))
}

/// The part of the screen where this window is. The area is in real pixels.
#[cfg(not(target_os = "android"))]
pub async fn window(area: [i32; 4]) -> Result<Shot> {
    let taken = spawn_blocking(move || take_window(area)).await;
    taken.ok().flatten().ok_or_else(|| Error::new("The computer did not allow a picture of the window."))
}

/// A picture is good for a second use only so long.
const YOUNG: Duration = Duration::from_millis(250);

thread_local!(static LAST: RefCell<Option<(Instant, [i32; 4], Shot)>> = const { RefCell::new(None) });

/// Keeps the picture of a small copy, because the next look is often at the same moment.
pub fn keep(area: [i32; 4], shot: Shot) {
    LAST.replace(Some((Instant::now(), area, shot)));
}

/// The picture that `keep` got, when it is young and shows all of this area.
pub fn again(area: [i32; 4]) -> Option<Shot> {
    let (at, whole, shot) = LAST.take()?;
    let ends = |[x, y, width, height]: [i32; 4]| (x + width, y + height);
    let inside = area[0] >= whole[0] && area[1] >= whole[1] && ends(area).0 <= ends(whole).0 && ends(area).1 <= ends(whole).1;
    if at.elapsed() > YOUNG || !inside {
        None
    } else if area == whole {
        Some(shot)
    } else {
        cut_out(&shot.picture, (shot.left, shot.top), area)
    }
}

/// Wayland gives one picture of all displays. It gets the size that the places of the windows have, because a display with a scale has more pixels.
#[cfg(target_os = "linux")]
fn whole_desk() -> Option<(DynamicImage, i32, i32)> {
    let displays = dost_driver::displays();
    let (left, top) = (displays.iter().map(|d| d.0).min()?, displays.iter().map(|d| d.1).min()?);
    let (right, bottom) = (displays.iter().map(|d| d.0 + d.2).max()?, displays.iter().map(|d| d.1 + d.3).max()?);
    let (width, height) = (u32::try_from(right - left).ok()?, u32::try_from(bottom - top).ok()?);
    let picture = image::load_from_memory(&dost_driver::picture().ok()?).ok()?;
    let same = picture.width() == width && picture.height() == height;
    Some((if same { picture } else { picture.resize_exact(width, height, FilterType::Triangle) }, left, top))
}

/// The picture around this place, and where it starts.
#[cfg(not(target_os = "android"))]
fn picture_at(x: i32, y: i32) -> Option<(DynamicImage, i32, i32)> {
    #[cfg(target_os = "linux")]
    if dost_driver::is_wayland() {
        return whole_desk();
    }
    let (monitor, left, top) = display_at(x, y)?;
    Some((DynamicImage::from(monitor.capture_image().ok()?), left, top))
}

/// The display with this place, and where its picture starts. All in real pixels.
#[cfg(not(target_os = "android"))]
fn display_at(x: i32, y: i32) -> Option<(xcap::Monitor, i32, i32)> {
    #[cfg(target_os = "linux")]
    {
        // Here xcap divides all places by the scale of the desktop, and the driver counts in real pixels.
        xcap::Monitor::all().ok()?.into_iter().find_map(|monitor| {
            let scale = f64::from(monitor.scale_factor().ok()?);
            let real = |at: f64| (at * scale).round() as i32;
            let (left, top) = (real(monitor.x().ok()?.into()), real(monitor.y().ok()?.into()));
            let (width, height) = (real(monitor.width().ok()?.into()), real(monitor.height().ok()?.into()));
            ((left..left + width).contains(&x) && (top..top + height).contains(&y)).then_some((monitor, left, top))
        })
    }
    #[cfg(not(target_os = "linux"))]
    {
        let monitor = xcap::Monitor::from_point(x, y).ok()?;
        let (left, top) = (monitor.x().ok()?, monitor.y().ok()?);
        Some((monitor, left, top))
    }
}

#[cfg(not(target_os = "android"))]
fn take_window(area: [i32; 4]) -> Option<Shot> {
    let [x, y, width, height] = area;
    let (picture, left, top) = picture_at(x + width / 2, y + height / 2)?;
    cut_out(&picture.to_rgb8(), (left, top), area)
}

/// This area of the screen, from a picture with its corner at this place.
fn cut_out(picture: &RgbImage, (left, top): (i32, i32), [x, y, width, height]: [i32; 4]) -> Option<Shot> {
    // A large window goes a little over the edge of its screen.
    let (from_x, from_y) = ((x - left).max(0), (y - top).max(0));
    let side = |to: i32, from: i32, all: u32| u32::try_from(to.min(all as i32) - from).ok();
    let (wide, high) = (side(x - left + width, from_x, picture.width())?, side(y - top + height, from_y, picture.height())?);
    let picture = imageops::crop_imm(picture, from_x as u32, from_y as u32, wide, high).to_image();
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

#[cfg(not(target_os = "android"))]
fn take(x: i32, y: i32) -> Option<String> {
    #[cfg(target_os = "linux")]
    if dost_driver::is_wayland() {
        let (picture, left, top) = whole_desk()?;
        let displays = dost_driver::displays();
        let holds = |d: &&(i32, i32, i32, i32)| (d.0..d.0 + d.2).contains(&x) && (d.1..d.1 + d.3).contains(&y);
        let (from_x, from_y, width, height) = *displays.iter().find(holds).or(displays.first())?;
        return for_model(picture.crop_imm((from_x - left) as u32, (from_y - top) as u32, width as u32, height as u32)).ok();
    }
    let monitor = display_at(x, y).map(|(monitor, ..)| monitor).or_else(|| xcap::Monitor::all().ok()?.into_iter().next())?;
    let picture = DynamicImage::from(monitor.capture_image().ok()?);
    if picture.width() == 0 || picture.height() == 0 {
        return None;
    }
    for_model(picture).ok()
}
