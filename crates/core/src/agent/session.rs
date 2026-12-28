//! One conversation with the user: what they said, what Dost is doing, and who may talk now.
//! It knows nothing about windows or the network. The engine gives it both, and the tests give it others.
use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    mem,
    pin::pin,
    rc::Rc,
};

use serde_json::Value;
use tokio::sync::{Notify, oneshot};
use unicode_properties::{GeneralCategoryGroup as Group, UnicodeGeneralCategory};

mod list;
mod side;

pub use list::{Change, Waits};

use list::Queued;

use super::{
    echo::sounds_like,
    elder::{Again, CALL_FAMILY, Nag, OFFER, REMINDER, Reminded, asks_again, asks_for_home, cannot_hear, is_done, wants_to_ask},
    follow::{
        Follow, When, Wish, asks_for_language, asks_to_queue, can_mean_close, clear_follow, ends_all, guess_follow, is_question, language_name, opening,
        read_follow, takes_back, writes,
    },
    fraud::{CHECK_FRAUD, Found, asks_if_fraud},
    guide::{Card, GUIDE, Help, KNOWS, Lesson, Screen, Taught, Voice, asks_to_do, asks_to_learn, teach},
    planner::{PLAN, Planner},
    prompt::user_message,
    read_back::{foreign, kept},
    run::{Agent, Chat, Message, Step, StepState, Trail, close_open_calls, for_model, only_looks, trim},
    safety::{Answer, Confirm, Decide, Done, FIELD_LETTERS, Reply, SafetyGate, did_work, read_reminder_reply, read_reply, read_step_reply, sends},
    seen::Seen,
    tool::{Args, Output, Tool, cut},
    voice::{Talk, may_be_family},
};
use crate::{
    Error, LocalBoxFuture, Result, Signal,
    languages::can_be_in,
    memory::{Kind, Memo, Memory, advice, hide_codes},
    rt::{ms, sleep},
    sarvam::{
        chat::{ChatReply, ChatRequest, Think},
        documents::ascii_digit,
    },
    settings::{Habits, Model},
};

/// How long after a sentence of Dost its echo can still arrive, when nobody knows when the talking began.
const ECHO_TAIL_MS: f64 = 1500.0;
/// The same from the first sound. Sarvam needs up to 0.45 s to notice it, and a wireless speaker plays later.
const ECHO_LAG_MS: f64 = 700.0;
/// How long the answer to a question inside a lesson still belongs to that lesson.
const LESSON_WAIT_MS: f64 = 120_000.0;
/// How long the list waits for the end of a sentence that the user began while Dost talked.
const SENTENCE_MS: u64 = 6000;
const LESSON: &str = "(Not from the user: a note by Dost.) The user wants to learn to do this themselves. Read the screen, then teach with guide, one step at a time. \
                      Do not click, type, open or send anything: Dost refuses it in a lesson. Write the sentence of each step in the language of the user.";
const PAUSED: &str = "(The task was paused, and the user may have changed the screen. Read the screen again before you act.)";
const NEW_TASK: &str = "(A note by Dost: this is a new task, and the one before is over. Do not go on with it, also not with parts that are still open. \
                        What was said before only explains words that point back to it. Read the screen again before you act.)";
const CORRECTED: &str = "(A note by Dost: this belongs to the task that is open. Keep what is done and still right, also a draft that is there: change only what is wrong now. \
                         Drop the steps that do not fit any more. Nothing that the user allowed before counts now. Read the screen again before you act. \
                         If something was already sent, bought or deleted before these words, say so.)";
const NEW_WORDS: &str = "(A note by Dost: the task before was not finished. Go on with it only if these words correct it or add to it. If they ask for something else, \
                         it is over. Read the screen again before you act.)";

pub(super) fn words(text: &str) -> Vec<String> {
    let is_word = |c: char| matches!(c.general_category_group(), Group::Letter | Group::Mark | Group::Number);
    text.to_lowercase().split(|c| !is_word(c)).filter(|w| !w.is_empty()).map(str::to_owned).collect()
}

/// When the user began to say something. The words come later, and in elder mode some seconds later.
#[derive(Debug, Clone, Copy)]
pub struct Began {
    /// The question that was open then.
    question: Option<u64>,
    at: f64,
    /// Sarvam heard the first sound. Without it, `at` is the time of the words.
    seen: bool,
}

/// True when the microphone heard Dost's own voice and not the user.
pub fn is_echo(heard: &str, spoken: &str) -> bool {
    let said: HashSet<_> = words(spoken).into_iter().collect();
    let got = words(heard);
    let same = got.iter().filter(|w| said.contains(*w)).count();
    !got.is_empty() && same as f64 / got.len() as f64 >= 0.7
}

/// The same, also when Saaras wrote the words in other letters than Dost.
fn comes_back(heard: &str, spoken: &str) -> bool {
    (is_echo(heard, spoken) || sounds_like(heard, spoken)) && !adds_to(heard, spoken)
}

/// The user says the words of a question again and puts their own to them: "haan, bhej do", or 7 and not 5. A microphone does not do that.
fn adds_to(heard: &str, spoken: &str) -> bool {
    // In "haan ya nahi boliye" Dost says the word itself, so there it proves nothing.
    let answers = opening(heard).0.is_some() && !words(spoken).iter().any(|word| opening(word).0.is_some());
    let digits = |text: &str| text.chars().map(ascii_digit).filter(char::is_ascii_digit).collect::<String>();
    let said = digits(spoken);
    // "पाँच" can come back as 5, so a number is new only beside other ones.
    answers || !said.is_empty() && words(heard).iter().any(|word| !said.contains(&digits(word)))
}

/// Word for word a part of what Dost said.
fn is_quote(heard: &str, spoken: &str) -> bool {
    let (got, said) = (words(heard), words(spoken));
    !got.is_empty() && said.windows(got.len()).any(|part| part == got)
}

/// A short, plain refusal. It needs no model, and a wrong guess here only stops an action.
fn is_no(text: &str) -> bool {
    const NO: [&str; 14] = ["no", "nope", "stop", "cancel", "don't", "nahi", "nahin", "mat", "ruko", "band", "नहीं", "मत", "रुको", "रुकिए"];
    let said = text.to_lowercase();
    let said: Vec<_> = said.split(|c: char| c.is_whitespace() || matches!(c, ',' | '.' | '!' | '?' | '।')).filter(|w| !w.is_empty()).collect();
    (1..=2).contains(&said.len()) && NO.contains(&said[0])
}

/// A yes just after Dost stopped talking. What the microphone still hears of a sentence is its end, so "yes" alone is no echo of "Please say yes or no".
/// "Yes or" is one.
fn is_late_yes(text: &str, spoken: &str) -> bool {
    const YES: [&str; 12] = ["yes", "yeah", "yep", "haan", "han", "haa", "ji", "हाँ", "हां", "जी", "ஆமாம்", "అవును"];
    let said = words(text);
    (1..=2).contains(&said.len()) && said.iter().all(|word| YES.contains(&word.as_str())) && words(spoken).last() != said.last()
}

/// English, and not Hindi in English letters. With only a name or a doubt it says no.
pub fn reads_english(text: &str) -> bool {
    const ENGLISH: [&str; 40] = [
        "the", "a", "an", "my", "me", "to", "on", "off", "in", "and", "of", "for", "is", "it", "this", "that", "with", "from", "please", "turn", "what",
        "when", "how", "find", "tell", "add", "set", "send", "delete", "search", "show", "read", "at", "do", "not", "your", "you", "i", "up", "where",
    ];
    const HINDI: [&str; 40] = [
        "karo", "kar", "kardo", "hai", "hain", "mein", "mai", "main", "ka", "ki", "ke", "ko", "se", "par", "pe", "aur", "nahi", "mat", "kya", "kaise", "kab",
        "kahan", "dikhao", "batao", "kholo", "bhejo", "chalao", "lagao", "do", "mujhe", "mera", "meri", "mere", "yeh", "ye", "woh", "wala", "wali", "abhi",
        "phir",
    ];
    let said = words(text);
    let has = |list: &[&str], but: &str| said.iter().filter(|w| list.contains(&w.as_str()) && w.as_str() != but).count();
    text.is_ascii() && has(&ENGLISH, "") >= 1 && said.len() >= 3 && has(&HINDI, "do") == 0
}

/// Out of a video come whole sentences, and none of them is a request. The user says a few words to end it, or begins with the name.
pub fn is_for_dost(text: &str) -> bool {
    const END: [&str; 16] = ["stop", "cancel", "enough", "pause", "ruko", "ruk", "roko", "band", "bas", "रुको", "रुक", "रुकिए", "रोको", "बंद", "बस", "रुकिये"];
    let said = words(text);
    said.len() <= 5 && said.iter().any(|word| END.contains(&word.as_str())) || said.iter().take(2).any(|word| ["dost", "दोस्त"].contains(&word.as_str()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Idle,
    Thinking,
    Speaking,
    Asking,
    /// The user has the mouse. The task waits for "continue".
    Paused,
    /// A lesson: the user does the steps, so Dost has no hands.
    Guiding,
}

impl State {
    pub fn name(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Thinking => "thinking",
            Self::Speaking => "speaking",
            Self::Asking => "asking",
            Self::Paused => "paused",
            Self::Guiding => "guiding",
        }
    }
}

/// What the session shows.
#[derive(Debug, Clone)]
pub enum Show {
    State(State),
    User(String),
    Dost(String),
    /// Dost said if something looks like a fraud. The panel has buttons to call somebody.
    Help,
    Step(Step),
    /// The names of the two buttons under the next question.
    Buttons(&'static str, &'static str),
    /// A question for the user, or None when it is answered.
    Ask(Option<String>),
    /// The present step of a lesson, or None when it is over.
    Guide(Option<Card>),
    Error(String),
    /// Why the task waits, in one short line.
    Paused(String),
    /// The tasks that wait for their turn.
    List(Vec<Waits>),
    /// The work of a task ended before its answer. What still runs on the computer must end too.
    Halt,
    Timing(&'static str, u64),
}

pub trait Deps: Chat + Decide {
    /// An English sentence of Dost in another language.
    fn translate<'a>(&'a self, text: &'a str, language: &'a str) -> LocalBoxFuture<'a, Result<String>>;
    /// The same for an answer, which can be in any language.
    fn retell<'a>(&'a self, text: &'a str, language: &'a str) -> LocalBoxFuture<'a, Result<String>> {
        self.translate(text, language)
    }
    /// Says the text. Resolves when the user has heard it, or when `hush` stops it.
    fn speak<'a>(&'a self, text: &'a str, hint: &'a str, on_start: &'a dyn Fn()) -> LocalBoxFuture<'a, Result<()>>;
    /// The same in the voice of a family member, when the user has one and it is on.
    fn speak_family<'a>(&'a self, text: &'a str, hint: &'a str, on_start: &'a dyn Fn()) -> LocalBoxFuture<'a, Result<()>> {
        self.speak(text, hint, on_start)
    }
    fn hush(&self);
    /// A name for the place where the user is, or an empty text.
    fn place(&self) -> LocalBoxFuture<'_, String>;
    fn show(&self, what: Show);
    /// False when the user turned the model off.
    fn allows(&self, _: Model) -> bool {
        true
    }
    /// True when the user turned on "Skip per-action prompts for authorized actions".
    fn trusts_requests(&self) -> bool {
        false
    }
    /// True when a planner works beside the agent: "Multi-agent planning" in the settings.
    fn plans(&self) -> bool {
        false
    }
    /// None when the user turned the memory off.
    fn memory(&self) -> Option<Rc<Memory>> {
        None
    }
    fn habits(&self) -> Habits {
        Habits::default()
    }
    /// "Freefall" in the settings.
    fn freefall(&self) -> bool {
        false
    }
    /// Elder mode in the settings.
    fn elder(&self) -> bool {
        false
    }
    /// The user wants a slower voice from now on, or the normal one again.
    fn slow(&self, _: bool) {}
    /// Milliseconds on any clock.
    fn clock(&self) -> f64 {
        crate::rt::clock()
    }
}

