//! The engine on its own thread. The windows, the hotkey and the tray send it mail and never wait for it.
use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::{Rc, Weak},
    sync::Arc,
    time::Duration,
};

use dost_core::{
    Error, LocalBoxFuture, Result, Signal,
    agent::{
        own_settings::{OwnSettings, setting_tool},
        prompt::conversation,
        research::{Read, Researcher},
        run::StepState,
        safety::Answer,
    },
    dictation::Dictation,
    engine::{Emit, Engine, Event},
    jobs::{Order, Worker},
    languages::{LANGUAGES, sample, voices},
    later::{Later, Task, local},
    memory::Memory,
    rt,
    sarvam::{
        chat::{Line, converse},
        documents::{Pace, read_paper},
        local as readers,
        look::look,
        meetings::write_notes,
        posts::write_post,
        recording::{self, write_note},
        tts::open_speech,
        voices::open_family,
    },
    settings::{Model, Settings},
    sync::{
        self, Devices, Kind, Thing,
        list::{SharedList, apply, meet},
    },
    timing::{PICTURE, part},
    usage,
};
use dost_desktop::{
    Desktop, Driver, World,
    draw::Drawing,
    eyes::{self, Shot},
    family::Family,
    github::{GITHUB, Github, Repo, check_token, github_tools},
    jobs::{Jobs, News, Office, Practice, job_tool},
    linkedin::{Account, LINKEDIN, LinkedIn, check_token as check_linkedin},
    managed::{MANAGED, Managed},
    mcp::McpGate,
    meeting::{Meetings, Tell},
    pictures::{Seen, Sight},
    posts::{Posts, post_tools},
    reply::{self, ReplyReader},
    report::Report,
    shots,
    store::{ConnectionStore, GithubAccount, ListStore, MemoStore, SettingsStore, UsageStore, system_vault},
    sync::{Board, SyncFile},
    web::is_public,
};
use serde_json::{Value, json};
use tauri::{
    AppHandle, Manager,
    ipc::{Channel, InvokeResponseBody},
};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_global_shortcut::GlobalShortcutExt;
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_opener::OpenerExt;
use tokio::{
    sync::{mpsc, oneshot},
    task::{LocalSet, spawn_blocking, spawn_local},
};

use crate::{
    DICTATE, HOTKEY, paper, reader, screen,
    testing::{self, Test},
    windows,
};

const HIDE_AFTER: Duration = Duration::from_secs(20);
/// How long the user has to see that a job ended.
const NEWS: Duration = Duration::from_secs(90);
/// How often the numbers for the dashboard go to the disk.
const SAVE_USAGE: Duration = Duration::from_secs(5);

fn today() -> String {
    local(rt::now_ms()).format("%Y-%m-%d").to_string()
}

pub enum Ask {
    /// The floating window is ready to show things.
    Connect(Channel<InvokeResponseBody>),
    Talk,
    /// The shortcut goes down (true) or up.
    Key(bool),
    /// The shortcut for dictation goes down (true) or up.
    DictateKey(bool),
    /// The desktop does not give Dost its shortcut.
    #[cfg(target_os = "linux")]
    NoShortcut,
    /// The user closed the words that Dost did not type.
    DictationDone,
    Audio(Vec<u8>),
    MicFailed(String),
    Submit(String),
    Press(String),
    /// The user filled the local field for a private value, or closed it.
    Secret(Option<String>),
    RemoveLater(String),
    /// A button in the list of tasks that wait.
    ChangeList(Value),
    /// A bill or another paper that the user chose in the app window.
    ReadBill(Vec<u8>, oneshot::Sender<Result<Value, String>>),
    /// The same for a comparison: only the values, and Dost says nothing.
    BillValues(Vec<u8>, oneshot::Sender<Result<Value, String>>),
    CompareBills(Value, oneshot::Sender<Result<Value, String>>),
    /// A recording that the user chose, for a note.
    ReadRecording(Vec<u8>, oneshot::Sender<Result<Value, String>>),
    /// The user pressed "Save reminder" under a paper.
    SaveReminder(Value, oneshot::Sender<Result<Value, String>>),
    /// The user wants to see the website behind an answer.
    OpenSource(String),
    /// The user closed the floating window: stop everything and go away.
    Hide,
    /// The user wants to type and has no mouse.
    Type,
    Settings(oneshot::Sender<Value>),
    Save(Value, oneshot::Sender<Result<(), String>>),
    /// Reads or changes what Dost remembers.
    Memory(Value, oneshot::Sender<Result<Value, String>>),
    /// Shows, makes or ends the connections to other services.
    Connections(Value, oneshot::Sender<Result<Value, String>>),
    Voice(Value, oneshot::Sender<Value>),
    Sample(Value, oneshot::Sender<Result<Vec<u8>, String>>),
    /// The voice of a family member: the sentence to read, on, off, or away.
    Family(Value, oneshot::Sender<Result<Value, String>>),
    /// The person read the sentence. This is the sound of the microphone.
    FamilySound(Vec<u8>, oneshot::Sender<Result<Value, String>>),
    /// The report about problems, for the user to copy.
    Report(oneshot::Sender<String>),
    /// Tries a model for a yes or a no.
    ReplyReader(String, oneshot::Sender<Value>),
    /// The app window wants its first page.
    Home(oneshot::Sender<Result<Value, String>>),
    Chat(Vec<Line>, Channel<String>, oneshot::Sender<Result<(), String>>),
    ChatStop,
    /// A button for a meeting, or news from the recorder.
    Meeting(Value, oneshot::Sender<Result<Value, String>>),
    /// A piece of the sound of a meeting, with its number.
    MeetingSound(Vec<u8>),
    MeetingFile(Vec<u8>, oneshot::Sender<Result<Value, String>>),
    /// The app window wants to know how the meeting goes.
    MeetingWatch(Channel<Value>),
    MeetingNotes(Value, oneshot::Sender<Result<Value, String>>),
    /// A change of the LinkedIn draft in the app window, or the yes to post it.
    Post(Value, oneshot::Sender<Result<Value, String>>),
    /// The picture or the video that the user chose for it: its name and its bytes.
    PostFile(String, Vec<u8>, oneshot::Sender<Result<Value, String>>),
    /// The bytes of that file, for the preview.
    PostMedia(oneshot::Sender<Result<Vec<u8>, String>>),
    PostWatch(Channel<Value>),
    /// A job in the background: a new one, or a button of one.
    Job(Value, oneshot::Sender<Result<Value, String>>),
    JobWatch(Channel<Value>),
    /// A chat that changed in the app window, or a button for the devices of the user.
    Sync(Value, oneshot::Sender<Result<Value, String>>),
    SyncWatch(Channel<Value>),
    /// Only in tests: a command for the driver.
    Drive(u64, String),
    /// Only in tests: Dost's own cursor goes along these places. No places: it goes away.
    Glide(u64, Vec<(i32, i32)>),
}

/// The way to the engine, from any thread.
pub struct Mail(mpsc::UnboundedSender<Ask>);

impl Mail {
    pub fn new(sender: mpsc::UnboundedSender<Ask>) -> Self {
        Self(sender)
    }

    pub fn send(&self, ask: Ask) {
        let _ = self.0.send(ask);
    }
}

pub fn start(app: AppHandle, inbox: mpsc::UnboundedReceiver<Ask>, test: Option<Test>, hotkey_failed: bool) {
    std::thread::Builder::new()
        .name("engine".into())
        .spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("a runtime");
            LocalSet::new().block_on(&runtime, run(app, inbox, test, hotkey_failed));
        })
        .expect("a thread");
}

