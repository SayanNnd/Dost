//! Work in what only a picture shows, such as games: look, touch a thing there, and look again. The eyes are those of the desktop app.
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

use base64::{Engine, prelude::BASE64_STANDARD};
use cozy_chess::{Board, Color, GameStatus};
use dost_core::{
    Error, Result,
    agent::{
        computer_tools::{NEW_PICTURE, SAME_PICTURE},
        tool::{Args, Facts, Output, Tool, cut, same_item, text, yes},
    },
    rt::{ms, sleep},
    sarvam::look::look,
    settings::Model,
};
use dost_desktop::{
    eyes::{self, Shot, tiny},
    pictures::{FIRST, Found, Scene, Seen, differs, lines, numbered},
    shots::data_url,
};
use image::{DynamicImage, RgbImage};
use serde_json::{Value, json};
use tokio::{task::spawn_blocking, time::Instant};

use crate::{
    chess::{self, Place},
    tools::Hand,
};

/// After this time a thing in a moving picture may be somewhere else.
const OLD: Duration = Duration::from_secs(8);
/// How long one side of a chess game may think before Dost stops to wait.
const PATIENCE: Duration = Duration::from_secs(150);

struct Known {
    app: String,
    scene: Scene,
    at: Instant,
    area: Value,
}

/// What the model named, where it is, and when Dost looked.
type Planned = (Vec<Value>, Vec<Found>, Instant);

/// A game of chess that Dost follows. A picture shows where pieces stand, and only the game before it says which ones.
#[derive(Clone)]
struct Chess {
    app: String,
    board: Board,
    /// The side at the bottom of the screen: the user.
    bottom: Color,
    /// All positions of the game, with the present one at the end.
    before: Vec<Board>,
}

#[derive(Default)]
pub(crate) struct Game {
    known: RefCell<Option<Known>>,
    /// The app in whose picture Dost works. Each view of it comes with a picture.
    app: RefCell<String>,
    /// What the gate saw, so the action touches the same thing.
    planned: RefCell<Option<Planned>>,
    chess: RefCell<Option<Chess>>,
    /// Touches in a row that changed nothing. Then the list of things can be wrong, and Dost makes a new one.
    useless: Cell<u32>,
}

impl Game {
    /// A new request.
    pub(crate) fn begin(&self) {
        self.app.take();
        self.known.take();
        self.planned.take();
        self.useless.set(0);
    }

    pub(crate) fn is_from_picture(&self, args: &Args) -> bool {
        args.get("ref").is_some_and(|r| numbered(r).is_some())
    }

    /// Adds the picture to the view of an app that gives no text, or in which Dost plays.
    pub(crate) async fn add_to(&self, hand: &Hand, app: &str, view: &mut String) {
        const NO_TEXT: &str = "This app gives no text. Use see.\n";
        let empty = view.ends_with(NO_TEXT);
        // A model that sees gets the screen anyway, and a second description only costs time. It can still ask for one with see.
        if !hand.settings.pictures || !(empty || *self.app.borrow() == app && !hand.settings.sees()) {
            return;
        }
        match hand.picture(app).await {
            Ok(picture) => {
                if empty {
                    view.truncate(view.len() - NO_TEXT.len());
                }
                view.push_str(&picture);
            }
            Err(error) => view.push_str(&format!("\n(Dost could not look at the picture: {error})")),
        }
    }

    fn thing(&self, target: &Value) -> Result<Option<Found>> {
        let Some((number, name)) = numbered(target) else { return Ok(None) };
        let gone = || Error::new(format!("There is no picture item {number} any more, so nothing was done. Use see again."));
        let known = self.known.borrow();
        let known = known.as_ref().ok_or_else(gone)?;
        let found = usize::try_from(number - FIRST).ok().and_then(|i| known.scene.things.get(i)).ok_or_else(gone)?;
        let given = json!({ "ref": number, "name": name });
        same_item(given.as_object().expect("an object"), &found.words)?;
        Ok(Some(found.clone()))
    }
}

