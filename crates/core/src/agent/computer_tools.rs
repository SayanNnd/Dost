//! Tools for a computer.
use std::{cell::RefCell, rc::Rc, sync::LazyLock};

use regex_lite::Regex;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{
    links::link_acts,
    safety::item,
    tool::{Args, Facts, Output, Tool, cut, same_item, text, yes},
};
use crate::{LocalBoxFuture, Result};

/// An item on the screen, as it is now.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Item {
    pub role: String,
    pub name: String,
    pub url: String,
    pub app: String,
    pub title: String,
    /// What the picture around it shows, for an item from a picture. A button that says only "80" can buy something.
    pub around: String,
    /// For a window: what has the keyboard there, such as `button "Send"`. Empty when the view does not tell it. See `focus_of`.
    pub focus: String,
}

/// The item that has the keyboard, from the text of a view, and never what is written in it.
pub fn focus_of(view: &str) -> String {
    let item = view.lines().find_map(|line| {
        let words = item(line)?;
        // The mark stands after the name and the value. In a quote it is only a word of the page.
        let (_, marks) = words.rsplit_once('"')?;
        let (end, _) = words.match_indices('"').nth(1).filter(|_| marks.contains(" (cursor is here)"))?;
        Some(&words[..=end])
    });
    item.unwrap_or_default().to_owned()
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Window {
    pub window: String,
    pub title: String,
    pub app: String,
    /// The number of the display that shows it, from 1.
    #[serde(default)]
    pub display: usize,
}

/// What does the work.
pub trait Computer {
    /// The arguments of a click as the model meant them, when it wrote a number in a short form.
    fn meant(&self, args: Args) -> Args {
        args
    }
    fn view(&self) -> LocalBoxFuture<'_, Result<String>>;
    /// The view after an action.
    fn view_after(&self) -> LocalBoxFuture<'_, Result<String>>;
    fn describe(&self, item: Value) -> LocalBoxFuture<'_, Result<Item>>;
    /// The window in front. Only `app` and `title` count.
    fn front(&self) -> LocalBoxFuture<'_, Result<Item>>;
    /// The item under the mouse.
    fn under(&self) -> LocalBoxFuture<'_, Result<Item>> {
        self.front()
    }
    fn windows(&self) -> LocalBoxFuture<'_, Result<Vec<Window>>>;
    /// Dost works in a picture in front now, such as a game.
    fn playing(&self) -> bool {
        false
    }
    fn act(&self, name: &'static str, args: Args) -> LocalBoxFuture<'_, Result<String>>;
    fn website(&self, address: String) -> LocalBoxFuture<'_, Result<String>>;
    fn folder(&self, name: String) -> LocalBoxFuture<'_, Result<String>>;
    fn look(&self, question: String) -> LocalBoxFuture<'_, Result<String>>;
}

/// The end of an action that can close a game while Dost plays it. The gate always asks then.
pub const LEAVES: &str = ", which can close the game";
/// The end of an action in a picture that changed something there. It can still be the wrong change.
pub const NEW_PICTURE: &str = " The picture changed, so it did something. Look at the view below to see what.";
/// The end of an action in a picture that changed nothing there.
pub const SAME_PICTURE: &str = " The picture looks the same after this, so it probably did nothing.";

/// Only a page has a reload and a way back. In a game with a window of its own, Escape is a normal key.
fn is_browser(app: &str) -> bool {
    let app = app.to_lowercase();
    ["chrome", "edge", "firefox", "brave", "opera", "vivaldi", "browser"].iter().any(|name| app.contains(name))
}

fn leaves_page(keys: &str) -> bool {
    let keys: String = keys.to_lowercase().chars().filter(|c| !c.is_whitespace() && *c != '_').collect();
    let all = [
        "escape",
        "esc",
        "f5",
        "f11",
        "ctrl+f5",
        "ctrl+r",
        "ctrl+shift+r",
        "ctrl+w",
        "ctrl+f4",
        "ctrl+l",
        "ctrl+t",
        "ctrl+n",
        "ctrl+tab",
        "alt+left",
        "alt+right",
        "alt+home",
        "browserback",
    ];
    all.contains(&keys.as_str())
}

/// The controls of the page around a game, not the ones in the picture of the game.
fn leaves_by_name(item: &Item) -> bool {
    static NAME: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)^(reload|refresh|(exit |leave )?full ?screen|home|back|forward|close|exit|quit|more games)\b").unwrap());
    item.role != "picture" && NAME.is_match(item.name.trim())
}