/// Where a page hears how something goes.
type Watch = Rc<RefCell<Option<Channel<Value>>>>;

fn watcher() -> (Watch, impl Fn(Value)) {
    let watch = Watch::default();
    let shared = watch.clone();
    (watch, move |state| {
        if let Some(watch) = &*shared.borrow() {
            let _ = watch.send(state);
        }
    })
}

struct Dost {
    app: AppHandle,
    folder: PathBuf,
    /// Settings that a test wants, whatever the file says.
    fixed: Value,
    testing: bool,
    store: SettingsStore,
    connections: ConnectionStore,
    mcp_gate: Rc<McpGate>,
    settings: RefCell<Settings>,
    /// The voice of a family member. It is not in the settings file, so nothing takes it to another device.
    family: Family,
    driver: Rc<Driver>,
    usage: Rc<UsageStore>,
    /// One for the engine and the settings, so their changes cannot mix.
    memory: Rc<Memory>,
    /// Stops the answer in the chat window.
    chatting: RefCell<Signal>,
    /// The key for the cache of Sarvam: the same for all requests of one chat window.
    chat_id: String,
    /// It does not know the engine: a recording goes on while Dost works, and Dost never hears it.
    meetings: Rc<Meetings>,
    /// Where the app window hears about a meeting.
    meeting_watch: Watch,
    /// The LinkedIn draft. It stays when the engine starts again.
    posts: Rc<Posts>,
    post_watch: Watch,
    /// The work in the background. It goes on when the engine starts again.
    jobs: Rc<Jobs>,
    job_watch: Watch,
    /// The saved tasks. One list for every engine, so their changes cannot mix.
    later: Rc<Later>,
    /// The other devices of the user. They share what they know. They never start anything here.
    devices: Rc<Devices>,
    board: Board,
    sync_watch: Watch,
    /// The card of a job that ended is on the screen, so the floating window stays longer.
    news: Cell<bool>,
    engine: RefCell<Option<Rc<Engine>>>,
    /// Hold to dictate. It does not know the engine, so its words start nothing.
    dictation: RefCell<Option<Rc<Dictation>>>,
    /// Words that the user can copy are on the screen, so the floating window stays.
    copying: Cell<bool>,
    screen: RefCell<Option<Channel<InvokeResponseBody>>>,
    hiding: RefCell<Signal>,
    report: RefCell<Report>,
    /// The reader of a yes or a no, when the user chose it and its file is in the folder.
    reply_reader: RefCell<Option<Arc<ReplyReader>>>,
    /// How much of its file is there, in percent, while Dost gets it.
    reader_comes: Cell<Option<u8>>,
    /// Ends the wait after which a drawing goes away.
    drawing: RefCell<Signal>,
    /// The user closed the window. What still arrives from the old work does not open it again.
    closed: Cell<bool>,
    /// A step of a lesson is on the screen, so the floating window stays.
    guiding: Cell<bool>,
    /// The tool that waits for a private value.
    secret: RefCell<Option<oneshot::Sender<Option<String>>>>,
    /// How long the user needs to read what is on the screen now.
    reading: Cell<Duration>,
}

/// What the jobs in the background get from the app.
struct Back {
    dost: Weak<Dost>,
    tell: Box<dyn Fn(Value)>,
}

impl Office for Back {
    fn worker(&self, name: &str) -> Result<Rc<dyn Worker>> {
        let dost = self.dost.upgrade().ok_or(Error::Aborted)?;
        let settings = dost.settings.borrow().clone();
        if !settings.background_jobs {
            return Err(Error::new("Background jobs are off in Dost settings."));
        }
        settings.need(Model::Chat)?;
        let app = dost.app.clone();
        let read: Read = Rc::new(move |url| {
            let app = app.clone();
            Box::pin(async move { reader::read(&app, url).await.map_err(Error::new) })
        });
        Ok(match name {
            "practice" if dost.testing => Rc::new(Practice { pause: Duration::from_millis(400), price: 0.25 }),
            "managed" => {
                Rc::new(Managed::new(dost.fixed["managedUrl"].as_str().filter(|_| dost.testing).unwrap_or(MANAGED), settings, read, Duration::from_secs(3)))
            }
            _ => Rc::new(Researcher::new(settings, read)),
        })
    }

    fn print(&self, html: String, file: PathBuf) -> LocalBoxFuture<'static, Result<()>> {
        let dost = self.dost.upgrade();
        Box::pin(async move { paper::print(dost.ok_or(Error::Aborted)?.app.clone(), html, file).await.map_err(Error::new) })
    }

    fn show(&self, state: Value) {
        if let Some(dost) = self.dost.upgrade() {
            dost.board.jobs(&state);
        }
        (self.tell)(state);
    }

    fn news(&self, news: News) {
        let Some(dost) = self.dost.upgrade() else { return };
        dost.tell_overlay(&json!({ "type": "job", "payload": news }));
        dost.news.set(true);
        dost.open_overlay();
        // Work or a question in front goes on as it is. Its end starts the time for the window.
        if !dost.engine.borrow().as_ref().is_some_and(|engine| engine.busy()) {
            dost.hide_soon();
        }
    }
}

fn make_driver() -> Driver {
    let program = std::env::current_exe().unwrap_or_default();
    if cfg!(any(windows, target_os = "linux")) && std::env::var("DOST_DRIVER").as_deref() != Ok("practice") {
        Driver::new(program, &["--driver", &std::process::id().to_string()])
    } else {
        // No driver for this system yet: a small imitation of a computer, for work on the rest of Dost.
        Driver::new(program, &["--practice-driver"])
    }
}