/// `only`: this part of the screen.
async fn shot(hand: &Hand, only: Option<Place>) -> Result<Shot> {
    let args = match only {
        None => json!({}),
        Some(p) => json!({ "only": [p.x as i64, p.y as i64, (p.x + p.size).ceil() as i64, (p.y + p.size).ceil() as i64] }),
    };
    let answer = hand.phone.call("shot", args).await?;
    let (left, top) = (answer["left"].as_i64().unwrap_or(0) as i32, answer["top"].as_i64().unwrap_or(0) as i32);
    let bytes = BASE64_STANDARD.decode(answer["image"].as_str().unwrap_or_default()).map_err(|e| Error::new(e.to_string()))?;
    let picture = spawn_blocking(move || image::load_from_memory(&bytes).map(|p| p.to_rgb8())).await;
    let picture = picture.ok().and_then(std::result::Result::ok).ok_or_else(|| Error::new("The phone gave no picture that Dost can read."))?;
    Ok(Shot { picture, left, top })
}

fn area_of(shot: &Shot) -> Value {
    json!({ "x": shot.left, "y": shot.top, "width": shot.picture.width(), "height": shot.picture.height() })
}

/// Work that needs the processor for longer. The microphone and a stop must not wait for it.
async fn think<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Result<T> {
    spawn_blocking(work).await.map_err(|_| Error::new("Dost could not think this through."))
}

fn number(args: &Args, key: &str) -> Option<f64> {
    let value = args.get(key)?;
    value.as_f64().or_else(|| value.as_str()?.trim().trim_end_matches(['%', '°']).parse().ok())
}

impl Hand {
    async fn picture(&self, app: &str) -> Result<String> {
        self.settings.need(Model::Gemma)?;
        let shot = shot(self, None).await?;
        let area = area_of(&shot);
        let game = self.game();
        let again = game.useless.get() >= 2;
        if again {
            game.useless.set(0);
        }
        let old = game.known.take().filter(|k| k.app == app && k.area == area && !again);
        let small = old.as_ref().map(|k| k.scene.small.clone()).unwrap_or_default();
        let (scene, note) = match (eyes::scene(&self.settings, shot, &small).await?, old) {
            (Seen::New(scene), _) => (scene, ""),
            (Seen::Same, Some(old)) => (old.scene, "The picture did not change since the last view.\n"),
            _ => return Ok("\nThe picture has one colour and nothing else. Perhaps the app still starts.\n".into()),
        };
        let text = lines(&scene, &area, note);
        game.known.replace(Some(Known { app: app.to_owned(), scene, at: Instant::now(), area }));
        Ok(text)
    }

    async fn see(&self) -> Result<Output> {
        self.settings.need(Model::Gemma)?;
        let app = self.screen("screen", json!({})).await?.package;
        self.game().app.replace(app);
        Ok(Output::view(self.view().await?))
    }

    /// Where these things are now. The picture can be older than the thought of the model.
    async fn places(&self, targets: &[Value]) -> Result<Vec<Found>> {
        self.settings.need(Model::Gemma)?;
        let mut found = Vec::new();
        for target in targets {
            let known = self.game().thing(target)?;
            let old = self.game().known.borrow().as_ref().filter(|k| k.at.elapsed() > OLD).map(|k| k.scene.small.clone());
            let name = match (&known, old) {
                (Some(thing), None) => {
                    found.push(thing.clone());
                    continue;
                }
                (Some(thing), Some(small)) => {
                    if !differs(&small, &tiny(&shot(self, None).await?.picture)) {
                        found.push(thing.clone());
                        continue;
                    }
                    thing.words.clone()
                }
                (None, _) => target.as_str().map_or_else(|| target.to_string(), str::to_owned),
            };
            let place = eyes::find(&self.settings, shot(self, None).await?, std::slice::from_ref(&name)).await?.found.pop().flatten();
            let place = place.ok_or_else(|| Error::new(format!("\"{name}\" is not in the picture, so nothing was done. Use see again and take a number.")))?;
            // The words of the look are for the user, and the name is what the model meant.
            let words = if place.words.is_empty() || name.contains(&place.words) { name } else { format!("{name}, which says {}", place.words) };
            found.push(Found { words, ..place });
        }
        Ok(found)
    }

