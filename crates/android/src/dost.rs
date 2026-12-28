//! What the app does with the messages from Kotlin and from its pages. crates/app/src/dost.rs is the same for a computer.
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
    time::Duration,
};

use base64::{Engine as _, prelude::BASE64_STANDARD};
use dost_core::{
    Error, Result, Signal,
    agent::{prompt::conversation, run::StepState, safety::Answer},
    engine::{Emit, Engine, Event},
    languages::{LANGUAGES, sample, voices},
    later::{Later, Store, local},
    memory::Memory,
    rt,
    sarvam::{
        chat::{Line, converse},
        tts::open_speech,
    },
    settings::Settings,
    usage,
};
use dost_desktop::{
    github::{GITHUB, Github, Repo, check_token, github_tools},
    mcp::McpGate,
    report::Report,
    store::{ConnectionStore, GithubAccount, ListStore, MemoStore, SettingsStore, UsageStore, Vault},
};
use serde_json::{Value, json};
use tokio::{sync::mpsc, task::spawn_local};

use crate::{
    bridge::{Ask, Config, Remote, Safe, Screen},
    tools::hands,
};

/// How often the numbers for the first page go to the disk.
const SAVE_USAGE: Duration = Duration::from_secs(5);

/// The longest wait for an engine with new settings, in ms.
const START_LIMIT: i64 = 15_000;

fn today() -> String {
    local(rt::now_ms()).format("%Y-%m-%d").to_string()
}

fn text(value: &Value, key: &str) -> String {
    value[key].as_str().unwrap_or_default().to_owned()
}

fn fix(settings: Settings, fixed: &Value) -> Settings {
    let Ok(mut all) = serde_json::to_value(&settings) else { return settings };
    if let (Some(all), Some(fixed)) = (all.as_object_mut(), fixed.as_object()) {
        all.extend(fixed.clone());
    }
    serde_json::from_value(all).unwrap_or(settings)
}

/// The settings and the connections have one safe together.
struct Shared(Safe);

impl Vault for Shared {
    fn lock(&self, text: &str) -> Option<Vec<u8>> {
        self.0.lock(text)
    }

    fn open(&self, bytes: &[u8]) -> Option<String> {
        self.0.open(bytes)
    }
}

struct Dost {
    folder: PathBuf,
    fixed: Value,
    display: String,
    store: SettingsStore,
    connections: ConnectionStore,
    mcp_gate: Rc<McpGate>,
    settings: RefCell<Settings>,
    usage: Rc<UsageStore>,
    /// One for the engine and the settings, so their changes cannot mix.
    memory: Rc<Memory>,
    remote: Rc<Remote>,
    screen: Screen,
    /// Stops the answer in the chat page.
    chatting: RefCell<Signal>,
    /// The key for the cache of Sarvam: the same for all requests of the chat page.
    chat_id: String,
    engine: RefCell<Option<Rc<Engine>>>,
    /// The number of the newest engine. Two changes of the settings can come close together, and only the last engine stays.
    turn: Cell<u64>,
    /// How many questions that can start a new engine have no answer yet.
    changing: Cell<u32>,
    /// How many times the user stopped the work.
    stops: Cell<u32>,
    report: RefCell<Report>,
}

pub(crate) async fn run(config: Config, safe: Option<Safe>, mut inbox: mpsc::UnboundedReceiver<Ask>, screen: Screen) {
    let Config { folder, fixed, display } = config;
    let vault = || safe.clone().map(|safe| Box::new(Shared(safe)) as Box<dyn Vault>);
    let store = SettingsStore::new(&folder, vault());
    let connections = ConnectionStore::new(&folder, vault());
    let settings = RefCell::new(fix(store.load().await, &fixed));
    let counts = Rc::new(UsageStore::load(&folder).await);
    let (counter, saver) = (counts.clone(), counts.clone());
    usage::listen(move |model, count| counter.count(&today(), model, &count));
    spawn_local(async move {
        loop {
            tokio::time::sleep(SAVE_USAGE).await;
            saver.save().await;
        }
    });
    let dost = Rc::new(Dost {
        memory: Rc::new(Memory::new(MemoStore::new(&folder))),
        folder,
        fixed,
        display,
        store,
        connections,
        mcp_gate: Rc::default(), // It asks until the settings say more.
        settings,
        usage: counts,
        remote: Remote::new(screen.clone()),
        screen,
        chatting: RefCell::default(),
        chat_id: format!("chat-{}", rt::now_ms()),
        engine: RefCell::default(),
        turn: Cell::default(),
        changing: Cell::default(),
        stops: Cell::default(),
        report: RefCell::default(),
    });
    dost.show_choices();
    dost.start_engine().await;

    // Never waits for the work of a message, because the next one can be the user who stops it.
    while let Some(ask) = inbox.recv().await {
        match ask {
            Ask::Audio(pcm) => {
                if let Some(engine) = &*dost.engine.borrow() {
                    engine.audio(pcm);
                }
            }
            Ask::Message(message) => dost.clone().handle(message),
            Ask::Close => break,
        }
    }
    dost.chatting.borrow().cancel();
    let engine = dost.engine.take();
    if let Some(engine) = engine {
        engine.close().await;
    }
    dost.usage.save().await;
}

