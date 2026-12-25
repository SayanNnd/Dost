//! What the agent may do with the phone.
use std::{cell::RefCell, rc::Rc};

use dost_core::{
    Error, LocalBoxFuture, Result,
    agent::{
        prompt::PHONE,
        tool::{Args, Facts, Output, Tool, cut, same_item, text, web_address, yes},
    },
    engine::Hands,
    rt::{ms, sleep},
    sarvam::look::look,
    settings::Settings,
};
use dost_driver::rules::{PRIVATE, score};
use serde_json::{Value, json};

use crate::screen::Screen;

/// The commands of the Kotlin side: screen, node, click, type, enter, key, scroll, apps, launch, url, media, picture.
pub trait Phone {
    fn call(&self, name: &'static str, args: Value) -> LocalBoxFuture<'_, Result<Value>>;
}

struct Hand {
    phone: Rc<dyn Phone>,
    settings: Settings,
    last: RefCell<String>,
}

const TERMINAL: &str = "This is a terminal. Dost never types there, because a text can be a command.";

/// The phone answers most commands with one sentence.
fn sentence(value: Value) -> String {
    if let Value::String(text) = value { text } else { value.to_string() }
}

impl Hand {
    async fn screen(&self, name: &'static str, args: Value) -> Result<Screen> {
        Ok(serde_json::from_value(self.phone.call(name, args).await?)?)
    }

    async fn view(&self) -> Result<String> {
        let text = self.screen("screen", json!({})).await?.to_text();
        self.last.replace(text.clone());
        Ok(text)
    }

    /// If nothing changed yet, the app may be slow, so look one more time.
    async fn with_view(&self, done: String) -> Result<Output> {
        let before = self.last.borrow().clone();
        sleep(ms(500)).await;
        let mut after = self.view().await?;
        if after == before {
            sleep(ms(900)).await;
            after = self.view().await?;
        }
        Ok(Output::view(format!("{done}\n\n{after}")))
    }

    /// The item as it is now, first in the list, with everything inside it.
    async fn node(&self, args: &Args) -> Result<Screen> {
        let node = self.screen("node", json!({ "ref": args.get("ref") })).await?;
        if node.items.is_empty() { Err(Error::new("This item is gone. Read the screen again.")) } else { Ok(node) }
    }

    async fn click(&self, args: Args) -> Result<Output> {
        let name = self.node(&args).await?.name(0);
        self.phone.call("click", json!({ "ref": args.get("ref") })).await?;
        self.with_view(format!("Clicked \"{name}\".")).await
    }

    async fn type_text(&self, args: Args) -> Result<Output> {
        let screen = self.node(&args).await?;
        if screen.is_terminal() {
            return Err(Error::new(TERMINAL));
        }
        if screen.items[0].is_private() {
            return Err(Error::new(PRIVATE));
        }
        if !screen.items[0].editable {
            return Err(Error::new("This is not a text field."));
        }
        self.phone.call("type", json!({ "ref": args.get("ref"), "text": text(&args, "text"), "replace": yes(&args, "replace") })).await?;
        if yes(&args, "submit") {
            self.phone.call("enter", json!({ "ref": args.get("ref") })).await?;
        }
        self.with_view("Typed the text.".into()).await
    }

    /// Waits until another app is in front, but not for ever. A slow phone needs seconds to open one.
    async fn arrive(&self, is_there: impl Fn(&str) -> bool) {
        for _ in 0..25 {
            sleep(ms(300)).await;
            if self.screen("screen", json!({})).await.is_ok_and(|s| is_there(&s.package) && !s.items.is_empty()) {
                return;
            }
        }
    }

    async fn open_app(&self, wanted: String) -> Result<Output> {
        let apps = self.phone.call("apps", json!({})).await?;
        let apps = apps.as_array().map(Vec::as_slice).unwrap_or_default();
        let fit = |app: &Value| score(app["name"].as_str().unwrap_or_default(), &wanted);
        let best = apps.iter().max_by_key(|app| fit(app)).filter(|app| fit(app) > 0);
        let best = best.ok_or_else(|| Error::new(format!("There is no app named {wanted} on this phone.")))?;
        self.phone.call("launch", json!({ "package": best["package"] })).await?;
        self.arrive(|package| best["package"] == package).await;
        self.with_view(format!("Opened {}.", best["name"].as_str().unwrap_or_default())).await
    }

    async fn open_website(&self, address: String) -> Result<Output> {
        let url = web_address(&address)?;
        let before = self.screen("screen", json!({})).await.map(|s| s.package).unwrap_or_default();
        self.phone.call("url", json!({ "url": url.as_str() })).await?;
        // In a browser that is already open, only the page changes.
        if ["chrome", "browser", "firefox", "brave", "opera", "edge", "emmx"].iter().any(|b| before.contains(b)) {
            sleep(ms(1200)).await;
        } else {
            self.arrive(|package| package != before).await;
        }
        self.with_view(format!("Opened {}.", url.host_str().unwrap_or_default())).await
    }

    async fn press(&self, key: String) -> Result<Output> {
        if key == "enter" && self.screen("screen", json!({})).await?.is_terminal() {
            return Err(Error::new(TERMINAL));
        }
        let done = sentence(self.phone.call("key", json!({ "key": key })).await?);
        self.with_view(done).await
    }