    async fn plan(&self, targets: Vec<Value>) -> Result<Vec<Found>> {
        let found = self.places(&targets).await?;
        self.game().planned.replace(Some((targets, found.clone(), Instant::now())));
        Ok(found)
    }

    /// What the gate asked about. When the user thought for long, the thing must still be there with the same words.
    async fn planned(&self, targets: Vec<Value>) -> Result<Vec<Found>> {
        match self.game().planned.take().filter(|(same, ..)| *same == targets) {
            Some((_, found, at)) if at.elapsed() < Duration::from_secs(4) => Ok(found),
            Some((_, old, _)) => {
                let new = self.places(&targets).await?;
                if new.iter().zip(&old).any(|(a, b)| a.words != b.words) {
                    return Err(Error::new("The picture changed before the action, so nothing was done. Use see again."));
                }
                Ok(new)
            }
            None => self.places(&targets).await,
        }
    }

    /// The gate knows "click" and "drag" in a picture, and asks before anything there that can buy something.
    async fn play_facts(&self, action: String) -> Result<Facts> {
        let screen = self.screen("screen", json!({})).await?;
        let shows = self.game().known.borrow().as_ref().map(|k| cut(&k.scene.shows, 200)).filter(|s| !s.is_empty());
        let around = shows.map(|s| format!(". The window shows: {s}")).unwrap_or_default();
        let place = cut(if screen.title.trim().is_empty() { &screen.app } else { &screen.title }, 60);
        Ok(Facts { action: action + &around, app: screen.app, place })
    }

    pub(crate) async fn tap_facts(&self, args: &Args, key: &str) -> Result<Facts> {
        let found = self.plan(vec![target(args, key)]).await?;
        // The number and the name must be the same thing.
        if key == "ref" {
            same_item(args, &found[0].words)?;
        }
        self.play_facts(format!("click \"{}\"", found[0].words)).await
    }

    pub(crate) async fn tap_picture(&self, args: &Args, key: &str) -> Result<Output> {
        let found = self.planned(vec![target(args, key)]).await?.remove(0);
        let held = number(args, "hold_ms").unwrap_or(60.0) as u64;
        let at = (f64::from(found.x), f64::from(found.y));
        let times = if yes(args, "double") { 2 } else { 1 };
        self.touch(at, at, held, times, ms(2500), format!("Tapped \"{}\".", found.words)).await
    }

    async fn drag(&self, args: &Args) -> Result<Output> {
        let found = self.planned(vec![target(args, "from"), target(args, "to")]).await?;
        let at = |i: usize| (f64::from(found[i].x), f64::from(found[i].y));
        self.touch(at(0), at(1), 500, 1, ms(4000), format!("Moved \"{}\" to \"{}\".", found[0].words, found[1].words)).await
    }

    async fn swipe(&self, args: &Args) -> Result<Output> {
        let moves: Vec<_> = args.get("moves").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
        let way = |name: &str| match name {
            "left" => Some((-1.0, 0.0)),
            "right" => Some((1.0, 0.0)),
            "up" => Some((0.0, -1.0)),
            "down" => Some((0.0, 1.0)),
            _ => None,
        };
        let ways: Option<Vec<_>> = moves.iter().map(|m| way(m)).collect();
        let ways = ways.filter(|w| (1..=10).contains(&w.len())).ok_or_else(|| Error::new("Give 1 to 10 moves: left, right, up or down."))?;
        self.settings.need(Model::Gemma)?;
        let app = self.screen("screen", json!({})).await?.package;
        let area = shot(self, None).await?;
        let (width, height) = (f64::from(area.picture.width()), f64::from(area.picture.height()));
        let middle = (f64::from(area.left) + width / 2.0, f64::from(area.top) + height / 2.0);
        let half = width.min(height) * 0.2;
        let (last, first) = ways.split_last().expect("one move or more");
        for (x, y) in first {
            self.phone
                .call(
                    "stroke",
                    json!({ "x": middle.0 - x * half, "y": middle.1 - y * half, "to_x": middle.0 + x * half, "to_y": middle.1 + y * half, "ms": 90 }),
                )
                .await?;
            sleep(ms(350)).await;
            if self.screen("screen", json!({})).await?.package != app {
                return Err(Error::new("Another app came to the front, so Dost stopped."));
            }
        }
        let (x, y) = last;
        let (from, to) = ((middle.0 - x * half, middle.1 - y * half), (middle.0 + x * half, middle.1 + y * half));
        self.touch(from, to, 90, 1, ms(2500), format!("Swiped {}.", moves.join(", "))).await
    }

