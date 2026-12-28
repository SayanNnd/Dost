//! Work in windows that only a picture shows, such as games: find a thing in the picture, click or drag there, and look again.
use std::{cell::RefCell, fmt::Write, rc::Rc, sync::LazyLock, time::Duration};

use dost_core::{
    Error, Result,
    agent::{
        computer_tools::{Computer, Item, NEW_PICTURE, SAME_PICTURE, click_word},
        safety::NEXT_MOVE,
        tool::{Args, Facts, Output, Tool, cut, same_item, text, yes},
    },
    rt::{ms, sleep},
    timing::{ACTION, PICTURE, STILL, part},
};
use regex_lite::Regex;
use serde_json::{Value, json};
use tokio::time::Instant;

use crate::{Desktop, World};

/// A picture is old after this time, for example when the user thought about a question. Then Dost looks again.
const FRESH: Duration = Duration::from_secs(4);
/// The world in a game needs a moment to react. This is for a computer that gives no small copies of the picture.
const SETTLE_MS: u64 = 600;
/// Before the first small copy after an action.
const REACT_MS: u64 = 150;
/// Between two small copies. To make one takes time too.
const GLANCE_MS: u64 = 30;
/// A game reacts within this time. Before it, a picture that did not change yet says nothing.
const SLOWEST_MS: u64 = 550;
/// A game that always moves gets no more time than this.
const LONGEST_MS: u64 = 1000;
/// After this time a numbered thing in a moving picture may be somewhere else.
const OLD: Duration = Duration::from_secs(8);

/// The most moves in one call of `moves`.
const MOVES: usize = 4;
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
    /// The places that were empty at some time. What stands there later is in that place.
    squares: Vec<Found>,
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
pub const FIRST: u64 = 90001;

/// The number of a picture item, and the name behind it: 90004, "[90004]" or "[90004] green pig".
pub fn numbered(target: &Value) -> Option<(u64, String)> {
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

    /// What the risk check gets.
    fn facts(&self, action: String) -> Facts {
        let word = |key: &str| self.place[key].as_str().unwrap_or_default().to_owned();
        let around = if self.shows.is_empty() { String::new() } else { format!(". The window shows: {}", cut(&self.shows, 200)) };
        Facts { action: action + &around, app: word("app"), place: cut(&word("title"), 60) }
    }
}

/// Do two small pictures differ? A few points can differ by chance.
pub fn differs(before: &[u8], after: &[u8]) -> bool {
    before.len() != after.len() || before.iter().zip(after).filter(|(a, b)| a.abs_diff(**b) > 12).count() >= 4
}

/// So many points changed that this is another screen, such as a shop or the next level.
pub fn is_another(before: &[u8], after: &[u8]) -> bool {
    before.len() != after.len() || before.iter().zip(after).filter(|(a, b)| a.abs_diff(**b) > 12).count() * 4 > before.len()
}

/// Waits until two small copies in a row are the same, and gives the last one. While nothing changed since `before`, the game can still
/// react, so this waits longer. A picture that always moves ends the wait too.
pub async fn settle(before: &[u8], mut glance: impl AsyncFnMut() -> Result<Vec<u8>>) -> Result<Vec<u8>> {
    let start = Instant::now();
    sleep(ms(REACT_MS)).await;
    let mut last = glance().await?;
    loop {
        sleep(ms(GLANCE_MS)).await;
        let now = glance().await?;
        let waited = start.elapsed();
        let still = !differs(&last, &now) && (differs(before, &now) || waited >= ms(SLOWEST_MS));
        if still || waited >= ms(LONGEST_MS) {
            return Ok(now);
        }
        last = now;
    }
}

fn is_empty_place(name: &str) -> bool {
    name.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|word| word == "empty") && !name.contains(IN_PLACE)
}

/// The look model writes this behind the name of a piece in a square, but not always. So Dost adds it when the piece stands where an empty
/// square was. Without it the model moves pieces that are right already.
const IN_PLACE: &str = "already in";

