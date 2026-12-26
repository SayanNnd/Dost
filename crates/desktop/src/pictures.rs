//! Work in windows that only a picture shows, such as games: find a thing in the picture, click or drag there, and look again.
use std::{
    cell::RefCell,
    fmt::Write,
    rc::Rc,
    time::{Duration, Instant},
};

use dost_core::{
    Error, Result,
    agent::{
        computer_tools::{Computer, Item, NEW_PICTURE, SAME_PICTURE, click_word},
        tool::{Args, Facts, Output, Tool, cut, same_item, yes},
    },
    rt::{ms, sleep},
    timing::{ACTION, PICTURE, STILL, part},
};
use serde_json::{Value, json};

use crate::{Desktop, World};

/// A picture is old after this time, for example when the user thought about a question. Then Dost looks again.
const FRESH: Duration = Duration::from_secs(4);
/// The world in a game needs a moment to react. This is for a computer that gives no small copies of the picture.
const SETTLE_MS: u64 = 600;
/// A game reacts within this time, so a picture that is still before it says nothing.
const REACT_MS: u64 = 250;
/// Between two small copies of the picture.
const GLANCE_MS: u64 = 100;
/// A game that always moves gets no more time than this.
const LONGEST_MS: u64 = 1000;
/// After this time a numbered thing in a moving picture may be somewhere else.
const OLD: Duration = Duration::from_secs(8);

/// After so many actions in a row that changed nothing, the list of things can be wrong, so Dost makes a new one.
const USELESS: u32 = 2;

/// A thing in the picture. The place is in real pixels of the screen.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Found {
    pub x: i32,
    pub y: i32,
    /// x, y, width and height.
    pub area: Value,
    /// What is written on it, or its name in a list of things.
    pub words: String,
}

/// What a look for some things gave: a place for each of them.
#[derive(Debug, Clone, Default)]
pub struct Sight {
    pub found: Vec<Option<Found>>,
}

/// A look at everything in a picture.
#[derive(Debug, Clone, Default)]
pub struct Scene {
    pub shows: String,
    pub things: Vec<Found>,
    pub small: Vec<u8>,
}

/// What a look gave.
pub enum Seen {
    /// Nothing is there.
    Plain,
    /// The picture is the same as at the last look.
    Same,
    New(Scene),
}

/// The scene of the last view. Its things have numbers, like the items of the window.
pub(crate) struct Known {
    scene: Scene,
    at: Instant,
    /// The part of the screen that the picture shows, and the window around it.
    area: Value,
    place: Value,
}

impl Known {
    /// The thing with this number. Numbers begin again in each view, so a name that comes with the number must fit too.
    fn thing(&self, target: &Value) -> Result<Option<&Found>> {
        let Some((number, name)) = numbered(target) else { return Ok(None) };
        let gone = || Error::new(format!("There is no picture item {number} any more, so nothing was done. Read the screen again."));
        let found = usize::try_from(number - FIRST).ok().and_then(|i| self.scene.things.get(i)).ok_or_else(gone)?;
        same_item(&args(json!({ "ref": number, "name": name })), &found.words)?;
        Ok(Some(found))
    }
}

fn args(value: Value) -> Args {
    if let Value::Object(map) = value { map } else { Args::default() }
}

/// The numbers of things in a picture begin here, far above the numbers of the driver.
const FIRST: u64 = 90001;

/// The number of a picture item, and the name behind it: 90004, "[90004]" or "[90004] green pig".
fn numbered(target: &Value) -> Option<(u64, String)> {
    let (number, name) = match target.as_str() {
        None => (target.as_u64()?, ""),
        Some(text) => {
            let text = text.trim().trim_start_matches('[');
            let end = text.find(|c: char| !c.is_ascii_digit()).unwrap_or(text.len());
            (text[..end].parse().ok()?, text[end..].trim_start_matches([']', ' ']))
        }
    };
    (number >= FIRST).then(|| (number, name.trim().trim_start_matches("picture ").trim_matches('"').to_owned()))
}

fn is_picture(target: &Value) -> bool {
    numbered(target).is_some()
}

struct Plan {
    /// As the model gave them: numbers or descriptions.
    targets: Vec<Value>,
    names: Vec<String>,
    at: Instant,
    place: Value,
    found: Vec<Found>,
    /// What the window shows, for the user and for the risk check.
    shows: String,
}