    async fn sling(&self, args: &Args) -> Result<Output> {
        let found = self.planned(vec![target(args, "from")]).await?.remove(0);
        let (width, height) = {
            let known = self.game().known.borrow();
            let side = |key: &str| known.as_ref().and_then(|k| k.area[key].as_f64()).unwrap_or(1080.0);
            (side("width"), side("height"))
        };
        let angle = number(args, "angle").unwrap_or(30.0).clamp(-180.0, 180.0);
        let power = number(args, "power").unwrap_or(100.0).clamp(5.0, 100.0);
        let from = (f64::from(found.x), f64::from(found.y));
        let to = pull(from, angle, power, (width, height));
        self.touch(from, to, 500, 1, Duration::from_secs(9), format!("Shot \"{}\" at {angle} degrees with {power} power.", found.words)).await
    }

    /// Touches the picture, waits until it is still, and says if it changed.
    async fn touch(&self, from: (f64, f64), to: (f64, f64), long: u64, times: u32, limit: Duration, done: String) -> Result<Output> {
        let app = self.screen("screen", json!({})).await?.package;
        let before = shot(self, None).await?;
        if self.game().known.borrow().as_ref().is_some_and(|k| k.area != area_of(&before)) {
            return Err(Error::new("The phone turned, so the places are wrong and nothing was done. Use see again."));
        }
        let before = tiny(&before.picture);
        for _ in 0..times {
            self.phone.call("stroke", json!({ "x": from.0, "y": from.1, "to_x": to.0, "to_y": to.1, "ms": long })).await?;
        }
        self.game().app.replace(app);
        let start = Instant::now();
        sleep(ms(400)).await;
        let mut last = tiny(&shot(self, None).await?.picture);
        // Android gives three pictures in a second at most. A game that always moves ends this too.
        while start.elapsed() < limit {
            sleep(ms(350)).await;
            let now = tiny(&shot(self, None).await?.picture);
            let calm = !differs(&last, &now) && (differs(&before, &now) || start.elapsed() > ms(1500));
            last = now;
            if calm {
                break;
            }
        }
        let same = !differs(&before, &last);
        self.game().useless.set(if same { self.game().useless.get() + 1 } else { 0 });
        Ok(Output::view(format!("{done}{}\n\n{}", if same { SAME_PICTURE } else { NEW_PICTURE }, self.view().await?)))
    }

    // ------------------------------------------------------------ chess

    /// The board as it is now. Two pictures must show the same, because a piece on its way also stands on squares.
    async fn still_board(&self, place: Place) -> Result<Option<chess::Seen>> {
        let mut last = None;
        for _ in 0..8 {
            let shot = shot(self, Some(place)).await?;
            let inside = Place { x: place.x - f64::from(shot.left), y: place.y - f64::from(shot.top), size: place.size };
            let now = think(move || chess::read(&shot.picture, inside)).await?;
            if now.is_some() && now == last {
                return Ok(now);
            }
            last = now;
            sleep(ms(150)).await;
        }
        Ok(None)
    }