fn number(thing: &Found, key: &str) -> i64 {
    thing.area[key].as_i64().unwrap_or(0)
}

/// Remembers the empty places, and says for each other thing in which of them it stands.
pub fn put_in_places(things: &mut [Found], squares: &mut Vec<Found>) {
    for thing in things.iter().filter(|thing| is_empty_place(&thing.words)) {
        let same = |known: &Found| {
            i64::from((known.x - thing.x).abs()) * 3 < number(known, "width") && i64::from((known.y - thing.y).abs()) * 3 < number(known, "height")
        };
        if !squares.iter().any(same) {
            squares.push(thing.clone());
        }
    }
    for thing in things.iter_mut().filter(|thing| !is_empty_place(&thing.words) && !thing.words.contains(IN_PLACE)) {
        let inside = |at: i32, start: i64, size: i64| (start..start + size).contains(&i64::from(at));
        let square = squares.iter().find(|square| {
            inside(thing.x, number(square, "x"), number(square, "width"))
                && inside(thing.y, number(square, "y"), number(square, "height"))
                // A board or a window around the squares is not a piece.
                && number(thing, "width") * 10 <= number(square, "width") * 13
                && number(thing, "height") * 10 <= number(square, "height") * 13
        });
        if let Some(square) = square {
            let name = square.words.to_lowercase().replacen("empty ", "", 1);
            thing.words = format!("{}, {IN_PLACE} {}", thing.words, name.strip_prefix("square, ").unwrap_or(&name));
        }
    }
}

/// Does the picture say that a level or a game ended?
pub fn is_over(shows: &str) -> bool {
    static OVER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)\b(level|game|stage|round|puzzle|mission)( \d+)?\W+(is\W+)?(done|completed?|cleared|won|finished)\b|\bgame over\b|\byou (win|won|lose|lost)\b|\bvictory\b",
        )
        .unwrap()
    });
    OVER.is_match(shows)
}

/// What the list of things means, in one line. The model reads it more surely than the list.
fn hint(scene: &Scene) -> &'static str {
    if is_over(&scene.shows) {
        return "The game says that it ended, so its pieces need no more moves. When that is what the user wanted, use no more tools and tell them.\n";
    }
    let (mut placed, mut empty) = (false, false);
    for thing in &scene.things {
        if thing.words.contains(IN_PLACE) {
            placed = true;
        } else if is_empty_place(&thing.words) {
            empty = true;
        } else if !thing.words.to_lowercase().contains("button") {
            return ""; // This can be a piece that still waits.
        }
    }
    if placed && empty { "No piece waits outside the squares any more.\n" } else { "" }
}