impl Plan {
    /// `click` is the word for the kind of click.
    fn action(&self, click: &str) -> String {
        let name = |i: usize| {
            let words = &self.found[i].words;
            let known = words.is_empty() || self.names[i].to_lowercase().contains(&words.to_lowercase());
            if known { format!("\"{}\"", self.names[i]) } else { format!("\"{}\", which says \"{}\"", self.names[i], cut(words, 60)) }
        };
        if self.names.len() == 1 { format!("{click} {}", name(0)) } else { format!("drag {} to {}", name(0), name(1)) }
    }

    fn words(&self) -> Vec<&str> {
        self.found.iter().map(|f| f.words.as_str()).collect()
    }
}

/// Do two small pictures differ? A few points can differ by chance.
pub fn differs(before: &[u8], after: &[u8]) -> bool {
    before.len() != after.len() || before.iter().zip(after).filter(|(a, b)| a.abs_diff(**b) > 12).count() >= 4
}

/// Waits until two small copies in a row are the same, and gives the last one. A picture that always moves ends the wait too.
pub async fn settle(mut glance: impl AsyncFnMut() -> Result<Vec<u8>>) -> Result<Vec<u8>> {
    sleep(ms(REACT_MS)).await;
    let mut last = glance().await?;
    let mut waited = REACT_MS;
    while waited < LONGEST_MS {
        sleep(ms(GLANCE_MS)).await;
        waited += GLANCE_MS;
        let now = glance().await?;
        if !differs(&last, &now) {
            return Ok(now);
        }
        last = now;
    }
    Ok(last)
}

/// Dost's own window lets clicks through for a moment, also when a stop drops this work.
pub(crate) struct Through<'a, W: World>(pub &'a W);

impl<W: World> Drop for Through<'_, W> {
    fn drop(&mut self) {
        self.0.let_through(false);
    }
}

/// What tells one window from another, also when it moved.
fn window(place: &Value) -> Value {
    json!([place["app"], place["title"]])
}

impl<W: World> Desktop<W> {
    /// The window in front, when a picture shows what is in it.
    pub(crate) fn window_of_picture(&self) -> Option<Value> {
        self.scene.borrow().as_ref().map(|known| window(&known.place))
    }

    /// The lines that a picture adds to the view of a window: what it shows, and its things with numbers.
    pub(crate) async fn picture_lines(&self, view: &Value) -> String {
        if !self.pictures.get() || !view["picture"].is_object() || self.may_take_picture().await.is_err() {
            self.scene.take();
            return String::new();
        }
        let (area, place) = (view["picture"].clone(), json!({ "app": view["app"], "title": view["title"], "box": view["box"] }));
        let old = self.scene.take().filter(|old| old.area == area && old.place == place);
        let again = self.useless.get() >= USELESS;
        if again {
            self.useless.set(0);
        }
        let known = old.as_ref().filter(|_| !again).map(|old| old.scene.small.clone()).unwrap_or_default();
        let mut note = "";
        let scene = match (self.world.scene(area.clone(), known).await, old) {
            (Ok(Seen::New(scene)), _) => scene,
            (Ok(Seen::Same), Some(old)) => {
                note = "The picture did not change since the last view.\n";
                old.scene
            }
            (Ok(_), _) => return String::new(),
            (Err(error), _) => return format!("\n(A part of this window is a picture, but Dost could not look at it: {error})"),
        };
        let corner = |key: &str| (area[key].as_i64().unwrap_or(0), area[if key == "x" { "width" } else { "height" }].as_i64().unwrap_or(1).max(1));
        let third = |at: i32, key: &str| ((i64::from(at) - corner(key).0) * 3 / corner(key).1).clamp(0, 2) as usize;
        let mut text = format!("\nSeen in a picture of this window: {}\n{note}", scene.shows);
        for (number, thing) in (FIRST..).zip(&scene.things) {
            let (row, column) = (["top", "middle", "bottom"][third(thing.y, "y")], ["left", "center", "right"][third(thing.x, "x")]);
            let _ = writeln!(text, "[{number}] picture \"{}\" ({row} {column})", cut(&thing.words, 80));
        }
        self.scene.replace(Some(Known { scene, at: Instant::now(), area, place }));
        text
    }