async fn run(app: AppHandle, mut inbox: mpsc::UnboundedReceiver<Ask>, test: Option<Test>, hotkey_failed: bool) {
    let testing = test.is_some();
    let (folder, fixed) = test.map_or_else(|| (dirs::config_dir().unwrap_or_default().join("Dost"), json!({})), |t| (t.folder, t.settings));
    let _ = tokio::fs::create_dir_all(&folder).await;
    let store = SettingsStore::new(&folder, if testing { None } else { system_vault() });
    let connections = ConnectionStore::new(&folder, if testing { None } else { system_vault() });
    let settings = RefCell::new(fix(store.load().await, &fixed));
    let counts = Rc::new(UsageStore::load(&folder).await);
    let counter = counts.clone();
    usage::listen(move |model, count| counter.count(&today(), model, &count));
    let saver = counts.clone();
    spawn_local(async move {
        loop {
            tokio::time::sleep(SAVE_USAGE).await;
            saver.save().await;
        }
    });
    let meeting_watch = Watch::default();
    let (post_watch, tell_post) = watcher();
    let (job_watch, tell_job) = watcher();
    let sync_file = SyncFile::new(&folder, if testing { None } else { system_vault() });
    // A test never writes in the documents of the person who runs it.
    let documents = dirs::document_dir().filter(|_| !testing).map_or_else(|| folder.join("Documents"), |place| place.join("Dost"));
    let dost = Rc::new_cyclic(|dost: &Weak<Dost>| {
        let there = dost.clone();
        let hear = move |news| {
            if let Some(dost) = there.upgrade() {
                dost.hear(news);
            }
        };
        let devices = Rc::new(Devices::new(sync_file, hear));
        Dost {
            app,
            later: Rc::new(Later::new(SharedList::new(ListStore::new(&folder, "later"), devices.clone()))),
            board: Board::new(devices.clone()),
            devices,
            sync_watch: Watch::default(),
            posts: Posts::open(&folder, tell_post),
            post_watch,
            jobs: Jobs::open(&folder, documents, Back { dost: dost.clone(), tell: Box::new(tell_job) }),
            job_watch,
            news: Cell::default(),
            meetings: open_meetings(dost.clone(), &folder, meeting_watch.clone()),
            meeting_watch,
            memory: Rc::new(Memory::new(MemoStore::new(&folder))),
            family: Family::open(&folder),
            folder,
            fixed,
            testing,
            store,
            connections,
            mcp_gate: Rc::default(), // It asks until the settings say more.
            settings,
            driver: Rc::new(make_driver()),
            usage: counts,
            chatting: RefCell::default(),
            chat_id: format!("chat-{}", rt::now_ms()),
            engine: RefCell::default(),
            dictation: RefCell::default(),
            copying: Cell::default(),
            screen: RefCell::default(),
            hiding: RefCell::default(),
            report: RefCell::default(),
            reply_reader: RefCell::default(),
            reader_comes: Cell::default(),
            drawing: RefCell::default(),
            closed: Cell::default(),
            guiding: Cell::default(),
            reading: Cell::new(HIDE_AFTER),
            secret: RefCell::default(),
        }
    });

    let paused = Rc::downgrade(&dost);
    dost.driver.on_takeover(move |what| {
        let Some(engine) = paused.upgrade().and_then(|dost| dost.engine.borrow().clone()) else { return };
        let why = if what == "mouse" { "Paused: you clicked" } else { "Paused: you changed the window" };
        spawn_local(async move { engine.pause(why).await });
    });

    dost.open_linkedin().await;
    dost.use_family();
    let family = dost.clone();
    spawn_local(async move {
        // What Sarvam did not delete the last time.
        let settings = family.settings.borrow().clone();
        family.family.clean(&settings).await;
    });
    dost.take_later(meet).await;
    let devices = dost.devices.clone();
    spawn_local(async move { devices.run().await });
    let meetings = dost.meetings.clone();
    spawn_local(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(60 * 60)).await;
            meetings.tidy();
        }
    });
    let mut first = true;
    while let Some(ask) = inbox.recv().await {
        let connected = matches!(ask, Ask::Connect(_));
        dost.clone().handle(ask);
        if connected && std::mem::take(&mut first) {
            if hotkey_failed {
                dost.show(&Event::Error(format!("Another program uses {HOTKEY}. Use the tray icon.")));
            }
            dost.start_engine().await;
            if dost.has_key() {
                dost.show_overlay();
                dost.hide_soon();
                dost.renew_start();
                // The user opened Dost. When the computer did, only the bird says hello. A test opens the window itself.
                if !testing && !std::env::args().any(|arg| arg == crate::QUIET) {
                    windows::open_app(&dost.app, "home");
                }
            } else {
                windows::open_app(&dost.app, "welcome");
            }
        }
    }
}

fn open_meetings(dost: Weak<Dost>, folder: &Path, watch: Watch) -> Rc<Meetings> {
    let settings = dost.clone();
    let settings = move || settings.upgrade().map(|dost| dost.settings.borrow().clone()).unwrap_or_default();
    Meetings::open(folder, settings, move |what| match what {
        Tell::Recorder(on) => {
            let Some(dost) = dost.upgrade() else { return };
            // The recorder says for which meeting its news is.
            let id = if on { dost.meetings.id() } else { String::new() };
            dost.tell_overlay(&json!({ "type": "recorder", "payload": id }));
            // The user sees all the time that the microphone is open.
            if on { dost.open_overlay() } else { dost.hide_soon() }
        }
        Tell::State(state) => {
            if let Some(watch) = &*watch.borrow() {
                let _ = watch.send(state);
            }
        }
    })
}

fn fix(settings: Settings, fixed: &Value) -> Settings {
    let Ok(mut all) = serde_json::to_value(&settings) else { return settings };
    if let (Some(all), Some(fixed)) = (all.as_object_mut(), fixed.as_object()) {
        all.extend(fixed.clone());
    }
    serde_json::from_value(all).unwrap_or(settings)
}

fn text(value: &Value, key: &str) -> String {
    value[key].as_str().unwrap_or_default().to_owned()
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
            windows::show_settings(&dost.app);
            let now = dost.settings.borrow().clone();
            Ok(now)
        })
    }

    /// Only a phone has calls.
    fn lacks(&self) -> &'static [&'static str] {
        &["callGuard"]
    }
}

impl Dost {
    fn has_key(&self) -> bool {
        !self.settings.borrow().api_key.is_empty()
    }