#[derive(Clone)]
struct Run {
    id: u64,
    abort: Signal,
    done: Signal,
}

struct Waiting {
    id: u64,
    asked: Asked,
    /// The question in English, and the part that is never translated. Dost can ask it again in another language.
    sentence: Rc<str>,
    exact: Rc<str>,
    message: bool,
    buttons: (&'static str, &'static str),
    /// The user has to do something and does not give permission.
    step: bool,
    /// A task asks it, and not Dost itself.
    task: bool,
    settle: Option<oneshot::Sender<Reply>>,
}

const YES_NO: (&str, &str) = ("Yes, do it", "No");
/// Under a reminder that only wants to be seen.
const SEEN: (&str, &str) = ("OK", "Close");
/// Under a task that another device can start.
const SKIP: (&str, &str) = ("OK", "Skip it");

/// The user wants something else in the moment of a reminder.
fn wants(reply: Option<Reply>) -> Option<String> {
    reply.filter(|reply| reply.answer == Answer::Change).map(|reply| reply.text)
}

/// Only the words of a reminder ask for nothing. All other words with buttons are a question.
fn talk_of(buttons: (&str, &str)) -> Talk {
    if buttons == SEEN || buttons == REMINDER { Talk::Reminder } else { Talk::Rest }
}

/// A question in the language of the user.
#[derive(Clone)]
struct Asked {
    /// Only the sentence of Dost. A reply answers this.
    own: Rc<str>,
    /// All that the user sees.
    question: Rc<str>,
    /// All that the user hears. A message in another language is on the screen as it is, and the voice says what it means.
    spoken: Rc<str>,
}

/// A question for the user, and its two buttons.
struct Question<'a> {
    buttons: (&'static str, &'static str),
    /// In English. Dost translates it.
    sentence: &'a str,
    /// Shown as it is.
    exact: &'a str,
    /// `exact` is what goes out to somebody.
    message: bool,
    step: bool,
    task: bool,
}

/// Words that no task has yet, because Dost still finds out what they mean.
#[derive(Default)]
struct Fresh {
    /// For the model, as the user said it.
    text: String,
    /// For the task, without the wish for a language.
    goal: String,
}

fn add(to: &mut String, line: &str) {
    if !to.is_empty() {
        to.push('\n');
    }
    to.push_str(line);
}

struct Inner {
    messages: Vec<Message>,
    /// How Dost talks now, for the end of the system prompt. It is not in `messages`, so a change counts from the next answer, also in an open task.
    style: String,
    run: Option<Run>,
    waiting: Option<Waiting>,
    /// This question opened while the user was already talking. So a "haan" in those words was about something else, and is no yes to it.
    unasked: Option<u64>,
    saying: Option<(u64, Rc<str>)>,
    said_at: f64,
    /// When words of the user made Dost quiet the last time.
    quiet_at: f64,
    last_said: Rc<str>,
    /// What the user wants now: the planner, the gate and the check of the result all get this. It ends with the task.
    request: String,
    /// When the user asked for it: the number of the wish. The highest one is the last wish.
    born: u64,
    fresh: Fresh,
    /// Dost finds out what the newest words mean. Words after them end this, and take them with them.
    sort: Option<Run>,
    /// An answer beside the task.
    side: Option<Run>,
    /// While this is not zero, no new action begins.
    holds: usize,
    /// The action that runs now.
    running: Option<String>,
    /// Dost swipes through videos now, and people talk in them.
    feed: bool,
    /// The agent works on the request, and not only a question of Dost is open.
    working: bool,
    /// What this task did so far, also before a correction or a break.
    steps: Vec<String>,
    /// The same as in `Trail`.
    unseen: bool,
    /// The risky actions among them.
    done: Done,
    /// The words of the task changed while it ran, so its way teaches nothing.
    corrected: bool,
    /// Dost took this task from the list, so the user did not start it in this moment.
    queued: bool,
    /// The user talked into the voice of Dost, and their sentence is not complete yet.
    cut: bool,
    list: Vec<Queued>,
    /// What the tools showed in this conversation.
    seen: Seen,
    /// Questions beside the task and their answers. They go into the history when the task does not use it.
    talk: Vec<Message>,
    /// The last answer of a task, for "say that in Hindi", and what it was.
    answer: String,
    answer_talk: Talk,
    /// What the check for a fraud found in this task. Its fixed words take the place of the answer.
    verdict: Option<Found>,
    /// The language that the user asked for in words. It stays until they ask for another one.
    wanted: Option<&'static str>,
    paused: bool,
    /// The user stopped a step of this task, so Dost does not ask for it again.
    no_step: bool,
    /// The user said no, or the words came from a saved task. Then Dost asks before every risky action of this task.
    no_trust: bool,
    /// Actions that already used the permission in the request.
    spent: HashSet<String>,
    view: String,
    /// The language before the user typed English.
    before_typing: Option<String>,
    language: String,
    /// The user asked to learn. It ends with the task, but not with a question of Dost.
    lesson: bool,
    /// When Dost asked that question.
    asked_at: f64,
}

/// What Dost can say about a task that ended in the middle.
enum Left {
    /// No task was open, or the user did the steps of it.
    Unknown,
    /// The list of what the task did proves that nothing went out.
    Clean,
    /// An action ended in the middle, or one of the steps can have sent something.
    Maybe,
    Did(String),
}

impl Left {
    /// In English. Dost translates it.
    fn words(&self, lead: &str) -> String {
        match self {
            Self::Unknown => lead.into(),
            Self::Clean => format!("{lead} Nothing was sent."),
            Self::Maybe => format!("{lead} The last step may have worked already, so please look at it."),
            Self::Did(what) => format!("{lead} Before that I already did this: {what}."),
        }
    }
}

impl Inner {
    /// `running`: a stop ended an action in the middle. `others`: a task in the list did something before, and it is over too.
    fn left(&self, running: bool, others: bool) -> Left {
        // In a lesson the user does the steps, and Dost cannot know what they sent.
        if self.request.is_empty() || self.lesson || others {
            return Left::Unknown;
        }
        if running {
            return Left::Maybe;
        }
        let done = self.done.borrow();
        if !done.is_empty() {
            let done: Vec<_> = done.iter().take(2).map(|(action, place)| cut(&format!("{action} in {place}"), 120)).collect();
            return Left::Did(done.join(", "));
        }
        // "Ctrl+Enter" sends a mail too.
        let sent = |step: &String| sends(step) || step.to_lowercase().ends_with("enter");
        if self.unseen || self.steps.iter().any(sent) { Left::Maybe } else { Left::Clean }
    }

    /// Permission never goes from one task to the next.
    fn end_task(&mut self) {
        self.request.clear();
        self.steps.clear();
        self.unseen = false;
        self.done = Done::default();
        self.corrected = false;
        self.queued = false;
        self.spent.clear();
        self.no_trust = false;
        self.lesson = false;
    }
}

/// If a task worked. None when nobody knows, such as after a no from the user, or when it was only an answer.
async fn result(decide: &dyn Decide, request: &str, trail: &Trail, answer: &str) -> Option<bool> {
    if trail.stuck {
        Some(false)
    } else if trail.steps.is_empty() {
        None
    } else if let Some(worked) = trail.worked {
        worked
    } else if trail.ended {
        did_work(decide, request, &trail.steps, answer, &trail.view).await
    } else {
        None
    }
}

/// Keeps the way of a task that worked, and counts when a known way did not. It never disturbs the user.
async fn learn(memory: &Memory, request: &str, known: &[Memo], trail: &Trail, worked: Option<bool>) {
    // An answer without an action teaches nothing.
    if trail.steps.is_empty() && !(trail.stuck && known.iter().any(|m| m.kind == Kind::Workflow)) {
        return;
    }
    let _ = memory.learn(request, known, &trail.steps, worked, crate::rt::now_ms()).await;
}

pub struct Session {
    deps: Rc<dyn Deps>,
    tools: Vec<Tool>,
    next: Cell<u64>,
    /// How often the user stopped everything. Words from before a stop start nothing after it.
    stops: Cell<u64>,
    /// How many tasks Dost began.
    begun: Cell<u64>,
    /// An urgent task takes the place of the open one now.
    trading: Cell<bool>,
    /// The next session waits for the end of the open task, so nothing from the list begins here any more.
    last: Cell<bool>,
    /// Something that others wait for changed: an action ended, or the task may go on.
    moved: Notify,
    s: RefCell<Inner>,
}

/// Runs its action when it goes away, also when the work that owns it is dropped.
struct Finally<F: FnMut()>(F);

impl<F: FnMut()> Drop for Finally<F> {
    fn drop(&mut self) {
        (self.0)();
    }
}

