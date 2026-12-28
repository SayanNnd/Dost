//! What the agent may do with the phone.
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

use dost_core::{
    Error, LocalBoxFuture, Result,
    agent::{
        elder::CALL_FAMILY,
        fraud::{self, CHECK_FRAUD},
        guide::{self, guide_tool},
        links::link_acts,
        prompt::PHONE,
        safety::Decide,
        tool::{Args, Facts, Output, Tool, cut, same_item, text, web_address, yes},
        web::{Url, Web, web_tools},
    },
    engine::Hands,
    rt::{ms, sleep},
    sarvam::{decide::decide, look::look},
    settings::{Model, Settings},
};
use dost_desktop::{computer::still, web::LOOK};
use dost_driver::rules::{PRIVATE, score};
use serde_json::{Value, json};

use crate::screen::Screen;

/// The commands of the Kotlin side: screen, node, click, type, enter, key, scroll, apps, launch, url, media, picture, circle, wipe, web, dial.
pub trait Phone {
    fn call(&self, name: &'static str, args: Value) -> LocalBoxFuture<'_, Result<Value>>;
    /// For a command without an answer.
    fn tell(&self, name: &'static str, args: Value);
}

/// How long a circle stays: normally, and for a step of a lesson.
const CIRCLE: Duration = Duration::from_secs(20);
const LESSON: Duration = Duration::from_secs(600);

struct Hand {
    phone: Rc<dyn Phone>,
    settings: Settings,
    /// The app, the title and the text of the last view.
    last: RefCell<Value>,
    /// The words that wait in a field. An Enter after them can send them, and the gate must know that.
    typed: RefCell<String>,
    /// The pages that the present request read in the background.
    pages: Cell<u32>,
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

    async fn scene(&self) -> Result<Value> {
        let screen = self.screen("screen", json!({})).await?;
        Ok(json!({ "app": screen.package, "title": screen.title, "text": screen.to_text() }))
    }

    async fn view(&self) -> Result<String> {
        let scene = self.scene().await?;
        let text = scene["text"].as_str().unwrap_or_default().to_owned();
        self.last.replace(scene);
        Ok(text)
    }

    /// With Freefall: waits only until the screen is new and still, and never longer than without it.
    async fn still(&self) {
        let before = self.last.borrow().clone();
        let tries = Cell::new(0);
        // Between two apps there is no screen for a moment. That is not a still one, so each of these counts as different.
        let look = async || {
            tries.set(tries.get() + 1);
            Ok(self.scene().await.unwrap_or_else(|_| json!({ "app": "", "title": "", "text": tries.get() })))
        };
        let _ = still(&before, look).await;
    }

    /// If nothing changed yet, the app may be slow, so look one more time.
    async fn with_view(&self, done: String) -> Result<Output> {
        if self.settings.freefall {
            self.still().await;
            return Ok(Output::view(format!("{done}\n\n{}", self.view().await?)));
        }
        let before = self.last.borrow()["text"].clone();
        sleep(ms(500)).await;
        let mut after = self.view().await?;
        if before == after.as_str() {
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
        let every = if self.settings.freefall { 100 } else { 300 };
        for _ in 0..7500 / every {
            sleep(ms(every)).await;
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
        self.settings.need(Model::Gemma)?;
        let picture = sentence(self.phone.call("picture", json!({})).await?);
        Ok(Output::text(look(&self.settings, &picture, &question).await?))
    }

    /// "Is this a fraud?" It only looks, at the screen or at what the user `told` about a call.
    async fn check_fraud(&self, told: String) -> Result<Output> {
        let texts = if told.trim().is_empty() { self.screen("screen", json!({})).await?.texts() } else { vec![told] };
        let prism = Prism(&self.settings);
        let decide = self.settings.allows(Model::Prism).then_some(&prism as &dyn Decide);
        Ok(Output::text(fraud::check(decide, &texts).await.to_text()))
    }
}

struct Prism<'a>(&'a Settings);

impl Decide for Prism<'_> {
    fn decide(&self, state: Value, questions: Value) -> LocalBoxFuture<'_, Result<Value>> {
        Box::pin(decide(self.0, state, questions))
    }
}

impl Web for Hand {
    fn read_web(&self, url: Url) -> LocalBoxFuture<'_, Result<Value>> {
        self.phone.call("web", json!({ "url": url.as_str(), "script": LOOK }))
    }

    fn pages(&self) -> &Cell<u32> {
        &self.pages
    }
}

/// What a lesson needs: the text of the app in front, and a circle around an item. Nothing here can tap or type.
impl guide::Screen for Hand {
    fn read_now(&self) -> LocalBoxFuture<'_, Result<String>> {
        Box::pin(async { Ok(self.screen("screen", json!({})).await?.to_text()) })
    }

    fn circle(&self, item: Option<u64>) -> LocalBoxFuture<'_, Result<()>> {
        Box::pin(async move {
            if let Some(item) = item {
                self.phone.call("circle", json!({ "ref": item, "seconds": LESSON.as_secs() })).await?;
            }
            Ok(())
        })
    }

    fn wipe(&self) {
        self.phone.tell("wipe", json!({}));
    }
}

fn facts(screen: &Screen, action: String) -> Option<Facts> {
    Some(Facts { action, app: screen.app.clone(), place: cut(&screen.title, 60) })
}