    async fn look(&self, question: String) -> Result<Output> {
        let picture = sentence(self.phone.call("picture", json!({})).await?);
        Ok(Output::text(look(&self.settings, &picture, &question).await?))
    }
}

fn facts(screen: &Screen, action: String) -> Option<Facts> {
    Some(Facts { action, app: screen.app.clone(), place: cut(&screen.title, 60) })
}

/// What the engine needs to work with this phone.
pub fn hands(phone: Rc<dyn Phone>, settings: Settings) -> Hands {
    let hand = Rc::new(Hand { phone, settings, last: RefCell::default() });
    let tools = tools(&hand);
    Hands {
        system: PHONE,
        tools,
        place: Box::new(move || {
            let hand = hand.clone();
            Box::pin(async move { Ok(hand.screen("screen", json!({})).await?.app) })
        }),
    }
}

fn tools(hand: &Rc<Hand>) -> Vec<Tool> {
    let item_number = json!({ "type": "integer", "description": "The number in [brackets] from the view." });
    // Every tool keeps its own handle on the phone.
    macro_rules! with {
        (|$hand:ident, $args:pat_param| $body:expr) => {{
            let hand = hand.clone();
            move |$args| {
                let $hand = hand.clone();
                async move { $body }
            }
        }};
    }
    vec![
        Tool::new(
            "read_screen",
            "Read the app in front. Use this first when the request is about what is on the screen.",
            json!({}),
            &[],
            with!(|h, _| Ok(Output::view(h.view().await?))),
        ),
        Tool::new(
            "open_app",
            "Open an installed app by its name, for example WhatsApp, YouTube, Messages or Settings.",
            json!({ "name": { "type": "string", "description": "The name under the icon, in English." } }),
            &["name"],
            with!(|h, args| h.open_app(text(&args, "name")).await),
        ),
        Tool::new(
            "open_website",
            "Open an address in the browser. To search the web, open https://www.google.com/search?q=your+words.",
            json!({ "url": { "type": "string" } }),
            &["url"],
            with!(|h, args| h.open_website(text(&args, "url")).await),
        ),
        Tool::new(
            "click",
            "Tap an item.",
            json!({ "ref": item_number, "name": { "type": "string", "description": "The name of that item, copied from the view." } }),
            &["ref"],
            with!(|h, args| h.click(args).await),
        )
        .wants("name")
        .risky(with!(|h, args| {
            let screen = h.node(&args).await?;
            let name = screen.name(0);
            same_item(&args, &name)?;
            let node = &screen.items[0];
            let web = node.role() == "link" && (node.url.starts_with("http:") || node.url.starts_with("https:")) && !node.url.ends_with('#');
            if web || matches!(node.role(), "textbox" | "dropdown" | "tab") {
                return Ok(None);
            }
            Ok(facts(&screen, format!("tap the {} \"{name}\"", node.role())))
        })),
        Tool::new(
            "type",
            "Type text in a field. Set replace to true to remove the old text first. Set submit to true to press Enter after it, for example in a search box.",
            json!({ "ref": item_number, "text": { "type": "string" }, "replace": { "type": "boolean" }, "submit": { "type": "boolean" } }),
            &["ref", "text"],
            with!(|h, args| h.type_text(args).await),
        )
        .risky(with!(|h, args| {
            if !yes(&args, "submit") {
                return Ok(None);
            }
            Ok(facts(&h.node(&args).await?, format!("type \"{}\" and press Enter", text(&args, "text"))))
        })),
        Tool::new(
            "press_key",
            "Press a button of the phone. Enter presses Enter in the field that has the cursor.",
            json!({ "key": { "type": "string", "enum": ["back", "home", "recent_apps", "notifications", "enter"] } }),
            &["key"],
            with!(|h, args| h.press(text(&args, "key")).await),
        )
        .risky(with!(|h, args| match text(&args, "key").as_str() {
            "enter" => Ok(facts(&h.screen("screen", json!({})).await?, "press Enter".into())),
            _ => Ok(None),
        })),
        Tool::new(
            "scroll",
            "Scroll the app in front to see more of it.",
            json!({ "direction": { "type": "string", "enum": ["down", "up"] } }),
            &["direction"],
            with!(|h, args| {
                let done = sentence(h.phone.call("scroll", json!({ "direction": args["direction"] })).await?);
                h.with_view(done).await
            }),
        ),
        Tool::new(
            "look_at_screen",
            "Look at a picture of the screen and answer a question about it. Slower than read_screen. Use it for photos, charts and apps that give no text.",
            json!({ "question": { "type": "string" } }),
            &["question"],
            with!(|h, args| h.look(text(&args, "question")).await),
        ),
        Tool::new(
            "media",
            "Control sound and music on the phone.",
            json!({ "action": { "type": "string", "enum": ["play_pause", "next", "previous", "volume_up", "volume_down", "mute"] } }),
            &["action"],
            with!(|h, args| Ok(Output::text(sentence(h.phone.call("media", json!({ "action": args["action"] })).await?)))),
        ),
    ]
}