impl Dost {
    fn handle(self: Rc<Self>, mut message: Value) {
        let text = text(&message, "text");
        match message["do"].as_str().unwrap_or_default() {
            "answer" => return self.remote.answer(&mut message),
            "ask" => {
                // These two can start a new engine.
                let changes = matches!(text.as_str(), "save_settings" | "connections");
                self.changing.set(self.changing.get() + u32::from(changes));
                spawn_local(async move {
                    let answer = self.answer(&text, &mut message).await;
                    self.changing.set(self.changing.get() - u32::from(changes));
                    self.screen.reply(&message["id"], answer);
                });
                return;
            }
            _ => {}
        }
        match message["do"].as_str().unwrap_or_default() {
            "talk" => {
                spawn_local(async move {
                    if let Some(engine) = self.ready().await {
                        engine.talk().await;
                    }
                });
            }
            "submit" => {
                spawn_local(async move {
                    if let Some(engine) = self.ready().await {
                        engine.submit(&text).await;
                    }
                });
            }
            now => self.at_once(now, text),
        }
    }

    /// What is only for the work of this moment. Without an engine there is none.
    fn at_once(self: &Rc<Self>, what: &str, text: String) {
        if what == "stop" {
            self.stops.set(self.stops.get() + 1);
        }
        let engine = self.engine.borrow().clone();
        match (what, engine) {
            ("press", Some(engine)) => engine.press(Answer::parse(&text)),
            ("stop", Some(engine)) => {
                spawn_local(async move { engine.stop().await });
            }
            ("stop_listening", Some(engine)) => engine.stop_listening(),
            ("mic_failed", engine) => {
                if let Some(engine) = engine {
                    engine.stop_listening();
                }
                self.emit(&Event::Error(text));
            }
            _ => {}
        }
    }