/// A picture for the model: what it shows, and its things with numbers.
pub fn lines(scene: &Scene, area: &Value, note: &str) -> String {
    let corner = |key: &str| (area[key].as_i64().unwrap_or(0), area[if key == "x" { "width" } else { "height" }].as_i64().unwrap_or(1).max(1));
    let third = |at: i32, key: &str| ((i64::from(at) - corner(key).0) * 3 / corner(key).1).clamp(0, 2) as usize;
    let mut text = format!("\nSeen in a picture of this window: {}\n{note}{}", scene.shows, hint(scene));
    let over = is_over(&scene.shows);
    for (number, thing) in (FIRST..).zip(&scene.things) {
        // After the end, an empty square only invites the model to fill it.
        if over && (is_empty_place(&thing.words) || thing.words.contains(IN_PLACE)) {
            continue;
        }
        let (row, column) = (["top", "middle", "bottom"][third(thing.y, "y")], ["left", "center", "right"][third(thing.x, "x")]);
        let _ = writeln!(text, "[{number}] picture \"{}\" ({row} {column})", cut(&thing.words, 80));
    }
    text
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
        let (before, mut squares) = old.as_ref().map(|old| (old.scene.small.clone(), old.squares.clone())).unwrap_or_default();
        let mut note = "";
        let scene = match (self.world.scene(area.clone(), known).await, old) {
            (Ok(Seen::New(mut scene)), _) => {
                if is_another(&before, &scene.small) {
                    squares.clear();
                }
                put_in_places(&mut scene.things, &mut squares);
                scene
            }
            (Ok(Seen::Same), Some(old)) => {
                note = "The picture did not change since the last view.\n";
                old.scene
            }
            (Ok(_), _) => return String::new(),
            (Err(error), _) => return format!("\n(A part of this window is a picture, but Dost could not look at it: {error})"),
        };
        let text = lines(&scene, &area, note);
        self.scene.replace(Some(Known { scene, at: Instant::now(), area, place, squares }));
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

    /// The model sometimes writes 8 for the picture item 90008. The name must be the name of that item, and not of the window's item 8.
    pub(crate) fn full_number(&self, mut args: Args) -> Args {
        let name = text(&args, "name").trim().trim_start_matches("picture ").trim_matches('"').to_lowercase();
        let short = args.get("ref").and_then(Value::as_u64).filter(|n| (1..FIRST).contains(n) && !name.is_empty());
        let Some(short) = short else { return args };
        let window = self.raw.borrow()["text"]
            .as_str()
            .unwrap_or_default()
            .lines()
            .any(|line| line.trim_start().strip_prefix(&format!("[{short}]")).is_some_and(|item| item.to_lowercase().contains(&name)));
        let known = self.scene.borrow();
        let thing = known.as_ref().and_then(|known| known.scene.things.get(short as usize - 1));
        if !window && thing.is_some_and(|thing| thing.words.to_lowercase() == name) {
            args.insert("ref".into(), (FIRST + short - 1).into());
        }
        args
    }

    /// Clicks a numbered thing in the picture.
    pub(crate) async fn click_picture(&self, number: Value, how: Args) -> Result<String> {
        Ok(self.do_plan(None, vec![number], &how).await?.text)
    }

    /// Several moves from one view. It stops when a move does nothing, when another screen comes, or when a move does not work.
    async fn do_moves(&self, moves: Vec<Vec<Value>>, plans: Vec<Plan>) -> Result<String> {
        let all = moves.len();
        let mut plans = plans.into_iter();
        let mut done = Vec::new();
        let mut end = "";
        for targets in moves.into_iter().take(MOVES) {
            match self.do_plan(plans.next(), targets, &Args::default()).await {
                Ok(did) => {
                    done.push(did.text);
                    end = match (did.same, did.another) {
                        (true, _) => "this one did nothing",
                        (_, true) => "the screen changed much",
                        _ => "",
                    };
                }
                Err(error) if done.is_empty() => return Err(error),
                Err(error) => return Ok(format!("{}\n{} moves were not done: {error}", done.join(" "), all - done.len())),
            }
            if !end.is_empty() {
                break;
            }
        }
        let left = all - done.len();
        let mut text = done.join(" ");
        if left > 0 {
            let why = if end.is_empty() { "one call does four moves at most" } else { end };
            let _ = write!(text, "\n{left} more were not done, because {why}.");
        }
        Ok(text)
    }

    async fn do_plan(&self, old: Option<Plan>, targets: Vec<Value>, how: &Args) -> Result<Did> {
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
        self.world.let_through(true);
        let through = Through(&self.world);
        let from = &plan.found[0];
        // Before Dost's own cursor shows, so that it cannot be in this picture.
        let before = part(PICTURE, self.world.glance(area.clone())).await;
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
        let after = match &before {
            Ok(before) => part(STILL, settle(before, async || self.world.glance(area.clone()).await)).await,
            Err(error) => Err(error.clone()),
        };
        let (mut same, mut another) = (false, false);
        let news = match (before, after) {
            (Ok(before), Ok(after)) => {
                self.settled.set(true);
                (same, another) = (!differs(&before, &after), is_another(&before, &after));
                self.useless.set(if same { self.useless.get() + 1 } else { 0 });
                if same { SAME_PICTURE } else { NEW_PICTURE }
            }
            _ => {
                sleep(ms(SETTLE_MS)).await;
                ""
            }
        };
        Ok(Did { text: format!("Done: {}.{news}", plan.action(&click_word(how))), same, another })
    }
}

