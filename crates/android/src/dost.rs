//! What the app does with the messages from Kotlin and from its pages. crates/app/src/dost.rs is the same for a computer.
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::{Rc, Weak},
    sync::Arc,
    time::{Duration, SystemTime},
};

use base64::{Engine as _, prelude::BASE64_STANDARD};
use dost_core::{
    Error, LocalBoxFuture, Result, Signal,
    agent::{
        elder::Again,
        own_settings::{OwnSettings, setting_tool},
        prompt::conversation,
        run::StepState,
        safety::Answer,
    },
    engine::{Emit, Engine, Event},
    languages::{LANGUAGES, sample, voices},
    later::{Later, Task, local},
    memory::Memory,
    rt,
    sarvam::{
        chat::{Line, converse},
        documents::{Pace, read_paper},
        local::{self as readers, read_reply},
        recording::{self, write_note},
        tts::open_speech,
    },
    settings::{Model, Settings},
    sync::{
        Devices, Kind, News, Thing,
        list::{SharedList, apply, meet},
    },
    usage,
};
use dost_desktop::{
    github::{GITHUB, Github, Repo, check_token, github_tools},
    mcp::McpGate,
    reply::{self, ReplyReader},
    report::Report,
    store::{ConnectionStore, GithubAccount, ListStore, MemoStore, SettingsStore, UsageStore, Vault},
    sync::{Board, SyncFile},
};
use serde_json::{Value, json};
use tokio::{
    sync::mpsc,
    task::{spawn_blocking, spawn_local},
};

use crate::{
    bridge::{Ask, Config, Remote, Safe, Screen},
    guard,
    tools::{glance, hands},
};

/// How often the numbers for the first page go to the disk.
const SAVE_USAGE: Duration = Duration::from_secs(5);

/// The longest wait for an engine with new settings, in ms.
const START_LIMIT: i64 = 15_000;

fn today() -> String {
    local(rt::now_ms()).format("%Y-%m-%d").to_string()
}

/// A file that the user chose.
fn bytes(value: &Value) -> Result<Vec<u8>> {
    BASE64_STANDARD.decode(value.as_str().unwrap_or_default()).map_err(|_| Error::new("Dost did not get the file."))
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

/// The settings, the connections and the keys for the other devices have one safe together.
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
    /// What the settings suggest as the name of this phone for the other devices.
    device: String,
    store: SettingsStore,
    connections: ConnectionStore,
    mcp_gate: Rc<McpGate>,
    settings: RefCell<Settings>,
    usage: Rc<UsageStore>,
    /// One for the engine and the settings, so their changes cannot mix.
    memory: Rc<Memory>,
    later: Rc<Later>,
    /// The other devices of the user. They share what they know. They never start anything here.
    devices: Rc<Devices>,
    board: Board,
    /// The question of the page that waits for news from the other devices. It never gets its last answer.
    sync_watch: RefCell<Option<Value>>,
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
    /// The microphone was open when the settings changed: how many stops there were then. The next engine opens it again.
    listened: Cell<Option<u32>>,
    report: RefCell<Report>,
    /// The trained reader of a yes or a no, while the user has chosen it, and the time of its file.
    reader: RefCell<Option<(SystemTime, Arc<ReplyReader>)>>,
    /// The sound of a call goes here, and not to the engine, while Dost listens for fraud.
    guard: RefCell<Option<mpsc::UnboundedSender<Vec<u8>>>>,
}