    /// Never waits, because the next mail can be the user who stops the work of this one.
    fn handle(self: Rc<Self>, ask: Ask) {
        let dictation = self.dictation.borrow().clone();
        if let Some(dictation) = dictation.as_ref().filter(|d| d.active()) {
            match &ask {
                // The shortcut and the main button stop, as they always do.
                Ask::Talk | Ask::Key(true) => return dictation.cancel(),
                Ask::Submit(_) | Ask::Hide => dictation.cancel(),
                Ask::MicFailed(message) => {
                    self.emit(Event::Error(message.clone()));
                    return dictation.cancel();
                }
                _ => {}
            }
        }
        let ask = match ask {
            Ask::Audio(pcm) if dictation.as_ref().is_some_and(|d| d.recording()) => {
                if let Some(dictation) = dictation {
                    dictation.audio(pcm);
                }
                return;
            }
            Ask::DictateKey(down) => {
                if let Some(dictation) = dictation {
                    self.dictate(dictation, down);
                }
                return;
            }
            #[cfg(target_os = "linux")]
            Ask::NoShortcut => {
                return self.show(&Event::Error(format!(
                    "This desktop does not give Dost a shortcut. In its settings, make one for the command \"Dost {}\", or use the tray icon.",
                    crate::TALK
                )));
            }
            Ask::Key(down) if self.settings.borrow().hold_to_talk && self.has_key() => {
                if let Some(engine) = self.engine.borrow().clone() {
                    if down {
                        self.open_overlay();
                    }
                    spawn_local(async move { if down { engine.hold().await } else { engine.release().await } });
                }
                return;
            }
            Ask::Key(true) => Ask::Talk,
            Ask::Key(false) => return,
            ask => ask,
        };
        let engine = self.engine.borrow().clone();
        match (ask, engine) {
            (Ask::Connect(channel), _) => {
                self.screen.replace(Some(channel));
                self.meetings.lost(); // The recorder was in the old page.
                self.show_mascot();
                windows::resize_overlay(&self.app, &self.settings.borrow().size);
            }
            (Ask::Audio(pcm), Some(engine)) => engine.audio(pcm),
            (Ask::Talk | Ask::Submit(_) | Ask::Type, _) if !self.has_key() => windows::open_app(&self.app, "welcome"),
            (Ask::Talk, Some(engine)) => {
                // After a close the old work can need a moment to end. This press begins something new.
                let fresh = self.closed.get();
                self.open_overlay();
                spawn_local(async move {
                    if fresh {
                        engine.stop().await;
                    }
                    engine.talk().await
                });
            }
            (Ask::Type, _) => {
                self.open_overlay();
                self.hide_soon();
                windows::let_type(&self.app, true);
                self.tell_overlay(&json!({ "type": "type", "payload": null }));
            }
            (Ask::Submit(text), Some(engine)) => {
                self.closed.set(false);
                spawn_local(async move { engine.typed(&text).await });
            }
            (Ask::MicFailed(message), Some(engine)) => {
                engine.stop_listening();
                self.emit(Event::Error(message));
            }
            (Ask::Secret(value), _) => {
                if let Some(reply) = self.secret.take() {
                    let _ = reply.send(value);
                }
            }
            (Ask::Press(answer), Some(engine)) => engine.press(Answer::parse(&answer)),
            (Ask::OpenSource(address), _) => {
                let Some(url) = url::Url::parse(&address).ok().filter(is_public) else { return };
                spawn_local(async move {
                    if let Err(error) = Computer(self.clone()).open_external(url).await {
                        self.emit(Event::Error(error.to_string()));
                    }
                });
            }
            (Ask::RemoveLater(id), Some(engine)) => {
                spawn_local(async move {
                    if let Err(error) = engine.remove_later(&id).await {
                        self.emit(Event::Error(error.to_string()));
                    }
                });
            }
            (Ask::ChangeList(change), Some(engine)) => {
                self.closed.set(false);
                spawn_local(async move { engine.change_list(&change).await });
            }
            (Ask::CompareBills(value, reply), Some(engine)) => {
                spawn_local(async move {
                    let bills = serde_json::from_value(value["bills"].clone()).map_err(|e| e.to_string());
                    reply.send(match bills {
                        Ok(bills) => Ok(json!(engine.compare_bills(&bills, value["anyway"] == true).await)),
                        Err(error) => Err(error),
                    })
                });
            }
            (Ask::ReadBill(file, reply), Some(engine)) => {
                spawn_local(async move {
                    match engine.read_paper(&file).await {
                        Ok((paper, words)) => {
                            // The window shows the values at once, and does not wait for the voice.
                            let _ = reply.send(Ok(json!({ "paper": paper, "form": paper.has_form(), "words": words })));
                            self.open_overlay();
                            engine.announce(&words).await;
                        }
                        Err(error) => {
                            let _ = reply.send(Err(error.to_string()));
                        }
                    }
                });
            }
            (Ask::SaveReminder(bill, reply), Some(engine)) => {
                spawn_local(async move {
                    let kind = serde_json::from_value(bill["kind"].clone()).unwrap_or_default();
                    let saved = engine.remind_paper(kind, &text(&bill, "issuer"), &text(&bill, "detail"), &text(&bill, "date")).await;
                    reply.send(saved.map(|task| json!(task)).map_err(|e| e.to_string()))
                });
            }
            (Ask::DictationDone, _) => {
                self.copying.set(false);
                windows::let_type(&self.app, false);
                self.hide_soon();
            }
            (Ask::Hide, engine) => {
                self.closed.set(true);
                self.copying.set(false);
                self.news.set(false);
                self.tell_overlay(&json!({ "type": "dictated", "payload": null }));
                self.tell_overlay(&json!({ "type": "job", "payload": null }));
                self.hiding.borrow().cancel();
                // While the microphone is open for a meeting, the user must see that.
                if !self.meetings.recording() {
                    windows::hide_overlay(&self.app);
                }
                self.drawing.borrow().cancel();
                windows::hide_drawing(&self.app);
                windows::let_type(&self.app, false);
                if let Some(reply) = self.secret.take() {
                    let _ = reply.send(None);
                }
                if let Some(engine) = engine {
                    engine.stop_listening();
                    spawn_local(async move { engine.stop().await });
                }
            }
            // The key itself never goes back to a window. The page only learns if there is one.
            (Ask::Settings(reply), _) => {
                let mut settings = json!(Settings { api_key: String::new(), ..self.settings.borrow().clone() });
                settings["apiKey"] = "".into();
                settings["hasKey"] = self.has_key().into();
                settings["hotkey"] = HOTKEY.into();
                settings["system"] = std::env::consts::OS.into();
                settings["languages"] = json!(LANGUAGES);
                settings["voices"] = json!(voices());
                let _ = reply.send(settings);
            }
            (Ask::Save(change, reply), _) => {
                spawn_local(async move { reply.send(self.save(&change).await.map_err(|e| e.to_string())) });
            }
            (Ask::Memory(change, reply), _) => {
                spawn_local(async move { reply.send(self.memory.change(&change).await.map(|list| json!(list)).map_err(|e| e.to_string())) });
            }
            (Ask::Connections(change, reply), _) => {
                spawn_local(async move { reply.send(self.connect(&change).await.map_err(|e| e.to_string())) });
            }
            (Ask::BillValues(file, reply), _) => {
                spawn_local(async move {
                    let settings = self.settings.borrow().clone();
                    let paper = read_paper(&settings, &file, &settings.language, Pace::default()).await;
                    reply.send(paper.map(|paper| json!(paper)).map_err(|e| e.to_string()))
                });
            }
            (Ask::ReadRecording(file, reply), _) => {
                spawn_local(async move {
                    let settings = self.settings.borrow().clone();
                    reply.send(write_note(&settings, &file, recording::PACE).await.map(|note| json!(note)).map_err(|e| e.to_string()))
                });
            }
            (Ask::Voice(wanted, reply), _) => {
                let _ = reply.send(self.with(&wanted).voice_shown());
            }
            (Ask::Sample(wanted, reply), _) => {
                spawn_local(async move { reply.send(self.sample(&wanted).await.map_err(|e| e.to_string())) });
            }
            (Ask::Family(change, reply), engine) => {
                if let Some(engine) = engine.filter(|_| change["do"] == "ask") {
                    engine.quiet(); // Dost does not take the sentence for a request, and its own voice is not in the recording.
                }
                spawn_local(async move { reply.send(self.change_family(&change).await.map_err(|e| e.to_string())) });
            }
            (Ask::FamilySound(sound, reply), _) => {
                spawn_local(async move {
                    let settings = self.settings.borrow().clone();
                    let made = self.family.enrol(&settings, &sound).await;
                    reply.send(made.map(|()| self.family.state(&settings)).map_err(|e| e.to_string()))
                });
            }
            (Ask::Report(reply), _) => {
                let _ = reply.send(self.report.borrow().text(&screen::displays(&self.app), &self.settings.borrow()));
            }
            (Ask::ReplyReader(model, reply), _) => {
                spawn_local(async move {
                    let comes = self.reader_comes.get().filter(|_| model == readers::INSIDE);
                    let chosen = Settings { reply_reader: model, ..self.settings.borrow().clone() };
                    // One real answer is the only proof that it runs.
                    let runs = comes.is_none() && {
                        self.open_reply_reader(&chosen).await;
                        readers::wake();
                        readers::read_reply(&chosen, Some(&self.reader()), "Should I go ahead?", "haan").await.is_some()
                    };
                    let file = self.folder.join(reply::FILE);
                    reply.send(json!({ "runs": runs, "riskCheck": chosen.allows(Model::Prism), "file": file, "comes": comes }))
                });
            }
            (Ask::Home(reply), _) => {
                spawn_local(async move { reply.send(self.home().await.map_err(|e| e.to_string())) });
            }
            (Ask::Chat(lines, channel, reply), _) => {
                let stop = Signal::new();
                self.chatting.replace(stop.clone()).cancel();
                spawn_local(async move {
                    let settings = self.settings.borrow().clone();
                    let system = conversation(&settings, local(rt::now_ms()));
                    let show = |words| {
                        let _ = channel.send(words);
                    };
                    let result = match converse(&settings, &system, &lines, &stop, &self.chat_id, show).await {
                        Err(Error::Aborted) => Ok(()), // The words that are there stay.
                        result => result.map_err(|e| e.to_string()),
                    };
                    reply.send(result)
                });
            }
            (Ask::ChatStop, _) => self.chatting.borrow().cancel(),
            (Ask::Meeting(change, reply), _) => {
                let _ = reply.send(self.meeting(&change).map_err(|e| e.to_string()));
            }
            (Ask::MeetingSound(piece), _) => self.meetings.sound(&piece),
            (Ask::MeetingFile(file, reply), _) => {
                let _ = reply.send(self.meetings.import(&file).map(Value::from).map_err(|e| e.to_string()));
            }
            (Ask::MeetingWatch(channel), _) => {
                let _ = channel.send(self.meetings.state());
                self.meeting_watch.replace(Some(channel));
            }
            (Ask::MeetingNotes(transcript, reply), _) => {
                spawn_local(async move {
                    let settings = self.settings.borrow().clone();
                    let work = async { write_notes(&settings, &serde_json::from_value(transcript)?, &Signal::new()).await };
                    reply.send(work.await.map(|notes| json!(notes)).map_err(|e| e.to_string()))
                });
            }
            (Ask::Post(change, reply), _) => {
                spawn_local(async move { reply.send(self.post(&change).await.map_err(|e| e.to_string())) });
            }
            (Ask::PostFile(name, bytes, reply), _) => {
                let _ = reply.send(self.posts.attach(&name, &bytes).map(Value::from).map_err(|e| e.to_string()));
            }
            (Ask::PostMedia(reply), _) => {
                let _ = reply.send(self.posts.file().map_err(|e| e.to_string()));
            }
            (Ask::PostWatch(channel), _) => {
                let _ = channel.send(self.posts.state());
                self.post_watch.replace(Some(channel));
            }
            (Ask::Job(change, reply), _) => {
                let _ = reply.send(self.job(&change).map_err(|e| e.to_string()));
            }
            (Ask::JobWatch(channel), _) => {
                let _ = channel.send(self.jobs.state());
                self.job_watch.replace(Some(channel));
            }
            (Ask::Sync(change, reply), _) => {
                spawn_local(async move { reply.send(self.sync(&change).await.map_err(|e| e.to_string())) });
            }
            (Ask::SyncWatch(channel), _) => {
                self.sync_watch.replace(Some(channel));
                self.tell_sync(&self.devices.chats_for_page());
            }
            (Ask::Glide(id, places), _) => {
                spawn_local(async move {
                    for (x, y) in &places {
                        windows::point_at(&self.app, &json!({ "x": x - 40, "y": y - 20, "width": 80, "height": 40 }), (*x, *y)).await;
                        windows::pulse(&self.app);
                    }
                    if places.is_empty() {
                        windows::hide_cursor(&self.app);
                    }
                    testing::answer(&json!({ "id": id, "ok": true }));
                });
            }
            (Ask::Drive(id, name), _) => {
                spawn_local(async move {
                    testing::answer(&match self.driver.call(&name, json!({})).await {
                        Ok(result) => json!({ "id": id, "ok": true, "result": result }),
                        Err(error) => json!({ "id": id, "ok": false, "error": error.to_string() }),
                    });
                });
            }
            #[cfg(target_os = "linux")]
            (Ask::NoShortcut, _) => {}
            (Ask::Key(_) | Ask::DictateKey(_), _) | (_, None) => {} // Dost still starts.
        }
    }