/// What one move did.
struct Did {
    text: String,
    same: bool,
    another: bool,
}

/// The targets of each move: one for a click, two for a drag. The model sometimes sends the list as a text.
pub fn each_move(args: &Args) -> Result<Vec<Vec<Value>>> {
    let list = match args.get("moves") {
        Some(Value::String(text)) => serde_json::from_str(text).unwrap_or_default(),
        Some(list) => list.clone(),
        None => Value::Null,
    };
    let there = |value: &Value| !(value.is_null() || value.as_str().is_some_and(|text| text.trim().is_empty()));
    let moves: Vec<Vec<Value>> =
        list.as_array().into_iter().flatten().map(|one| ["from", "to"].map(|key| one[key].clone()).into_iter().filter(there).collect()).collect();
    let right = |(targets, one): (&Vec<Value>, &Value)| there(&one["from"]) && !targets.is_empty();
    if moves.is_empty() || !moves.iter().zip(list.as_array().into_iter().flatten()).all(right) {
        return Err(Error::new("Each move needs \"from\", and a drag also needs \"to\". Nothing was done."));
    }
    Ok(moves)
}

fn moves_tool<W: World + 'static>(desk: &Rc<Desktop<W>>) -> Tool {
    let plans = Rc::<RefCell<Vec<Plan>>>::default();
    let (acting, looking, made) = (desk.clone(), desk.clone(), plans.clone());
    Tool::new(
        "moves",
        "Do two to four moves in a picture, such as a game, one after the other and without a new look between them. Use it when you already know all of them from this view. It stops by itself when a move does nothing or when the screen changes much.",
        json!({ "moves": {
            "type": "array",
            "description": "In their order.",
            "items": { "type": "object", "required": ["from"], "properties": {
                "from": { "type": "string", "description": "The number and the name of the picture item to drag or to click, copied from the last view, for example: [90004] red wheel." },
                "to": { "type": "string", "description": "Where to let it go: the number and the name of a picture item. Leave it out for a click." },
            } },
        } }),
        &["moves"],
        move |args| {
            let (desk, plans) = (acting.clone(), plans.take());
            async move {
                let done = desk.do_moves(each_move(&args)?, plans).await?;
                Ok(Output::view(format!("{done}\n\n{}", desk.view_after().await?)))
            }
        },
    )
    // One check for all of them. The gate sees each move with its names, and one risky move makes all of them wait for a yes.
    .risky(move |args| {
        let (desk, made) = (looking.clone(), made.clone());
        async move {
            made.take();
            let mut plans = Vec::new();
            for targets in each_move(&args)?.into_iter().take(MOVES) {
                plans.push(desk.plan(targets).await?);
            }
            let action = plans.iter().map(|plan| plan.action("click")).collect::<Vec<_>>().join(NEXT_MOVE);
            let facts = plans.first().map(|plan| plan.facts(action));
            made.replace(plans);
            Ok(facts)
        }
    })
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
                let done = desk.do_plan(plan, targets(&args), &args).await?.text;
                Ok(Output::view(format!("{done}\n\n{}", desk.view_after().await?)))
            }
        })
        .risky(move |args| {
            let (desk, made) = (looking.clone(), made.clone());
            async move {
                let plan = desk.plan(targets(&args)).await?;
                let facts = plan.facts(plan.action(&click_word(&args)));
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
        moves_tool(desk),
    ]
}
