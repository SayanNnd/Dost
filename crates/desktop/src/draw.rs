//! Drawings over the screen of the user: a ring around an item, an arrow to it, a line, words. They only show something.
//! The app draws them in a window that lets every click through.
use std::rc::Rc;

use dost_core::{
    Error, Result,
    agent::{
        computer_tools::Computer,
        tool::{Args, Facts, Output, Tool, cut, text, yes},
    },
};
use serde_json::{Value, json};

use crate::{Desktop, World, pictures::Through};

const SHAPES: [&str; 7] = ["circle", "box", "underline", "arrow", "line", "curve", "text"];
const PAINTED: [&str; 5] = ["line", "curve", "circle", "box", "arrow"];
const MAX_MARKS: usize = 60;
const MAX_POINTS: usize = 200;
/// How long a drawing stays when nobody says it, and at most. In seconds.
const STAYS: u64 = 20;
pub(crate) const LONGEST: u64 = 600;

/// All places are in real pixels of the whole desktop.
#[derive(Debug, Clone, PartialEq)]
pub struct Drawing {
    /// The display: x, y, width and height.
    pub area: Value,
    /// Each has a shape, a colour and words, and a box or points.
    pub marks: Vec<Value>,
    /// What is there already stays.
    pub keep: bool,
    pub seconds: u64,
}

fn number(value: &Value) -> Option<f64> {
    value.as_f64().or_else(|| value.as_str()?.trim().trim_end_matches('%').parse().ok()).filter(|n| n.is_finite())
}

/// [x, y] or {"x": …, "y": …}, in percent of the display.
fn point(value: &Value, area: &Value, edge: f64) -> Option<[f64; 2]> {
    let (x, y) = if value.is_array() { (&value[0], &value[1]) } else { (&value["x"], &value["y"]) };
    let on = |part: f64, from: &str, size: &str| {
        (area[from].as_f64().unwrap_or(0.0) + part.clamp(edge, 100.0 - edge) / 100.0 * area[size].as_f64().unwrap_or(0.0)).round()
    };
    Some([on(number(x)?, "x", "width"), on(number(y)?, "y", "height")])
}

/// The lines that a hand draws for a shape. Its points are the same as for a mark.
fn lines(shape: &str, points: &[[f64; 2]]) -> Vec<Vec<[f64; 2]>> {
    const ROUND: usize = 48;
    const SOFT: usize = 10;
    let ([ax, ay], [bx, by]) = (points[0], points[points.len() - 1]);
    match shape {
        "circle" => {
            let turn = |i: usize| (i as f64 / ROUND as f64 * std::f64::consts::TAU - std::f64::consts::FRAC_PI_2).sin_cos();
            let at = |i| {
                let (sin, cos) = turn(i);
                [(ax + bx) / 2.0 + (bx - ax) / 2.0 * cos, (ay + by) / 2.0 + (by - ay) / 2.0 * sin]
            };
            vec![(0..=ROUND).map(at).collect()]
        }
        "box" => vec![vec![[ax, ay], [bx, ay], [bx, by], [ax, by], [ax, ay]]],
        "arrow" => {
            let (turn, size) = ((by - ay).atan2(bx - ax), ((bx - ax).hypot(by - ay) / 4.0).clamp(12.0, 45.0));
            let wing = |side: f64| [bx - size * (turn + side).cos(), by - size * (turn + side).sin()];
            vec![vec![[ax, ay], [bx, by]], vec![wing(0.5), [bx, by], wing(-0.5)]]
        }
        "curve" if points.len() > 2 => {
            let mut all = vec![points[0]];
            for i in 0..points.len() - 1 {
                let [a, b, c, d] = [points[i.saturating_sub(1)], points[i], points[i + 1], points[(i + 2).min(points.len() - 1)]];
                all.extend((1..=SOFT).map(|step| {
                    let t = step as f64 / SOFT as f64;
                    [0, 1].map(|k| {
                        0.5 * (2.0 * b[k]
                            + (c[k] - a[k]) * t
                            + (2.0 * a[k] - 5.0 * b[k] + 4.0 * c[k] - d[k]) * t * t
                            + (3.0 * b[k] - a[k] - 3.0 * c[k] + d[k]) * t * t * t)
                    })
                }));
            }
            vec![all]
        }
        _ => vec![points.to_vec()],
    }
}