    /// The game in the picture: the one that Dost follows, a new one, or one that the model for pictures reads.
    async fn game_on(&self, app: &str, place: Place, seen: &chess::Seen) -> Result<Chess> {
        let old = self.game().chess.borrow().clone().filter(|game| game.app == app);
        if let Some(mut game) = old
            && let Some(board) = chess::follow(&game.board, seen, game.bottom)
        {
            game.go_on(board);
            return Ok(game);
        }
        for bottom in [Color::White, Color::Black] {
            if let Some(board) = chess::follow(&Board::default(), seen, bottom) {
                return Ok(Chess { app: app.to_owned(), before: vec![board.clone()], board, bottom });
            }
        }
        self.settings.need(Model::Gemma)?;
        let picture: RgbImage = shot(self, Some(place)).await?.picture;
        let image = data_url(&DynamicImage::from(picture))?;
        for _ in 0..2 {
            let words = look(
                &self.settings,
                &image,
                "This is a chess board. Write what stands on it like in a FEN: from the top row of the picture to the bottom row, each row from the left, \
                 rows with / between, digits for empty squares, large letters KQRBNP for white and small letters for black. Write only these eight rows, in one word.",
            )
            .await?;
            for bottom in [Color::White, Color::Black] {
                // Without the start of the game, the side of the user is the one whose king is lower.
                if let Some(board) = chess::from_words(&words, seen, bottom).filter(|b| low_king(b, bottom)) {
                    return Ok(Chess { app: app.to_owned(), before: vec![board.clone()], board, bottom });
                }
            }
        }
        Err(Error::new(
            "Dost sees the board, but it cannot read this position surely, and it does not guess. Stop here: do not move a piece in another way, and do not abort, resign or start a game. Tell the user that Dost can play from the first move of a new game, and ask if they want one.",
        ))
    }

    async fn play_chess(&self, args: Args) -> Result<Output> {
        if text(&args, "opponent") == "stranger" {
            return Err(Error::new(
                "Dost does not play for the user against a person who does not know it. That is cheating, and chess apps close accounts for it. Tell the user this, and offer a game against the computer.",
            ));
        }
        let most = number(&args, "moves").map_or(150, |n| n.clamp(1.0, 150.0) as u32);
        let app = self.screen("screen", json!({})).await?.package;
        let whole = shot(self, None).await?.picture;
        let place = think(move || chess::find(&whole))
            .await?
            .ok_or_else(|| Error::new("There is no chess board in view. Open a game first, and take away what covers it."))?;
        let seen = self.still_board(place).await?.ok_or_else(|| Error::new("The board does not stay still, or something covers it. Look at the screen. If nothing covers it, tell the user that Dost cannot read this board. Do not abort, resign or start a game for it."))?;
        let mut game = self.game_on(&app, place, &seen).await?;
        let (mut played, mut waits) = (Vec::new(), Instant::now());
        let end = loop {
            self.game().chess.replace(Some(game.clone()));
            match game.board.status() {
                GameStatus::Won => {
                    break if game.board.side_to_move() == game.bottom { "Checkmate: the user's side lost." } else { "Checkmate: the user's side won." }
                        .to_owned();
                }
                GameStatus::Drawn => break "The game is a draw.".to_owned(),
                GameStatus::Ongoing => {}
            }
            if self.screen("screen", json!({})).await?.package != app {
                break "Another app came to the front, so Dost stopped.".into();
            }
            if played.len() as u32 >= most {
                break "These were all the moves that the user wanted.".into();
            }
            if game.board.side_to_move() != game.bottom {
                if waits.elapsed() > PATIENCE {
                    break "The other side did not move for a long time.".into();
                }
                sleep(ms(500)).await;
                if let Some(seen) = self.still_board(place).await?
                    && let Some(board) = chess::follow(&game.board, &seen, game.bottom)
                {
                    game.go_on(board);
                } else if waits.elapsed() > Duration::from_secs(20) {
                    break "The board changed in a way that is no move, or something covers it. Look at the screen.".into();
                }
                continue;
            }
            let before = game.before.clone();
            let step = think(move || chess::choose(&before, Duration::from_millis(1200))).await?;
            let step = step.ok_or_else(|| Error::new("There is no move."))?;
            let words = chess::words(&game.board, step);
            let next = self.make_move(&game, place, step).await.map_err(|e| Error::new(format!("{e} The moves so far: {}.", played.join(", "))))?;
            game.go_on(chess::after(&game.board, step));
            game.go_on(next);
            played.push(words);
            waits = Instant::now();
        };
        self.game().chess.replace(Some(game));
        let done = if played.is_empty() {
            "No move was needed".to_owned()
        } else {
            format!("Dost played {} moves, the last ones: {}", played.len(), played[played.len().saturating_sub(4)..].join(", "))
        };
        Ok(Output::view(format!("{end} {done}.\n\n{}", self.view().await?)))
    }