/// The facts for an action that leaves the page of the game that Dost plays now.
async fn leaving(computer: &dyn Computer, action: &str) -> Result<Option<Facts>> {
    if !computer.playing() {
        return Ok(None);
    }
    let front = computer.front().await?;
    Ok(if is_browser(&front.app) { facts(front, format!("{action}{LEAVES}")) } else { None })
}

fn facts(item: Item, action: String) -> Option<Facts> {
    Some(Facts { action, app: item.app, place: cut(&item.title, 60) })
}

/// Keys that only move around or can be undone. Every other key goes to the gate.
fn is_safe_key(keys: &str) -> bool {
    let keys: String = keys.to_lowercase().chars().filter(|c| !c.is_whitespace() && *c != '_').collect();
    matches!(
        keys.as_str(),
        "escape"
            | "esc"
            | "tab"
            | "shift+tab"
            | "up"
            | "down"
            | "left"
            | "right"
            | "home"
            | "end"
            | "pageup"
            | "pagedown"
            | "f5"
            | "ctrl+shift+t"
            | "capslock"
            | "caps"
            | "numlock"
            | "scrolllock"
            | "insert"
            | "printscreen"
            | "shift"
            | "ctrl"
            | "alt"
            | "win"
            | "win+d"
            | "win+e"
            | "win+tab"
            | "alt+tab"
            | "menu"
            | "apps"
            | "shift+f10"
            | "shift+up"
            | "shift+down"
            | "shift+left"
            | "shift+right"
            | "volumeup"
            | "volumedown"
            | "mute"
    ) || matches!(
        keys.strip_prefix("ctrl+").map(str::as_bytes),
        Some([b'a' | b'c' | b'f' | b'l' | b't' | b'n' | b's' | b'v' | b'x' | b'y' | b'z' | b'0'..=b'9'])
    )
}

/// "click", "right-click", or "hold ctrl and click": what a click is, for the user and for the risk check.
pub fn click_word(args: &Args) -> String {
    let word = match text(args, "button").as_str() {
        "" | "left" => "click".to_owned(),
        button => format!("{button}-click"),
    };
    let keys = text(args, "hold_keys");
    if keys.is_empty() { word } else { format!("hold {keys} and {word}") }
}

/// " 5 times" and " for 2000 ms", when the call asks for it.
fn how_long(args: &Args) -> String {
    let number = |key: &str| args.get(key).and_then(Value::as_u64).filter(|n| *n > 1);
    let times = number("times").map(|n| format!(" {n} times"));
    let hold = number("hold_ms").map(|n| format!(" for {n} ms"));
    times.unwrap_or_default() + &hold.unwrap_or_default()
}

async fn with_view(computer: &dyn Computer, text: String) -> Result<Output> {
    Ok(Output::view(format!("{text}\n\n{}", computer.view_after().await?)))
}