impl Session {
    pub fn new(deps: Rc<dyn Deps>, language: &str, system: &str, tools: Vec<Tool>) -> Self {
        let language = if language.is_empty() || language == "auto" { "hi-IN" } else { language };
        Self {
            deps,
            tools,
            next: Cell::new(1),
            stops: Cell::new(0),
            begun: Cell::new(0),
            trading: Cell::new(false),
            last: Cell::new(false),
            moved: Notify::new(),
            s: RefCell::new(Inner {
                messages: vec![Message::System(system.to_owned())],
                style: String::new(),
                run: None,
                waiting: None,
                unasked: None,
                saying: None,
                said_at: f64::NEG_INFINITY,
                quiet_at: f64::NEG_INFINITY,
                last_said: "".into(),
                request: String::new(),
                born: 0,
                fresh: Fresh::default(),
                sort: None,
                side: None,
                holds: 0,
                running: None,
                feed: false,
                working: false,
                steps: Vec::new(),
                unseen: false,
                done: Done::default(),
                corrected: false,
                queued: false,
                cut: false,
                list: Vec::new(),
                seen: Seen::default(),
                talk: Vec::new(),
                answer: String::new(),
                answer_talk: Talk::Rest,
                verdict: None,
                wanted: None,
                paused: false,
                no_step: false,
                no_trust: false,
                spent: HashSet::new(),
                view: String::new(),
                language: language.to_owned(),
                before_typing: None,
                lesson: false,
                asked_at: f64::NEG_INFINITY,
            }),
        }
    }

    pub fn busy(&self) -> bool {
        self.s.borrow().run.is_some()
    }

    /// The open task is the last one of this session. The list waits for the next one.
    pub fn is_last(&self) {
        self.last.set(true);
    }

    /// The talk goes on, and the next answer has the new style.
    pub fn set_style(&self, style: String) {
        self.s.borrow_mut().style = style;
    }

    /// A question of Dost is open.
    pub fn asks(&self) -> bool {
        self.s.borrow().waiting.is_some()
    }

    /// Dost only waits for the answer to a reminder, or to the offer after it. Nothing else runs.
    pub fn reminds(&self) -> bool {
        self.s.borrow().waiting.as_ref().is_some_and(|w| [REMINDER, OFFER].contains(&w.buttons))
    }

    /// Dost teaches now. Without the tool for it, such as in the extension, there are no lessons.
    fn lesson(&self) -> bool {
        self.s.borrow().lesson && self.tools.iter().any(|tool| tool.name == GUIDE)
    }

    fn id(&self) -> u64 {
        self.next.replace(self.next.get() + 1)
    }

    fn state(&self, state: State) {
        self.deps.show(Show::State(state));
    }

    /// Dost stops talking, and the work goes on.
    pub fn hush(&self) {
        self.deps.hush();
    }

    /// Words arrive while the user is still talking. Two of them are enough to make Dost quiet. True when they are the voice of Dost.
    pub fn heard_partial(&self, text: &str) -> bool {
        let saying = self.s.borrow().saying.clone();
        let Some((_, saying)) = saying.filter(|_| words(text).len() >= 2) else { return false };
        if comes_back(text, &saying) {
            return true;
        }
        let now = self.deps.clock();
        {
            let mut s = self.s.borrow_mut();
            (s.cut, s.quiet_at) = (true, now);
        }
        self.deps.hush();
        false
    }

    /// The user begins to talk now.
    pub fn begins(&self) -> Began {
        Began { question: self.s.borrow().waiting.as_ref().map(|w| w.id), at: self.deps.clock(), seen: true }
    }

    /// Words came, and nobody noticed when they began.
    pub fn began_unseen(&self) -> Began {
        Began { seen: false, ..self.begins() }
    }

    /// The microphone heard Dost and not the user.
    pub fn is_own_voice(&self, text: &str, began: Began) -> bool {
        let s = self.s.borrow();
        let late = if began.seen { ECHO_LAG_MS } else { ECHO_TAIL_MS };
        let own = match &s.saying {
            // The first words made Dost quiet, so somebody talks.
            _ if began.seen && s.quiet_at >= began.at => is_quote(text, &s.last_said),
            Some((_, saying)) => comes_back(text, saying),
            // The echo of the last sentence begins while Dost still talks. How long Sarvam then waits for the end of it does not matter. Who
            // begins later answers, and can use the same words: "Ravi ko" or "baad mein".
            None => began.at - s.said_at < late && comes_back(text, &s.last_said),
        };
        // A plain no to an open question always counts, also when Dost just said "yes or no". A yes gives a permission, so it counts only when it
        // cannot be the voice of Dost.
        let clear = is_no(text) || s.saying.is_none() && is_late_yes(text, &s.last_said);
        own && !(s.waiting.is_some() && clear)
    }

    /// A complete sentence from the microphone.
    pub async fn heard(&self, text: &str, language: Option<&str>) {
        self.heard_since(text, language, self.began_unseen()).await;
    }

    /// The same, when it is known when the user began.
    pub async fn heard_since(&self, text: &str, language: Option<&str>, began: Began) {
        if self.is_own_voice(text, began) {
            return;
        }
        {
            let mut s = self.s.borrow_mut();
            // Out of a video come words too.
            if s.feed && !is_for_dost(text) {
                return;
            }
            s.unasked = s.waiting.as_ref().map(|w| w.id).filter(|id| began.question != Some(*id));
            if let Some(language) = language.filter(|_| s.wanted.is_none()) {
                s.language = language.to_owned();
            }
        }
        self.submit(text).await;
    }

    /// A request that the user typed. No microphone says its language, so questions follow the words: English for English, and else as before.
    pub async fn typed(&self, text: &str) {
        {
            let mut s = self.s.borrow_mut();
            if s.wanted.is_none() && reads_english(text) {
                if s.before_typing.is_none() {
                    s.before_typing = Some(s.language.clone());
                }
                s.language = "en-IN".into();
            } else if let Some(before) = s.before_typing.take()
                && s.wanted.is_none()
            {
                s.language = before;
            }
        }
        self.submit(text).await;
    }

    /// A complete request, spoken or typed.
    pub async fn submit(&self, text: &str) {
        // The list waited for these words. When they start nothing, it goes on.
        let waited = mem::take(&mut self.s.borrow_mut().cut);
        let begun = self.begun.get();
        self.take(text).await;
        if waited && self.begun.get() == begun {
            self.next_task().await;
        }
    }

    async fn take(&self, text: &str) {
        self.deps.show(Show::User(text.to_owned()));
        // A stop comes before everything else that the words can mean.
        if ends_all(text) && self.ends(text).await {
            return;
        }
        if let Some(how) = asks_again(text)
            && self.again(how).await
        {
            return;
        }
        if self.deps.elder() && cannot_hear(text) && self.louder().await {
            return;
        }
        if asks_if_fraud(text) && self.check_fraud(text).await {
            return;
        }
        if self.deps.elder() && asks_for_home(text) {
            return self.home(false).await;
        }
        let wish = asks_for_language(text).filter(|wish| wish.sure || !self.can_mean_a_text());
        let goal = match &wish {
            Some(wish) => {
                self.speak_in(wish);
                if wish.rest.is_empty() {
                    return self.only_language(text).await;
                }
                wish.rest.as_str()
            }
            None => text,
        };
        if ends_all(goal) && self.ends(goal).await || self.takes_last(goal).await {
            return;
        }
        if self.about_list(goal).await {
            return;
        }
        if self.s.borrow().waiting.is_some() {
            return self.reply(goal).await;
        }
        // "Continue" after a stop: the user starts the list again. As the answer to a question of Dost it means something else.
        let asked = self.s.borrow().answer.trim_end().ends_with(['?', '？']);
        if !(asked || self.open() || self.list().is_empty()) && clear_follow(goal) == Some(Follow::Continue) {
            return self.change_list(Change::Start).await;
        }
        self.start(text, goal, None, false).await;
    }

    /// "Stop", "chhod do": at once, without a model and without a question back. False when the words are about something else.
    async fn ends(&self, text: &str) -> bool {
        let (own, idle) = {
            let s = self.s.borrow();
            let quiet = s.saying.is_none() && s.sort.is_none() && s.side.is_none();
            (s.waiting.as_ref().is_some_and(|w| !w.task), quiet && s.run.is_none() && !s.paused && s.list.is_empty())
        };
        if own {
            // A reminder or an offer gets a no, and learns from it. The work before it ends too.
            self.clear_list();
            {
                let mut s = self.s.borrow_mut();
                s.end_task();
                s.fresh = Fresh::default();
                s.paused = false;
            }
            self.reply(text).await;
            return true;
        }
        // When Dost does nothing, "band karo" is about a window or the music.
        if idle && can_mean_close(text) {
            return false;
        }
        self.stop().await;
        true
    }

    /// "Don't do the last thing anymore". False when the words are about something else.
    async fn takes_last(&self, text: &str) -> bool {
        let Some(last) = takes_back(text) else { return false };
        let asked = self.s.borrow().waiting.as_ref().map(|w| w.task);
        match asked {
            // "Don't do it" is the answer to the question.
            Some(_) if !last => return false,
            Some(false) => self.press(Answer::No),
            // "Cancel it" can be about a window when Dost does nothing.
            None if !(last || self.open() || !self.list().is_empty()) => return false,
            _ => self.cancel_last().await,
        }
        true
    }

    /// "Hindi mein" can be the answer to a question of Dost, or about the mail that it writes.
    fn can_mean_a_text(&self) -> bool {
        let s = self.s.borrow();
        if s.request.is_empty() { s.answer.trim_end().ends_with(['?', '？']) } else { writes(&s.request) }
    }

    fn speak_in(&self, wish: &Wish) {
        let mut s = self.s.borrow_mut();
        s.language = wish.code.to_owned();
        s.wanted = Some(wish.code);
    }

    /// The user wants another language and nothing else. That allows nothing, starts nothing and stops nothing.
    async fn only_language(&self, text: &str) {
        if self.s.borrow().waiting.is_some() {
            return self.ask_again().await;
        }
        if self.busy() && !self.s.borrow().request.is_empty() {
            return; // The task goes on, and its answer comes in the new language.
        }
        self.deps.hush();
        if !self.turn().await {
            return;
        }
        let (run, _finish) = self.begin();
        let paused = self.paused();
        let answer = if paused { String::new() } else { self.s.borrow().answer.clone() };
        self.state(State::Thinking);
        let words = async {
            Ok(if paused {
                self.translate("Okay. The task is still paused. Say continue when I should go on.").await
            } else if answer.is_empty() {
                self.translate("Okay, I will talk to you in this language now.").await
            } else {
                self.retold(&answer, true).await
            })
        };
        let Ok(words) = crate::until(&run.abort, words).await else { return };
        let talk = if answer.is_empty() { Talk::Rest } else { self.s.borrow().answer_talk };
        if !answer.is_empty() {
            let mut s = self.s.borrow_mut();
            s.messages.push(Message::User(text.to_owned()));
            s.messages.push(Message::Assistant { content: words.clone(), calls: Vec::new() });
            s.answer.clone_from(&words);
        }
        self.deps.show(Show::Dost(words.clone()));
        self.say(talk, &words, &|| {}).await;
        if !run.abort.is_cancelled() {
            self.state(if self.paused() { State::Paused } else { State::Idle });
        }
    }