/// Is the middle of this box on the display?
fn holds(display: &Value, area: &Value) -> bool {
    let inside = |from: &str, size: &str| {
        let get = |value: &Value, key: &str| value[key].as_f64().unwrap_or(0.0);
        let middle = get(area, from) + get(area, size) / 2.0;
        middle >= get(display, from) && middle < get(display, from) + get(display, size)
    };
    inside("x", "width") && inside("y", "height")
}

impl<W: World> Desktop<W> {
    /// The box of the item that a mark belongs to: an item of the window, a numbered thing in a picture, or a description of one.
    pub(crate) async fn box_of(&self, target: &Value) -> Result<Value> {
        if let Some(found) = self.picture_box(target) {
            return found;
        }
        let words = text(&Args::from_iter([("on".to_owned(), target.clone())]), "on");
        let words = words.trim();
        // "[12] button" and "12" are both item 12.
        let start = words.trim_start_matches('[');
        let digits = &start[..start.find(|c: char| !c.is_ascii_digit()).unwrap_or(start.len())];
        if let Ok(item) = digits.parse::<u32>() {
            let area = self.driver.call("describe", json!({ "ref": item })).await?["box"].take();
            return if area.is_object() { Ok(area) } else { Err(Error::new(format!("Item {item} is not in view. Scroll to it first."))) };
        }
        // Plain text in a window has no number.
        if let Ok(mut found) = self.driver.call("locate", json!({ "text": words })).await
            && found["box"].is_object()
        {
            return Ok(found["box"].take());
        }
        let lost = || Error::new(format!("Dost does not see \"{}\". Read the screen and use the number of an item, or give points.", cut(words, 80)));
        if !self.pictures.get() {
            return Err(lost());
        }
        self.may_take_picture().await?;
        let place = self.driver.call("picture_place", json!({})).await?;
        let found = self.world.find(place["box"].clone(), vec![words.to_owned()]).await?.found.pop().flatten();
        Ok(found.ok_or_else(lost)?.area)
    }

    async fn paint(&self, args: &Args) -> Result<String> {
        let shapes = args.get("shapes").and_then(Value::as_array).cloned().unwrap_or_default();
        let place = self.driver.call("drawing_place", json!({})).await?;
        let mut all = Vec::new();
        for wish in shapes.iter().take(MAX_MARKS) {
            let shape = wish["shape"].as_str().unwrap_or_default();
            if !PAINTED.contains(&shape) {
                return Err(Error::new(format!("There is no shape \"{}\". Use {}.", cut(shape, 20), PAINTED.join(", "))));
            }
            // A little inside, so that no line begins on the edge.
            let points: Vec<_> = wish["points"].as_array().into_iter().flatten().take(MAX_POINTS).filter_map(|p| point(p, &place["canvas"], 2.0)).collect();
            if points.len() < 2 {
                return Err(Error::new(format!("The {shape} needs at least two points such as [20, 30].")));
            }
            all.extend(lines(shape, &points));
        }
        if all.is_empty() {
            return Err(Error::new("Give at least one shape."));
        }
        // The driver stops an action that takes too long, so a large picture goes in parts.
        self.world.let_through(true);
        let _through = Through(&self.world);
        let start = [all[0][0][0] as i32, all[0][0][1] as i32];
        self.world.ring(place["canvas"].clone(), (start[0], start[1])).await;
        for part in all.chunks(4) {
            tokio::select! {
                drawn = self.driver.call("strokes", json!({ "lines": part })) => drawn.map(drop)?,
                () = self.world.follow() => {}
            }
        }
        self.world.landed();
        Ok(format!("Drew {} shapes on the canvas.", shapes.len().min(MAX_MARKS)))
    }