    /// Makes the move with two taps, like a person, and gives the position after it. The other side can have answered already.
    async fn make_move(&self, game: &Chess, place: Place, step: cozy_chess::Move) -> Result<Board> {
        let (from, to) = chess::taps(&game.board, step);
        let (from, to) = (chess::middle(place, from, game.bottom), chess::middle(place, to, game.bottom));
        let wanted = chess::after(&game.board, step);
        let stroke = async |a: (i32, i32), b: (i32, i32)| {
            self.phone.call("stroke", json!({ "x": a.0, "y": a.1, "to_x": b.0, "to_y": b.1, "ms": if a == b { 60 } else { 300 } })).await
        };
        for turn in 0..4 {
            if turn < 3 {
                // The app can have taken only the first tap. A second one there would put the piece down again.
                if turn != 1 {
                    stroke(from, from).await?;
                    sleep(ms(200)).await;
                }
                stroke(to, to).await?;
            } else {
                stroke(from, to).await?; // Some apps want the piece moved.
            }
            if step.promotion.is_some() {
                // The queen is the first of the pieces to choose from, on the same square.
                sleep(ms(600)).await;
                stroke(to, to).await?;
            }
            for _ in 0..4 {
                sleep(ms(250)).await;
                let Some(seen) = self.still_board(place).await? else { continue };
                if let Some(board) = chess::follow(&wanted, &seen, game.bottom) {
                    return Ok(board);
                }
                if chess::looks_like(&game.board, &seen, game.bottom) {
                    break; // Nothing happened, so try again.
                }
            }
        }
        Err(Error::new("The app did not accept the move of Dost, or something covers the board."))
    }
}

impl Chess {
    fn go_on(&mut self, board: Board) {
        if board.hash() != self.board.hash() {
            self.board = board;
            self.before.push(self.board.clone());
        }
    }
}

fn low_king(board: &Board, bottom: Color) -> bool {
    let row = |color| if bottom == Color::White { board.king(color).rank() as i32 } else { 7 - board.king(color).rank() as i32 };
    row(bottom) <= row(!bottom)
}

fn target(args: &Args, key: &str) -> Value {
    args.get(key).cloned().unwrap_or_default()
}

/// Where the finger lets go. A slingshot shoots to the other side of the pull, and the finger must stay on the screen.
fn pull(from: (f64, f64), angle: f64, power: f64, (width, height): (f64, f64)) -> (f64, f64) {
    let (sin, cos) = angle.to_radians().sin_cos();
    let long = power / 100.0 * 0.3 * width.min(height);
    let room = |at: f64, way: f64, size: f64| match way {
        w if w < -0.001 => (at - 12.0) / -w,
        w if w > 0.001 => (size - 12.0 - at) / w,
        _ => f64::INFINITY,
    };
    let long = long.min(room(from.0, -cos, width)).min(room(from.1, sin, height)).max(0.0);
    (from.0 - cos * long, from.1 + sin * long)
}

