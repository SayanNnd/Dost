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
    engine::{self, Hands},
    rt::{ms, sleep},
    sarvam::{decide::decide, look::look},
    settings::{Model, Settings},
};
use dost_desktop::{computer::still, web::LOOK};
use dost_driver::rules::{PRIVATE, score};
use serde_json::{Value, json};

use crate::{
    daily::daily_tools,
    play::{Game, play_tools},
    screen::Screen,
};

/// The commands of the Kotlin side: screen, node, click, type, enter, key, scroll, apps, launch, url, media, picture, shot, stroke, circle, wipe, web, contacts, dial, dialler,
/// sms, alarm, event, setting. "dial" calls, and "dialler" only shows the number.
pub trait Phone {
    fn call(&self, name: &'static str, args: Value) -> LocalBoxFuture<'_, Result<Value>>;
    /// For a command without an answer.
    fn tell(&self, name: &'static str, args: Value);
}

/// How long a circle stays: normally, and for a step of a lesson.
const CIRCLE: Duration = Duration::from_secs(20);
const LESSON: Duration = Duration::from_secs(600);

pub(crate) struct Hand {
    pub(crate) phone: Rc<dyn Phone>,
    pub(crate) settings: Settings,
    /// The app, the title and the text of the last view.
    last: RefCell<Value>,
    /// The words that wait in a field. An Enter after them can send them, and the gate must know that.
    typed: RefCell<String>,
    /// These words were in view already. When the model looks for them again, it wants a real search.
    seen: RefCell<String>,
    /// The pages that the present request read in the background.
    pages: Cell<u32>,
    /// What a picture shows, for games and all that has no text.
    game: Game,
}

const TERMINAL: &str = "This is a terminal. Dost never types there, because a text can be a command.";

/// The phone answers most commands with one sentence.
pub(crate) fn sentence(value: Value) -> String {
    if let Value::String(text) = value { text } else { value.to_string() }
}

impl Hand {
    pub(crate) fn game(&self) -> &Game {
        &self.game
    }

    pub(crate) async fn screen(&self, name: &'static str, args: Value) -> Result<Screen> {
        Ok(serde_json::from_value(self.phone.call(name, args).await?)?)
    }

    async fn scene(&self) -> Result<Value> {
        let screen = self.screen("screen", json!({})).await?;
        Ok(
            json!({ "app": screen.package, "title": screen.title, "text": screen.to_text(), "search": screen.search_field().is_some() || screen.search_button(&[]).is_some() }),
        )
    }

    pub(crate) async fn view(&self) -> Result<String> {
        let scene = self.scene().await?;
        let mut text = scene["text"].as_str().unwrap_or_default().to_owned();
        let app = scene["app"].as_str().unwrap_or_default().to_owned();
        self.last.replace(scene);
        self.game.add_to(self, &app, &mut text).await;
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
    pub(crate) async fn with_view(&self, done: String) -> Result<Output> {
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

    /// The item that the model means. Pages change while it thinks: then the item with the same name counts, when there is only one.
    async fn aim(&self, args: &Args) -> Result<Screen> {
        let found = self.node(args).await;
        let problem = match found {
            Ok(screen) => match same_item(args, &screen.name(0)) {
                Ok(()) => return Ok(screen),
                // The words in a search bar change by themselves.
                Err(_) if screen.items[0].looks_like_search(screen.width, screen.height) => return Ok(screen),
                Err(problem) => problem,
            },
            Err(problem) => problem,
        };
        let number = self.screen("screen", json!({})).await?.only_named(&text(args, "name")).ok_or(problem)?;
        self.screen("node", json!({ "ref": number })).await
    }

    async fn click(&self, args: Args) -> Result<Output> {
        if self.game.is_from_picture(&args) {
            return self.tap_picture(&args, "ref").await;
        }
        let node = self.aim(&args).await?;
        let name = node.name(0);
        self.phone.call("click", json!({ "ref": node.items[0].number })).await?;
        self.with_view(format!("Clicked \"{name}\".")).await
    }

    /// The text field that is meant.
    async fn field(&self, args: &Args) -> Result<Screen> {
        let screen = self.node(args).await?;
        if screen.items[0].editable {
            return Ok(screen);
        }
        match self.screen("screen", json!({})).await?.field_inside(screen.items[0].number) {
            Some(number) => self.screen("node", json!({ "ref": number })).await,
            None => Ok(screen),
        }
    }

    async fn type_text(&self, args: Args) -> Result<Output> {
        let screen = self.field(&args).await?;
        if screen.is_terminal() {
            return Err(Error::new(TERMINAL));
        }
        if screen.items[0].is_private() {
            return Err(Error::new(PRIVATE));
        }
        if !screen.items[0].editable {
            return Err(Error::new("This is not a text field."));
        }
        let field = screen.items[0].number;
        self.phone.call("type", json!({ "ref": field, "text": text(&args, "text"), "replace": yes(&args, "replace") })).await?;
        if yes(&args, "submit") {
            self.phone.call("enter", json!({ "ref": field })).await?;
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

    /// Uses the search of the app in front, in one step. The model needs three or more for it, and often only scrolls.
    /// `home`: from another page of the app, go back until there is a search.
    async fn find(&self, wanted: String, home: bool) -> Result<Output> {
        let wanted = wanted.trim();
        if wanted.is_empty() {
            return Err(Error::new("Say what to find."));
        }
        let look = || self.screen("screen", json!({}));
        let mut screen = look().await?;
        let mut app = screen.package.clone();
        // An app that just opened has nothing to see for a moment.
        for turn in 0..8 {
            if screen.is_terminal() {
                return Err(Error::new(TERMINAL));
            }
            if let Some(says) = screen.brings_nothing() {
                return Err(Error::new(format!(
                    "There is nothing to find here: the app says \"{}\". Tell the user this with the name of the app and the address that it shows, and do not change the address.",
                    cut(&says, 160)
                )));
            }
            let (lines, begin) = screen.named(wanted);
            if begin > 0 && self.seen.replace(wanted.to_owned()) != wanted {
                return Ok(Output::view(format!(
                    "Already in view: {}. Use find again only when this is not what the user means.\n\n{}",
                    list(&lines),
                    self.view().await?
                )));
            }
            if begin > 0 || screen.search_field().is_some() || screen.search_button(&[]).is_some() || turn > 3 && screen.search_bar(&[]).is_some() {
                break;
            }
            sleep(ms(250)).await;
            screen = look().await?;
        }

        let place = screen.asks_for_a_place();
        let (mut tried, mut backs) = (Vec::new(), 0);
        let field = loop {
            if screen.package != app {
                return Err(Error::new("Another app came to the front. Read the screen."));
            }
            let only = if tried.is_empty() { None } else { screen.only_field() };
            if let Some(field) = screen.search_field().or(only) {
                break field.clone();
            }
            let by_name = screen.search_button(&tried);
            let bar = by_name.is_none();
            if let Some(button) = by_name.or_else(|| screen.search_bar(&tried)).filter(|_| tried.len() < 3) {
                tried.push(button.number);
                self.phone.call("click", json!({ "ref": button.number })).await?;
                for _ in 0..8 {
                    sleep(ms(250)).await;
                    screen = look().await?;
                    if screen.search_field().or(screen.only_field()).is_some() {
                        app.clone_from(&screen.package); // The search of the settings is an app of its own.
                        break;
                    }
                }
                if bar && screen.search_field().or(screen.only_field()).is_none() {
                    // It was something else, such as the address.
                    self.phone.call("key", json!({ "key": "back" })).await?;
                    sleep(ms(500)).await;
                    screen = look().await?;
                }
            } else if home && tried.is_empty() && backs < 3 {
                backs += 1;
                self.phone.call("key", json!({ "key": "back" })).await?;
                sleep(ms(600)).await;
                screen = look().await?;
                if screen.package != app {
                    // That was the first page, and it has no search.
                    self.phone.call("launch", json!({ "package": app })).await?;
                    self.arrive(|package| app == package).await;
                    backs = 3;
                    screen = look().await?;
                }
            } else if place || screen.asks_for_a_place() {
                return Err(Error::new(
                    "The app first wants to know where to deliver. Open the app and read the screen. When it still wants an address, tell the user which ones it shows and ask which one to use. Never choose one yourself, also not when there is only one.",
                ));
            } else {
                return Err(Error::new(
                    "There is no search on this page. When the app has one on its first page, call open_app with find. Otherwise look for it with scroll.",
                ));
            }
        };

        self.typed.take();
        self.phone.call("type", json!({ "ref": field.number, "text": wanted, "replace": true })).await?;
        let found = async |turns: usize| {
            for _ in 0..turns {
                sleep(ms(300)).await;
                if look().await.is_ok_and(|s| !s.named(wanted).0.is_empty()) {
                    return true;
                }
            }
            false
        };
        // Most apps search while somebody types. The others want Enter, but there it must not ask an AI, as in WhatsApp.
        let asks = [&field.hint, &field.label, &field.description].into_iter().any(|t| asks_an_ai(t));
        // More than one that begins with the words is mostly a list of suggestions, as in a shop, and Enter brings the results.
        let suggests = found(5).await && look().await?.named(wanted).1 > 1;
        if !asks && (suggests || look().await?.named(wanted).0.is_empty()) && self.phone.call("enter", json!({ "ref": field.number })).await.is_ok() {
            found(8).await;
        }
        let view = self.view().await?;
        let (lines, _) = look().await?.named(wanted);
        let result = if lines.is_empty() {
            "These are the results, but none has exactly this name. In a shop the names differ: choose what fits, and scroll for more. Do not go back. Only when there are no results, try one other spelling, for example in Hindi letters or a shorter word.".to_owned()
        } else {
            format!("Found: {}. When one of them is what the user means, click it now.", list(&lines))
        };
        Ok(Output::view(format!("Searched for \"{wanted}\". {result}\n\n{view}")))
    }

    async fn open_app(&self, wanted: String, find: String) -> Result<Output> {
        let apps = self.phone.call("apps", json!({})).await?;
        let apps = apps.as_array().map(Vec::as_slice).unwrap_or_default();
        let fit = |app: &Value| score(app["name"].as_str().unwrap_or_default(), &wanted);
        let best = apps.iter().max_by_key(|app| fit(app)).filter(|app| fit(app) > 0);
        let best = best.ok_or_else(|| Error::new(format!("There is no app named {wanted} on this phone.")))?;
        self.phone.call("launch", json!({ "package": best["package"], "icon": best["icon"] })).await?;
        self.arrive(|package| best["package"] == package).await;
        if !find.trim().is_empty() {
            let found = self.find(find, true).await?;
            return Ok(Output::view(format!("Opened {}. {}", best["name"].as_str().unwrap_or_default(), found.text)));
        }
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

    /// Runs a command that opens something of another app, and gives the view of that app.
    pub(crate) async fn opens(&self, name: &'static str, args: Value, done: Option<String>) -> Result<Output> {
        let front = async || self.screen("screen", json!({})).await.map(|s| (s.package, s.title)).unwrap_or_default();
        let before = front().await;
        let said = sentence(self.phone.call(name, args).await?);
        for _ in 0..20 {
            if front().await != before {
                break;
            }
            sleep(ms(150)).await;
        }
        self.with_view(done.unwrap_or(said)).await
    }

    async fn press(&self, key: String) -> Result<Output> {
        if key == "enter" && self.screen("screen", json!({})).await?.is_terminal() {
            return Err(Error::new(TERMINAL));
        }
        let done = sentence(self.phone.call("key", json!({ "key": key })).await?);
        self.with_view(done).await
    }

    /// Many swipes with a pause are one step, because the model would need a request for each of them. A stop ends it in the middle.
    async fn scroll(&self, args: Args) -> Result<Output> {
        let times = args.get("times").and_then(Value::as_u64).unwrap_or(1).clamp(1, 50);
        let rest = Duration::from_secs(args.get("seconds").and_then(Value::as_u64).unwrap_or(8).clamp(1, 60));
        let swipe = json!({ "direction": args["direction"], "quick": times > 1 });
        if times == 1 {
            let done = sentence(self.phone.call("scroll", swipe).await?);
            let mut output = self.with_view(done).await?;
            if self.last.borrow()["search"] == true {
                output.text = output.text.replacen("\n\n", " This page has a search: to reach something by its name, use find and do not scroll on.\n\n", 1);
            }
            return Ok(output);
        }
        let app = self.screen("screen", json!({})).await?.package;
        let (mut done, mut stays) = (0, 0);
        let mut why = String::new();
        while done < times {
            if done > 0 {
                sleep(rest).await;
                // The user can leave the app while this runs. Dost must not swipe in the next one.
                if self.screen("screen", json!({})).await?.package != app {
                    why = " Then another app came to the front, so it stopped.".into();
                    break;
                }
            }
            let said = sentence(self.phone.call("scroll", swipe.clone()).await?);
            stays = if said.starts_with("Scrolled") { 0 } else { stays + 1 };
            if stays == 2 {
                why = format!(" Then it stopped: {said}");
                break;
            }
            done += 1;
        }
        self.with_view(format!("Swiped {done} times.{why}")).await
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

/// "Ask Meta AI or Search", but not "Search or ask a question", which is the search of a shop.
fn asks_an_ai(hint: &str) -> bool {
    let hint = hint.to_lowercase();
    let has = |word: &str| hint.split(|c: char| !c.is_alphanumeric()).any(|w| w == word);
    has("ai") || has("ask") && !has("question")
}

/// The first matches, for the model.
fn list(lines: &[String]) -> String {
    lines.iter().take(4).cloned().collect::<Vec<_>>().join(", ")
}

fn facts(screen: &Screen, action: String) -> Option<Facts> {
    // Some apps give their window no title.
    let place = if screen.title.trim().is_empty() { &screen.app } else { &screen.title };
    Some(Facts { action, app: screen.app.clone(), place: cut(place, 60) })
}

/// What the engine needs to work with this phone.
/// The screen now for a model that sees. None when a password, a code or a card number can be in it, also when that came after the last view.
pub async fn glance(phone: &dyn Phone) -> Option<String> {
    let picture = phone.call("glance", json!({})).await.ok()?.as_str()?.to_owned();
    let screen: Screen = serde_json::from_value(phone.call("screen", json!({})).await.ok()?).ok()?;
    (!screen.to_text().contains(engine::PRIVATE)).then_some(picture)
}

pub fn hands(phone: Rc<dyn Phone>, settings: Settings) -> Hands {
    let (lookup, elder) = (settings.background_lookup, settings.elder);
    let hand = Rc::new(Hand {
        phone,
        settings,
        last: RefCell::default(),
        typed: RefCell::default(),
        seen: RefCell::default(),
        pages: Cell::default(),
        game: Game::default(),
    });
    let mut tools = tools(&hand);
    tools.push(guide_tool(hand.clone()));
    tools.extend(daily_tools(&hand));
    tools.extend(play_tools(&hand));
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
            hand.seen.take();
            hand.game.begin();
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
                hand.phone.call("dialler", json!({ "number": hand.settings.trusted.number })).await?;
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
            json!({
                "name": { "type": "string", "description": "The name under the icon, in English." },
                "find": { "type": "string", "description": "What to search for in that app at once: a person, chat, song, video, product or setting. For \"open Mummy in WhatsApp\": Mummy." },
            }),
            &["name"],
            with!(|h, args| h.open_app(text(&args, "name"), text(&args, "find")).await),
        ),
        Tool::new(
            "find",
            "Find a person, chat, song, video, product or setting by its name in the app in front. It opens the search of the app, types the name and gives the results. \
             Always use this and not scroll when you know the name. Then click the right result.",
            json!({ "name": { "type": "string", "description": "Only the name, short, as the app writes it. Usually in English letters: Mummy." } }),
            &["name"],
            with!(|h, args| h.find(text(&args, "name"), false).await),
        ),
        Tool::new(
            "open_website",
            "Open an address in the browser. To show a web search, open https://www.google.com/search?gl=in&q=your+words. For the way to a place, open https://www.google.com/maps/dir/?api=1&destination=the+place.",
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
            if h.game.is_from_picture(&args) {
                return h.tap_facts(&args, "ref").await.map(Some);
            }
            let screen = h.aim(&args).await?;
            let node = &screen.items[0];
            if matches!(node.role(), "textbox" | "dropdown" | "tab") {
                return Ok(None);
            }
            let name = screen.name(0);
            // An ordinary link only opens a page. A link such as "Delete" or "Log out" goes to the gate.
            let acts = if node.role() == "link" { link_acts(&name, &node.url) } else { Some(String::new()) };
            // On a page that asks where to deliver, a name with commas is an address, and a tap chooses it.
            let address = name.matches(',').count() >= 2 && h.screen("screen", json!({})).await?.asks_for_a_place();
            let Some(goes) = acts.or(address.then(String::new)) else { return Ok(None) };
            Ok(facts(&screen, format!("tap the {} \"{}{name}\"{goes}", node.role(), if address { "to deliver to: " } else { "" })))
        })),
        Tool::new(
            "type",
            "Type text in a field, only when the user wants text there. Never type your own answer to the user. Set replace to true to remove the old text first. Set submit to true to press Enter after it, for example in a search box. In a chat this sends the text, so do it only when the user asked to send.",
            json!({ "ref": item_number, "text": { "type": "string" }, "replace": { "type": "boolean" }, "submit": { "type": "boolean" } }),
            &["ref", "text"],
            with!(|h, args| h.type_text(args).await),
        )
        .risky(with!(|h, args| {
            let screen = h.field(&args).await?;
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
            "Swipe in the app in front. down shows what comes next: more of a page, or the next reel, short or post. left and right change to the page beside this one. \
             When the user wants you to go through reels, shorts or a feed for them, call this once with times and seconds. It goes on by itself until the user says stop.",
            json!({
                "direction": { "type": "string", "enum": ["down", "up", "left", "right"] },
                "times": { "type": "integer", "description": "How many swipes, 1 to 50. 1 when you leave it out. For reels without a number from the user, 20." },
                "seconds": { "type": "integer", "description": "How long each reel or post stays before the next swipe, 1 to 60. 8 is good for reels." },
            }),
            &["direction"],
            with!(|h, args| h.scroll(args).await),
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
            "Look at a picture of the screen and answer a question about it. Slower than read_screen. Use it for photos and charts. To act on what a picture shows, use see.",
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

#[cfg(test)]
mod tests {
    #[test]
    fn enter_asks_no_ai_but_starts_the_search_of_a_shop() {
        assert!(super::asks_an_ai("Ask Meta AI or Search") && super::asks_an_ai("Ask anything"));
        assert!(!super::asks_an_ai("Search or ask a question") && !super::asks_an_ai("Search for products"));
    }
}
