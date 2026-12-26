//! Finds things in a picture of one window. First a small picture with strong colours, which is fast.
//! When a thing is small Dost looks closer, and when it is not found Dost looks at the large picture.
use dost_core::{
    Error, Result,
    sarvam::look::{Spot, list, locate},
    settings::Settings,
    timing::{LOOK, part},
};
use image::{
    DynamicImage, GrayImage, RgbImage,
    imageops::{self, FilterType},
};
use serde_json::{Value, json};

use crate::{
    pictures::{Found, Scene, Seen, Sight, differs},
    shots::data_url,
};

const SMALL: u32 = 480;
/// To list all things, also faint ones, takes a little more.
const LIST: u32 = 800;
const LARGE: u32 = 1600;
/// A thing whose shorter side has fewer pixels than this gets a closer look.
const CLOSER: f64 = 80.0;
const CROP: (u32, u32) = (500, 320);

/// The picture of a window, and where its corner is on the screen.
pub struct Shot {
    pub picture: RgbImage,
    pub left: i32,
    pub top: i32,
}

/// 64 x 40 grey points, enough to see that something changed.
pub fn tiny(picture: &RgbImage) -> Vec<u8> {
    let grey: GrayImage = imageops::grayscale(&imageops::thumbnail(picture, 64, 40));
    grey.into_raw()
}

/// The size inside this limit, with the same shape. It never gets larger.
fn inside(picture: &RgbImage, limit: u32) -> (u32, u32) {
    let (width, height) = picture.dimensions();
    let part = (f64::from(limit) / f64::from(width.max(height))).min(1.0);
    let side = |n: u32| ((f64::from(n) * part) as u32).max(1);
    (side(width), side(height))
}

/// Makes the colours use the whole range and moves them apart. Grey would lose what tells things apart.
fn strong(picture: &mut RgbImage) {
    let points = (picture.width() * picture.height()) as usize;
    let mut table = [[0.0f64; 256]; 3];
    for (channel, table) in table.iter_mut().enumerate() {
        let mut count = [0usize; 256];
        picture.pixels().for_each(|p| count[p[channel] as usize] += 1);
        // The first shade from this side that is not among the rarest 2 %.
        let edge = |shades: &mut dyn Iterator<Item = usize>| {
            let mut seen = 0;
            for shade in shades {
                seen += count[shade];
                if seen > points / 50 {
                    return shade as f64;
                }
            }
            0.0
        };
        let (low, high) = (edge(&mut (0..256)), edge(&mut (0..256).rev()));
        for (shade, to) in table.iter_mut().enumerate() {
            *to = if high > low { ((shade as f64 - low) * 255.0 / (high - low)).clamp(0.0, 255.0) } else { shade as f64 };
        }
    }
    let light = |p: &image::Rgb<u8>| 0.3 * table[0][p[0] as usize] + 0.59 * table[1][p[1] as usize] + 0.11 * table[2][p[2] as usize];
    let middle = picture.pixels().map(light).sum::<f64>() / points.max(1) as f64;
    for p in picture.pixels_mut() {
        for channel in 0..3 {
            p[channel] = (middle + (table[channel][p[channel] as usize] - middle) * 1.8).clamp(0.0, 255.0) as u8;
        }
    }
}

/// A spot in a part of the picture, as pixels of the whole picture: left, top, right, bottom.
fn pixels(spot: &Spot, (left, top, width, height): (u32, u32, u32, u32)) -> [f64; 4] {
    let x = |part: f64| f64::from(left) + part * f64::from(width);
    let y = |part: f64| f64::from(top) + part * f64::from(height);
    [x(spot.left), y(spot.top), x(spot.right), y(spot.bottom)]
}

/// The part of the picture around a thing. It stays inside the picture.
fn around([left, top, right, bottom]: [f64; 4], (width, height): (u32, u32)) -> (u32, u32, u32, u32) {
    let side = |low: f64, high: f64, crop: u32, all: u32| {
        let length = crop.max(((high - low) * 2.0) as u32).min(all);
        let start = ((low + high) / 2.0 - f64::from(length) / 2.0).clamp(0.0, f64::from(all - length)) as u32;
        (start, length)
    };
    let ((x, w), (y, h)) = (side(left, right, CROP.0, width), side(top, bottom, CROP.1, height));
    (x, y, w, h)
}