    /// Says the open question or the last answer again, at once and without a model. False when there is nothing to say again.
    pub async fn again(&self, how: Again) -> bool {
        if how != Again::Same {
            self.deps.slow(how == Again::Slower);
        }
        let open = self.s.borrow().waiting.as_ref().map(|w| (w.id, w.asked.spoken.clone(), talk_of(w.buttons)));
        if let Some((id, question, talk)) = open {
            self.deps.hush();
            self.say(talk, &question, &|| {}).await;
            if self.is_waiting(id) {
                self.state(State::Asking);
            }
            return true;
        }
        let (answer, talk) = {
            let s = self.s.borrow();
            // While a task runs, the old answer would only confuse.
            (if s.request.is_empty() { s.answer.clone() } else { String::new() }, s.answer_talk)
        };
        if answer.is_empty() {
            // The new pace counts from the next words, and the task goes on.
            return how != Again::Same && self.busy();
        }
        self.deps.hush();
        if self.turn().await {
            let (run, _finish) = self.begin();
            self.deps.show(Show::Dost(answer.clone()));
            let said = async {
                self.say(talk, &answer, &|| {}).await;
                Ok(())
            };
            if crate::until(&run.abort, said).await.is_ok() {
                self.state(if self.paused() { State::Paused } else { State::Idle });
            }
        }
        true
    }

    /// "Awaaz nahi aa rahi": the phone gets louder, and Dost says the last words again. No model, and an open question stays open.
    /// False when this place has no sound to change.
    async fn louder(&self) -> bool {
        let Some(tool) = self.tools.iter().find(|tool| tool.name == "media") else { return false };
        if tool.run(Args::from_iter([("action".to_owned(), Value::from("volume_up"))])).await.is_err() {
            return false;
        }
        if !self.again(Again::Same).await {
            let words = self.translate("Can you hear me now? If not, say it again.").await;
            self.announce(&words).await;
        }
        true
    }

    /// "Is this a fraud?": Dost itself looks at the screen and answers. Beside a task too, and then an open question stays open.
    /// False when Dost cannot look here.
    async fn check_fraud(&self, text: &str) -> bool {
        let Some(tool) = self.tools.iter().find(|tool| tool.name == CHECK_FRAUD) else { return false };
        // The task does not leave the screen that the user asks about.
        let hold = self.hold();
        let (open, alone) = {
            let s = self.s.borrow();
            (s.waiting.as_ref().map(|w| w.id), s.waiting.is_none() && s.run.is_none() && !s.paused)
        };
        if alone {
            self.state(State::Thinking);
        }
        self.beside(async |_| {
            let found = Found::read(&tool.run(Args::new()).await?.text).unwrap_or_default();
            let words = self.fraud_words(&found).await;
            {
                let mut s = self.s.borrow_mut();
                s.talk.extend([Message::User(text.to_owned()), Message::Assistant { content: words.clone(), calls: Vec::new() }]);
                if s.request.is_empty() {
                    s.answer.clone_from(&words);
                    s.answer_talk = Talk::Rest;
                }
            }
            self.deps.show(Show::Help);
            if alone {
                self.state(State::Speaking);
            }
            Ok(words)
        })
        .await;
        drop(hold);
        if open.is_some_and(|id| self.is_waiting(id)) {
            self.ask_again().await;
        }
        true
    }

    /// One of the two fixed sentences, and at most two reasons. No model writes them.
    async fn fraud_words(&self, found: &Found) -> String {
        let language = self.language();
        let mut words = match found.sentence(&language) {
            Some(sentence) => sentence.to_owned(),
            None => self.translate(found.sentence("en").unwrap_or_default()).await,
        };
        for sign in found.signs.iter().take(2) {
            // The sentence itself says what to do, so a reason without a translation stays away.
            if let Ok(why) = self.deps.translate(sign.why(), &language).await {
                words.push(' ');
                words.push_str(&why);
            }
        }
        words
    }

    /// The open question again, in the language that the user wants now, or after something in between. It stays open.
    async fn ask_again(&self) {
        let open = self.s.borrow().waiting.as_ref().map(|w| (w.id, w.sentence.clone(), w.exact.clone(), w.message, w.buttons));
        let Some((id, sentence, exact, message, buttons)) = open else { return };
        self.deps.hush();
        let asked = self.question(&sentence, &exact, message).await;
        if !self.is_waiting(id) {
            return;
        }
        if let Some(waiting) = &mut self.s.borrow_mut().waiting {
            waiting.asked = asked.clone();
        }
        self.deps.show(Show::Buttons(buttons.0, buttons.1));
        self.deps.show(Show::Ask(Some(asked.question.to_string())));
        self.say(talk_of(buttons), &asked.spoken, &|| {}).await;
        if self.is_waiting(id) {
            self.state(State::Asking);
        }
    }

    /// A question of Dost in the language of the user, also when that changes in this moment.
    async fn question(&self, sentence: &str, exact: &str, message: bool) -> Asked {
        let join = |parts: [&str; 3]| -> Rc<str> { parts.into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join("\n").into() };
        loop {
            let language = self.language();
            let unread = if message && self.deps.elder() { foreign(exact, &language) } else { None };
            let told = async {
                match &unread {
                    Some(text) => self.read_back(text, &language).await,
                    None => String::new(),
                }
            };
            let (own, told) = tokio::join!(self.translate(sentence), told);
            if self.s.borrow().language == language {
                let spoken = join([&own, if told.is_empty() { exact } else { &told }, ""]);
                return Asked { question: join([&own, &told, exact]), spoken, own: own.into() };
            }
        }
    }

    /// What a message says, in the language of the user, before it goes out. When no translation keeps the numbers and the days, Dost says that.
    async fn read_back(&self, text: &str, code: &str) -> String {
        const WRONG: &str = "I cannot read this message to you without a mistake. Ask somebody to look at it before you say yes.";
        let told = async {
            if let Some(told) = self.deps.retell(text, code).await.ok().and_then(|told| kept(text, &told, code)) {
                return Some(told);
            }
            kept(text, &self.retell_by_model(text, code).await?, code)
        };
        // The gate cuts a very long message.
        let lead = if text.ends_with('…') { "The message is long. It begins like this:" } else { "This is the message:" };
        match tokio::join!(self.translate(lead), told) {
            (lead, Some(told)) => format!("{lead} {told}"),
            (_, None) => self.translate(WRONG).await,
        }
    }

    /// An answer in the language that the user asked for. `late`: the model did not know about the wish when it wrote the answer.
    async fn retold(&self, answer: &str, late: bool) -> String {
        let mut late = late;
        loop {
            let Some(code) = self.s.borrow().wanted else { return answer.to_owned() };
            let told = if !late && can_be_in(answer, code) { answer.to_owned() } else { self.retell(answer, code).await };
            if self.s.borrow().wanted == Some(code) {
                return told;
            }
            late = true;
        }
    }

    async fn retell(&self, answer: &str, code: &str) -> String {
        if let Ok(told) = self.deps.retell(answer, code).await {
            return told;
        }
        self.retell_by_model(answer, code).await.unwrap_or_else(|| answer.to_owned())
    }

    /// Without the translation, Sarvam 105B can do it. It gets no tools, so it cannot do anything again.
    async fn retell_by_model(&self, text: &str, code: &str) -> Option<String> {
        // With "say it in Bengali", it wrote the English words in Bengali letters.
        let language = language_name(code);
        let order = format!(
            "Translate the text of the user into {language}, in the script of {language}, with everyday words. Keep every name, number, date, time and link. \
             Write each number with the same digits as the text. Write only the result."
        );
        let messages = [Message::System(order), Message::User(text.to_owned())];
        let request =
            ChatRequest { messages: for_model(&messages), tools: &Value::Null, signal: &Signal::new(), think: Think::No, picture: None, several: false };
        self.deps.chat(request).await.ok()?.message.content.filter(|told| !told.trim().is_empty())
    }

    /// The words that Dost sorts now. Newer ones end this, and take the words with them.
    fn sort(&self) -> (Run, impl Drop + '_) {
        let sort = Run { id: self.id(), abort: Signal::new(), done: Signal::new() };
        if let Some(before) = self.s.borrow_mut().sort.replace(sort.clone()) {
            before.abort.cancel();
        }
        let id = sort.id;
        let finish = Finally(move || {
            self.s.borrow_mut().sort.take_if(|sort| sort.id == id);
        });
        (sort, finish)
    }

    /// Starts with new words. `known` says what they mean, when that is clear. `careful`: Dost asks before every risky action, whatever the words say.
    async fn start(&self, text: &str, goal: &str, known: Option<Follow>, careful: bool) {
        let paused = self.paused();
        // A no to a paused task or to a lesson ends it, and starts nothing. What waits stays in the list.
        if is_no(text) && (paused || self.busy() && self.lesson()) {
            self.halt(true).await;
            return;
        }
        let started = self.deps.clock();
        // The task that runs begins nothing new while Dost thinks about the new words. What it does now comes to its end.
        let hold = self.hold();
        let (sort, _finish) = self.sort();
        let (task, goal) = {
            let mut s = self.s.borrow_mut();
            if !paused && s.run.is_none() && self.deps.clock() - s.asked_at > LESSON_WAIT_MS {
                s.lesson = false;
            }
            s.no_step = false; // New words, new attempt.
            add(&mut s.fresh.text, text);
            add(&mut s.fresh.goal, goal);
            (s.request.clone(), s.fresh.goal.clone())
        };
        let mut follow = match known {
            _ if task.is_empty() => None,
            Some(follow) => Some(follow),
            None => match self.meaning(&task, &goal, &sort.abort).await {
                Ok(follow) => Some(follow),
                Err(_) => return, // Newer words came, or a stop.
            },
        };
        match follow {
            // The task goes on, or waits, as if nobody had spoken.
            Some(Follow::Ask | Follow::Queue(_)) => {
                let words = mem::take(&mut self.s.borrow_mut().fresh);
                drop(hold);
                if let Some(Follow::Queue(when)) = follow {
                    self.queue(when, &words.goal).await;
                } else {
                    self.answer_beside(&words.goal).await;
                }
                return;
            }
            Some(Follow::Continue) if !self.paused() && self.open() => {
                self.s.borrow_mut().fresh = Fresh::default();
                drop(hold);
                return self.show_state();
            }
            Some(Follow::Stop) => return self.stop().await,
            Some(Follow::Drop | Follow::Last) => {
                self.s.borrow_mut().fresh = Fresh::default();
                drop(hold);
                return if follow == Some(Follow::Drop) { self.forget().await } else { self.cancel_last().await };
            }
            // The model must know how far it came. So this waits for the end of the present action, and not for the end of the task.
            Some(Follow::Change) => self.at_rest().await,
            _ => {}
        }
        if sort.abort.is_cancelled() {
            return;
        }
        self.stop_run().await;
        if sort.abort.is_cancelled() {
            return;
        }
        drop(hold);
        if self.s.borrow().request.is_empty() {
            follow = None; // The task came to its end in that time.
        }
        let text = self.take_on(follow, careful);
        self.work_on(text, started).await;
    }