    pub(crate) async fn draw(&self, args: &Args) -> Result<String> {
        if yes(args, "clear") {
            self.world.draw(None).await?;
            return Ok("The drawing is gone.".into());
        }
        let wanted = args.get("marks").and_then(Value::as_array).filter(|marks| !marks.is_empty()).ok_or_else(|| Error::new("Give at least one mark."))?;
        let answer = self.driver.call("displays", json!({})).await?;
        let displays = answer["all"].as_array().cloned().unwrap_or_default();
        let front = answer["front"].as_u64().and_then(|n| displays.get(usize::try_from(n).ok()?.checked_sub(1)?));
        let front = front.or_else(|| displays.iter().find(|d| d["main"] == true)).or_else(|| displays.first());
        let mut area = front.ok_or_else(|| Error::new("There is no display to draw on."))?["box"].clone();
        let mut marks = Vec::new();
        for wish in wanted.iter().take(MAX_MARKS) {
            let shape = wish["shape"].as_str().unwrap_or_default();
            if !SHAPES.contains(&shape) {
                return Err(Error::new(format!("There is no shape \"{}\". Use {}.", cut(shape, 20), SHAPES.join(", "))));
            }
            let words = cut(wish["text"].as_str().unwrap_or_default().trim(), 120);
            if shape == "text" && words.is_empty() {
                return Err(Error::new("A mark with the shape text needs its text."));
            }
            let mut mark = json!({ "shape": shape, "text": words, "color": wish["color"] });
            if wish["on"].is_null() || wish["on"] == "" {
                let points: Vec<_> = wish["points"].as_array().into_iter().flatten().take(MAX_POINTS).filter_map(|p| point(p, &area, 0.0)).collect();
                let least = if shape == "text" { 1 } else { 2 };
                if points.len() < least {
                    return Err(Error::new(format!("The {shape} needs an item in \"on\", or at least {least} points such as [50, 20].")));
                }
                mark["points"] = json!(points);
            } else {
                mark["box"] = self.box_of(&wish["on"]).await?;
                // The window of the item can be on another display than the one in front.
                if let Some(display) = displays.iter().find(|d| holds(&d["box"], &mark["box"])).filter(|_| marks.is_empty()) {
                    area = display["box"].clone();
                }
            }
            marks.push(mark);
        }
        let seconds = args.get("seconds").and_then(number).map_or(STAYS, |s| (s as u64).clamp(2, LONGEST));
        let count = marks.len();
        let marked = marks.iter().any(|mark| mark["box"].is_object());
        self.world.draw(Some(Drawing { area, marks, keep: yes(args, "keep"), seconds })).await?;
        self.marked.set(marked);
        Ok(format!(
            "The user sees {} for {seconds} seconds. A view of the screen does not show the drawing.",
            if count == 1 { "the mark".into() } else { format!("{count} marks") }
        ))
    }
}