pub(crate) async fn run(config: Config, safe: Option<Safe>, mut inbox: mpsc::UnboundedReceiver<Ask>, screen: Screen) {
    let Config { folder, fixed, display, device } = config;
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
    let sync_file = SyncFile::new(&folder, vault());
    let dost = Rc::new_cyclic(|dost: &Weak<Dost>| {
        let there = dost.clone();
        let devices = Rc::new(Devices::new(sync_file, move |news| {
            if let Some(dost) = there.upgrade() {
                dost.hear(news);
            }
        }));
        Dost {
            later: Rc::new(Later::new(SharedList::new(ListStore::new(&folder, "later"), devices.clone()))),
            board: Board::new(devices.clone()),
            devices,
            sync_watch: RefCell::default(),
            memory: Rc::new(Memory::new(MemoStore::new(&folder))),
            folder: folder.clone(),
            fixed,
            display,
            device,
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
            listened: Cell::default(),
            report: RefCell::default(),
            reader: RefCell::default(),
            guard: RefCell::default(),
        }
    });
    dost.show_choices();
    dost.take_later(meet).await;
    let devices = dost.devices.clone();
    spawn_local(async move { devices.run().await });
    dost.start_engine().await;

    // Never waits for the work of a message, because the next one can be the user who stops it.
    while let Some(ask) = inbox.recv().await {
        match ask {
            Ask::Audio(pcm) => {
                if let Some(guard) = &*dost.guard.borrow() {
                    let _ = guard.send(pcm);
                    continue;
                }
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

/// For "Dost, memory band karo". The tool lives in the engine, and the engine in `Dost`.
struct Own(Weak<Dost>);

impl OwnSettings for Own {
    fn now(&self) -> Settings {
        self.0.upgrade().map(|dost| dost.settings.borrow().clone()).unwrap_or_default()
    }

    fn change(&self, change: Value) -> LocalBoxFuture<'_, Result<Settings>> {
        Box::pin(async move {
            let dost = self.0.upgrade().ok_or_else(|| Error::new("Dost closes now, so nothing was changed."))?;
            if dost.take_in(&change).await? {
                dost.renew_engine();
            }
            dost.screen.show(&json!({ "type": "settings" })); // An open page reads them again.
            let now = dost.settings.borrow().clone();
            Ok(now)
        })
    }

    /// Only a computer has these. The trained reader needs a file, which the user adds on the settings page.
    fn lacks(&self) -> &'static [&'static str] {
        &[
            "fillPrivate",
            "screens",
            "backgroundJobs",
            "jobWorker",
            "jobLimit",
            "runCommands",
            "useTerminals",
            "holdToTalk",
            "dictation",
            "startWithComputer",
            "size",
            "replyReader",
        ]
    }
}

impl Dost {
    fn handle(self: Rc<Self>, mut message: Value) {
        let text = text(&message, "text");
        match message["do"].as_str().unwrap_or_default() {
            "answer" => return self.remote.answer(&mut message),
            // The page gets the present state now, and then each change.
            "ask" if text == "sync_watch" => {
                self.sync_watch.replace(Some(message["id"].take()));
                return self.tell_sync(&self.devices.chats_for_page());
            }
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
            // The same without the stop: work and voice go on.
            "listen" => {
                spawn_local(async move {
                    if let Some(engine) = self.ready().await {
                        engine.listen().await;
                    }
                });
            }
            "submit" => {
                spawn_local(async move {
                    if let Some(engine) = self.ready().await {
                        engine.typed(&text).await;
                    }
                });
            }
            now => self.at_once(now, text),
        }
    }

    /// What is only for the work of this moment. Without an engine there is none.
    fn at_once(self: &Rc<Self>, what: &str, text: String) {
        if what == "stop" || what == "home" {
            self.stops.set(self.stops.get() + 1);
        }
        let engine = self.engine.borrow().clone();
        match (what, engine) {
            ("guard", _) if self.settings.borrow().call_guard => {
                let (sound, ears) = mpsc::unbounded_channel();
                self.guard.replace(Some(sound));
                let (screen, settings) = (self.screen.clone(), self.settings.borrow().clone());
                spawn_local(guard::watch(settings, ears, move |level, why| {
                    screen.show(&json!({ "type": "guard", "payload": { "level": level, "why": why } }));
                }));
            }
            ("guard_stop", _) => drop(self.guard.take()),
            ("press", Some(engine)) => engine.press(Answer::parse(&text)),
            ("stop", Some(engine)) => {
                spawn_local(async move { engine.stop().await });
            }
            ("home", Some(engine)) => {
                spawn_local(async move { engine.home().await });
            }
            ("stop_listening", engine) => {
                self.listened.take();
                if let Some(engine) = engine {
                    engine.stop_listening();
                }
            }
            ("again", Some(engine)) => {
                let how = if text == "slow" { Again::Slower } else { Again::Same };
                spawn_local(async move { engine.again(how).await });
            }
            ("rest", Some(engine)) => engine.rest(),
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
        let mut value = message["value"].take();
        let engine = || self.engine.borrow().clone().ok_or_else(|| Error::new("Dost still starts. Try again in a moment."));
        Ok(match name {
            "settings" => self.shown(),
            "save_settings" => {
                if self.take_in(&value).await? {
                    self.start_engine().await;
                }
                Value::Null
            }
            "memory" => json!(self.memory.change(&value).await?),
            "connections" => self.connect(&value).await?,
            "voice" => self.with(&value).voice_shown(),
            "sample" => BASE64_STANDARD.encode(self.sample(&value).await?).into(),
            "home" => {
                let waiting = self.engine.borrow().as_ref().map(|engine| engine.list()).unwrap_or_default();
                json!({ "today": today(), "days": self.usage.show(), "tasks": self.later.list().await?, "waiting": waiting, "pricesFrom": usage::PRICES_FROM })
            }
            "sync" => self.sync(&value).await?,
            "change_list" => {
                engine()?.change_list(&value).await;
                Value::Null
            }
            "reply_reader" => self.try_reader(value.as_str().unwrap_or_default().to_owned()).await,
            "remove_reader" => {
                self.reader.take();
                let _ = std::fs::remove_file(self.reader_file());
                Value::Null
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
            "bill_values" => {
                let (settings, file) = (self.settings.borrow().clone(), bytes(&value)?);
                json!(read_paper(&settings, &file, &settings.language, Pace::default()).await?)
            }
            "compare_bills" => json!(engine()?.compare_bills(&serde_json::from_value(value["bills"].take())?, value["anyway"] == true).await),
            "read_recording" => {
                let (settings, file) = (self.settings.borrow().clone(), bytes(&value)?);
                json!(write_note(&settings, &file, recording::PACE).await?)
            }
            "read_bill" => {
                let file = bytes(&value)?;
                let (engine, elder) = (engine()?, self.settings.borrow().elder);
                let (paper, words) = match engine.read_paper(&file).await {
                    Ok(read) => read,
                    Err(error) => {
                        // In elder mode the page has no line for it.
                        let why = error.to_string();
                        if elder {
                            spawn_local(async move { engine.say_to_user(&why).await });
                        }
                        return Err(error);
                    }
                };
                let answer = json!({ "paper": paper, "form": paper.has_form(), "words": words });
                // The page shows the values at once, and does not wait for the voice. Elder mode has no form, so there Dost asks.
                spawn_local(async move { if elder { engine.tell_paper(&paper, &words).await } else { engine.announce(&words).await } });
                answer
            }
            "say_hands" => {
                let this = self.clone();
                // The settings of Android open now. The page does not wait for the voice.
                spawn_local(async move {
                    if let Some(engine) = this.ready().await {
                        engine.guide_hands().await;
                    }
                });
                Value::Null
            }
            "save_reminder" => {
                let kind = serde_json::from_value(value["kind"].clone()).unwrap_or_default();
                json!(engine()?.remind_paper(kind, &text(&value, "issuer"), &text(&value, "detail"), &text(&value, "date")).await?)
            }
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
        settings["system"] = "android".into();
        settings["languages"] = json!(LANGUAGES);
        settings["voices"] = json!(voices());
        settings
    }

    /// The panel has the bird that the user chose, and Kotlin must know if there is a key. In elder mode it has another panel, with labels in
    /// the language of the user, and a button for the trusted person. Their name and number go only to the panel.
    fn show_choices(&self) {
        let settings = self.settings.borrow();
        let look = json!({
            "hasKey": self.has_key(), "voice": settings.allows(Model::Bulbul), "guard": settings.call_guard, "id": settings.mascot, "custom": settings.custom,
            "elder": settings.elder, "language": settings.language, "size": settings.size, "trusted": settings.trusted,
        });
        self.screen.show(&json!({ "type": "choices", "payload": look }));
    }

    /// Saves a change of the settings. True when it needs a new engine.
    async fn take_in(&self, change: &Value) -> Result<bool> {
        let saved = self.store.save(change).await?;
        let old = self.settings.replace(fix(saved, &self.fixed));
        let engine = self.engine.borrow().clone().filter(|_| old.only_tone_changed(&self.settings.borrow()));
        if let Some(engine) = engine {
            engine.restyle(&self.settings.borrow());
            return Ok(false);
        }
        self.show_choices();
        Ok(true)
    }

    /// The user changed a setting with words. The task that did it runs in the present engine, so the next one waits for its end.
    fn renew_engine(self: &Rc<Self>) {
        let Some(engine) = self.engine.borrow().clone() else { return };
        let dost = self.clone();
        spawn_local(async move {
            let goes_on = engine.wind_down().await;
            // The settings page was faster, or a second change in the same task.
            if !dost.engine.borrow().as_ref().is_some_and(|now| Rc::ptr_eq(now, &engine)) {
                return;
            }
            drop(engine);
            dost.changing.set(dost.changing.get() + 1);
            dost.start_engine().await;
            dost.changing.set(dost.changing.get() - 1);
            let engine = dost.engine.borrow().clone().filter(|_| goes_on);
            if let Some(engine) = engine {
                engine.change_list(&json!({ "start": true })).await;
            }
        });
    }

    async fn start_engine(self: &Rc<Self>) {
        let turn = self.turn.get() + 1;
        self.turn.set(turn);
        let old = self.engine.take();
        let mut waiting = Vec::new();
        if let Some(old) = old {
            if old.listening() {
                self.listened.set(Some(self.stops.get()));
            }
            old.close().await;
            waiting.extend(old.list().into_iter().map(|task| task.task));
        }
        let settings = self.settings.borrow().clone();
        let hears = settings.allows(Model::Saaras);
        self.mcp_gate.set(settings.mcp_gate.as_str().into());
        let mut hands = hands(self.remote.clone(), settings.clone());
        hands.tools.push(setting_tool(Rc::new(Own(Rc::downgrade(self)))));
        // Without a connection there is no tool, and nothing goes to GitHub.
        if let Some(github) = self.github().await {
            hands.tools.extend(github_tools(&Rc::new(github)));
        }
        if self.turn.get() != turn {
            return;
        }
        let dost = self.clone();
        let emit: Emit = Rc::new(move |event| dost.emit(&event));
        let engine = Engine::new(settings, hands, self.later.clone(), self.memory.clone(), emit);
        let dost = Rc::downgrade(self);
        engine.set_reader(Rc::new(move |question, reply| {
            let reader = dost.upgrade().and_then(|dost| dost.reader.borrow().as_ref().map(|(_, reader)| reader.clone()));
            Box::pin(async move { spawn_blocking(move || reader?.read(&question, &reply).ok()).await.ok()? })
        }));
        let remote = self.remote.clone();
        engine.set_eyes(Rc::new(move || {
            let remote = remote.clone();
            Box::pin(async move { glance(&*remote).await })
        }));
        // The file takes a moment. Until then Prism reads a reply alone.
        let dost = self.clone();
        spawn_local(async move {
            let settings = dost.settings.borrow().clone();
            let _ = dost.open_reader(&settings.reply_reader).await;
        });
        engine.always_on();
        self.engine.replace(Some(engine.clone()));
        // The user did not close the microphone, so a new setting does not close it either.
        if self.listened.take() == Some(self.stops.get()) && hears {
            let engine = engine.clone();
            spawn_local(async move { engine.listen().await });
        }
        engine.keep_list(waiting); // A change in the settings does not lose what the user still wants.
        engine.start().await;
    }

    // ---------------------------------------------------------------- the trained reader of a yes or a no

    fn reader_file(&self) -> PathBuf {
        self.folder.join(reply::FILE)
    }

    /// Opens the file when the user wants this model, and gives its memory back when not. The error is a sentence for the settings.
    async fn open_reader(&self, model: &str) -> Result<()> {
        if model != readers::INSIDE {
            self.reader.take();
            return Ok(());
        }
        let file = self.reader_file();
        let Ok(time) = file.metadata().and_then(|about| about.modified()) else {
            self.reader.take();
            return Err(Error::new("Its file is not on this phone yet. Add it below."));
        };
        if self.reader.borrow().as_ref().is_some_and(|(old, _)| *old == time) {
            return Ok(());
        }
        self.reader.take(); // Two at once could be too much for a phone.
        let opened = spawn_blocking(move || ReplyReader::open(&file)).await;
        let reader = opened.ok().and_then(|reader| reader.ok()).ok_or_else(|| Error::new("The file is damaged, or it is another model. Add it again."))?;
        self.reader.replace(Some((time, Arc::new(reader))));
        Ok(())
    }

    /// One real answer is the only proof that a model runs.
    async fn try_reader(&self, model: String) -> Value {
        let chosen = Settings { reply_reader: model, ..self.settings.borrow().clone() };
        let risk_check = chosen.allows(Model::Prism);
        let problem = match self.open_reader(&chosen.reply_reader).await {
            Err(error) => error.to_string(),
            Ok(()) => {
                let reader = self.reader.borrow().as_ref().map(|(_, reader)| reader.clone());
                let inside: readers::Reader = Rc::new(move |question, reply| {
                    let reader = reader.clone();
                    Box::pin(async move { spawn_blocking(move || reader?.read(&question, &reply).ok()).await.ok()? })
                });
                let runs = read_reply(&chosen, Some(&inside), "Should I go ahead?", "haan").await.is_some();
                if runs { String::new() } else { "This phone was too slow for it just now.".into() }
            }
        };
        json!({ "runs": risk_check && problem.is_empty(), "riskCheck": risk_check, "problem": problem, "there": self.reader_file().is_file() })
    }

    fn emit(&self, event: &Event) {
        self.screen.emit(event);
        self.board.see(event);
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

    // ---------------------------------------------------------------- the other devices

    /// News from the other devices. It changes lists and pages. It starts no task, and it answers a question here only by taking it away.
    fn hear(self: &Rc<Self>, news: News) {
        let dost = self.clone();
        match news {
            News::State => {
                self.tell_sync(&[]);
                spawn_local(async move { dost.take_later(meet).await });
            }
            News::Things(things) | News::Unlinked(things) => {
                self.tell_sync(&things);
                if things.iter().any(|thing| thing.kind == Kind::Reminder) {
                    spawn_local(async move { dost.take_later(|devices, list| Ok(apply(devices, list, &things))).await });
                }
            }
        }
    }

    /// Kotlin gets the new list too, and with it the alarms change.
    async fn take_later(self: &Rc<Self>, change: impl FnOnce(&Devices, Vec<Task>) -> Result<Vec<Task>>) {
        let changed = async {
            self.later.set(|list| change(&self.devices, list)).await?;
            self.later.list().await
        };
        match changed.await {
            Ok(list) => self.screen.emit(&Event::Later(list)),
            Err(error) => self.emit(&Event::Error(error.to_string())),
        }
    }

    /// The page gets the state, the tasks of the other devices, and the chats that changed.
    fn tell_sync(&self, things: &[Thing]) {
        let Some(id) = self.sync_watch.borrow().clone() else { return };
        let mut state = self.devices.state();
        state["name"] = self.device.as_str().into();
        let chats = things.iter().filter(|thing| thing.kind == Kind::Chat).map(|chat| json!({ "id": chat.id, "gone": chat.gone, "body": chat.body }));
        let news = json!({ "state": state, "tasks": self.board.others(), "chats": chats.collect::<Vec<_>>() });
        self.screen.show(&json!({ "type": "words", "payload": { "id": id, "text": news } }));
    }

    async fn sync(&self, change: &Value) -> Result<Value> {
        let devices = &self.devices;
        let ids = || change["ids"].as_array().into_iter().flatten().filter_map(Value::as_str);
        match text(change, "do").as_str() {
            "begin" => devices.begin(&text(change, "server"), &text(change, "name")).await?,
            "join" => devices.join(&text(change, "server"), &text(change, "code"), &text(change, "name")).await?,
            "code" => return devices.code().await.map(Value::from),
            "unlink" => devices.unlink(&text(change, "id")).await?,
            "leave" => devices.leave().await?,
            "chats" => {
                for chat in change["chats"].as_array().into_iter().flatten() {
                    devices.put(Kind::Chat, &text(chat, "id"), chat["body"].clone())?;
                }
            }
            "cleared" => devices.page_forgot(&ids().collect::<Vec<_>>())?,
            "forget" => ids().try_for_each(|id| devices.remove(Kind::Chat, id))?,
            "forget-all" => devices.list(Kind::Chat).iter().try_for_each(|chat| devices.remove(Kind::Chat, &chat.id))?,
            _ => {}
        }
        Ok(Value::Null)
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