    /// Does the open task, and then what waits after it, one task at a time.
    async fn work_on(&self, text: String, started: f64) {
        let mut next = Some((text, started));
        while let Some((text, started)) = next {
            self.begun.set(self.begun.get() + 1);
            let (run, finish) = self.begin();
            let over = self.work(&text, &run.abort, started).await;
            // The user spoke into the answer. Their words come first, or Dost would read them as words about the next task.
            let cut = over && self.s.borrow().cut;
            next = if over && !cut { self.take_next().map(|text| (text, self.deps.clock())) } else { None };
            drop(finish);
            if cut {
                sleep(ms(SENTENCE_MS)).await;
                // It was a noise, and no sentence came.
                if mem::take(&mut self.s.borrow_mut().cut) {
                    next = self.take_next_if_free().map(|text| (text, self.deps.clock()));
                }
            }
        }
    }

    /// Makes the fresh words a part of the task, or a task of their own. Returns what the model reads.
    fn take_on(&self, follow: Option<Follow>, careful: bool) -> String {
        let mut s = self.s.borrow_mut();
        let Fresh { text, goal } = mem::take(&mut s.fresh);
        let paused = mem::take(&mut s.paused);
        let mut back = false;
        match follow {
            Some(Follow::Unclear | Follow::New) => {
                // A task from the list that did nothing yet goes back there. The user can speak without knowing that it began.
                if s.queued && s.steps.is_empty() && follow == Some(Follow::New) && clear_follow(&goal) != Some(Follow::New) {
                    let (task, done) = (mem::take(&mut s.request), mem::take(&mut s.done));
                    let task = Queued::back(self.id(), s.born, task, done, s.lesson);
                    s.list.insert(0, task);
                    back = true;
                }
                // Permission, refusals and what the screen showed belong to the task before.
                let lesson = s.lesson && follow == Some(Follow::Unclear);
                s.end_task();
                s.request = goal;
                s.view.clear();
                s.lesson = lesson;
                s.no_trust = careful || follow == Some(Follow::Unclear);
            }
            Some(Follow::Continue) => {}
            // "Tum kar do" and "the second one" take nothing back. All other words can change who gets a mail or what it costs.
            Some(_) => {
                s.no_trust |= careful || !(asks_to_do(&goal) || clear_follow(&goal) == Some(Follow::Change));
                s.corrected = true;
                s.queued = false; // They know what it does.
                add(&mut s.request, &goal);
            }
            None => {
                s.no_trust |= careful;
                add(&mut s.request, &goal);
            }
        }
        if matches!(follow, None | Some(Follow::Unclear | Follow::New)) {
            s.born = self.id();
        }
        if asks_to_learn(&text) {
            s.lesson = true;
        } else if asks_to_do(&text) {
            s.lesson = false;
        }
        drop(s);
        if back {
            self.show_list();
        }
        match follow {
            Some(Follow::New) => format!("{text}\n\n{NEW_TASK}"),
            Some(Follow::Unclear) => format!("{text}\n\n{NEW_WORDS}"),
            Some(Follow::Change) => format!("{text}\n\n{CORRECTED}"),
            _ if paused => format!("{text}\n\n{PAUSED}"),
            _ => text,
        }
    }

    /// How new words belong to the open task. Dost never asks that. When nobody can say it for sure, the model goes on from what was said,
    /// and no permission from before counts.
    async fn meaning(&self, task: &str, words: &str, signal: &Signal) -> Result<Follow> {
        if is_no(words) {
            self.s.borrow_mut().no_trust = true;
            return Ok(Follow::Change);
        }
        if let Some(follow) = clear_follow(words) {
            return Ok(follow);
        }
        let decide: &dyn Decide = &*self.deps;
        let read = crate::until(signal, async { Ok(read_follow(decide, task, "", words).await) }).await?;
        Ok(read.ok().flatten().unwrap_or_else(|| guess_follow(words)))
    }

    /// The user took the mouse or went to another window. The task stops at once and keeps its place.
    pub async fn pause(&self, why: &str) {
        // While a question is open, the user needs the mouse to answer it.
        if !self.busy() || self.s.borrow().waiting.is_some() {
            return;
        }
        self.s.borrow_mut().paused = true;
        self.stop_run().await;
        if self.paused() && !self.busy() {
            self.deps.show(Show::Paused(why.to_owned()));
            self.state(State::Paused);
        }
    }

    pub fn paused(&self) -> bool {
        self.s.borrow().paused
    }

    /// Starts a conversation about a saved task. Dost asks first and begins only after a yes.
    /// `settled` runs when the user has answered, and before the work. Until then the task stays saved. A stop is no answer.
    /// `gone` ends when the user has answered it on another device. Then the question goes away, and nothing starts.
    pub async fn offer(&self, task: &str, gone: impl Future<Output = ()>, settled: impl Future<Output = ()>) {
        if !self.turn().await {
            return;
        }
        let (run, finish) = self.begin();
        let sentence = format!("It is time for this task: {task}. Should I start?");
        let ask = Question { buttons: YES_NO, sentence: &sentence, exact: "", message: false, step: false, task: false };
        let reply = self.confirm_until(ask, &run.abort, gone).await;
        if !run.abort.is_cancelled() {
            settled.await;
        }
        drop(finish);
        if run.abort.is_cancelled() {
            return;
        }
        match reply.unwrap_or(Answer::No.into()) {
            Reply { answer: Answer::Yes, .. } => {
                // A model wrote the text of the task down, so it is not a permission.
                self.saved(&format!("Do this task now: {task}")).await;
            }
            Reply { answer: Answer::Change, text } => self.saved(&format!("About the saved task \"{task}\": {text}")).await,
            _ => {
                if !self.paused() {
                    self.s.borrow_mut().no_trust = false;
                }
                self.state(if self.paused() { State::Paused } else { State::Idle });
                self.next_task().await;
            }
        }
    }

    /// Starts with the words of a saved task. A task that is still paused ends here.
    async fn saved(&self, text: &str) {
        self.deps.show(Show::User(text.to_owned()));
        self.start(text, text, Some(Follow::New), true).await;
    }

    /// Waits until nothing runs. False when the user stopped Dost in that time.
    async fn turn(&self) -> bool {
        let stops = self.stops.get();
        loop {
            let run = self.s.borrow().run.clone();
            match run {
                Some(run) => run.done.cancelled().await,
                None => break,
            }
        }
        self.stops.get() == stops
    }

    /// The time of a reminder has come. Dost says it and waits until the user has seen it. No answer starts anything. After a stop it stays saved.
    pub async fn remind(&self, what: &str, gone: impl Future<Output = ()>, settled: impl Future<Output = ()>) {
        let seen = async |reply: Option<Reply>| {
            if reply.is_some() {
                settled.await;
            }
            wants(reply)
        };
        self.tell(SEEN, &format!("Reminder: {what}."), gone, seen).await;
    }

    /// The time of a task has come that only another device can start. "OK" leaves it to that device.
    /// "Skip it" takes this time away on all devices, and then `skipped` runs. False when the user stopped the question and gave no answer.
    pub async fn point_to(&self, task: &str, device: &str, gone: impl Future<Output = ()>, skipped: impl Future<Output = ()>) -> bool {
        let sentence = format!("It is time for this task: {task}. You can start it here: {device}.");
        let skip = async |reply: Option<Reply>| {
            if reply.as_ref().is_some_and(|reply| reply.answer == Answer::No) {
                skipped.await;
            }
            wants(reply)
        };
        self.tell(SKIP, &sentence, gone, skip).await
    }

    /// Elder mode: says the reminder again and again until the user says "ho gaya" or "baad mein", but not for ever. `then` learns how it ended.
    pub async fn remind_until(&self, what: &str, nag: Nag, gone: impl Future<Output = ()>, then: impl AsyncFnOnce(Reminded)) {
        let ended = Cell::new(None);
        let ends = async {
            let again = async {
                for _ in 1..nag.times {
                    sleep(ms(nag.every_ms)).await;
                    self.ask_again().await;
                }
                sleep(ms(nag.every_ms)).await;
            };
            tokio::select! {
                () = gone => ended.set(Some(Reminded::Gone)),
                () = again => ended.set(Some(Reminded::Missed)),
            }
        };
        let over = async |reply: Option<Reply>| {
            let (how, wish) = match (ended.take(), reply) {
                (Some(how), _) => (how, None),
                (None, Some(Reply { answer: Answer::Yes, .. })) => (Reminded::Done, None),
                // The user wants something else in this moment.
                (None, Some(Reply { answer: Answer::Change, text })) => (Reminded::Later, Some(text)),
                // Also a stop. The reminder comes again, and nobody takes it for done.
                _ => (Reminded::Later, None),
            };
            then(how).await;
            wish
        };
        self.tell(REMINDER, &format!("It is time: {what}. Say when it is done, or say later."), ends, over).await;
    }

    /// After a reminder that nobody answered: the offer to call the trusted person. Dost calls nobody, and the offer ends by itself, or with `gone`.
    /// True when the user says that it is done now.
    pub async fn offer_family(&self, what: &str, nag: Nag, gone: impl Future<Output = ()>) -> bool {
        let Some(tool) = self.tools.iter().find(|tool| tool.name == CALL_FAMILY) else { return false };
        let done = Cell::new(false);
        let call = async |reply: Option<Reply>| {
            match &reply {
                Some(Reply { answer: Answer::Yes, .. }) => drop(tool.run(Args::new()).await),
                Some(Reply { answer: Answer::No, text }) => done.set(is_done(text, what) == Some(true)),
                _ => {}
            }
            wants(reply)
        };
        let sentence = format!("Nobody answered this reminder: {what}. Do you want to call someone you trust?");
        let ends = async {
            tokio::select! {
                () = gone => {}
                () = sleep(ms(nag.offer_ms)) => {}
            }
        };
        self.tell(OFFER, &sentence, ends, call).await;
        done.get()
    }