    /// An item from the picture, for the risk check. None when the number is not from a picture.
    pub(crate) fn picture_item(&self, number: &Value) -> Option<Result<Item>> {
        is_picture(number).then(|| {
            let known = self.scene.borrow();
            let gone = || Error::new("That picture is gone. Read the screen again.");
            let known = known.as_ref().ok_or_else(gone)?;
            let thing = known.thing(number)?.ok_or_else(gone)?;
            let word = |key: &str| known.place[key].as_str().unwrap_or_default().to_owned();
            Ok(Item {
                role: "picture".into(),
                name: thing.words.clone(),
                app: word("app"),
                title: word("title"),
                around: known.scene.shows.clone(),
                ..Item::default()
            })
        })
    }

    /// The box of a numbered thing in the picture. None when the target is not from a picture.
    pub(crate) fn picture_box(&self, target: &Value) -> Option<Result<Value>> {
        is_picture(target).then(|| {
            let known = self.scene.borrow();
            let thing = known.as_ref().map(|known| known.thing(target)).transpose()?.flatten();
            Ok(thing.ok_or_else(|| Error::new("That picture is gone. Read the screen again."))?.area.clone())
        })
    }

    /// Where the numbered things are now. The picture can be older than the thought of the model, so look again when it changed.
    async fn places(&self, targets: &[Value], place: &Value) -> Result<Option<Vec<Option<Found>>>> {
        if !targets.iter().any(is_picture) {
            return Ok(None);
        }
        let gone = || Error::new("The window or its picture changed, so nothing was done. Read the screen again.");
        let (mut found, area, small, old) = {
            let known = self.scene.borrow();
            let known = known.as_ref().filter(|k| k.place == *place).ok_or_else(gone)?;
            let found: Vec<_> = targets.iter().map(|t| Ok(known.thing(t)?.cloned())).collect::<Result<_>>()?;
            (found, known.area.clone(), known.scene.small.clone(), known.at.elapsed() > OLD)
        };
        if old && differs(&small, &self.world.glance(area.clone()).await?) {
            for thing in found.iter_mut().flatten() {
                let now = self.world.find(area.clone(), vec![thing.words.clone()]).await?.found.pop().flatten().ok_or_else(gone)?;
                *thing = Found { words: std::mem::take(&mut thing.words), ..now };
            }
        }
        Ok(Some(found))
    }

    async fn plan(&self, targets: Vec<Value>) -> Result<Plan> {
        self.may_take_picture().await?;
        let place = self.driver.call("picture_place", json!({})).await?;
        let mut found = self.places(&targets, &place).await?.unwrap_or_else(|| vec![None; targets.len()]);
        let mut names = Vec::new();
        for (target, found) in targets.iter().zip(&mut found) {
            let name = target.as_str().map_or_else(|| target.to_string(), str::to_owned);
            if found.is_none() {
                *found = self.world.find(place["box"].clone(), vec![name.clone()]).await?.found.pop().flatten();
            }
            let Some(found) = found else {
                return Err(Error::new(format!(
                    "\"{name}\" is not in the picture of the window. Nothing was done. Read the screen again and use a number, or describe it by its colour, shape, words and place."
                )));
            };
            names.push(if is_picture(target) { found.words.clone() } else { name });
        }
        let shows = self.scene.borrow().as_ref().filter(|k| k.place == place).map(|k| k.scene.shows.clone()).unwrap_or_default();
        Ok(Plan { targets, names, at: Instant::now(), place, found: found.into_iter().flatten().collect(), shows })
    }

    /// Clicks a numbered thing in the picture.
    pub(crate) async fn click_picture(&self, number: Value, how: Args) -> Result<String> {
        self.do_plan(None, vec![number], &how).await
    }

