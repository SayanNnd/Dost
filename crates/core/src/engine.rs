//! Ears, brain, voice and saved tasks together. The desktop app and the browser extension
//! give it their own tools and show what it emits.
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    sync::atomic::{AtomicU32, Ordering},
};

use serde::Serialize;
use serde_json::Value;

use crate::{
    LocalBoxFuture, Result, Signal,
    agent::{
        checklist::Checklist,
        elder::{self, Again, Nag, Reminded, wait_for_more},
        guide::Card,
        handoff::wait_for_user,
        later_tools::later_tools,
        memory_tools::memory_tools,
        prompt,
        read_back::kept,
        run::{Chat, Step, StepState},
        safety::{Answer, Decide},
        session::{Began, Change, Deps, Session, Show, Waits},
        sums::calculate,
        tool::{Tool, note},
    },
    bills::{Bill, Compared, compare},
    dictation::Dictated,
    languages::speech_language,
    later::{Later, Repeat, Task, day_before},
    memory::Memory,
    rt,
    sarvam::{
        chat::{ChatReply, ChatRequest, chat},
        decide::decide,
        documents::{self, Pace, Paper, read_paper, reminder},
        local::{self, Reader},
        stt::{Heard, Stt, open_stt},
        translate::{retell, translate},
        tts::{SAMPLE_RATE, open_speech, speakable},
        voices::open_family,
    },
    settings::{Habits, Model, Settings},
    timing, until,
    wake::Wake,
    within,
};

/// While Sarvam connects, the microphone is open and its sound waits in memory.
const CONNECT_LIMIT_MS: u64 = 10_000;
const QUIET_LIMIT_MS: i64 = 45_000;
/// The same for an engine that rests: see `Engine::always_on`. It loses nothing, so it waits less, and least after a sound that was no speech.
const REST_AFTER_MS: i64 = 20_000;
const REST_AFTER_NOISE_MS: i64 = 6_000;
/// Without Sarvam, each word would show the same problem again. After so many in a row the microphone closes.
const FAILURES: u32 = 3;
const DUE_CHECK_MS: u64 = 10_000;
/// After a stop, Dost asks about the same task again when this time is over.
const ASK_AGAIN_MS: i64 = 10 * 60_000;
/// The last word is still on its way from the microphone when the user lets go of the key.
pub(crate) const TAIL_MS: u64 = 250;
/// Less sound than this is a tap and not a sentence. 32 bytes are one millisecond.
pub(crate) const TAP_BYTES: usize = 32 * 500;
/// The system can lose the release of a key, so the microphone closes by itself.
pub(crate) const HOLD_LIMIT_BYTES: usize = 32 * 60_000;
/// Elder mode: the user speaks again, so the words that Dost already has wait at least this long for the next ones.
const NEXT_WORDS_MS: i64 = 4000;
/// How long Dost talks low after a sound, when no words come.
const SOFT_MS: u64 = 4500;
/// After so many echoes of its own voice, Dost does not talk low any more.
const MOST_ECHOES: u32 = 3;
/// How long the parts of one request can wait for each other, all together.
const LONGEST_WAIT_MS: i64 = 20_000;
/// A new engine takes the place of this one only after so much time without a word of the user.
const QUIET_BEFORE_NEW_MS: i64 = 1500;
/// "Baad mein": the reminder of elder mode comes again after this time.
const SNOOZE_MS: i64 = 600_000;
/// Sarvam sends the last words well within this time.
pub(crate) const LAST_WORDS_MS: i64 = 4000;