/// Draws with the mouse inside a program. What it draws stays there.
pub fn paint_tool<W: World + 'static>(desk: &Rc<Desktop<W>>) -> Tool {
    let (acting, looking) = (desk.clone(), desk.clone());
    Tool::new(
        "paint",
        "Draw with the mouse on the canvas of the window in front: Paint, another program or a web page with a canvas. The drawing stays there. When it has a brush or a pencil, click that one time before, and choose a colour only when the user names one: the view does not show what is chosen, so do not click it again. Give the whole picture in one call. The view does not list what is drawn.",
        json!({
            "shapes": { "type": "array", "items": { "type": "object", "properties": {
                "shape": { "type": "string", "enum": PAINTED },
                "points": { "type": "array", "items": { "type": "array", "items": { "type": "number" } }, "description": "[x, y] pairs in percent of the canvas, [0, 0] is the top left and [100, 100] the bottom right. circle and box: two opposite corners. arrow: from, to. line goes straight through all its points, curve goes softly." },
            }, "required": ["shape", "points"] } },
        }),
        &["shapes"],
        move |args| {
            let desk = acting.clone();
            async move {
                let done = desk.paint(&args).await?;
                Ok(Output::view(format!("{done}\n\n{}", desk.view_after().await?)))
            }
        },
    )
    .risky(move |args| {
        let desk = looking.clone();
        async move {
            let place = desk.driver.call("drawing_place", json!({})).await?;
            let word = |key: &str| place[key].as_str().unwrap_or_default().to_owned();
            let count = args.get("shapes").and_then(Value::as_array).map_or(0, Vec::len);
            Ok(Some(Facts { action: format!("draw {count} shapes with the mouse on the canvas"), app: word("app"), place: cut(&word("title"), 60) }))
        }
    })
}

pub fn draw_tool<W: World + 'static>(desk: &Rc<Desktop<W>>) -> Tool {
    let desk = desk.clone();
    Tool::new(
        "draw",
        "Draw over the user's screen, on top of all windows, for some seconds. To draw in Paint or another program, use paint. Use it when the user asks where something on the screen is, or asks you to show, draw, mark, circle, underline or highlight something. It only shows: to click or to do a task, use the other tools. To point at something, read the screen first and give the number of the item.",
        json!({
            "marks": { "type": "array", "items": { "type": "object", "properties": {
                "shape": { "type": "string", "enum": SHAPES, "description": "line goes straight through its points, curve goes softly." },
                "on": { "type": "string", "description": "The number of the item from the last view, for example 12. For something without a number, the exact words that the view shows there, or a description in English of what a picture shows." },
                "points": { "type": "array", "items": { "type": "array", "items": { "type": "number" } }, "description": "Only without \"on\": [x, y] pairs in percent of the screen, [0, 0] is the top left and [100, 100] the bottom right. circle and box: two opposite corners. arrow: from, to. line and curve: all points in order. text: one point." },
                "color": { "type": "string", "enum": ["orange", "red", "green", "blue", "yellow", "purple", "white", "black"], "description": "Only when the user names a colour. Without it, the mark has the colour of the bird." },
                "text": { "type": "string", "description": "Short words next to the mark." },
            }, "required": ["shape"] } },
            "seconds": { "type": "number", "description": "How long it stays. Normally 20." },
            "keep": { "type": "boolean", "description": "true adds to the drawing that is there." },
            "clear": { "type": "boolean", "description": "true removes the drawing." },
        }),
        &[],
        move |args| {
            let desk = desk.clone();
            async move { Ok(Output::text(desk.draw(&args).await?)) }
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shape_becomes_lines_for_a_hand() {
        let corners = [[0.0, 0.0], [100.0, 50.0]];
        let circle = &lines("circle", &corners)[0];
        assert!(circle.iter().all(|[x, y]| (-0.01..=100.01).contains(x) && (-0.01..=50.01).contains(y)));
        let (first, last) = (circle[0], circle[circle.len() - 1]);
        assert!((first[0] - last[0]).abs() < 0.01 && (first[1] - last[1]).abs() < 0.01, "it closes");
        assert_eq!(lines("box", &corners)[0].len(), 5);
        assert_eq!(lines("arrow", &corners).len(), 2);
        // A curve goes through all its points.
        let points = [[0.0, 0.0], [50.0, 80.0], [100.0, 0.0]];
        let curve = &lines("curve", &points)[0];
        assert!(points.iter().all(|p| curve.iter().any(|c| (c[0] - p[0]).abs() < 0.01 && (c[1] - p[1]).abs() < 0.01)));
        assert_eq!(lines("line", &points), [points.to_vec()]);
    }
}