    /// The engine with the newest settings. A task that comes while they change waits for it, or it would be lost with the old engine.
    async fn ready(&self) -> Option<Rc<Engine>> {
        let stops = self.stops.get();
        let end = rt::now_ms() + START_LIMIT;
        loop {
            let engine = self.engine.borrow().clone().filter(|_| self.changing.get() == 0);
            if self.stops.get() != stops {
                return None; // The user stopped it before it began.
            }
            if engine.is_some() {
                return engine;
            }
            if rt::now_ms() > end {
                self.emit(&Event::Error("Dost still starts. Try again in a moment.".into()));
                return None;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// The answer to a question of a page. The names are the ones of ui/bridge.js.
    async fn answer(self: &Rc<Self>, name: &str, message: &mut Value) -> Result<Value> {
        let value = message["value"].take();
        let engine = || self.engine.borrow().clone().ok_or_else(|| Error::new("Dost still starts. Try again in a moment."));
        Ok(match name {
            "settings" => self.shown(),
            "save_settings" => {
                let saved = self.store.save(&value).await?;
                self.settings.replace(fix(saved, &self.fixed));
                self.show_choices();
                self.start_engine().await;
                Value::Null
            }
            "memory" => json!(self.memory.change(&value).await?),
            "connections" => self.connect(&value).await?,
            "voice" => self.with(&value).voice_shown(),
            "sample" => BASE64_STANDARD.encode(self.sample(&value).await?).into(),
            "home" => {
                let tasks = ListStore::new(&self.folder, "later").load().await?;
                json!({ "today": today(), "days": self.usage.show(), "tasks": tasks, "pricesFrom": usage::PRICES_FROM })
            }
            "report" => self.report.borrow().text(&self.display, &self.settings.borrow()).into(),
            "chat" => {
                self.chat(&message["id"], serde_json::from_value(value)?).await?;
                Value::Null
            }
            "chat_stop" => {
                self.chatting.borrow().cancel();
                Value::Null
            }
            "remove_later" => {
                engine()?.remove_later(value.as_str().unwrap_or_default()).await?;
                Value::Null
            }
            "read_bill" => {
                let file = BASE64_STANDARD.decode(value.as_str().unwrap_or_default()).map_err(|_| Error::new("Dost did not get the file."))?;
                let engine = engine()?;
                let (bill, words) = engine.read_bill(&file).await?;
                let answer = json!({ "bill": bill, "words": words });
                // The page shows the values at once, and does not wait for the voice.
                spawn_local(async move { engine.announce(&words).await });
                answer
            }
            "save_reminder" => json!(engine()?.remind_bill(&text(&value, "issuer"), &text(&value, "amount"), &text(&value, "date")).await?),
            _ => return Err(Error::new(format!("The app has no command {name}."))),
        })
    }

    fn has_key(&self) -> bool {
        !self.settings.borrow().api_key.is_empty()
    }

    /// The key itself never goes back to a page. The page only learns if there is one.
    fn shown(&self) -> Value {
        let mut settings = json!(Settings { api_key: String::new(), ..self.settings.borrow().clone() });
        settings["apiKey"] = "".into();
        settings["hasKey"] = self.has_key().into();
        settings["hotkey"] = "".into();
        settings["windows"] = false.into();
        settings["languages"] = json!(LANGUAGES);
        settings["voices"] = json!(voices());
        settings
    }

    /// The panel has the bird that the user chose, and Kotlin must know if there is a key.
    fn show_choices(&self) {
        let settings = self.settings.borrow();
        let look = json!({ "hasKey": self.has_key(), "id": settings.mascot, "custom": settings.custom });
        self.screen.show(&json!({ "type": "choices", "payload": look }));
    }

    async fn start_engine(self: &Rc<Self>) {
        let turn = self.turn.get() + 1;
        self.turn.set(turn);
        let old = self.engine.take();
        if let Some(old) = old {
            old.close().await;
        }
        let settings = self.settings.borrow().clone();
        self.mcp_gate.set(settings.mcp_gate.as_str().into());
        let mut hands = hands(self.remote.clone(), settings.clone());
        // Without a connection there is no tool, and nothing goes to GitHub.
        if let Some(github) = self.github().await {
            hands.tools.extend(github_tools(&Rc::new(github)));
        }
        if self.turn.get() != turn {
            return;
        }
        let dost = self.clone();
        let emit: Emit = Rc::new(move |event| dost.emit(&event));
        let later = Rc::new(Later::new(ListStore::new(&self.folder, "later")));
        let engine = Engine::new(settings, hands, later, self.memory.clone(), emit);
        self.engine.replace(Some(engine.clone()));
        engine.start().await;
    }

    fn emit(&self, event: &Event) {
        self.screen.emit(event);
        self.report.borrow_mut().add(event);
        // Only counts for the first page, never the words.
        match event {
            Event::User(text) => self.usage.change(&today(), |day| {
                day.asked += 1;
                day.words += text.split_whitespace().count() as u64;
            }),
            Event::Step(step) if step.state == StepState::Done => self.usage.change(&today(), |day| day.steps += 1),
            _ => {}
        }
    }

    // ---------------------------------------------------------------- the pages

    async fn chat(&self, id: &Value, lines: Vec<Line>) -> Result<()> {
        let stop = Signal::new();
        self.chatting.replace(stop.clone()).cancel();
        let settings = self.settings.borrow().clone();
        let system = conversation(&settings, local(rt::now_ms()));
        let show = |words: String| self.screen.show(&json!({ "type": "words", "payload": { "id": id, "text": words } }));
        match converse(&settings, &system, &lines, &stop, &self.chat_id, show).await {
            Err(Error::Aborted) => Ok(()), // The words that are there stay.
            result => result,
        }
    }

    /// The settings with choices that the user has not saved yet.
    fn with(&self, wanted: &Value) -> Settings {
        let mut choices = json!({});
        for key in ["language", "mascot", "sounds", "custom"] {
            if let Some(choice) = wanted.get(key) {
                choices[key] = choice.clone();
            }
        }
        fix(self.settings.borrow().clone(), &choices)
    }

    async fn sample(&self, wanted: &Value) -> Result<Vec<u8>> {
        let spoken_replies = wanted["spokenReplies"] == true;
        let mut settings = Settings { spoken_replies, ..self.with(wanted) };
        let key = text(wanted, "apiKey");
        if !key.is_empty() {
            settings.api_key = key;
        }
        let (words, hint) = sample(&settings.language).ok_or_else(|| Error::new("Sarvam has no voice for this language yet."))?;
        let mut speech = open_speech(&settings, words, hint).await?;
        let mut pcm = Vec::new();
        while let Some(block) = speech.next().await? {
            pcm.extend(block);
        }
        Ok(pcm)
    }

    // ---------------------------------------------------------------- GitHub

    fn open_github(&self, repo: Repo, token: String) -> Result<Github> {
        // A test has an imitation of GitHub. The real token goes only to GitHub.
        Github::new(self.fixed["githubUrl"].as_str().unwrap_or(GITHUB), repo, token, self.mcp_gate.clone())
    }

    async fn github(&self) -> Option<Github> {
        let saved = self.connections.github().await?;
        self.open_github(Repo::parse(&saved.repo).ok()?, saved.token).ok()
    }

    /// The answer says what is connected, without the token.
    async fn connect(self: &Rc<Self>, change: &Value) -> Result<Value> {
        if change["disconnect"] == true {
            self.connections.disconnect_github().await?;
            self.start_engine().await; // The old engine ends its calls, and forgets what it read.
        } else if let Some(repo) = change["repo"].as_str() {
            let repo = Repo::parse(repo)?;
            let mut token = text(change, "token").trim().to_owned();
            if token.is_empty() {
                // The user changes only the repository.
                token = self.connections.github().await.map(|saved| saved.token).unwrap_or_default();
            }
            check_token(&token)?;
            let account = self.open_github(repo.clone(), token.clone())?.account().await?;
            self.connections.connect_github(&GithubAccount { repo: repo.full(), account, token }).await?;
            self.start_engine().await;
        }
        let github = self.connections.github().await.map(|saved| json!({ "repo": saved.repo, "account": saved.account }));
        Ok(json!({ "github": github, "requests": self.mcp_gate.seen() }))
    }
}