/// What the window shows.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", content = "payload", rename_all = "lowercase")]
pub enum Event {
    State(&'static str),
    User(String),
    Dost(String),
    /// Buttons to call somebody, after the question "Is this a fraud?".
    Help,
    Step(Step),
    /// The names of the two buttons under the next question.
    Buttons((&'static str, &'static str)),
    Ask(Option<String>),
    /// The present step of a lesson, or None when it is over.
    Guide(Option<Card>),
    Error(String),
    /// The task waits for "continue". The text says why.
    Paused(String),
    Timing((&'static str, u64)),
    /// What the user is saying now.
    Live(String),
    Listening(bool),
    /// Dictated words that Dost did not type, for the user to copy. None takes them away.
    Dictated(Option<Dictated>),
    Later(Vec<Task>),
    /// The tasks that wait until the open one is over.
    List(Vec<Waits>),
    /// The open task ended before its answer. The hands of Dost stop.
    #[serde(skip)]
    Halt,
    /// The time of a saved task has come.
    Due(String),
    /// 16-bit samples of the sentence `id`. They do not travel as JSON.
    #[serde(skip)]
    Voice {
        id: u32,
        block: Vec<u8>,
    },
    #[serde(skip)]
    Hush,
    /// Somebody talks into the sentence, so the voice becomes low. False: normal again.
    #[serde(skip)]
    Soft(bool),
}

pub type Emit = Rc<dyn Fn(Event)>;
type Place = Box<dyn Fn() -> LocalBoxFuture<'static, Result<String>>>;

/// How each view marks a field that only the user fills.
pub const PRIVATE: &str = "(private field";

/// A picture of the screen now, as a data URL. None when the phone gives none.
pub type Eyes = Rc<dyn Fn() -> LocalBoxFuture<'static, Option<String>>>;

/// What Dost can do in a place: the prompt, the tools, and a name for where the user is.
pub struct Hands {
    pub system: &'static str,
    pub tools: Vec<Tool>,
    pub place: Place,
}

pub struct Engine {
    link: Rc<Link>,
    session: Session,
    ears: RefCell<Ears>,
    ear: Cell<u64>,
    /// When the user began the sentence that Dost hears now.
    began: Cell<Option<Began>>,
    /// How often the microphone heard Dost and not the user.
    echoes: Cell<u32>,
    /// The present sentence counts already.
    echoed: Cell<bool>,
    /// How often Dost began to talk low.
    softs: Cell<u32>,
    last_active: Cell<i64>,
    always_on: Cell<bool>,
    failures: Cell<u32>,
    hold: RefCell<Option<Hold>>,
    parts: RefCell<Option<Parts>>,
    closed: Signal,
}

/// Elder mode: what the user said so far, while the next part of the sentence can still come.
#[derive(Default)]
struct Parts {
    words: Vec<String>,
    language: Option<String>,
    /// When the user began with the first part.
    began: Option<Began>,
    /// When the sentence is over, on the clock of `now_ms`.
    until: i64,
    /// Not later than this. A television in the room never stops talking.
    latest: i64,
}

/// One sentence of push-to-talk, from the press of the key to the last word.
struct Hold {
    id: u64,
    /// The key went down now, so a "haan" is no yes to a question that comes later.
    began: Began,
    /// Dost was working when the key went down.
    busy: bool,
    bytes: usize,
    released: bool,
    /// Sarvam has sent everything, or cannot.
    done: bool,
    words: Vec<String>,
    partial: String,
    language: Option<String>,
}

impl Hold {
    fn text(&self) -> String {
        self.words.iter().chain([&self.partial]).filter(|w| !w.trim().is_empty()).map(|w| w.trim()).collect::<Vec<_>>().join(" ")
    }
}

enum Ears {
    Closed,
    /// Sound that arrives while Sarvam connects waits here.
    Opening {
        id: u64,
        early: Vec<Vec<u8>>,
    },
    Open {
        id: u64,
        stt: Stt,
    },
    /// The microphone is open, and its sound stays here until somebody speaks.
    Resting {
        id: u64,
        wake: Wake,
    },
}

impl Ears {
    fn id(&self) -> Option<u64> {
        match self {
            Self::Closed => None,
            Self::Opening { id, .. } | Self::Open { id, .. } | Self::Resting { id, .. } => Some(*id),
        }
    }
}

impl Engine {
    pub fn new(settings: Settings, hands: Hands, later: Rc<Later>, memory: Rc<Memory>, emit: Emit) -> Rc<Self> {
        let Hands { system, mut tools, place } = hands;
        tools.extend(later_tools(&later, settings.elder));
        tools.push(wait_for_user());
        tools.push(calculate());
        if settings.memory {
            tools.extend(memory_tools(&memory));
        }
        if settings.habits.notepad {
            tools.push(note());
        }
        if settings.habits.checklist {
            tools.push(Checklist::tool());
        }
        let manner = if settings.elder { elder::MANNER } else { "" };
        let system = system.to_owned() + &prompt::habits(settings.habits) + &settings.about_user() + manner;
        let style = settings.style();
        let language = settings.language.clone();
        let conversation = crate::rt::unique();
        timing::listen(&emit);
        let link = Rc::new(Link {
            family: RefCell::new(settings.family.clone()),
            settings,
            conversation,
            place,
            later,
            memory,
            emit,
            voice: RefCell::new(None),
            voice_id: Cell::new(0),
            soft: Cell::default(),
            slow: Cell::new(false),
            no_family: Cell::default(),
            reader: RefCell::default(),
            eyes: RefCell::default(),
        });
        let engine = Rc::new(Self {
            session: Session::new(link.clone(), &language, &system, tools),
            link,
            ears: RefCell::new(Ears::Closed),
            ear: Cell::new(0),
            began: Cell::default(),
            echoes: Cell::default(),
            echoed: Cell::default(),
            softs: Cell::default(),
            last_active: Cell::new(0),
            always_on: Cell::new(false),
            failures: Cell::new(0),
            hold: RefCell::new(None),
            parts: RefCell::default(),
            closed: Signal::new(),
        });
        engine.session.set_style(style);
        engine
    }

    /// The user changed only the tone, or the voice of a family member. The talk, the task and the microphone go on, and the next answer has it.
    pub fn restyle(&self, settings: &Settings) {
        if *self.link.family.borrow() != settings.family {
            self.link.hush(); // The old voice ends in the middle of the word.
            self.link.family.replace(settings.family.clone());
            self.link.no_family.set(0.0); // An error of the voice before says nothing about this one.
        }
        self.session.set_style(settings.style());
    }

    pub fn set_reader(&self, reader: Reader) {
        self.link.reader.replace(Some(reader));
    }

    /// Without this, no model gets a picture of the screen with its steps.
    pub fn set_eyes(&self, eyes: Eyes) {
        self.link.eyes.replace(Some(eyes));
    }

    /// The microphone stays open until the user closes it. In a quiet time only the connection to Sarvam closes, and the first word opens it again.
    pub fn always_on(&self) {
        self.always_on.set(true);
    }

    fn emit(&self, event: Event) {
        (self.link.emit)(event);
    }

    /// Call one time when the app is ready to show things.
    pub async fn start(self: &Rc<Self>) {
        self.link.show_later().await;
        let engine = self.clone();
        rt::spawn(async move {
            // Until when Dost is quiet about a task. After an answer that is for ever: when the disk does not take the change, the same question must not
            // come again and again.
            let mut quiet: HashMap<(String, i64), i64> = HashMap::new();
            while !engine.closed.is_cancelled() {
                for task in engine.link.later.due(rt::now_ms()).await.unwrap_or_default() {
                    if engine.closed.is_cancelled() {
                        return;
                    }
                    // The one before it can take long, and the user can remove this one in that time.
                    let there = engine.link.later.list().await.is_ok_and(|all| all.contains(&task));
                    let key = (task.id.clone(), task.at);
                    if !there || quiet.get(&key).is_some_and(|until| rt::now_ms() < *until) {
                        continue;
                    }
                    engine.emit(Event::Due(task.task.clone()));
                    if task.remind && engine.link.settings.elder {
                        quiet.insert(key, i64::MAX); // It asks again by itself, and a "later" gives it a new time.
                        engine.remind_until_done(&task, &quiet).await;
                        continue;
                    }
                    let answered = Cell::new(false);
                    let settled = async {
                        // Dost closes: nobody has answered, so the task stays for the next start.
                        if !engine.closed.is_cancelled() {
                            answered.set(true);
                            let _ = engine.link.later.settle(&task, rt::now_ms()).await;
                            engine.link.show_later().await;
                        }
                    };
                    // The user can answer on another device. Then the question here has no sense any more.
                    let gone = engine.link.later.gone(&task);
                    if task.remind {
                        engine.session.remind(&task.task, gone, settled).await;
                    } else if task.on.is_empty() {
                        engine.session.offer(&task.task, gone, settled).await;
                    } else {
                        // "OK" does not settle it, because the other device still starts it. But this one is quiet about it.
                        let heard = engine.session.point_to(&task.task, &task.on, gone, settled).await;
                        answered.set(heard);
                    }
                    // The user stopped the question and did not answer it. The task is still saved, and Dost asks again later.
                    quiet.insert(key, if answered.get() { i64::MAX } else { rt::now_ms() + ASK_AGAIN_MS });
                }
                tokio::select! {
                    () = engine.closed.cancelled() => {}
                    () = rt::sleep(rt::ms(DUE_CHECK_MS)) => {}
                }
            }
        });
    }

    /// Elder mode: the reminder speaks again and again. One that nobody answered stays in the list, or comes at its next time.
    /// `quiet`: the tasks that Dost says nothing about now.
    async fn remind_until_done(&self, task: &Task, quiet: &HashMap<(String, i64), i64>) {
        let missed = Cell::new(false);
        let settled = async |how: Reminded| {
            // Dost closes: nobody has answered, so the reminder stays for the next start.
            if self.closed.is_cancelled() {
                return;
            }
            let (later, now) = (&self.link.later, rt::now_ms());
            missed.set(how == Reminded::Missed);
            let _ = match how {
                Reminded::Later => later.snooze(task, now + SNOOZE_MS, now).await,
                Reminded::Missed if task.repeat == Repeat::None => Ok(()),
                Reminded::Done | Reminded::Missed => later.settle(task, now).await,
                Reminded::Gone => Ok(()),
            };
            self.link.show_later().await;
        };
        self.session.remind_until(&task.task, Nag::default(), self.link.later.gone(task), settled).await;
        if missed.get() && self.link.settings.trusted.missed {
            // The next medicine does not wait for the end of the offer.
            let next = async {
                loop {
                    rt::sleep(rt::ms(DUE_CHECK_MS)).await;
                    let (now, due) = (rt::now_ms(), self.link.later.due(rt::now_ms()).await.unwrap_or_default());
                    if due.iter().any(|other| quiet.get(&(other.id.clone(), other.at)).is_none_or(|until| *until <= now)) {
                        break;
                    }
                }
            };
            if self.session.offer_family(&task.task, Nag::default(), next).await {
                let _ = self.link.later.settle(task, rt::now_ms()).await;
                self.link.show_later().await;
            }
        }
    }

    pub async fn close(&self) {
        self.closed.cancel();
        self.parts.take();
        self.stop_listening();
        self.session.close().await;
    }

    /// The user changed a setting with words, and the task that did it still runs here. This waits for the end of it and of its answer, and no task from
    /// the list begins in that time. True when the list may go on in the next engine: a task that began already, or that waits for the user, does not.
    pub async fn wind_down(&self) -> bool {
        self.session.is_last();
        let talks = || self.hold.borrow().is_some() || self.parts.borrow().is_some() || rt::now_ms() - self.last_active.get() < QUIET_BEFORE_NEW_MS;
        while !self.closed.is_cancelled() && (self.busy() || self.session.asks() || talks()) {
            rt::sleep(rt::ms(100)).await;
        }
        let list = self.list();
        !list.is_empty() && list.iter().all(|task| !(task.held || task.begun))
    }

    /// Everything at once: the voice, the microphone, the task and its question.
    pub async fn stop(&self) {
        self.parts.take();
        self.stop_listening();
        self.session.stop().await;
    }

    /// "Ghar wapas", the button of elder mode: the same, and one sentence about what Dost did. The app shows the home screen itself, at once.
    pub async fn home(&self) {
        self.parts.take();
        self.stop_listening();
        self.session.home(true).await;
    }

    // ---------------------------------------------------------------- ears

    pub fn listening(&self) -> bool {
        self.ears.borrow().id().is_some() && !self.released()
    }

    /// The user let go of the key, and the last words are on their way.
    fn released(&self) -> bool {
        self.hold.borrow().as_ref().is_some_and(|h| h.released)
    }

    /// A task runs, or a spoken request is on its way to one. Dictation waits for the end of it.
    pub fn busy(&self) -> bool {
        self.released() || self.session.busy()
    }

    /// Closes the microphone and ends the voice, so that dictation has both to itself.
    pub fn quiet(&self) {
        self.stop_listening();
        self.session.hush();
    }

    pub async fn listen(self: &Rc<Self>) {
        if self.listening() {
            return;
        }
        if let Err(error) = self.link.settings.need(Model::Saaras) {
            self.emit(Event::Error(error.to_string()));
            return self.emit(Event::Listening(false));
        }
        self.active();
        self.failures.set(0);
        let id = self.next_ear(Vec::new());
        self.emit(Event::Listening(true));
        self.connect(id).await;
    }

    /// Sound waits from now on until `connect` is ready.
    fn next_ear(&self, early: Vec<Vec<u8>>) -> u64 {
        let id = self.ear.get() + 1;
        self.ear.set(id);
        self.ears.replace(Ears::Opening { id, early });
        id
    }

    async fn connect(self: &Rc<Self>, id: u64) {
        #[cfg(not(target_arch = "wasm32"))]
        rt::spawn({
            let link = self.link.clone();
            async move { crate::sarvam::http::warm(&link.settings).await }
        });
        let engine = Rc::downgrade(self);
        let hear = Rc::new(move |heard| {
            if let Some(engine) = engine.upgrade() {
                engine.hear(id, heard)
            }
        });
        let opened = within(CONNECT_LIMIT_MS, open_stt(&self.link.settings, hear)).await;

        // The user can press the key again while Sarvam connects.
        if self.ears.borrow().id() != Some(id) {
            return;
        }
        match opened {
            Ok(stt) => {
                self.failures.set(0);
                let mut ears = self.ears.borrow_mut();
                if let Ears::Opening { early, .. } = &mut *ears {
                    early.drain(..).for_each(|pcm| stt.send(pcm));
                }
                if self.released() {
                    stt.finish();
                }
                *ears = Ears::Open { id, stt };
            }
            // The user said something, so they see why nothing happens. The next words try it again.
            Err(error) if self.failures.get() > 0 && self.failures.get() < FAILURES => {
                self.emit(Event::Error(error.to_string()));
                self.rest();
            }
            Err(error) => {
                *self.ears.borrow_mut() = Ears::Closed;
                self.hold.take();
                self.emit(Event::Error(error.to_string()));
                self.emit(Event::Listening(false));
            }
        }
    }

    fn hear(self: &Rc<Self>, id: u64, heard: Heard) {
        // A connection that closes late must not disturb the next one.
        if self.ears.borrow().id() != Some(id) {
            return;
        }
        let Some(heard) = self.keep(id, heard) else { return };
        match heard {
            Heard::SpeechStart => {
                self.began.set(Some(self.session.begins()));
                self.echoed.set(false);
                self.active();
                self.soften();
                self.still_speaks();
            }
            Heard::Partial(text) => {
                self.active();
                self.still_speaks();
                let before = self.parts.borrow().as_ref().map(|parts| parts.words.join(" ") + " ").unwrap_or_default();
                self.emit(Event::Live(before + &text));
                if self.session.heard_partial(&text) {
                    self.own_voice();
                }
            }
            Heard::Final { text, language } if self.link.settings.elder => {
                self.active();
                self.join(text, language);
            }
            Heard::Final { text, language } => {
                self.active();
                self.emit(Event::Live(String::new()));
                let began = self.began.take().unwrap_or_else(|| self.session.began_unseen());
                if self.session.is_own_voice(&text, began) {
                    return self.own_voice();
                }
                let engine = self.clone();
                rt::spawn(async move { engine.session.heard_since(&text, language.as_deref(), began).await });
            }
            Heard::Error(message) => self.emit(Event::Error(message)),
            Heard::Closed if self.always_on.get() => self.rest(),
            Heard::Closed => self.stop_listening(),
        }
    }

    /// Somebody talks into a sentence of Dost. Sarvam says so after 0.3 seconds, but the first words come after 1 to 4 seconds. So Dost talks low in
    /// that time. The words of the user then make it quiet, and after a noise it goes on as before.
    fn soften(self: &Rc<Self>) {
        // Where the microphone hears Dost well, each sentence would become low.
        if self.link.voice.borrow().is_none() || self.echoes.get() >= MOST_ECHOES {
            return;
        }
        self.link.soft(true);
        self.softs.set(self.softs.get() + 1);
        let (engine, sentence, soft) = (self.clone(), self.link.voice_id.get(), self.softs.get());
        rt::spawn(async move {
            rt::sleep(rt::ms(SOFT_MS)).await;
            // A second voice in the same sentence has its own time.
            if (engine.link.voice_id.get(), engine.softs.get()) == (sentence, soft) {
                engine.link.soft(false);
            }
        });
    }

    fn own_voice(&self) {
        // The first words, more words and the end of one sentence are one echo.
        if !self.echoed.replace(true) {
            self.echoes.set(self.echoes.get() + 1);
        }
        self.link.soft(false);
    }

    /// The next part is on its way, so the words before it wait for it.
    fn still_speaks(&self) {
        if let Some(parts) = &mut *self.parts.borrow_mut() {
            parts.until = parts.until.max(rt::now_ms() + NEXT_WORDS_MS).min(parts.latest);
        }
    }

    /// Elder mode: "Ravi ko" and, after some seconds, "call karo" are one request. Dost begins when no next part comes.
    fn join(self: &Rc<Self>, text: String, language: Option<String>) {
        let began = self.began.take().unwrap_or_else(|| self.session.began_unseen());
        // The last sentence of Dost comes back here only after some seconds. It must not become a part of what the user says.
        if self.session.is_own_voice(&text, began) {
            self.own_voice();
            return self.emit(Event::Live(self.parts.borrow().as_ref().map(|parts| parts.words.join(" ")).unwrap_or_default()));
        }
        let (first, so_far) = {
            let mut parts = self.parts.borrow_mut();
            let first = parts.is_none();
            let parts = parts.get_or_insert_default();
            if first {
                (parts.began, parts.latest) = (Some(began), rt::now_ms() + LONGEST_WAIT_MS);
            }
            parts.words.push(text);
            parts.language = language.or(parts.language.take());
            let so_far = parts.words.join(" ");
            parts.until = (rt::now_ms() + wait_for_more(&so_far, self.session.asks()) as i64).min(parts.latest);
            (first, so_far)
        };
        self.emit(Event::Live(so_far)); // The user sees that Dost heard them and waits.
        if !first {
            return;
        }
        let engine = self.clone();
        rt::spawn(async move {
            loop {
                let until = engine.parts.borrow().as_ref().map(|parts| parts.until);
                let Some(until) = until else { return }; // The user stopped Dost.
                if until <= rt::now_ms() {
                    break;
                }
                rt::sleep(rt::ms(50)).await;
            }
            let Some(parts) = engine.parts.take() else { return };
            engine.emit(Event::Live(String::new()));
            let began = parts.began.unwrap_or_else(|| engine.session.began_unseen());
            engine.session.heard_since(&parts.words.join(" "), parts.language.as_deref(), began).await;
        });
    }

    /// During push-to-talk the words wait until the user lets go of the key. Returns what is not a word.
    fn keep(&self, id: u64, heard: Heard) -> Option<Heard> {
        let mut hold = self.hold.borrow_mut();
        let Some(hold) = hold.as_mut().filter(|h| h.id == id) else { return Some(heard) };
        match heard {
            Heard::Partial(text) => hold.partial = text,
            Heard::Final { text, language } => {
                hold.partial.clear();
                hold.words.push(text);
                hold.language = language.or(hold.language.take());
            }
            Heard::Closed if hold.released => {
                hold.done = true;
                return None;
            }
            other => return Some(other),
        }
        let text = hold.text();
        self.active();
        self.emit(Event::Live(text));
        None
    }

    /// The key of push-to-talk goes down. The system repeats this while the user holds the key.
    pub async fn hold(self: &Rc<Self>) {
        if self.hold.borrow().as_ref().is_some_and(|h| !h.released) {
            return;
        }
        // The sentence before this one is complete enough. It must not get lost.
        self.send_held();
        let ears = self.ears.replace(Ears::Closed);
        drop(ears);
        self.session.hush();
        let id = self.ear.get() + 1; // The number that `listen` takes next.
        let busy = self.session.busy();
        let began = self.session.begins();
        *self.hold.borrow_mut() =
            Some(Hold { id, began, busy, bytes: 0, released: false, done: false, words: Vec::new(), partial: String::new(), language: None });
        self.listen().await;
        if self.ears.borrow().id().is_none() {
            self.hold.borrow_mut().take_if(|h| h.id == id); // It could not start.
        }
    }

    /// The key goes up: the microphone closes, and the last words become the request. A tap stops the work.
    pub async fn release(self: &Rc<Self>) {
        let Some(id) = self.hold.borrow().as_ref().filter(|h| !h.released).map(|h| h.id) else { return };
        rt::sleep(rt::ms(TAIL_MS)).await;
        let Some((tap, busy)) = self.hold.borrow().as_ref().filter(|h| h.id == id && !h.released).map(|h| (h.bytes < TAP_BYTES, h.busy)) else { return };
        if tap {
            self.stop_listening();
            if busy {
                self.session.stop().await;
            }
            return;
        }
        if let Some(hold) = self.hold.borrow_mut().as_mut() {
            hold.released = true;
        }
        self.emit(Event::Listening(false));
        if let Ears::Open { stt, .. } = &*self.ears.borrow() {
            stt.finish();
        }
        let end = rt::now_ms() + LAST_WORDS_MS;
        while rt::now_ms() < end {
            match self.hold.borrow().as_ref().filter(|h| h.id == id) {
                None => return, // Stopped, or the next sentence began.
                Some(hold) if hold.done => break,
                _ => {}
            }
            rt::sleep(rt::ms(50)).await;
        }
        if self.hold.borrow().as_ref().is_some_and(|h| h.id == id) {
            self.ears.replace(Ears::Closed);
            self.send_held();
        }
    }

    /// Gives the words of push-to-talk to the session. Silence gives nothing.
    fn send_held(self: &Rc<Self>) {
        let Some(hold) = self.hold.take() else { return };
        self.emit(Event::Live(String::new()));
        let text = hold.text();
        if !text.is_empty() {
            let engine = self.clone();
            rt::spawn(async move { engine.session.heard_since(&text, hold.language.as_deref(), hold.began).await });
        }
    }

    fn active(&self) {
        self.last_active.set(rt::now_ms());
    }

    /// 100 ms of 16 kHz PCM from the microphone.
    pub fn audio(self: &Rc<Self>, pcm: Vec<u8>) {
        let mut too_long = false;
        if let Some(hold) = &mut *self.hold.borrow_mut() {
            if hold.released {
                return;
            }
            hold.bytes += pcm.len();
            too_long = hold.bytes > HOLD_LIMIT_BYTES;
        }
        if too_long {
            let engine = self.clone();
            rt::spawn(async move { engine.release().await });
        }
        let words = match &mut *self.ears.borrow_mut() {
            Ears::Closed => return,
            Ears::Opening { early, .. } => return early.push(pcm),
            Ears::Resting { wake, .. } => match wake.hear(pcm) {
                Some(sound) => Some(sound),
                None => return,
            },
            Ears::Open { stt, .. } => {
                stt.send(pcm);
                None
            }
        };
        if let Some(sound) = words {
            // When Sarvam hears no words in it either, the rest goes on soon.
            self.last_active.set(rt::now_ms() - REST_AFTER_MS + REST_AFTER_NOISE_MS);
            self.failures.set(self.failures.get() + 1); // Until it is open.
            let id = self.next_ear(sound);
            let engine = self.clone();
            rt::spawn(async move { engine.connect(id).await });
            return;
        }
        // An open microphone uses credits, so it closes after a quiet time.
        // A reminder can wait for many minutes, and the microphone does not wait with it.
        if self.session.busy() && !self.session.reminds() {
            self.active();
        } else if self.always_on.get() && rt::now_ms() - self.last_active.get() > REST_AFTER_MS {
            self.rest();
        } else if rt::now_ms() - self.last_active.get() > QUIET_LIMIT_MS {
            self.stop_listening();
        }
    }

    /// Nothing more goes to Sarvam until somebody speaks again.
    pub fn rest(&self) {
        let Some(id) = self.ears.borrow().id() else { return };
        self.hold.take();
        drop(self.ears.replace(Ears::Resting { id, wake: Wake::default() }));
        self.emit(Event::Live(String::new()));
    }

    pub fn stop_listening(&self) {
        self.hold.take();
        // The user closed the microphone, so no next part comes.
        if let Some(parts) = &mut *self.parts.borrow_mut() {
            parts.until = 0;
        }
        let ears = self.ears.replace(Ears::Closed);
        if ears.id().is_some() {
            drop(ears);
            self.emit(Event::Live(String::new()));
            self.emit(Event::Listening(false));
        }
    }

    // ---------------------------------------------------------------- conversation

    /// The hotkey and the main button: start, or stop everything at once.
    pub async fn talk(self: &Rc<Self>) {
        if self.listening() || self.released() || self.session.busy() {
            self.stop().await;
        } else {
            self.listen().await;
        }
    }

    pub async fn submit(&self, text: &str) {
        self.session.submit(text).await;
    }

    /// The buttons "Say it again" and "Slower".
    pub async fn again(&self, how: Again) {
        self.session.again(how).await;
    }

    /// The same for words that the user typed.
    pub async fn typed(&self, text: &str) {
        self.session.typed(text).await;
    }

    /// The Yes and No buttons. While the task is paused they are Continue and Stop.
    pub fn press(self: &Rc<Self>, answer: Answer) {
        if !self.session.paused() || self.session.busy() {
            return self.session.press(answer);
        }
        let engine = self.clone();
        rt::spawn(async move { if answer == Answer::Yes { engine.session.submit("Continue.").await } else { engine.session.stop().await } });
    }

    /// The buttons of the list: `{"now": 3}`, `{"next": 3}`, `{"remove": 3}` or `{"start": true}`.
    pub async fn change_list(&self, change: &Value) {
        let id = |key: &str| change[key].as_u64();
        let change = if let Some(id) = id("remove") {
            Change::Remove(id)
        } else if let Some(id) = id("next") {
            Change::Next(id)
        } else if let Some(id) = id("now") {
            Change::Now(id)
        } else if change["start"] == true {
            Change::Start
        } else {
            return;
        };
        self.session.change_list(change).await;
    }

    pub fn list(&self) -> Vec<Waits> {
        self.session.list()
    }

    /// Tasks that waited in an engine before this one. They start only when the user says so.
    pub fn keep_list(&self, tasks: impl IntoIterator<Item = String>) {
        self.session.keep(tasks);
    }

    pub async fn pause(&self, why: &str) {
        self.session.pause(why).await;
    }

    pub async fn remove_later(&self, id: &str) -> Result<()> {
        self.link.later.remove(id).await?;
        self.link.show_later().await;
        Ok(())
    }

    /// Reads a paper that the user chose. Returns its values, and what Dost says about them in the language of the user.
    pub async fn read_paper(&self, file: &[u8]) -> Result<(Paper, String)> {
        let paper = read_paper(&self.link.settings, file, &self.session.language(), Pace::default()).await?;
        let words = self.session.translated(&paper.sentence(chrono::Local::now().date_naive())).await;
        if !paper.point.sure {
            return Ok((paper, words));
        }
        // These are the words of the letter itself, so they have their own language.
        let point = self.session.in_their_language(&paper.point.value).await;
        let words = format!("{words} {point}").trim().to_owned();
        Ok((paper, words))
    }

    /// Compares two bills with the values that the user saw and could correct. The draft is in the language of the user, and only when each number is
    /// still the same there.
    pub async fn compare_bills(&self, bills: &[Bill; 2], anyway: bool) -> Compared {
        let found = compare(bills, anyway);
        if found.draft.is_empty() {
            return found;
        }
        let told = self.session.translated(&found.draft).await;
        match kept(&found.draft, &told, &self.session.language()) {
            Some(draft) => Compared { draft, ..found },
            None => found,
        }
    }

    /// Says what is on a paper, and asks if Dost should remind the user. Only a yes saves it. For a user who sees no form.
    pub async fn tell_paper(&self, paper: &Paper, words: &str) {
        self.session.announce(words).await;
        // For today and tomorrow there is no day before.
        let today = chrono::Local::now().date_naive();
        let Some(day) = paper.day(today).filter(|day| (*day - today).num_days() > 1) else { return };
        let what = paper.reminder(day);
        let saved = RefCell::new(None);
        let save = async {
            saved.replace(Some(self.save_reminder(&what, day).await));
        };
        self.session.ask(&format!("Should I remind you one day before? {what}."), save).await;
        let told = match saved.into_inner() {
            Some(Ok(_)) => "Good. I will remind you.".to_owned(),
            Some(Err(error)) => error.to_string(),
            None => return,
        };
        self.say_to_user(&told).await;
    }

    /// An English sentence of the app, in the language of the user.
    pub async fn say_to_user(&self, sentence: &str) {
        self.session.announce(&self.session.translated(sentence).await).await;
    }

    pub async fn announce(&self, words: &str) {
        self.session.announce(words).await;
    }

    /// The steps for the accessibility service, aloud and in the language of the user.
    pub async fn guide_hands(&self) {
        let words = self.session.translated(elder::HANDS_GUIDE).await;
        self.session.announce(&words).await;
    }

    /// Only the button of the user saves this. `detail` is the amount of a bill, the time of a visit or the subject of a letter, and
    /// `date` is the day, as 2027-01-05.
    pub async fn remind_paper(&self, kind: documents::Kind, issuer: &str, detail: &str, date: &str) -> Result<Task> {
        let day = chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").map_err(|_| crate::Error::new("Choose the date first."))?;
        self.save_reminder(&reminder(kind, issuer, detail, day), day).await
    }

    async fn save_reminder(&self, what: &str, day: chrono::NaiveDate) -> Result<Task> {
        let task = self.link.later.remind(what, day_before(day, rt::now_ms())).await?;
        self.link.show_later().await;
        Ok(task)
    }
}

/// What the session needs from the world: Sarvam, the voice and the window.
struct Link {
    settings: Settings,
    conversation: String,
    place: Place,
    later: Rc<Later>,
    memory: Rc<Memory>,
    emit: Emit,
    voice: RefCell<Option<(u32, Signal)>>,
    voice_id: Cell<u32>,
    soft: Cell<bool>,
    /// The user asked for a slower voice.
    slow: Cell<bool>,
    /// The voice of a family member that says the answers now, or empty. The user can change it while this engine runs.
    family: RefCell<String>,
    /// The voice of the family member gave an error, so Bulbul talks until this time.
    no_family: Cell<f64>,
    reader: RefCell<Option<Reader>>,
    eyes: RefCell<Option<Eyes>>,
}

/// How long Dost does not try the voice of a family member after an error, so that not every sentence waits for it.
const FAMILY_REST_MS: f64 = 60_000.0;

/// The number of the last sentence that any engine said. A new engine takes the place of the old one, but the window keeps its speaker, and that drops
/// each number up to the one that it stopped. So the numbers go up over all engines.
static SENTENCES: AtomicU32 = AtomicU32::new(0);

impl Link {
    async fn show_later(&self) {
        (self.emit)(match self.later.list().await {
            Ok(list) => Event::Later(list),
            Err(error) => Event::Error(error.to_string()),
        });
    }

    /// Sends sound to the window while Bulbul still produces it. Resolves when it has been heard, or was stopped.
    /// `family`: in the voice of the family member, when one is on. After an error there, Bulbul says the same sentence.
    async fn say(&self, text: &str, hint: &str, family: bool, on_start: &dyn Fn()) -> Result<()> {
        self.hush();
        let clean = speakable(text);
        if clean.is_empty() || speech_language(&clean, hint).is_none() {
            return Ok(());
        }
        let id = SENTENCES.fetch_add(1, Ordering::Relaxed) + 1;
        self.voice_id.set(id);
        let stop = Signal::new();
        *self.voice.borrow_mut() = Some((id, stop.clone()));

        let voice = self.family.borrow().clone();
        let family = family && !voice.is_empty() && rt::clock() >= self.no_family.get();
        let settings = Settings { slow: self.slow.get(), family: voice, ..self.settings.clone() };
        let started = Cell::new(None::<f64>);
        let samples = Cell::new(0_usize);
        let play = async |family: bool| {
            let mut speech = if family { open_family(&settings, &clean, hint).await? } else { open_speech(&settings, &clean, hint).await? };
            while let Some(block) = speech.next().await? {
                if started.get().is_none() {
                    started.set(Some(rt::clock()));
                    on_start();
                }
                samples.set(samples.get() + block.len() / 2);
                (self.emit)(Event::Voice { id, block });
            }
            Ok::<_, crate::Error>(())
        };
        let work = async {
            if !family {
                play(false).await?;
            } else {
                let failed = match play(true).await {
                    Ok(()) => started.get().is_none().then(|| "It sent no sound.".to_owned()),
                    Err(error) => Some(error.to_string()),
                };
                if let Some(why) = failed {
                    self.no_family.set(rt::clock() + FAMILY_REST_MS);
                    (self.emit)(Event::Error(format!("The family voice did not work. {why} Dost uses its own voice for now.")));
                    play(false).await?;
                }
            }
            if let Some(started) = started.get() {
                let left = started + samples.get() as f64 / f64::from(SAMPLE_RATE) * 1000.0 + 150.0 - rt::clock();
                if left > 0.0 {
                    rt::sleep(rt::ms(left as u64)).await;
                }
            }
            Ok(())
        };
        let result = until(&stop, work).await;
        self.voice.borrow_mut().take_if(|(voice, _)| *voice == id);
        if stop.is_cancelled() { Ok(()) } else { result }
    }
}

impl Link {
    fn soft(&self, on: bool) {
        if self.soft.replace(on) != on {
            (self.emit)(Event::Soft(on));
        }
    }
}

impl Chat for Link {
    fn chat<'a>(&'a self, mut request: ChatRequest<'a>) -> LocalBoxFuture<'a, Result<ChatReply>> {
        Box::pin(async move {
            // After a step, a model that sees gets the screen too. Never while a password, a code or a card number can be on it.
            let step = !request.tools.is_null() && request.messages.last().is_some_and(|m| m.role == "tool");
            let private = || request.messages.iter().any(|m| m.role == "tool" && m.content.contains(PRIVATE));
            request.several = self.eyes.borrow().is_some();
            let eyes = self.eyes.borrow().clone().filter(|_| step && self.settings.sees() && !private());
            if let Some(eyes) = eyes {
                request.picture = eyes().await;
            }
            chat(&self.settings, request, &self.conversation).await
        })
    }
}

impl Decide for Link {
    fn decide(&self, state: Value, questions: Value) -> LocalBoxFuture<'_, Result<Value>> {
        Box::pin(decide(&self.settings, state, questions))
    }

    fn read_here<'a>(&'a self, question: &'a str, reply: &'a str) -> LocalBoxFuture<'a, Option<Answer>> {
        let inside = self.reader.borrow().clone();
        Box::pin(async move { local::read_reply(&self.settings, inside.as_ref(), question, reply).await })
    }
}