pub(crate) fn play_tools(hand: &Rc<Hand>) -> Vec<Tool> {
    macro_rules! with {
        (|$hand:ident, $args:pat_param| $body:expr) => {{
            let hand = hand.clone();
            move |$args| {
                let $hand = hand.clone();
                async move { $body }
            }
        }};
    }
    let item = "The number and the name of the thing, copied from the last view, for example: [90004] red bird. When it has no number, describe it in English by its colour, shape, words and place.";
    vec![
        Tool::new(
            "see",
            "Take a picture of the screen and list what is in it, with numbers that you can tap or move. For games, drawings and all that read_screen does not show. After it, each view of this app comes with a new picture.",
            json!({}),
            &[],
            with!(|h, _| h.see().await),
        ),
        Tool::new(
            "tap_picture",
            "Tap something in the picture that has no number. For everything with a number use click.",
            json!({
                "target": { "type": "string", "description": item },
                "double": { "type": "boolean", "description": "Two taps." },
                "hold_ms": { "type": "integer", "description": "To keep the finger there, 600 or more." },
            }),
            &["target"],
            with!(|h, args| h.tap_picture(&args, "target").await),
        )
        .risky(with!(|h, args| h.tap_facts(&args, "target").await.map(Some))),
        Tool::new(
            "drag",
            "Move something in the picture with the finger and let it go in another place, for example a piece in a game.",
            json!({ "from": { "type": "string", "description": item }, "to": { "type": "string", "description": item } }),
            &["from", "to"],
            with!(|h, args| h.drag(&args).await),
        )
        .risky(with!(|h, args| {
            let found = h.plan(vec![target(&args, "from"), target(&args, "to")]).await?;
            h.play_facts(format!("drag \"{}\" to \"{}\"", found[0].words, found[1].words)).await.map(Some)
        })),
        Tool::new(
            "swipe",
            "Swipe over the picture of a game, one time or several times in a row: 2048, snakes, runners, or turning a page. Give more than one only when the next moves do not depend on what comes.",
            json!({ "moves": { "type": "array", "items": { "type": "string", "enum": ["left", "right", "up", "down"] }, "description": "1 to 10 swipes, in order." } }),
            &["moves"],
            with!(|h, args| h.swipe(&args).await),
        ),
        Tool::new(
            "sling",
            "Shoot with a slingshot, as in Angry Birds: it pulls the bird back and lets it go. Too short: more power, or an angle nearer to 45. Too far: less power. Look at the view after it, and change one thing at a time.",
            json!({
                "from": { "type": "string", "description": item },
                "angle": { "type": "number", "description": "Where the shot goes: 0 is right, 45 is right and up, 90 is up, 180 is left. Begin with 25." },
                "power": { "type": "number", "description": "5 to 100. Begin with 100." },
            }),
            &["from", "angle", "power"],
            with!(|h, args| h.sling(&args).await),
        )
        .risky(with!(|h, args| {
            let found = h.plan(vec![target(&args, "from")]).await?;
            h.play_facts(format!("shoot \"{}\" in the game", found[0].words)).await.map(Some)
        })),
        Tool::new(
            "play_chess",
            "Play chess on the board in view, for the side at the bottom. It sees the board, thinks, moves, waits for the other side and goes on by itself until the game ends or the user says stop. Never move chess pieces in another way.",
            json!({
                "opponent": { "type": "string", "enum": ["computer", "friend", "stranger"], "description": "Who plays the other side: the computer or a bot, a friend who knows that Dost plays, or a person on the internet. When the screen does not say it, ask the user." },
                "moves": { "type": "integer", "description": "How many moves of the user's side. Leave it out to play until the end. 1 for only the next move." },
            }),
            &["opponent"],
            with!(|h, args| h.play_chess(args).await),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slingshot_shoots_away_from_the_pull_and_the_finger_stays_on_the_screen() {
        let near = |(x, y): (f64, f64), to: (f64, f64)| assert!((x - to.0).abs() < 1.0 && (y - to.1).abs() < 1.0, "{x} {y}");
        near(pull((500.0, 700.0), 0.0, 100.0, (2400.0, 1000.0)), (200.0, 700.0));
        near(pull((500.0, 700.0), 90.0, 50.0, (2400.0, 1000.0)), (500.0, 850.0));
        near(pull((500.0, 700.0), 180.0, 100.0, (2400.0, 1000.0)), (800.0, 700.0));
        near(pull((112.0, 700.0), 0.0, 100.0, (2400.0, 1000.0)), (12.0, 700.0));
    }
}
