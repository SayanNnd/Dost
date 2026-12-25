//! Tools for a computer.
use std::{cell::RefCell, rc::Rc};

use serde::Deserialize;
use serde_json::{Value, json};

use super::tool::{Args, Facts, Output, Tool, cut, same_item, text, yes};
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
    fn view(&self) -> LocalBoxFuture<'_, Result<String>>;
    /// The view after an action.
    fn view_after(&self) -> LocalBoxFuture<'_, Result<String>>;
    fn describe(&self, item: Value) -> LocalBoxFuture<'_, Result<Item>>;
    /// The window in front. Only `app` and `title` count.
    fn front(&self) -> LocalBoxFuture<'_, Result<Item>>;
    fn windows(&self) -> LocalBoxFuture<'_, Result<Vec<Window>>>;
    fn act(&self, name: &'static str, args: Args) -> LocalBoxFuture<'_, Result<String>>;
    fn website(&self, address: String) -> LocalBoxFuture<'_, Result<String>>;
    fn folder(&self, name: String) -> LocalBoxFuture<'_, Result<String>>;
    fn look(&self, question: String) -> LocalBoxFuture<'_, Result<String>>;
    /// Shows the user an item with a frame and a label, without a click.
    fn point(&self, _item: Value, _label: String) -> LocalBoxFuture<'_, Result<String>> {
        Box::pin(async { Err(crate::Error::new("Dost cannot point at things here.")) })
    }
}

fn facts(item: Item, action: String) -> Option<Facts> {
    Some(Facts { action, app: item.app, place: cut(&item.title, 60) })
}

/// Keys that only move around or can be undone. Every other key goes to the gate.
fn is_safe_key(keys: &str) -> bool {
    let keys: String = keys.to_lowercase().split_whitespace().collect();
    matches!(
        keys.as_str(),
        "escape" | "esc" | "tab" | "shift+tab" | "up" | "down" | "left" | "right" | "home" | "end" | "pageup" | "pagedown" | "space" | "f5" | "ctrl+shift+t"
    ) || matches!(
        keys.strip_prefix("ctrl+").map(str::as_bytes),
        Some([b'a' | b'c' | b'f' | b'l' | b't' | b'n' | b's' | b'v' | b'x' | b'y' | b'z' | b'0'..=b'9'])
    )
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
        ),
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
            "Click an item. Set double to true to open a file or folder in a list.",
            json!({ "ref": item_number, "name": { "type": "string", "description": "The name of that item, copied from the view." }, "double": { "type": "boolean" } }),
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
                    let item = computer.describe(args["ref"].clone()).await?;
                    same_item(&args, &item.name)?;
                    let web = item.role == "link" && (item.url.starts_with("http:") || item.url.starts_with("https:"));
                    if web || matches!(item.role.as_str(), "textbox" | "dropdown" | "tab") {
                        return Ok(None);
                    }
                    let around = if item.around.is_empty() { String::new() } else { format!(". The window shows: {}", cut(&item.around, 200)) };
                    let action = format!("click the {} \"{}\"{around}", item.role, item.name);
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
            "Press a key or a shortcut, for example escape, enter, down, ctrl+s or ctrl+t.",
            json!({ "keys": { "type": "string" } }),
            &["keys"],
            act!("press"),
        )
        .risky({
            let computer = computer.clone();
            move |args| {
                let (computer, typed) = (computer.clone(), pressed.borrow().clone());
                async move {
                    let keys = text(&args, "keys");
                    if is_safe_key(&keys) {
                        return Ok(None);
                    }
                    let after = if typed.is_empty() { String::new() } else { format!(", after typing {typed}") };
                    Ok(facts(computer.front().await?, format!("press {keys}{after}")))
                }
            }
        }),
        Tool::new(
            "scroll",
            "Scroll the window in front to see more of it.",
            json!({ "direction": { "type": "string", "enum": ["down", "up"] } }),
            &["direction"],
            act!("scroll"),
        ),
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
            "show_where",
            "Show the user where an item is, with a frame and a short label, without a click. Use it only when the user asks where something is or says that they want to do the step themselves. When they ask you to do something, do it with click and type, and never give them positions or coordinates to click.",
            json!({ "ref": item_number, "label": { "type": "string", "description": "A few words in the language of the user." } }),
            &["ref", "label"],
            with!(|c, args| {
                let item = args.get("ref").cloned().unwrap_or_default();
                Ok(Output::text(c.point(item, cut(&text(&args, "label"), 40)).await?))
            }),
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