/// What the engine needs to work with this phone.
pub fn hands(phone: Rc<dyn Phone>, settings: Settings) -> Hands {
    let (lookup, elder) = (settings.background_lookup, settings.elder);
    let hand = Rc::new(Hand { phone, settings, last: RefCell::default(), typed: RefCell::default(), pages: Cell::default() });
    let mut tools = tools(&hand);
    tools.push(guide_tool(hand.clone()));
    if lookup {
        tools.extend(web_tools(&hand));
    }
    if elder {
        tools.push(fraud_tool(hand.clone()));
        if !hand.settings.trusted.number.is_empty() {
            tools.push(family_tool(hand.clone()));
        }
    }
    Hands {
        system: PHONE,
        tools,
        // The engine asks for this once, at the start of a request.
        place: Box::new(move || {
            hand.pages.set(0);
            let hand = hand.clone();
            Box::pin(async move { Ok(hand.screen("screen", json!({})).await?.app) })
        }),
    }
}

/// `session` runs it itself after "Is this a fraud?". The model calls it when the user asks the same in other words.
fn fraud_tool(hand: Rc<Hand>) -> Tool {
    Tool::new(
        CHECK_FRAUD,
        "Find out if a message, a page or a call wants to cheat the user. Call it only when the user asks if something is real, true, safe or a fraud, and with that message on the screen. Never judge that yourself, and never say that something is safe.",
        json!({ "told": { "type": "string", "description": "Only for something that is not on the screen, such as a call: what the user says about it, in their words." } }),
        &[],
        move |args| {
            let hand = hand.clone();
            async move { hand.check_fraud(text(&args, "told")).await }
        },
    )
}

/// The number goes from the settings to the dialler of the same phone. The model never learns it, and not the name either.
fn family_tool(hand: Rc<Hand>) -> Tool {
    Tool::new(
        CALL_FAMILY,
        "Open the dialler with the number of the one person whom the user trusts, chosen in the settings. Use it only when the user wants to call or ask \"my family\", \"ghar walon ko\" or \"someone I trust\", and names nobody else. The user presses the green button. It sends nothing to this person.",
        json!({}),
        &[],
        move |_| {
            let hand = hand.clone();
            async move {
                hand.phone.call("dial", json!({ "number": hand.settings.trusted.number })).await?;
                Ok(Output::text("The dialler is open with the number. No call began: tell the user to press the green button. Do nothing else there."))
            }
        },
    )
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
            "Open an address in the browser. To show a web search, open https://www.google.com/search?gl=in&q=your+words.",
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
            h.typed.take();
            let screen = h.node(&args).await?;
            let name = screen.name(0);
            same_item(&args, &name)?;
            let node = &screen.items[0];
            if matches!(node.role(), "textbox" | "dropdown" | "tab") {
                return Ok(None);
            }
            // An ordinary link only opens a page. A link such as "Delete" or "Log out" goes to the gate.
            let acts = if node.role() == "link" { link_acts(&screen.name(0), &node.url) } else { Some(String::new()) };
            let Some(goes) = acts else { return Ok(None) };
            Ok(facts(&screen, format!("tap the {} \"{}\"{goes}", node.role(), screen.name(0))))
        })),
        Tool::new(
            "type",
            "Type text in a field, only when the user wants text there. Never type your own answer to the user. Set replace to true to remove the old text first. Set submit to true to press Enter after it, for example in a search box. In a chat this sends the text, so do it only when the user asked to send.",
            json!({ "ref": item_number, "text": { "type": "string" }, "replace": { "type": "boolean" }, "submit": { "type": "boolean" } }),
            &["ref", "text"],
            with!(|h, args| h.type_text(args).await),
        )
        .risky(with!(|h, args| {
            let screen = h.node(&args).await?;
            let words = format!("\"{}\" in the {} \"{}\"", text(&args, "text"), screen.items[0].role(), screen.name(0));
            if !yes(&args, "submit") {
                h.typed.replace(words);
                return Ok(None);
            }
            Ok(facts(&screen, format!("type {words} and press Enter")))
        })),
        Tool::new(
            "press_key",
            "Press a button of the phone. Enter presses Enter in the field that has the cursor.",
            json!({ "key": { "type": "string", "enum": ["back", "home", "recent_apps", "notifications", "enter"] } }),
            &["key"],
            with!(|h, args| h.press(text(&args, "key")).await),
        )
        .risky(with!(|h, args| match text(&args, "key").as_str() {
            "enter" => {
                let typed = h.typed.borrow().clone();
                let after = if typed.is_empty() { String::new() } else { format!(", after typing {typed}") };
                Ok(facts(&h.screen("screen", json!({})).await?, format!("press Enter{after}")))
            }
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
            "draw",
            "Draw a circle around an item on the user's screen for some seconds. Use it when the user asks where something is, or asks you to show or mark it. It only shows: to tap or to do a task, use the other tools. Read the screen first.",
            json!({
                "on": { "type": "integer", "description": "The number of the item from the last view." },
                "clear": { "type": "boolean", "description": "true removes the circle." },
            }),
            &[],
            with!(|h, args| {
                if yes(&args, "clear") {
                    h.phone.call("wipe", json!({})).await?;
                    return Ok(Output::text("The circle is gone."));
                }
                h.phone.call("circle", json!({ "ref": args.get("on"), "seconds": CIRCLE.as_secs() })).await?;
                Ok(Output::text(format!("The circle is around the item for {} seconds. The view does not show it.", CIRCLE.as_secs())))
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