    /// The shortcut for dictation. Its words go from the microphone to the field, and never to the engine.
    fn dictate(self: &Rc<Self>, dictation: Rc<Dictation>, down: bool) {
        if !down {
            spawn_local(async move { dictation.release().await });
            return;
        }
        if !self.settings.borrow().dictation {
            return;
        }
        if !self.has_key() {
            return windows::open_app(&self.app, "welcome");
        }
        if !self.settings.borrow().dictation || dictation.active() {
            return;
        }
        let engine = self.engine.borrow().clone();
        let Some(engine) = engine else { return };
        if engine.busy() {
            return self.emit(Event::Error("Dost is working. Stop it first, then dictate.".into()));
        }
        engine.quiet();
        self.open_overlay();
        dictation.press();
    }

    /// Takes the shortcut for dictation, or gives it back. A program that has it already must not stop Dost.
    fn set_dictation_key(&self) {
        // Tests run many copies of the app, and only one of them can have the key.
        if self.testing {
            return;
        }
        // There the desktop hears it: see `hear_shortcuts` in main.rs.
        #[cfg(target_os = "linux")]
        if dost_driver::is_wayland() {
            return;
        }
        let wanted = self.settings.borrow().dictation;
        let keys = self.app.global_shortcut();
        if wanted == keys.is_registered(DICTATE) {
            return;
        }
        let changed = if wanted { keys.register(DICTATE) } else { keys.unregister(DICTATE) };
        if wanted && changed.is_err() {
            self.show(&Event::Error(format!("Another program uses {DICTATE}, so Dost cannot dictate with it.")));
        }
    }

    /// Opens the file for the model inside Dost. It takes about 400 MB of memory, so only when the user wants this model.
    async fn open_reply_reader(&self, settings: &Settings) {
        let file = self.folder.join(reply::FILE);
        if settings.reply_reader != readers::INSIDE || self.reply_reader.borrow().is_some() || !file.is_file() {
            return;
        }
        if let Ok(Ok(reader)) = spawn_blocking(move || ReplyReader::open(&file)).await {
            self.reply_reader.replace(Some(Arc::new(reader)));
        }
    }

    /// Gets the file of that model once, for somebody who uses the model. Until it is there, Prism reads alone.
    async fn get_reply_reader(&self, settings: &Settings) {
        let address = if self.testing { self.fixed["readerUrl"].as_str() } else { Some(reply::ADDRESS) };
        let wanted = settings.reply_reader == readers::INSIDE && settings.allows(Model::Prism) && self.has_key();
        let Some(address) = address.filter(|_| wanted && self.reader_comes.get().is_none()) else { return };
        if self.folder.join(reply::FILE).exists() || reply::metered() {
            return;
        }
        self.reader_comes.set(Some(0));
        if reply::fetch(address, reply::MARK, &self.folder, |percent| self.reader_comes.set(Some(percent))).await.is_ok() {
            let now = self.settings.borrow().clone();
            self.open_reply_reader(&now).await;
        }
        self.reader_comes.set(None);
    }

    fn reader(self: &Rc<Self>) -> readers::Reader {
        let dost = self.clone();
        Rc::new(move |question, reply| {
            let reader = dost.reply_reader.borrow().clone();
            Box::pin(async move { spawn_blocking(move || reader?.read(&question, &reply).ok()).await.ok()? })
        })
    }

    async fn start_engine(self: &Rc<Self>) {
        let old = self.engine.borrow_mut().take();
        let mut waiting = Vec::new();
        if let Some(old) = old {
            old.close().await;
            waiting.extend(old.list().into_iter().map(|task| task.task));
        }
        if let Some(old) = self.dictation.take() {
            old.cancel();
        }
        let dost = self.clone();
        let emit: Emit = Rc::new(move |event| dost.emit(event));
        self.dictation.replace(Some(Dictation::new(self.settings.borrow().clone(), self.driver.clone(), emit.clone())));
        self.set_dictation_key();
        self.mcp_gate.set(self.settings.borrow().mcp_gate.as_str().into());
        let mut hands = Desktop::new(self.driver.clone(), Computer(self.clone())).hands(&self.settings.borrow());
        // Without a connection there is no tool, and nothing goes to GitHub.
        if let Some(github) = self.github().await {
            hands.tools.extend(github_tools(&Rc::new(github)));
        }
        hands.tools.push(setting_tool(Rc::new(Own(Rc::downgrade(self)))));
        let app = self.app.clone();
        hands.tools.extend(post_tools(&self.posts, move || windows::open_app(&app, "work")));
        if self.settings.borrow().background_jobs {
            let dost = Rc::downgrade(self);
            hands.tools.push(job_tool(&self.jobs, move |request| dost.upgrade().map(|dost| dost.order(request, "")).unwrap_or_default()));
        }
        let engine = Engine::new(self.settings.borrow().clone(), hands, self.later.clone(), self.memory.clone(), emit);
        engine.set_reader(self.reader());
        if self.settings.borrow().reply_reader != readers::INSIDE {
            self.reply_reader.take();
        }
        let dost = self.clone();
        spawn_local(async move {
            let settings = dost.settings.borrow().clone();
            dost.open_reply_reader(&settings).await;
            dost.get_reply_reader(&settings).await;
        });
        self.engine.replace(Some(engine.clone()));
        engine.keep_list(waiting); // A change in the settings does not lose what the user still wants.
        engine.start().await;
        if self.has_key() {
            self.jobs.wake();
        }
    }