    /// `then` gets the reply, or None when a stop came first. When it returns words, the user wants that now, and it comes before the list.
    async fn tell(
        &self,
        buttons: (&'static str, &'static str),
        sentence: &str,
        gone: impl Future<Output = ()>,
        then: impl AsyncFnOnce(Option<Reply>) -> Option<String>,
    ) -> bool {
        if !self.turn().await {
            then(None).await;
            return false;
        }
        let (run, finish) = self.begin();
        // As a step: every reply closes it, and a reply is not read as a permission.
        let ask = Question { buttons, sentence, exact: "", message: false, step: true, task: false };
        let reply = self.confirm_until(ask, &run.abort, gone).await;
        let wish = then(reply.ok().filter(|_| !run.abort.is_cancelled())).await;
        drop(finish);
        if run.abort.is_cancelled() {
            return false;
        }
        if let Some(wish) = wish {
            self.start(&wish, &wish, None, false).await;
            return true;
        }
        self.state(if self.paused() { State::Paused } else { State::Idle });
        self.next_task().await;
        true
    }

    /// The language of the user: the setting, or the last language that Dost heard.
    pub fn language(&self) -> String {
        self.s.borrow().language.clone()
    }

    /// An English sentence in the language of the user, or as it is when there is no translation.
    pub async fn translated(&self, sentence: &str) -> String {
        self.translate(sentence).await
    }

    /// Words from somewhere else, such as a letter, in the language of the user.
    pub async fn in_their_language(&self, words: &str) -> String {
        let language = self.language();
        if matches!(language.as_str(), "" | "auto") || can_be_in(words, &language) {
            return words.to_owned();
        }
        self.retell(words, &language).await
    }

    /// Asks the user something that no task asked for. Only a yes runs `yes`. While a task runs, the question waits.
    pub async fn ask(&self, sentence: &str, yes: impl Future<Output = ()>) {
        if !self.turn().await {
            return;
        }
        let (run, finish) = self.begin();
        let ask = Question { buttons: YES_NO, sentence, exact: "", message: false, step: false, task: false };
        let reply = self.confirm_with(ask, &run.abort).await;
        if matches!(reply, Ok(Reply { answer: Answer::Yes, .. })) {
            yes.await;
        }
        drop(finish);
        if run.abort.is_cancelled() {
            return;
        }
        if let Ok(Reply { answer: Answer::Change, text }) = reply {
            // The user said more than yes or no.
            return self.saved(&format!("Dost asked: \"{sentence}\" and saved nothing. My answer: {text}")).await;
        }
        if !self.paused() {
            self.s.borrow_mut().no_trust = false;
        }
        self.state(if self.paused() { State::Paused } else { State::Idle });
        self.next_task().await;
    }

    /// Says something that no task asked for. While a task runs, Dost stays quiet.
    pub async fn announce(&self, words: &str) {
        if self.busy() {
            return;
        }
        if self.deps.elder() {
            let mut s = self.s.borrow_mut();
            words.clone_into(&mut s.answer); // "Phir se bolo" is about the last words.
            s.answer_talk = Talk::Rest;
        }
        self.deps.show(Show::Dost(words.to_owned()));
        self.say(Talk::Rest, words, &|| {}).await;
        if !self.busy() {
            self.state(if self.paused() { State::Paused } else { State::Idle });
        }
    }

    /// The Yes and No buttons.
    pub fn press(&self, answer: Answer) {
        self.settle(None, answer.into());
    }

    /// "Ghar wapas": everything stops, and the phone shows its first screen. What Dost says about the task comes only from the list of what it did.
    /// `there`: the phone shows that screen already.
    pub async fn home(&self, there: bool) {
        let left = self.halt(false).await.words("I stopped everything.");
        let press = async {
            if let Some(tool) = self.tools.iter().find(|tool| tool.name == "press_key" && !there) {
                let _ = tool.run(Args::from_iter([("key".to_owned(), Value::from("home"))])).await;
            }
        };
        let ((), words) = tokio::join!(press, self.translate(&left));
        self.announce(&words).await;
    }

    /// Everything ends: the task, its question, the words that Dost still sorts, and the list. Nothing of it comes back by itself.
    pub async fn stop(&self) {
        self.halt(false).await;
    }

    /// The same for the end of this session. The list stays, for the next session.
    pub async fn close(&self) {
        self.halt(true).await;
    }

    /// `keep`: the list stays, but nothing in it starts until the user says so.
    async fn halt(&self, keep: bool) -> Left {
        let (running, others) = {
            let s = self.s.borrow();
            (s.running.as_ref().is_some_and(|name| !only_looks(name)), s.list.iter().any(Queued::did))
        };
        self.stops.set(self.stops.get() + 1);
        self.deps.hush();
        if keep {
            self.hold_list();
        } else {
            self.clear_list();
        }
        for run in [self.s.borrow().sort.clone(), self.s.borrow().side.clone()].into_iter().flatten() {
            run.abort.cancel();
        }
        self.stop_run().await;
        let left = {
            let mut s = self.s.borrow_mut();
            let left = s.left(running, others);
            s.end_task();
            s.fresh = Fresh::default();
            s.paused = false;
            left
        };
        self.state(State::Idle);
        left
    }

    fn begin(&self) -> (Run, impl Drop + '_) {
        let run = Run { id: self.id(), abort: Signal::new(), done: Signal::new() };
        {
            let mut s = self.s.borrow_mut();
            s.run = Some(run.clone());
            s.working = false;
        }
        let ended = run.clone();
        let finish = Finally(move || {
            self.s.borrow_mut().run.take_if(|r| r.id == ended.id);
            ended.done.cancel();
        });
        (run, finish)
    }

    async fn stop_run(&self) {
        // Two sentences can arrive together. Each one waits until nothing runs.
        loop {
            let Some(run) = self.s.borrow().run.clone() else { return };
            if self.s.borrow().working && !run.abort.is_cancelled() {
                self.deps.show(Show::Halt);
            }
            run.abort.cancel();
            self.deps.hush();
            self.settle(None, Answer::No.into());
            run.done.cancelled().await;
        }
    }

    /// Answers the open question. With an id, only that question.
    fn settle(&self, id: Option<u64>, reply: Reply) {
        let settle = self.s.borrow_mut().waiting.as_mut().filter(|w| id.is_none_or(|id| w.id == id)).and_then(|w| w.settle.take());
        if let Some(settle) = settle {
            let _ = settle.send(reply);
        }
    }

    fn is_waiting(&self, id: u64) -> bool {
        self.s.borrow().waiting.as_ref().is_some_and(|w| w.id == id && w.settle.is_some())
    }

    /// Works until there is an answer. True when the task is over, and the next one may start.
    async fn work(&self, text: &str, signal: &Signal, started: f64) -> bool {
        let first = Cell::new(true);
        let mark = |name| {
            if first.replace(false) {
                self.deps.show(Show::Timing(name, (self.deps.clock() - started).round() as u64));
            }
        };
        let lesson = self.lesson();
        // In the state "guiding" the app keeps the hands of the driver off, and the clicks of the user pause nothing.
        self.state(if lesson { State::Guiding } else { State::Thinking });
        let (request, steps, done) = {
            let mut s = self.s.borrow_mut();
            s.working = true;
            s.cut = false;
            s.answer.clear();
            (s.request.clone(), s.steps.clone(), s.done.clone())
        };
        let place = self.deps.place().await;
        let memory = self.deps.memory();
        // Without its memory, Dost still does the task.
        let known = match &memory {
            Some(memory) => memory.recall(&request).await.unwrap_or_default(),
            None => Vec::new(),
        };
        let mut messages = mem::take(&mut self.s.borrow_mut().messages);
        close_open_calls(&mut messages, false);
        messages.append(&mut self.s.borrow_mut().talk);
        messages.retain(|m| !matches!(m, Message::Aside(_)));
        trim(&mut messages);
        messages.push(Message::User(user_message(text, chrono::Local::now(), &place)));
        let remembered = if known.is_empty() { String::new() } else { advice(&known) };
        if !remembered.is_empty() {
            messages.push(Message::Aside(remembered.clone()));
        }
        if lesson {
            messages.push(Message::Aside(LESSON.into()));
        }

        let lessons = match memory.as_ref().filter(|_| lesson) {
            Some(memory) => memory.lessons(&request).await,
            None => 0,
        };
        let user = User { session: self, signal, lessons };
        let on_step = |step: Step| {
            if step.name != PLAN {
                if step.state == StepState::Running {
                    mark("first action");
                }
                let mut s = self.s.borrow_mut();
                s.running = (step.state == StepState::Running).then(|| step.name.clone());
                s.feed = s.running.is_some() && step.name == "scroll" && step.args.get("times").and_then(Value::as_u64) > Some(1);
                drop(s);
                self.moved.notify_waiters();
            }
            self.deps.show(Show::Step(step));
        };
        let chat: &dyn Chat = &*self.deps;
        let speaker = Speaker { session: self, told: Cell::new(None) };
        let decide = &Stoppable { deps: &*self.deps, signal };
        let gate = SafetyGate::of_task(decide, &user, done);
        let planner = self.deps.plans().then(|| Planner { chat, decide, tools: &self.tools, signal, request: request.clone(), place, memory: remembered });
        // After a correction or a break, what the task did before still counts.
        let trail = RefCell::new(Trail { steps, unseen: self.s.borrow().unseen, ..Trail::default() });
        let agent = Agent {
            tools: &self.tools,
            chat: &speaker,
            gate: Some(&gate),
            on_step: &on_step,
            signal,
            planner: planner.as_ref(),
            habits: self.deps.habits(),
            freefall: self.deps.freefall(),
            trail: &trail,
            check: self.deps.allows(Model::Prism).then_some((decide as &dyn Decide, request.as_str())),
        };
        let answer = agent.run(&mut messages).await;
        {
            let mut s = self.s.borrow_mut();
            // An action that a stop ended in the middle: the next request must know that nobody saw its result.
            close_open_calls(&mut messages, s.running.take().is_some());
            s.feed = false;
            s.messages = messages;
            s.steps.clone_from(&trail.borrow().steps);
            s.unseen = trail.borrow().unseen;
        }
        self.moved.notify_waiters();
        let verdict = self.s.borrow_mut().verdict.take();
        // A warning about fraud and a task that did not work are nothing for the voice of a family member.
        let talk = if verdict.is_some() || trail.borrow().stuck { Talk::Rest } else { Talk::Answer };
        let answer = match (answer, verdict) {
            // A model could say "this is safe". So its words stay away.
            (Ok(_), Some(found)) => {
                crate::until(signal, async {
                    let words = self.fraud_words(&found).await;
                    self.side_over().await;
                    self.deps.show(Show::Help);
                    Ok(words)
                })
                .await
            }
            // The user asked for another language. The work is done, so only the words change.
            (Ok(answer), None) => {
                // Not inside the call: the user can speak while Sarvam writes, and then the state must be free.
                let changed = speaker.told.get() != self.s.borrow().wanted;
                crate::until(signal, async {
                    let answer = self.retold(&answer, changed).await;
                    self.side_over().await; // One answer after the other.
                    Ok(answer)
                })
                .await
            }
            (error, _) => error,
        };

        match answer {
            Ok(answer) => {
                let answer = hide_codes(&answer);
                // A question to the user is not the end, and the words that follow belong to it.
                let over = !answer.trim_end().ends_with(['?', '？']);
                let corrected = {
                    let mut s = self.s.borrow_mut();
                    let corrected = s.corrected;
                    s.end_task();
                    s.working = false;
                    s.answer.clone_from(&answer);
                    s.answer_talk = talk;
                    // The reply to a question of a lesson must not make Dost do the task.
                    if lesson && !over {
                        (s.lesson, s.asked_at) = (true, self.deps.clock());
                    }
                    corrected
                };
                self.deps.show(Show::Dost(answer.clone()));
                let judge = async {
                    let trail = trail.take();
                    // A lesson has no way of Dost to remember, and a way with a correction in it is not one to repeat.
                    let memory = memory.as_ref().filter(|_| !(lesson || corrected));
                    let worked = if memory.is_some() || self.waits() { result(decide, &request, &trail, &answer).await } else { None };
                    if let Some(memory) = memory {
                        learn(memory, &request, &known, &trail, worked).await;
                    }
                    worked
                };
                let heard = || mark("first sound");
                let ((), worked) = tokio::join!(self.say(talk, &answer, &heard), judge);
                if signal.is_cancelled() {
                    return false;
                }
                // The next task can need the result of this one.
                if over && worked == Some(false) && self.waits() {
                    self.hold_list();
                    self.mention("That did not work, so I did not start the next task. Say continue when I should start it.").await;
                    if !signal.is_cancelled() {
                        self.state(State::Idle);
                    }
                    return false;
                }
                self.state(State::Idle);
                over
            }
            Err(_) if signal.is_cancelled() => false,
            Err(error) => {
                self.s.borrow_mut().end_task();
                self.deps.show(Show::Error(error.to_string()));
                self.hold_list(); // The next task would meet the same problem.
                self.state(State::Idle);
                false
            }
        }
    }