impl Deps for Link {
    fn translate<'a>(&'a self, text: &'a str, language: &'a str) -> LocalBoxFuture<'a, Result<String>> {
        Box::pin(translate(&self.settings, text, language))
    }

    fn retell<'a>(&'a self, text: &'a str, language: &'a str) -> LocalBoxFuture<'a, Result<String>> {
        Box::pin(retell(&self.settings, text, language))
    }

    fn speak<'a>(&'a self, text: &'a str, hint: &'a str, on_start: &'a dyn Fn()) -> LocalBoxFuture<'a, Result<()>> {
        Box::pin(self.say(text, hint, false, on_start))
    }

    fn speak_family<'a>(&'a self, text: &'a str, hint: &'a str, on_start: &'a dyn Fn()) -> LocalBoxFuture<'a, Result<()>> {
        Box::pin(self.say(text, hint, true, on_start))
    }

    fn allows(&self, model: Model) -> bool {
        self.settings.allows(model)
    }

    /// Elder mode reads every message to the user before it goes out, so there it always asks.
    fn trusts_requests(&self) -> bool {
        self.settings.trust_requests && !self.settings.elder
    }

    fn plans(&self) -> bool {
        self.settings.planning
    }

    fn memory(&self) -> Option<Rc<Memory>> {
        self.settings.memory.then(|| self.memory.clone())
    }

    fn habits(&self) -> Habits {
        self.settings.habits
    }

    fn freefall(&self) -> bool {
        self.settings.freefall
    }

    fn elder(&self) -> bool {
        self.settings.elder
    }

    fn slow(&self, on: bool) {
        self.slow.set(on);
    }

    fn hush(&self) {
        let voice = self.voice.borrow_mut().take();
        if let Some((_, stop)) = voice {
            stop.cancel();
            (self.emit)(Event::Hush);
        }
        self.soft(false); // For the next sentence.
    }

    fn place(&self) -> LocalBoxFuture<'_, String> {
        let place = (self.place)();
        Box::pin(async { place.await.unwrap_or_default() })
    }

    fn show(&self, what: Show) {
        (self.emit)(match what {
            Show::State(state) => Event::State(state.name()),
            Show::User(text) => Event::User(text),
            Show::Dost(text) => Event::Dost(text),
            Show::Help => Event::Help,
            Show::Buttons(yes, no) => Event::Buttons((yes, no)),
            Show::Ask(question) => Event::Ask(question),
            Show::Guide(card) => Event::Guide(card),
            Show::Error(message) => Event::Error(message),
            Show::Paused(why) => Event::Paused(why),
            Show::List(list) => Event::List(list),
            Show::Halt => Event::Halt,
            Show::Timing(name, ms) => Event::Timing((name, ms)),
            Show::Step(step) => {
                if step.name.ends_with("_later") && step.state == StepState::Done {
                    // The list on the screen follows. The store can be slow, so do not wait for it here.
                    let (later, emit) = (self.later.clone(), self.emit.clone());
                    rt::spawn(async move {
                        if let Ok(list) = later.list().await {
                            emit(Event::Later(list));
                        }
                    });
                }
                Event::Step(step)
            }
        });
    }
}