    async fn do_plan(&self, old: Option<Plan>, targets: Vec<Value>, how: &Args) -> Result<String> {
        let plan = match old.filter(|p| p.targets == targets) {
            Some(plan) if plan.at.elapsed() < FRESH => plan,
            Some(old) => {
                let new = self.plan(targets).await?;
                // The user agreed to what they saw, and to nothing else.
                if new.words() != old.words() || new.place["title"] != old.place["title"] {
                    return Err(Error::new("The window changed before the action, so nothing was done. Read the screen again."));
                }
                new
            }
            None => self.plan(targets).await?,
        };
        let area = plan.place["box"].clone();
        let before = part(PICTURE, self.world.glance(area.clone())).await;
        self.world.let_through(true);
        let through = Through(&self.world);
        let from = &plan.found[0];
        self.world.ring(from.area.clone(), (from.x, from.y)).await;
        // The driver clicks only when the same window is still at the same place.
        match plan.found.get(1) {
            None => {
                let click = json!({ "x": from.x, "y": from.y, "double": yes(how, "double"), "button": how.get("button"), "hold_keys": how.get("hold_keys") });
                part(ACTION, self.driver.call("click_at", click)).await?
            }
            Some(to) => {
                let drag = part(ACTION, self.driver.call("drag", json!({ "x": from.x, "y": from.y, "to_x": to.x, "to_y": to.y })));
                // Dost's own cursor goes along with the thing that it drags.
                tokio::select! {
                    dragged = drag => dragged?,
                    () = self.world.follow() => Value::Null,
                }
            }
        };
        self.world.landed();
        drop(through);
        self.played.replace(window(&plan.place));
        let after = part(STILL, settle(async || self.world.glance(area.clone()).await)).await;
        let news = match (before, after) {
            (Ok(before), Ok(after)) => {
                self.settled.set(true);
                let same = !differs(&before, &after);
                self.useless.set(if same { self.useless.get() + 1 } else { 0 });
                if same { SAME_PICTURE } else { NEW_PICTURE }
            }
            _ => {
                sleep(ms(SETTLE_MS)).await;
                ""
            }
        };
        Ok(format!("Done: {}.{news}", plan.action(&click_word(how))))
    }
}

pub fn picture_tools<W: World + 'static>(desk: &Rc<Desktop<W>>) -> Vec<Tool> {
    // The gate looks first, so that the user hears what is written on the thing. The action then uses the same place.
    let tool = |name, about, parameters: Value, keys: &'static [&'static str]| {
        let plans = Rc::<RefCell<Option<Plan>>>::default();
        let (acting, looking, made) = (desk.clone(), desk.clone(), plans.clone());
        let targets = move |args: &Args| keys.iter().map(|key| args.get(*key).cloned().unwrap_or_default()).collect::<Vec<_>>();
        Tool::new(name, about, parameters, keys, move |args| {
            let (desk, plan) = (acting.clone(), plans.take());
            async move {
                let done = desk.do_plan(plan, targets(&args), &args).await?;
                Ok(Output::view(format!("{done}\n\n{}", desk.view_after().await?)))
            }
        })
        .risky(move |args| {
            let (desk, made) = (looking.clone(), made.clone());
            async move {
                let plan = desk.plan(targets(&args)).await?;
                let word = |key: &str| plan.place[key].as_str().unwrap_or_default().to_owned();
                let around = if plan.shows.is_empty() { String::new() } else { format!(". The window shows: {}", cut(&plan.shows, 200)) };
                let facts = Facts { action: plan.action(&click_word(&args)) + &around, app: word("app"), place: cut(&word("title"), 60) };
                made.replace(Some(plan));
                Ok(Some(facts))
            }
        })
    };
    vec![
        tool(
            "drag",
            "Drag something with the mouse and let it go in another place, for example a piece in a game or a slider in a picture.",
            json!({
                "from": { "type": "string", "description": "The number and the name of the picture item to drag, copied from the last view, for example: [90004] red wheel. When it has no number, describe it in English by its colour, shape, words and place." },
                "to": { "type": "string", "description": "The number and the name of the picture item where to let it go, copied from the last view, or a description of the place." },
            }),
            &["from", "to"],
        ),
        tool(
            "click_picture",
            "Click something that has no number in the view. For everything with a number use click.",
            json!({ "target": { "type": "string", "description": "What to click, in English, by its colour, shape, words and place, for example: the orange PLAY button in the middle." }, "double": { "type": "boolean" }, "button": { "type": "string", "enum": ["left", "right", "middle"] }, "hold_keys": { "type": "string", "description": "Keys to hold during the click." } }),
            &["target"],
        ),
    ]
}