    async fn say(&self, talk: Talk, text: &str, on_start: &dyn Fn()) {
        self.voice(talk, text, true, on_start).await;
    }

    /// `alone`: nothing else happens. Beside a task, the state of the task stays on the screen, and Dost keeps its hands.
    async fn voice(&self, talk: Talk, text: &str, alone: bool, on_start: &dyn Fn()) {
        if !self.deps.allows(Model::Bulbul) {
            return; // The text is on the screen.
        }
        let id = self.id();
        let language = {
            let mut s = self.s.borrow_mut();
            s.last_said = text.into();
            s.saying = Some((id, s.last_said.clone()));
            s.language.clone()
        };
        let _quiet = Finally(|| {
            let mut s = self.s.borrow_mut();
            if s.saying.take_if(|(saying, _)| *saying == id).is_some() {
                s.said_at = self.deps.clock();
            }
        });
        if alone {
            self.state(State::Speaking);
        }
        let said = if may_be_family(talk, text) { self.deps.speak_family(text, &language, on_start) } else { self.deps.speak(text, &language, on_start) };
        if let Err(error) = said.await {
            // The answer is on the screen already. A missing voice must not undo a finished task.
            self.deps.show(Show::Error(format!("No sound: {error}")));
        }
    }

    async fn translate(&self, sentence: &str) -> String {
        let language = self.s.borrow().language.clone();
        self.deps.translate(sentence, &language).await.unwrap_or_else(|_| sentence.to_owned())
    }

    /// Asks for permission and waits for a button or a spoken reply. The task asks nothing while the user still speaks about something else.
    async fn confirm(&self, sentence: &str, exact: &str, message: bool, step: bool, signal: &Signal) -> Result<Reply> {
        let quiet = async {
            self.ready().await;
            self.side_over().await;
            Ok(())
        };
        crate::until(signal, quiet).await?;
        let buttons = if step { ("Continue", "Stop") } else { YES_NO };
        self.confirm_with(Question { buttons, sentence, exact, message, step, task: true }, signal).await
    }

    /// The same until `gone` ends. Then nobody needs the answer any more, and the question closes with a no.
    async fn confirm_until(&self, ask: Question<'_>, signal: &Signal, gone: impl Future<Output = ()>) -> Result<Reply> {
        let mut asking = pin!(self.confirm_with(ask, signal));
        tokio::select! {
            biased;
            reply = &mut asking => return reply,
            () = gone => {}
        }
        loop {
            // It can still be on its way to the screen.
            self.press(Answer::No);
            tokio::select! {
                biased;
                reply = &mut asking => return reply,
                () = sleep(ms(50)) => {}
            }
        }
    }

    async fn confirm_with(&self, ask: Question<'_>, signal: &Signal) -> Result<Reply> {
        let Question { buttons: (yes, no), sentence, exact, message, step, task } = ask;
        if signal.is_cancelled() {
            return Err(Error::Aborted);
        }
        let asked = crate::until(signal, async {
            let asked = self.question(sentence, exact, message).await;
            // The user can begin to speak while Sarvam translates, and then Dost can have another question for them. One question at a time.
            while task && (self.s.borrow().holds > 0 || self.s.borrow().waiting.is_some()) {
                sleep(ms(50)).await;
            }
            Ok(asked)
        })
        .await?;
        let id = self.id();
        let (settle, mut reply) = oneshot::channel();
        self.s.borrow_mut().waiting = Some(Waiting {
            id,
            asked: asked.clone(),
            sentence: sentence.into(),
            exact: exact.into(),
            message,
            buttons: (yes, no),
            step,
            task,
            settle: Some(settle),
        });
        self.deps.show(Show::Buttons(yes, no));
        self.deps.show(Show::Ask(Some(asked.question.to_string())));

        // Do not wait for the voice: the user can answer before Dost has finished the sentence.
        let result = {
            let ask = async {
                self.say(talk_of((yes, no)), &asked.spoken, &|| {}).await;
                if self.is_waiting(id) {
                    self.state(State::Asking);
                }
            };
            tokio::select! {
                biased;
                () = signal.cancelled() => Ok(Answer::No.into()),
                reply = async {
                    tokio::select! {
                        biased;
                        reply = &mut reply => reply,
                        () = ask => reply.await,
                    }
                } => reply,
            }
        };
        self.s.borrow_mut().waiting.take_if(|w| w.id == id);
        self.deps.show(Show::Ask(None));
        self.deps.hush();
        if !signal.is_cancelled() {
            self.state(if self.lesson() { State::Guiding } else { State::Thinking });
        }
        if !step && !matches!(result, Ok(Reply { answer: Answer::Yes, .. })) {
            self.s.borrow_mut().no_trust = true;
        }
        if signal.is_cancelled() { Err(Error::Aborted) } else { result.map_err(|_| Error::Aborted) }
    }

    /// Shows and says one step of a lesson, and waits until the user has done it. A stop ends it at once.
    /// `lessons`: how often the user did this lesson to its end before.
    async fn guide(&self, lesson: &Lesson, screen: &dyn Screen, signal: &Signal, lessons: u32) -> Result<Taught> {
        if signal.is_cancelled() {
            return Err(Error::Aborted);
        }
        self.state(State::Guiding);
        let help = Help::after(lessons);
        let mut card = lesson.card();
        if help.say_after > 0 {
            card.say = self.translated("You know this. Try the step yourself. I will help you if you wait.").await;
        }
        self.deps.show(Show::Guide(Some(card.clone())));
        let _over = Finally(|| {
            self.deps.hush();
            self.deps.show(Show::Guide(None));
        });
        // One time in a lesson is enough. The words stay on the card.
        let cheer = if lesson.step == 1 { card.say } else { String::new() };
        let voice = Teacher { session: self, cheer, card: (help.say_after > 0).then(|| lesson.card()) };
        let taught = crate::until(signal, teach(lesson, screen, &voice, help)).await?;
        if taught != Taught::Done || lesson.step != lesson.steps {
            return Ok(taught);
        }
        let request = self.s.borrow().request.clone();
        let times = match self.deps.memory() {
            Some(memory) => memory.taught(&request, crate::rt::now_ms()).await.unwrap_or_default(),
            None => 0,
        };
        Ok(if times >= KNOWS { Taught::Knows } else { taught })
    }

    /// Opens the dialler with the number of the trusted person. The user calls, and Dost tells this person nothing. False when there is none.
    async fn call_family(&self) -> bool {
        let Some(tool) = self.tools.iter().find(|tool| tool.name == CALL_FAMILY) else { return false };
        let opened = tool.run(Args::new()).await.is_ok();
        self.mention(if opened { "Press the green button to call. My question waits for you." } else { "This phone cannot open the dialler." }).await;
        true
    }

