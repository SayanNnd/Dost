//! How Dost's own cursor moves: from where it is to the next target, soft at both ends. Only numbers, so the tests need no
//! screen. The mouse of the user is never part of it.
use std::time::Duration;

use dost_core::{Error, Result};
use serde_json::Value;

/// A move takes from 150 to 340 ms, so with the short look at the target a click waits 400 ms at most.
const SHORT_MS: f64 = 150.0;
const LONG_MS: f64 = 340.0;
/// From this distance on, a move takes the longest time.
const FAR: f64 = 1600.0;

/// A place in real pixels of the whole desktop. Left of the main display the numbers are below zero.
pub type Point = (i32, i32);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glide {
    from: Point,
    to: Point,
    pub time: Duration,
}

impl Glide {
    pub fn new(from: Point, to: Point) -> Self {
        let far = f64::from(to.0 - from.0).hypot(f64::from(to.1 - from.1));
        let ms = if far < 2.0 { 0.0 } else { SHORT_MS + (LONG_MS - SHORT_MS) * (far / FAR).min(1.0).sqrt() };
        Self { from, to, time: Duration::from_millis(ms as u64) }
    }

    /// Where the tip is after this time. It depends on the clock and not on the number of frames.
    pub fn at(&self, passed: Duration) -> Point {
        if passed >= self.time {
            return self.to; // Exactly there, without a rounding.
        }
        let t = passed.as_secs_f64() / self.time.as_secs_f64();
        // Slow, fast, slow: the speed and its change are zero at both ends.
        let way = t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
        let between = |a: i32, b: i32| (f64::from(a) + f64::from(b - a) * way).round() as i32;
        (between(self.from.0, self.to.0), between(self.from.1, self.to.1))
    }
}

pub fn middle(area: &Value) -> Point {
    let half = |at: &str, size: &str| (area[at].as_i64().unwrap_or(0) + area[size].as_i64().unwrap_or(0) / 2) as i32;
    (half("x", "width"), half("y", "height"))
}

/// Moves the cursor to an item, and makes sure that it is still the same item at the end. When only its place changed, the
/// cursor follows one time. `look` describes the item now, and `show` moves the cursor.
pub async fn approach(look: impl AsyncFn() -> Result<Value>, show: impl AsyncFn(Value, Point)) -> Result<()> {
    let mut item = look().await?;
    for _ in 0..2 {
        if !item["box"].is_object() {
            break;
        }
        show(item["box"].clone(), middle(&item["box"])).await;
        let now = look().await?;
        if ["role", "name", "app"].iter().any(|key| now[*key] != item[*key]) {
            return Err(Error::new("The item changed before the action, so nothing was done. Read the screen again."));
        }
        if now["box"] == item["box"] {
            break;
        }
        item = now;
    }
    Ok(())
}