    // ---------------------------------------------------------------- the other devices

    /// News from the other devices. It changes lists and pages. It starts no task, and it answers a question here only by taking it away.
    fn hear(self: &Rc<Self>, news: sync::News) {
        match news {
            sync::News::State => {
                self.board.jobs(&self.jobs.state()); // A new link knows nothing about them.
                self.tell_sync(&[]);
                let dost = self.clone();
                spawn_local(async move { dost.take_later(meet).await });
            }
            sync::News::Things(things) | sync::News::Unlinked(things) => {
                self.tell_sync(&things);
                if things.iter().any(|thing| thing.kind == Kind::Reminder) {
                    let dost = self.clone();
                    spawn_local(async move { dost.take_later(|devices, list| Ok(apply(devices, list, &things))).await });
                }
            }
        }
    }

    async fn take_later(self: &Rc<Self>, change: impl FnOnce(&Devices, Vec<Task>) -> Result<Vec<Task>>) {
        let changed = async {
            self.later.set(|list| change(&self.devices, list)).await?;
            self.later.list().await
        };
        match changed.await {
            Ok(list) => self.show(&Event::Later(list)),
            Err(error) => self.show(&Event::Error(error.to_string())),
        }
    }

    /// The page gets the state, the tasks of the other devices, and the chats that changed.
    fn tell_sync(&self, things: &[Thing]) {
        let mut state = self.devices.state();
        // What the settings suggest as the name of this device.
        state["name"] = std::env::var("COMPUTERNAME").unwrap_or_default().into();
        let chats = things.iter().filter(|thing| thing.kind == Kind::Chat).map(|chat| json!({ "id": chat.id, "gone": chat.gone, "body": chat.body }));
        if let Some(watch) = &*self.sync_watch.borrow() {
            let _ = watch.send(json!({ "state": state, "tasks": self.board.others(), "chats": chats.collect::<Vec<_>>() }));
        }
    }

    async fn sync(self: &Rc<Self>, change: &Value) -> Result<Value> {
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

    /// A job with the limit and the worker of the settings.
    fn order(&self, request: String, facts: &str) -> (Order, String) {
        let settings = self.settings.borrow();
        let most = settings.job_limit.clamp(1.0, 50.0);
        (Order { request: request.trim().to_owned(), facts: facts.trim().to_owned(), most, ..Order::default() }, settings.job_worker.clone())
    }

    fn job(self: &Rc<Self>, change: &Value) -> Result<Value> {
        let id = text(change, "id");
        let what = text(change, "do");
        if matches!(what.as_str(), "open" | "show" | "seen") {
            self.news.set(false);
            self.hide_soon();
        }
        match what.as_str() {
            "start" => {
                if !self.settings.borrow().background_jobs {
                    return Err(Error::new("Background jobs are off in Dost settings."));
                }
                let (order, worker) = self.order(text(change, "request"), &text(change, "facts"));
                return self.jobs.start(order, &worker).map(Value::from);
            }
            "cancel" => self.jobs.cancel(&id)?,
            "again" => self.jobs.again(&id)?,
            "remove" => self.jobs.remove(&id)?,
            "open" => {
                let file = self.jobs.pdf(&id)?;
                // A test only wants to know which file it is.
                if !self.testing {
                    self.app.opener().open_path(file.to_string_lossy(), None::<&str>).map_err(|e| Error::new(e.to_string()))?;
                }
                return Ok(json!(file));
            }
            "show" => windows::open_app(&self.app, "work"),
            _ => {}
        }
        Ok(Value::Null)
    }

    fn open_github(&self, repo: Repo, token: String) -> Result<Github> {
        // A test has an imitation of GitHub. The real token goes only to GitHub.
        let url = self.fixed["githubUrl"].as_str().filter(|_| self.testing).unwrap_or(GITHUB);
        Github::new(url, repo, token, self.mcp_gate.clone())
    }

    async fn github(&self) -> Option<Github> {
        let saved = self.connections.github().await?;
        self.open_github(Repo::parse(&saved.repo).ok()?, saved.token).ok()
    }

    /// Opens the account of the user for posts, or closes it. No request goes out here.
    async fn open_linkedin(&self) {
        // A test has an imitation of LinkedIn. The real token goes only to LinkedIn.
        let base = self.fixed["linkedinUrl"].as_str().filter(|_| self.testing).unwrap_or(LINKEDIN);
        let saved = self.connections.linkedin().await;
        self.posts.connect(saved.map(|(account, token)| LinkedIn::new(base, token, account)));
    }

    async fn post(self: &Rc<Self>, change: &Value) -> Result<Value> {
        let posts = &self.posts;
        match text(change, "do").as_str() {
            "write" => {
                let settings = self.settings.borrow().clone();
                let written = write_post(&settings, &text(change, "wish"), &text(&posts.state(), "text"), &Signal::new()).await?;
                posts.write(&written.text)?;
                return Ok(json!(written.check));
            }
            "type" => posts.typed(&text(change, "text"))?,
            // An answer from the chat. The user can go back to the draft before it.
            "take" => posts.write(&text(change, "text"))?,
            "audience" => posts.choose_audience(serde_json::from_value(change["audience"].clone())?)?,
            "undo" => posts.undo()?,
            "detach" => posts.detach()?,
            "clear" => posts.clear()?,
            "found" => posts.found(change["there"] == true)?,
            "look" => return Ok(json!(posts.exact()?)),
            // The page sends back the whole post that the user saw, and only that can go out.
            "post" => return posts.publish(&serde_json::from_value(change["seen"].clone())?, &Signal::new()).await.map(Value::from),
            "stop" => posts.cancel(),
            _ => {}
        }
        Ok(Value::Null)
    }

    /// The answer says what is connected, without the token.
    async fn connect(self: &Rc<Self>, change: &Value) -> Result<Value> {
        if change["linkedinOff"] == true {
            self.connections.disconnect_linkedin().await?;
            self.open_linkedin().await;
        } else if let Some(token) = change["linkedin"].as_str().map(str::trim) {
            check_linkedin(token)?;
            let base = self.fixed["linkedinUrl"].as_str().filter(|_| self.testing).unwrap_or(LINKEDIN);
            let nobody = Account { id: String::new(), name: String::new() };
            let account = LinkedIn::new(base, token.to_owned(), nobody).who().await?;
            self.connections.connect_linkedin(&account, token).await?;
            self.open_linkedin().await;
        } else if change["disconnect"] == true {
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
        let linkedin = self.connections.linkedin().await.map(|(account, _)| account.name);
        Ok(json!({ "github": github, "linkedin": linkedin, "requests": self.mcp_gate.seen() }))
    }

    async fn save(self: &Rc<Self>, change: &Value) -> Result<()> {
        if self.take_in(change).await? {
            self.start_engine().await;
        }
        Ok(())
    }

    /// Saves a change, and does all that belongs to it but the new engine. True when one is needed.
    async fn take_in(self: &Rc<Self>, change: &Value) -> Result<bool> {
        let saved = self.store.save(change).await?;
        let start_with_computer = saved.start_with_computer;
        let old = self.settings.replace(fix(saved, &self.fixed));
        self.use_family();
        let engine = self.engine.borrow().clone().filter(|_| old.only_tone_changed(&self.settings.borrow()));
        if let Some(engine) = engine {
            engine.restyle(&self.settings.borrow());
            return Ok(false);
        }
        if !self.settings.borrow().background_jobs {
            self.jobs.stop();
        }
        // Only the installed program starts with the computer, not a build that somebody works on.
        if !tauri::is_dev() && !self.testing {
            let start = self.app.autolaunch();
            let _ = if start_with_computer { start.enable() } else { start.disable() };
        }
        self.show_mascot();
        let size = self.settings.borrow().size.clone();
        windows::resize_overlay(&self.app, &size);
        if size != old.size && self.has_key() {
            // The user sees the new size at once.
            self.open_overlay();
            self.hide_soon();
        }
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
            let listens = engine.listening();
            drop(engine);
            dost.start_engine().await;
            let Some(engine) = dost.engine.borrow().clone() else { return };
            if listens {
                engine.listen().await;
            }
            if goes_on {
                engine.change_list(&json!({ "start": true })).await;
            }
        });
    }