pub fn computer_tools(computer: Rc<dyn Computer>) -> Vec<Tool> {
    let item_number = json!({ "type": "integer", "description": "The number in [brackets] from the view." });
    // The words that wait in a field. An Enter after them can send them, and the gate must know that.
    let (typed, clicked, pressed) = {
        let typed = Rc::new(RefCell::new(String::new()));
        (typed.clone(), typed.clone(), typed)
    };
    // Every tool keeps its own handle on the computer.
    macro_rules! with {
        (|$computer:ident, $args:pat_param| $body:expr) => {{
            let computer = computer.clone();
            move |$args| {
                let $computer = computer.clone();
                async move { $body }
            }
        }};
    }
    macro_rules! act {
        ($name:literal) => {
            with!(|c, args| {
                let done = c.act($name, args).await?;
                with_view(&*c, done).await
            })
        };
    }
    vec![
        Tool::new(
            "read_screen",
            "Read the window in front. Use this first when the request is about what is on the screen.",
            json!({}),
            &[],
            with!(|c, _| Ok(Output::view(c.view().await?))),
        ),
        Tool::new(
            "open_app",
            "Open an installed program by its name, for example Notepad, Spotify, WhatsApp, Word or Settings.",
            json!({ "name": { "type": "string", "description": "The name in the Start menu, in English." } }),
            &["name"],
            act!("open"),
        ),
        Tool::new(
            "open_website",
            "Open an address in the browser of the user. To show a web search, open https://www.google.com/search?gl=in&q=your+words. To search inside a known site, open its search address directly when you know it.",
            json!({ "url": { "type": "string" } }),
            &["url"],
            with!(|c, args| {
                let done = c.website(text(&args, "url")).await?;
                with_view(&*c, done).await
            }),
        )
        .risky({
            let computer = computer.clone();
            move |args| {
                let computer = computer.clone();
                async move { leaving(&*computer, &format!("open {}", cut(&text(&args, "url"), 80))).await }
            }
        }),
        Tool::new(
            "open_folder",
            "Open one of the user folders in the file manager.",
            json!({ "name": { "type": "string", "enum": ["home", "desktop", "documents", "downloads", "pictures", "music", "videos"] } }),
            &["name"],
            with!(|c, args| {
                let done = c.folder(text(&args, "name")).await?;
                with_view(&*c, done).await
            }),
        ),
        Tool::new(
            "click",
            "Click an item. Set double to true to open a file or folder in a list. The right button opens the menu of the item, and the next view shows it.",
            json!({
                "ref": item_number,
                "name": { "type": "string", "description": "The name of that item, copied from the view." },
                "double": { "type": "boolean" },
                "button": { "type": "string", "enum": ["left", "right", "middle"] },
                "hold_keys": { "type": "string", "description": "Keys to hold during the click, for example ctrl to choose several items, or shift." },
            }),
            &["ref"],
            act!("click"),
        )
        .wants("name")
        .risky({
            let computer = computer.clone();
            move |args| {
                clicked.take();
                let computer = computer.clone();
                async move {
                    let args = computer.meant(args);
                    let item = computer.describe(args["ref"].clone()).await?;
                    same_item(&args, &item.name)?;
                    if leaves_by_name(&item)
                        && let Some(facts) = leaving(&*computer, &format!("{} the {} \"{}\"", click_word(&args), item.role, item.name)).await?
                    {
                        return Ok(Some(facts));
                    }
                    // An ordinary link only opens a page. A link such as "Delete" or "Log out" goes to the gate.
                    let acts = if item.role == "link" { link_acts(&item.name, &item.url) } else { Some(String::new()) };
                    // The right button only opens a menu, and what the user chooses there goes to the gate. In a picture, such as a
                    // game, it can act at once.
                    let menu = text(&args, "button") == "right" && item.role != "picture";
                    if menu || matches!(item.role.as_str(), "textbox" | "dropdown") || item.role == "tab" && text(&args, "button") != "middle" {
                        return Ok(None);
                    }
                    let Some(goes) = acts else { return Ok(None) };
                    let around = if item.around.is_empty() { String::new() } else { format!(". The window shows: {}", cut(&item.around, 200)) };
                    let action = format!("{} the {} \"{}\"{goes}{around}", click_word(&args), item.role, item.name);
                    Ok(facts(item, action))
                }
            }
        }),
        Tool::new(
            "type",
            "Type text in a field, only when the user wants text there. Never type your own answer to the user. Set replace to true to remove the old text first. Set submit to true to press Enter after it, for example in a search box. In a chat this sends the text, so do it only when the user asked to send.",
            json!({ "ref": item_number, "text": { "type": "string" }, "replace": { "type": "boolean" }, "submit": { "type": "boolean" } }),
            &["ref", "text"],
            act!("type"),
        )
        .risky({
            let computer = computer.clone();
            move |args| {
                let (computer, typed) = (computer.clone(), typed.clone());
                async move {
                    let item = computer.describe(args["ref"].clone()).await;
                    let words = |item: &Item| format!("\"{}\" in the {} \"{}\"", text(&args, "text"), item.role, item.name);
                    if yes(&args, "submit") {
                        let item = item?;
                        let action = format!("type {} and press Enter", words(&item));
                        return Ok(facts(item, action));
                    }
                    typed.replace(item.as_ref().map(words).unwrap_or_default());
                    Ok(None)
                }
            }
        }),
        Tool::new(
            "press_key",
            "Press any key or shortcut, for example escape, enter, capslock, win, f11, ctrl+s or w+space. Set hold_ms to keep it down, for example to walk in a game. When keys do nothing in a game, click in the game first, because the keys go to the window with the cursor.",
            json!({
                "keys": { "type": "string" },
                "hold_ms": { "type": "integer", "description": "How long to keep the keys down, at most 10000." },
                "times": { "type": "integer", "description": "How often to press them." },
            }),
            &["keys"],
            act!("press"),
        )
        .risky({
            let computer = computer.clone();
            move |args| {
                let (computer, typed) = (computer.clone(), pressed.borrow().clone());
                async move {
                    let keys = text(&args, "keys");
                    if leaves_page(&keys)
                        && let Some(facts) = leaving(&*computer, &format!("press {keys}")).await?
                    {
                        return Ok(Some(facts));
                    }
                    if is_safe_key(&keys) {
                        return Ok(None);
                    }
                    let front = computer.front().await?;
                    // Space and Enter press the button that has the keyboard, so the question names it.
                    let at = match front.focus.as_str() {
                        "" => String::new(),
                        focus if typed.ends_with(focus) => String::new(), // `after` says it.
                        focus if focus.starts_with("textbox") => format!(" in the {focus}"),
                        focus => format!(" on the {focus}"),
                    };
                    let after = if typed.is_empty() { String::new() } else { format!(", after typing {typed}") };
                    Ok(facts(front, format!("press {keys}{}{at}{after}", how_long(&args))))
                }
            }
        }),
        Tool::new(
            "scroll",
            "Scroll the window in front to see more of it.",
            json!({
                "direction": { "type": "string", "enum": ["down", "up", "left", "right"] },
                "amount": { "type": "integer", "description": "Steps of the mouse wheel, 5 when you leave it out." },
            }),
            &["direction"],
            act!("scroll"),
        ),
        Tool::new(
            "mouse",
            "Use the mouse where it is now, without an item: press a side button (back, forward), keep a button down, or move the mouse, for example to look around in a game. To click an item, use click.",
            json!({
                "button": { "type": "string", "enum": ["left", "right", "middle", "back", "forward"] },
                "hold_ms": { "type": "integer", "description": "How long to keep the button down, at most 10000." },
                "times": { "type": "integer", "description": "How often to press it." },
                "hold_keys": { "type": "string", "description": "Keys to hold during it, for example shift." },
                "move_x": { "type": "integer", "description": "Pixels to the right, or to the left when it is below zero. Without a button." },
                "move_y": { "type": "integer", "description": "Pixels down, or up when it is below zero. Without a button." },
            }),
            &[],
            act!("mouse"),
        )
        .risky({
            let computer = computer.clone();
            move |args| {
                let computer = computer.clone();
                async move {
                    if matches!(text(&args, "button").as_str(), "" | "right") {
                        return Ok(None);
                    }
                    let item = computer.under().await?;
                    let action = format!("{} the {} \"{}\" under the mouse{}", click_word(&args), item.role, item.name, how_long(&args));
                    if matches!(text(&args, "button").as_str(), "back" | "forward")
                        && let Some(facts) = leaving(&*computer, &action).await?
                    {
                        return Ok(Some(facts));
                    }
                    Ok(facts(item, action))
                }
            }
        }),
        Tool::new(
            "list_windows",
            "List the open windows with their numbers.",
            json!({}),
            &[],
            with!(|c, _| {
                let all: Vec<_> = c.windows().await?.iter().map(|w| format!("{}: {} ({})", w.window, w.title, w.app)).collect();
                Ok(Output::text(if all.is_empty() { "No window is open.".into() } else { all.join("\n") }))
            }),
        ),
        Tool::new(
            "switch_window",
            "Bring an open window to the front.",
            json!({ "window": { "type": "string", "description": "The number from list_windows." } }),
            &["window"],
            act!("focus"),
        ),
        Tool::new(
            "look_at_screen",
            "Answer a question about what the screen looks like, for example about a photo, a chart or the state of a game.",
            json!({ "question": { "type": "string" } }),
            &["question"],
            with!(|c, args| Ok(Output::text(c.look(text(&args, "question")).await?))),
        ),
        Tool::new(
            "media",
            "Control sound and music on the computer.",
            json!({ "action": { "type": "string", "enum": ["play_pause", "next", "previous", "volume_up", "volume_down", "mute"] } }),
            &["action"],
            with!(|c, args| Ok(Output::text(c.act("media", args).await?))),
        ),
    ]
}