async fn find_one(settings: &Settings, shot: &Shot, small: &str, target: &str) -> Result<Option<Found>> {
    let picture = &shot.picture;
    let all = (0, 0, picture.width(), picture.height());
    let spot = match locate(settings, small, target).await? {
        Some(spot) => spot,
        None => {
            let (width, height) = inside(picture, LARGE);
            let large = DynamicImage::from(imageops::resize(picture, width, height, FilterType::Triangle));
            let Some(spot) = locate(settings, &data_url(&large)?, target).await? else { return Ok(None) };
            spot
        }
    };
    let (mut area, mut words) = (pixels(&spot, all), spot.words);
    if (area[2] - area[0]).min(area[3] - area[1]) < CLOSER {
        let crop = around(area, picture.dimensions());
        let near = DynamicImage::from(imageops::crop_imm(picture, crop.0, crop.1, crop.2, crop.3).to_image());
        // Without an answer the first place is good enough.
        if let Some(spot) = locate(settings, &data_url(&near)?, target).await? {
            area = pixels(&spot, crop);
            if !spot.words.is_empty() {
                words = spot.words;
            }
        }
    }
    Ok(Some(on_screen(shot, area, words)))
}

fn on_screen(shot: &Shot, area: [f64; 4], words: String) -> Found {
    let [left, top, right, bottom] = area.map(f64::round);
    let on_screen = |at: f64, corner: i32| at as i32 + corner;
    Found {
        x: on_screen((left + right) / 2.0, shot.left),
        y: on_screen((top + bottom) / 2.0, shot.top),
        area: json!({ "x": on_screen(left, shot.left), "y": on_screen(top, shot.top), "width": (right - left) as i32, "height": (bottom - top) as i32 }),
        words,
    }
}

/// A small copy with strong colours, as the models get it.
fn copy(picture: &RgbImage, limit: u32) -> Result<String> {
    let (width, height) = inside(picture, limit);
    let mut small = imageops::thumbnail(picture, width, height);
    strong(&mut small);
    data_url(&DynamicImage::from(small))
}

/// One colour and almost nothing else: an empty page or an empty desk.
fn is_plain(small: &[u8]) -> bool {
    let mut shades = small.to_vec();
    shades.sort_unstable();
    let middle = shades.get(shades.len() / 2).copied().unwrap_or(0);
    small.iter().filter(|shade| shade.abs_diff(middle) > 12).count() * 50 < small.len()
}

/// Everything in the picture that Dost can use. `known` is the small copy of the last look: the same picture needs no new look.
pub async fn scene(settings: &Settings, shot: Shot, known: &[u8]) -> Result<Seen> {
    let small = tiny(&shot.picture);
    if is_plain(&small) {
        return Ok(Seen::Plain);
    }
    if !differs(known, &small) {
        return Ok(Seen::Same);
    }
    let (shows, spots) = part(LOOK, list(settings, &copy(&shot.picture, LIST)?)).await?;
    let all = (0, 0, shot.picture.width(), shot.picture.height());
    let things = spots.into_iter().map(|spot| on_screen(&shot, pixels(&spot, all), spot.words)).collect();
    Ok(Seen::New(Scene { shows, things, small }))
}

pub async fn find(settings: &Settings, shot: Shot, targets: &[String]) -> Result<Sight> {
    if shot.picture.width() < 20 || shot.picture.height() < 20 {
        return Err(Error::new("The window is not on the screen."));
    }
    let small = copy(&shot.picture, SMALL)?;
    let mut found = Vec::new();
    for target in targets {
        found.push(part(LOOK, find_one(settings, &shot, &small, target)).await?);
    }
    Ok(Sight { found })
}

/// The window as x, y, width and height, from the driver.
pub fn numbers(area: &Value) -> [i32; 4] {
    ["x", "y", "width", "height"].map(|key| area[key].as_i64().unwrap_or(0) as i32)
}

#[cfg(test)]
mod tests {
    use image::Rgb;

    use super::*;

    #[test]
    fn a_closer_look_stays_inside_the_picture_and_gives_places_in_the_whole_picture() {
        assert_eq!(around([1500.0, 10.0, 1560.0, 40.0], (1600, 1000)), (1100, 0, 500, 320));
        assert_eq!(around([10.0, 10.0, 20.0, 20.0], (300, 200)), (0, 0, 300, 200));
        let spot = Spot { left: 0.5, top: 0.25, right: 0.6, bottom: 0.5, words: String::new() };
        assert_eq!(pixels(&spot, (1100, 0, 500, 320)), [1350.0, 80.0, 1400.0, 160.0]);
    }

    #[test]
    fn an_empty_page_is_plain_and_a_game_is_not() {
        assert!(is_plain(&[250; 2560]));
        assert!(!is_plain(&(0..2560).map(|i| (i % 200) as u8).collect::<Vec<_>>()));
    }

    #[test]
    fn strong_colours_stay_colours() {
        let mut picture = RgbImage::from_fn(40, 40, |x, _| if x < 20 { Rgb([120, 100, 100]) } else { Rgb([100, 120, 100]) });
        strong(&mut picture);
        let (red, green) = (picture.get_pixel(5, 5), picture.get_pixel(35, 5));
        assert!(red[0] > 200 && red[1] < 50 && green[1] > 200 && green[0] < 50, "{red:?} {green:?}");
    }
}