    /// The entry that starts Dost with the computer can be from a version that did not say so.
    fn renew_start(&self) {
        let start = self.app.autolaunch();
        if !tauri::is_dev() && !self.testing && start.is_enabled().unwrap_or(false) {
            let _ = start.enable();
        }
    }

    async fn home(&self) -> Result<Value> {
        let tasks = self.later.list().await?;
        let waiting = self.engine.borrow().as_ref().map(|engine| engine.list()).unwrap_or_default();
        Ok(json!({ "today": today(), "days": self.usage.show(), "tasks": tasks, "waiting": waiting, "pricesFrom": usage::PRICES_FROM }))
    }

    /// Counts for the dashboard what the user asked and what Dost did, without the words.
    fn note(&self, event: &Event) {
        match event {
            Event::User(text) => self.usage.change(&today(), |day| {
                day.asked += 1;
                day.words += text.split_whitespace().count() as u64;
            }),
            Event::Step(step) if step.state == StepState::Done => self.usage.change(&today(), |day| day.steps += 1),
            _ => {}
        }
    }

    fn meeting(&self, change: &Value) -> Result<Value> {
        let (what, id, why) = (text(change, "do"), text(change, "id"), text(change, "why"));
        match what.as_str() {
            // The recorder of a meeting that the user deleted. There can be a new one already.
            "began" | "failed" | "ended" if id != self.meetings.id() => {}
            "start" => return self.meetings.start().map(Value::from),
            "began" => self.meetings.began(),
            "failed" => self.meetings.failed(&why),
            "stop" => self.meetings.stop(),
            "ended" => self.meetings.ended(change["pieces"].as_u64().unwrap_or_default() as u32, &why),
            "delete" => self.meetings.discard(),
            "again" => self.meetings.again(),
            "taken" => self.meetings.taken(&id),
            _ => {}
        }
        Ok(Value::Null)
    }

    /// Which voice says the answers now. True when that changed.
    fn use_family(&self) -> bool {
        let family = self.family.in_use(&self.settings.borrow());
        let old = std::mem::replace(&mut self.settings.borrow_mut().family, family.clone());
        old != family
    }

    async fn change_family(&self, change: &Value) -> Result<Value> {
        let what = text(change, "do");
        let done = match what.as_str() {
            "ask" => return Ok(json!({ "sentence": self.family.ask(&text(change, "language"))? })),
            "on" | "off" => self.family.turn(what == "on"),
            "away" => self.family.take_away(),
            _ => Ok(()),
        };
        if self.use_family() {
            self.show_mascot();
            // Not a new engine: that closes the microphone, forgets the talk, and hears nothing while it starts.
            let engine = self.engine.borrow().clone();
            if let Some(engine) = engine {
                engine.restyle(&self.settings.borrow().clone());
            }
        }
        let settings = self.settings.borrow().clone();
        if what == "away" {
            self.family.clean(&settings).await;
        }
        done?;
        Ok(self.family.state(&settings))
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

    fn show_mascot(&self) {
        let settings = self.settings.borrow();
        let look = json!({ "id": settings.mascot, "custom": settings.custom, "family": !settings.family.is_empty() });
        self.tell_overlay(&json!({ "type": "mascot", "payload": look }));
    }

    async fn sample(&self, wanted: &Value) -> Result<Vec<u8>> {
        let spoken_replies = wanted["spokenReplies"] == true;
        let mut settings = Settings { spoken_replies, ..self.with(wanted) };
        let key = text(wanted, "apiKey");
        if !key.is_empty() {
            settings.api_key = key;
        }
        let (words, hint) = sample(&settings.language).ok_or_else(|| Error::new("Sarvam has no voice for this language yet."))?;
        let mut speech = if wanted["family"] == true {
            settings.family = self.family.voice(&settings).ok_or_else(|| Error::new("There is no such voice."))?;
            open_family(&settings, words, hint).await?
        } else {
            open_speech(&settings, words, hint).await?
        };
        let mut pcm = Vec::new();
        while let Some(block) = speech.next().await? {
            pcm.extend(block);
        }
        Ok(pcm)
    }

    // ---------------------------------------------------------------- the floating window

    fn show(&self, event: &Event) {
        let body = match event {
            Event::Voice { id, block } => {
                let mut bytes = Vec::with_capacity(block.len() + 4);
                bytes.extend(id.to_le_bytes());
                bytes.extend(block);
                InvokeResponseBody::Raw(bytes)
            }
            Event::Hush => InvokeResponseBody::Json(r#"{"type":"voice","payload":{"stop":true}}"#.into()),
            Event::Soft(on) => InvokeResponseBody::Json(json!({ "type": "voice", "payload": { "soft": on } }).to_string()),
            event => match serde_json::to_string(event) {
                Ok(json) => InvokeResponseBody::Json(json),
                Err(_) => return,
            },
        };
        if let Some(screen) = &*self.screen.borrow() {
            let _ = screen.send(body);
        }
    }

    fn tell_overlay(&self, message: &Value) {
        if let Some(screen) = &*self.screen.borrow() {
            let _ = screen.send(InvokeResponseBody::Json(message.to_string()));
        }
    }

    fn emit(self: &Rc<Self>, event: Event) {
        self.show(&event);
        self.note(&event);
        self.board.see(&event);
        self.report.borrow_mut().add(&event);
        if let Event::Guide(card) = &event {
            self.guiding.set(card.is_some());
        }
        match &event {
            Event::Dictated(card) => self.copying.set(card.is_some()),
            Event::User(_) => self.copying.set(false),
            _ => {}
        }
        // Dost uses the mouse and the keyboard only in the state "thinking". New words alone end nothing: they can be a question in between.
        // In a lesson the state is "guiding": the driver refuses to act, and the clicks of the user pause nothing.
        match &event {
            Event::State(state) => self.driver.watch(*state == "thinking"),
            Event::Halt => self.driver.watch(false),
            _ => {}
        }
        // Its own cursor is there only while it works. A stop already dropped the move, so nothing shows it again.
        if matches!(&event, Event::Halt) || matches!(&event, Event::State(state) if *state != "thinking") {
            windows::hide_cursor(&self.app);
        }
        match &event {
            // Slow readers need about a second for ten letters.
            Event::Dost(text) | Event::Error(text) => self.reading.set(HIDE_AFTER.max(Duration::from_millis(100 * text.chars().count() as u64))),
            Event::User(_) => self.reading.set(HIDE_AFTER),
            _ => {}
        }
        match event {
            Event::Due(task) => {
                self.open_overlay();
                let _ = self.app.notification().builder().title("Dost: it is time").body(task).silent().show();
            }
            Event::State("idle") | Event::Listening(false) => self.hide_soon(),
            Event::State(_)
            | Event::Listening(true)
            | Event::User(_)
            | Event::Ask(Some(_))
            | Event::Guide(Some(_))
            | Event::Dictated(Some(_))
            | Event::Dost(_)
            | Event::Error(_) => self.show_overlay(),
            _ => {}
        }
    }

    /// For what the user starts, and for a saved task whose time has come.
    fn open_overlay(&self) {
        self.closed.set(false);
        self.show_overlay();
    }

    fn show_overlay(&self) {
        if self.closed.get() {
            return;
        }
        self.hiding.borrow().cancel();
        windows::show_overlay(&self.app);
    }

    fn hide_soon(self: &Rc<Self>) {
        let stop = Signal::new();
        self.hiding.replace(stop.clone()).cancel();
        let dost = self.clone();
        let reading = if self.news.get() { NEWS } else { self.reading.get() };
        spawn_local(async move {
            tokio::select! {
                () = stop.cancelled() => return,
                () = tokio::time::sleep(reading) => {}
            }
            let listening = dost.engine.borrow().as_ref().is_some_and(|e| e.listening());
            if !listening && !dost.meetings.recording() && !dost.guiding.get() && !dost.copying.get() && !windows::is_typing(&dost.app) {
                windows::hide_overlay(&dost.app);
            }
        });
    }
}

/// What the app does for the agent.
struct Computer(Rc<Dost>);

impl Computer {
    /// A test gets an empty picture and not the screen of the person who runs it.
    async fn window(&self, area: &Value) -> Result<Shot> {
        let area = eyes::numbers(area);
        if self.0.testing {
            // By the place on the screen, so that a part of a picture is the same as a picture of that part.
            let picture = image::RgbImage::from_fn(area[2] as u32, area[3] as u32, |x, _| image::Rgb([(x as i32 + area[0]).rem_euclid(256) as u8; 3]));
            return Ok(Shot { picture, left: area[0], top: area[1] });
        }
        screen::window(&self.0.app, area).await
    }
}

impl World for Computer {
    fn open_external(&self, url: url::Url) -> LocalBoxFuture<'_, Result<()>> {
        Box::pin(async move {
            if self.0.testing {
                return self.0.driver.call("website", json!({ "url": url.as_str() })).await.map(drop);
            }
            self.0.app.opener().open_url(url, None::<&str>).map_err(|e| Error::new(e.to_string()))
        })
    }

    fn open_folder(&self, name: String) -> LocalBoxFuture<'_, Result<()>> {
        Box::pin(async move {
            let path = self.0.app.path();
            let folder = match name.as_str() {
                "home" => path.home_dir(),
                "desktop" => path.desktop_dir(),
                "documents" => path.document_dir(),
                "downloads" => path.download_dir(),
                "pictures" => path.picture_dir(),
                "music" => path.audio_dir(),
                _ => path.video_dir(),
            };
            let folder = folder.map_err(|e| Error::new(e.to_string()))?;
            self.0.app.opener().open_path(folder.to_string_lossy(), None::<&str>).map_err(|e| Error::new(e.to_string()))
        })
    }