    async fn reply(&self, text: &str) {
        let Some((id, waits, step, task)) = self.s.borrow().waiting.as_ref().map(|w| (w.id, w.asked.clone(), w.step, w.task)) else { return };
        let unasked = self.s.borrow_mut().unasked.take() == Some(id);
        // "Pehle beti se pooch loon" is no yes and no no. The dialler opens, and the question waits.
        if self.deps.elder() && !step && wants_to_ask(text) && self.call_family().await {
            return;
        }
        // Only the own sentence of Dost says what a reply means. The exact words under it can come from a page, and "yes" can stand there too.
        let asked = waits.own.to_string();
        let decide: &dyn Decide = &*self.deps;
        // "Nahi, iske baad gaana chalao": an answer, and a task for later.
        let (says, rest) = opening(text);
        let later = asks_to_queue(rest).filter(|(_, other)| says.is_some() && !other.is_empty());
        // "Rukiye" is a stop, and an open question has no yes after it. "Mat karo" and "cancel it" are about the question too.
        let plain = is_no(text) || ends_all(text) || takes_back(text).is_some();
        let buttons = self.s.borrow().waiting.as_ref().map(|w| w.buttons);
        let (reminder, offer) = (buttons == Some(REMINDER), buttons == Some(OFFER));
        let done = is_done(text, &asked);
        let answer = if plain || says == Some(false) && later.is_some() {
            Answer::No
        } else if let Some(done) = done.filter(|_| reminder) {
            if done { Answer::Yes } else { Answer::No }
        } else if offer && done == Some(true) {
            Answer::No // "Haan, le li": nobody needs a call now. `offer_family` reads the words again.
        } else if offer && says == Some(true) {
            Answer::Yes // It only opens the dialler.
        } else if reminder || offer {
            // "Theek hai" can also mean "I will take it". So only the fixed words above and the button say that it is done.
            match read_reminder_reply(decide, &asked, text, offer).await {
                Ok(Answer::Yes) if reminder => Answer::Unclear,
                other => other.unwrap_or(Answer::Unclear),
            }
        } else if step {
            // Nothing is allowed here, so words that Prism cannot read go to the model.
            let unread = if buttons.is_some_and(|buttons| [SEEN, SKIP].contains(&buttons)) { Answer::Unclear } else { Answer::Change };
            read_step_reply(decide, &asked, text).await.unwrap_or(unread)
        } else {
            read_reply(decide, &asked, text).await.unwrap_or(Answer::Unclear)
        };
        // "Haan, kitna tha?" is a question and allows nothing.
        let asks = is_question(text);
        let answer = if (asks || unasked) && answer == Answer::Yes { Answer::Unclear } else { answer };
        if !self.is_waiting(id) {
            return;
        }
        // Prism says no to the action before it says anything about the other words.
        let refused = answer == Answer::No && !step;
        let both = match answer {
            Answer::Yes | Answer::No => true,
            // A reminder cannot do anything with other words, so the second task would be lost.
            Answer::Change => !task && step,
            Answer::Unclear => !task,
        };
        if let Some((when, other)) = later.as_ref().filter(|_| both) {
            // "Yes, open Calculator now, then go on": it is not sure what the yes is for. So Calculator comes first, and the task asks again after it.
            let unsure = answer == Answer::Unclear || answer == Answer::Yes && *when == When::Now && task && !step;
            if !unsure {
                self.settle(Some(id), answer.into());
            }
            // What the user said yes to begins first. To change places now would end it before it began.
            let when = if !task && !step && *when == When::Now { When::Next } else { *when };
            return self.queue(when, other).await;
        }
        // "Open Calculator" is no answer. A plain no needs no second look.
        if answer != Answer::Yes && !plain && task {
            let request = self.s.borrow().request.clone();
            let sure = later.as_ref().map(|(when, _)| Follow::Queue(*when)).or_else(|| clear_follow(text));
            let follow = match sure {
                Some(follow) => Some(follow),
                None => read_follow(decide, &request, &asked, text).await.unwrap_or_default().or((asks && answer != Answer::No).then_some(Follow::Ask)),
            };
            if !self.is_waiting(id) {
                return;
            }
            match follow {
                Some(Follow::New) => return self.start(text, text, follow, false).await,
                // The question of Dost stays open, and the user hears it again after the answer. After a clear no it is over, and the task itself answers.
                Some(Follow::Ask) if !refused => {
                    self.answer_beside(text).await;
                    if self.is_waiting(id) {
                        self.ask_again().await;
                    }
                    return;
                }
                Some(Follow::Queue(when)) => {
                    if refused {
                        self.settle(Some(id), Answer::No.into());
                    }
                    return self.queue(when, later.as_ref().map_or(text, |(_, other)| other.as_str())).await;
                }
                Some(Follow::Stop) => return self.stop().await,
                Some(Follow::Last) => return self.cancel_last().await,
                // "Rehne do": this action is off, and the task says how things stand.
                Some(Follow::Drop) => return self.settle(Some(id), Answer::No.into()),
                _ => {}
            }
            // A correction can change what the question was about. So the permission is gone, and the task goes on with the new words.
            if answer == Answer::Change && !step {
                return self.start(text, text, Some(Follow::Change), true).await;
            }
        }
        if answer != Answer::Unclear {
            if answer == Answer::No && task && !step && !plain {
                // The model hears these words with the no. What it does for them counts as asked for, but nothing in them is a permission.
                let mut s = self.s.borrow_mut();
                add(&mut s.request, text);
                (s.corrected, s.no_trust) = (true, true);
            }
            return self.settle(Some(id), Reply { answer, text: text.to_owned() });
        }
        if !self.is_waiting(id) {
            return;
        }
        // Without Prism nothing can read a reply for sure, so only the buttons give permission.
        let sure = self.deps.allows(Model::Prism);
        let again = self
            .translate(if reminder {
                "Say when it is done, or say later."
            } else if step {
                "Tell me when I can continue."
            } else if sure {
                "Please say yes or no."
            } else {
                "Please press Yes or No in the Dost window."
            })
            .await;
        if self.is_waiting(id) {
            if !sure || !self.deps.allows(Model::Bulbul) {
                self.deps.show(Show::Ask(Some(format!("{}\n{again}", waits.question))));
            }
            self.say(Talk::Rest, &again, &|| {}).await;
            if self.is_waiting(id) {
                self.state(State::Asking);
            }
        }
    }
}

/// Sarvam 105B, with the style of now and the language that the user asked for. Both are a part of the system prompt, so they are no new message in the task.
struct Speaker<'a> {
    session: &'a Session,
    /// The language that the model knew about in its last request.
    told: Cell<Option<&'static str>>,
}

impl Chat for Speaker<'_> {
    fn chat<'a>(&'a self, mut request: ChatRequest<'a>) -> LocalBoxFuture<'a, Result<ChatReply>> {
        let wanted = self.session.s.borrow().wanted;
        self.told.set(wanted);
        if let Some(system) = request.messages.first_mut() {
            system.content.to_mut().push_str(&self.session.s.borrow().style);
        }
        if let (Some(code), Some(system)) = (wanted, request.messages.first_mut()) {
            let name = language_name(code);
            system.content.to_mut().push_str(&format!(
                "\n\nLanguage\n- The user asked you to talk to them in {name}. Say every answer and every question to the user in {name}, in its own script, \
                 also when the user writes in another language. This comes before the other rule about the language of your answers.\n\
                 - It is only about your words to the user. A mail, a message or a text that you write for them keeps the language that they want for it."
            ));
        }
        self.session.deps.chat(request)
    }
}

/// Prism, for as long as the task runs.
struct Stoppable<'a> {
    deps: &'a dyn Deps,
    signal: &'a Signal,
}

impl Decide for Stoppable<'_> {
    fn decide(&self, state: Value, questions: Value) -> LocalBoxFuture<'_, Result<Value>> {
        Box::pin(crate::until(self.signal, self.deps.decide(state, questions)))
    }
}

/// The voice of a lesson.
struct Teacher<'a> {
    session: &'a Session,
    cheer: String,
    /// The sentence of the step comes on the card only with the voice, when the user should try without it first.
    card: Option<Card>,
}

impl Voice for Teacher<'_> {
    fn say<'a>(&'a self, text: &'a str) -> LocalBoxFuture<'a, ()> {
        Box::pin(async move {
            if self.card.is_some() {
                self.session.deps.show(Show::Guide(self.card.clone()));
            }
            self.session.say(Talk::Lesson, text, &|| {}).await;
            self.session.state(State::Guiding);
        })
    }

    fn cheer(&self) -> LocalBoxFuture<'_, ()> {
        Box::pin(async {
            if !self.cheer.is_empty() {
                self.session.say(Talk::Lesson, &self.cheer, &|| {}).await;
                self.session.state(State::Guiding);
            }
        })
    }
}

/// The user, as the safety gate sees them.
struct User<'a> {
    session: &'a Session,
    signal: &'a Signal,
    /// How often the user did the present lesson to its end before.
    lessons: u32,
}

impl Confirm for User<'_> {
    fn confirm(&self, sentence: String) -> LocalBoxFuture<'_, Result<Reply>> {
        Box::pin(async move { self.session.confirm(&sentence, "", false, false, self.signal).await })
    }

    fn ready(&self) -> LocalBoxFuture<'_, ()> {
        Box::pin(self.session.ready())
    }

    fn read(&self, tool: &str, output: &Output) {
        let mut s = self.session.s.borrow_mut();
        s.seen.add(tool, output);
        if tool == CHECK_FRAUD {
            s.verdict = Found::read(&output.text);
        }
    }

    fn confirm_exact(&self, sentence: String, exact: String) -> LocalBoxFuture<'_, Result<Reply>> {
        Box::pin(async move { self.session.confirm(&sentence, &exact, false, false, self.signal).await })
    }

    fn confirm_message(&self, sentence: String, shown: String) -> LocalBoxFuture<'_, Result<Reply>> {
        Box::pin(async move { self.session.confirm(&sentence, &shown, true, false, self.signal).await })
    }

    fn letters(&self) -> usize {
        if self.session.deps.elder() { 300 } else { FIELD_LETTERS } // The large panel scrolls.
    }

    fn unread(&self, shown: &str) -> bool {
        self.session.deps.elder() && foreign(shown, &self.session.language()).is_some()
    }

    fn trusts(&self, action: &str) -> bool {
        let s = self.session.s.borrow();
        self.session.deps.trusts_requests() && !s.no_trust && !s.spent.contains(action)
    }

    fn own_words(&self) -> bool {
        !self.session.s.borrow().no_trust
    }

    fn spend(&self, action: &str) {
        self.session.s.borrow_mut().spent.insert(action.to_owned());
    }

    fn saw(&self, view: &str) {
        view.clone_into(&mut self.session.s.borrow_mut().view);
    }

    fn view(&self) -> String {
        self.session.s.borrow().view.clone()
    }

    fn wait_for_step(&self, need: String) -> LocalBoxFuture<'_, Result<Reply>> {
        Box::pin(async move {
            if self.session.s.borrow().no_step {
                return Ok(Answer::No.into());
            }
            let reply = self.session.confirm(&format!("{need} Tell me when I can continue."), "", false, true, self.signal).await?;
            self.session.s.borrow_mut().no_step = matches!(reply.answer, Answer::No | Answer::Unclear);
            Ok(reply)
        })
    }

    fn look(&self) -> LocalBoxFuture<'_, Option<String>> {
        Box::pin(async move {
            let read = self.session.tools.iter().find(|tool| ["read_screen", "read_page"].contains(&tool.name))?;
            // A yes is not for a screen that Dost cannot read any more.
            let Ok(output) = crate::until(self.signal, read.run(Args::new())).await else { return Some(String::new()) };
            self.saw(&output.text);
            Some(output.text)
        })
    }

    fn request(&self) -> String {
        self.session.s.borrow().request.clone()
    }

    fn lesson(&self) -> bool {
        self.session.lesson()
    }

    fn guide<'a>(&'a self, lesson: &'a Lesson, screen: &'a dyn Screen) -> LocalBoxFuture<'a, Result<Taught>> {
        Box::pin(self.session.guide(lesson, screen, self.signal, self.lessons))
    }
}