    fn look(&self, question: String) -> LocalBoxFuture<'_, Result<String>> {
        Box::pin(async move {
            let settings = self.0.settings.borrow().clone();
            settings.need(Model::Gemma)?;
            let picture = screen::picture(&self.0.app).await?;
            look(&settings, &picture, &question).await
        })
    }

    fn look_at(&self, area: Value, question: String) -> LocalBoxFuture<'_, Result<String>> {
        Box::pin(async move {
            let settings = self.0.settings.borrow().clone();
            settings.need(Model::Gemma)?;
            look(&settings, &shots::for_model(self.window(&area).await?.picture.into())?, &question).await
        })
    }

    fn scene(&self, area: Value, known: Vec<u8>) -> LocalBoxFuture<'_, Result<Seen>> {
        Box::pin(async move {
            let settings = self.0.settings.borrow().clone();
            settings.need(Model::Gemma)?;
            let shot = match shots::again(eyes::numbers(&area)) {
                Some(shot) => shot,
                None => part(PICTURE, self.window(&area)).await?,
            };
            eyes::scene(&settings, shot, &known).await
        })
    }

    fn find(&self, area: Value, targets: Vec<String>) -> LocalBoxFuture<'_, Result<Sight>> {
        Box::pin(async move {
            let settings = self.0.settings.borrow().clone();
            settings.need(Model::Gemma)?;
            eyes::find(&settings, part(PICTURE, self.window(&area)).await?, &targets).await
        })
    }

    fn glance(&self, area: Value) -> LocalBoxFuture<'_, Result<Vec<u8>>> {
        Box::pin(async move {
            let shot = self.window(&area).await?;
            let small = eyes::tiny(&shot.picture);
            shots::keep(eyes::numbers(&area), shot);
            Ok(small)
        })
    }

    fn let_through(&self, on: bool) {
        windows::let_through(&self.0.app, on);
    }

    fn reads_web(&self) -> bool {
        !self.0.testing || testing::web().is_some()
    }

    fn read_web(&self, url: url::Url) -> LocalBoxFuture<'_, Result<Value>> {
        Box::pin(async move { reader::read(&self.0.app, url).await.map_err(Error::new) })
    }

    fn ask_secret(&self, place: String) -> LocalBoxFuture<'_, Result<Option<String>>> {
        Box::pin(async move {
            /// Closes the field also when a stop drops this work.
            struct Close<'a>(&'a Dost);
            impl Drop for Close<'_> {
                fn drop(&mut self) {
                    self.0.secret.take();
                    self.0.tell_overlay(&json!({ "type": "secret", "payload": null }));
                }
            }
            let (reply, answer) = oneshot::channel();
            self.0.secret.replace(Some(reply));
            let _close = Close(&self.0);
            self.0.show_overlay();
            self.0.tell_overlay(&json!({ "type": "secret", "payload": place }));
            Ok(answer.await.ok().flatten().filter(|value| !value.is_empty()))
        })
    }

    fn ring(&self, area: Value, tip: (i32, i32)) -> LocalBoxFuture<'_, ()> {
        Box::pin(async move { windows::point_at(&self.0.app, &area, tip).await })
    }

    fn draw(&self, drawing: Option<Drawing>) -> LocalBoxFuture<'_, Result<()>> {
        Box::pin(async move {
            self.0.drawing.replace(Signal::new()).cancel();
            let Some(drawing) = drawing else {
                windows::hide_drawing(&self.0.app);
                return Ok(());
            };
            let end = self.0.drawing.borrow().clone();
            let (app, time) = (self.0.app.clone(), Duration::from_secs(drawing.seconds));
            if !windows::draw(&app, &drawing).await {
                return Err(Error::new("Dost could not open the window for the drawing."));
            }
            spawn_local(async move {
                tokio::select! {
                    () = end.cancelled() => {}
                    () = tokio::time::sleep(time) => windows::hide_drawing(&app),
                }
            });
            Ok(())
        })
    }

    fn erase(&self) {
        self.0.drawing.replace(Signal::new()).cancel();
        windows::hide_drawing(&self.0.app);
    }

    fn follow(&self) -> LocalBoxFuture<'_, ()> {
        Box::pin(windows::follow(&self.0.app))
    }

    fn landed(&self) {
        windows::pulse(&self.0.app);
    }
}
