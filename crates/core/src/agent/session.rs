//! One conversation with the user: what they said, what Dost is doing, and who may talk now.
//! It knows nothing about windows or the network. The engine gives it both, and the tests give it others.
use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    mem,
    rc::Rc,
};

use serde_json::Value;
use tokio::sync::oneshot;
use unicode_properties::{GeneralCategoryGroup as Group, UnicodeGeneralCategory};

use super::{
    guide::{Card, GUIDE, Lesson, Screen, Taught, Voice, asks_to_do, asks_to_learn, teach},
    planner::{PLAN, Planner},
    prompt::user_message,
    run::{Agent, Chat, Message, Step, StepState, Trail, close_open_calls, trim},
    safety::{Answer, Confirm, Decide, Reply, SafetyGate, did_work, read_reply, read_step_reply},
    tool::Tool,
};
use crate::{
    Error, LocalBoxFuture, Result, Signal,
    memory::{Kind, Memo, Memory, advice},
    settings::{Habits, Model},
};

const ECHO_TAIL_MS: f64 = 1500.0;
/// How long the answer to a question inside a lesson still belongs to that lesson.
const LESSON_WAIT_MS: f64 = 120_000.0;
const LESSON: &str = "(Not from the user: a note by Dost.) The user wants to learn to do this themselves. Read the screen, then teach with guide, one step at a time. \
                      Do not click, type, open or send anything: Dost refuses it in a lesson. Write the sentence of each step in the language of the user.";

pub(super) fn words(text: &str) -> Vec<String> {
    let is_word = |c: char| matches!(c.general_category_group(), Group::Letter | Group::Mark | Group::Number);
    text.to_lowercase().split(|c| !is_word(c)).filter(|w| !w.is_empty()).map(str::to_owned).collect()
}

/// True when the microphone heard Dost's own voice and not the user.
pub fn is_echo(heard: &str, spoken: &str) -> bool {
    let said: HashSet<_> = words(spoken).into_iter().collect();
    let got = words(heard);
    let same = got.iter().filter(|w| said.contains(*w)).count();
    !got.is_empty() && same as f64 / got.len() as f64 >= 0.7
}

/// A short, plain refusal. It needs no model, and a wrong guess here only stops an action.
fn is_no(text: &str) -> bool {
    const NO: [&str; 14] = ["no", "nope", "stop", "cancel", "don't", "nahi", "nahin", "mat", "ruko", "band", "नहीं", "मत", "रुको", "रुकिए"];
    let said = text.to_lowercase();
    let said: Vec<_> = said.split(|c: char| c.is_whitespace() || matches!(c, ',' | '.' | '!' | '?' | '।')).filter(|w| !w.is_empty()).collect();
    (1..=2).contains(&said.len()) && NO.contains(&said[0])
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
    Timing(&'static str, u64),
}

pub trait Deps: Chat + Decide {
    fn translate<'a>(&'a self, text: &'a str, language: &'a str) -> LocalBoxFuture<'a, Result<String>>;
    /// Says the text. Resolves when the user has heard it, or when `hush` stops it.
    fn speak<'a>(&'a self, text: &'a str, hint: &'a str, on_start: &'a dyn Fn()) -> LocalBoxFuture<'a, Result<()>>;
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
    question: Rc<str>,
    /// The user has to do something and does not give permission.
    step: bool,
    settle: Option<oneshot::Sender<Reply>>,
}

struct Inner {
    messages: Vec<Message>,
    run: Option<Run>,
    waiting: Option<Waiting>,
    saying: Option<(u64, Rc<str>)>,
    said_at: f64,
    last_said: Rc<str>,
    request: String,
    paused: bool,
    /// The user stopped a step of this task, so Dost does not ask for it again.
    no_step: bool,
    /// The user said no, or the words came from a saved task. Then Dost asks before every risky action of this task.
    no_trust: bool,
    /// Actions that already used the permission in the request.
    spent: HashSet<String>,
    view: String,
    language: String,
    /// The user asked to learn. It ends with the task, but not with a question of Dost.
    lesson: bool,
    /// When Dost asked that question.
    asked_at: f64,
}

impl Inner {
    /// Permission never goes from one task to the next.
    fn end_task(&mut self) {
        self.request.clear();
        self.spent.clear();
        self.no_trust = false;
        self.lesson = false;
    }
}

/// Keeps the way of a task that worked, and counts when a known way did not. It never disturbs the user.
async fn learn(memory: &Memory, decide: &dyn Decide, request: &str, known: &[Memo], trail: &Trail, answer: &str) {
    // An answer without an action teaches nothing, and after a no from the user nobody knows.
    if trail.steps.is_empty() && !(trail.stuck && known.iter().any(|m| m.kind == Kind::Workflow)) {
        return;
    }
    let worked = if trail.stuck {
        Some(false)
    } else if let Some(worked) = trail.worked {
        worked
    } else if trail.ended {
        did_work(decide, request, &trail.steps, answer, &trail.view).await
    } else {
        None
    };
    let _ = memory.learn(request, known, &trail.steps, worked, crate::rt::now_ms()).await;
}

pub struct Session {
    deps: Rc<dyn Deps>,
    tools: Vec<Tool>,
    next: Cell<u64>,
    /// How often the user stopped everything. Words from before a stop start nothing after it.
    stops: Cell<u64>,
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
            s: RefCell::new(Inner {
                messages: vec![Message::System(system.to_owned())],
                run: None,
                waiting: None,
                saying: None,
                said_at: f64::NEG_INFINITY,
                last_said: "".into(),
                request: String::new(),
                paused: false,
                no_step: false,
                no_trust: false,
                spent: HashSet::new(),
                view: String::new(),
                language: language.to_owned(),
                lesson: false,
                asked_at: f64::NEG_INFINITY,
            }),
        }
    }

    pub fn busy(&self) -> bool {
        self.s.borrow().run.is_some()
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

    /// Words arrive while the user is still talking. Two of them are enough to make Dost quiet.
    pub fn heard_partial(&self, text: &str) {
        let saying = self.s.borrow().saying.clone();
        if saying.is_some_and(|(_, saying)| words(text).len() >= 2 && !is_echo(text, &saying)) {
            self.deps.hush();
        }
    }

    /// A complete sentence from the microphone.
    pub async fn heard(&self, text: &str, language: Option<&str>) {
        {
            let mut s = self.s.borrow_mut();
            let own = match &s.saying {
                Some((_, saying)) => is_echo(text, saying),
                None => self.deps.clock() - s.said_at < ECHO_TAIL_MS && is_echo(text, &s.last_said),
            };
            if own {
                return;
            }
            if let Some(language) = language {
                s.language = language.to_owned();
            }
        }
        self.submit(text).await;
    }

    /// A complete request, spoken or typed.
    pub async fn submit(&self, text: &str) {
        self.deps.show(Show::User(text.to_owned()));
        if self.s.borrow().waiting.is_some() {
            return self.reply(text).await;
        }
        let paused = mem::take(&mut self.s.borrow_mut().paused);
        if paused && is_no(text) {
            return self.stop().await;
        }
        // "Stop" or "ruko" ends a lesson, and starts nothing.
        if self.busy() && self.lesson() && is_no(text) {
            return self.stop().await;
        }
        {
            let mut s = self.s.borrow_mut();
            if !paused && s.run.is_none() && self.deps.clock() - s.asked_at > LESSON_WAIT_MS {
                s.lesson = false;
            }
            if asks_to_learn(text) {
                s.lesson = true;
            } else if asks_to_do(text) {
                s.lesson = false;
            }
            s.no_step = false; // New words, new attempt.
            if !s.request.is_empty() {
                s.request.push('\n');
            }
            s.request.push_str(text);
        }
        let stops = self.stops.get();
        self.stop_run().await;
        if self.stops.get() != stops {
            return;
        }

        let started = self.deps.clock();
        let (run, _finish) = self.begin();
        if paused {
            let text = format!("{text}\n\n(The task was paused, and the user may have changed the screen. Read the screen again before you act.)");
            return self.work(&text, &run.abort, started).await;
        }
        self.work(text, &run.abort, started).await;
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
    /// `settled` runs when the user has answered or stopped the question, and before the work. Until then the task stays saved.
    pub async fn offer(&self, task: &str, settled: impl Future<Output = ()>) {
        if !self.turn().await {
            return;
        }
        let (run, finish) = self.begin();
        let reply = self.confirm(&format!("It is time for this task: {task}. Should I start?"), "", false, &run.abort).await;
        settled.await;
        drop(finish);
        if run.abort.is_cancelled() {
            return;
        }
        match reply.unwrap_or(Answer::No.into()) {
            Reply { answer: Answer::Yes, .. } => {
                // A model wrote the text of the task down, so it is not a permission.
                self.s.borrow_mut().no_trust = true;
                self.submit(&format!("Do this task now: {task}")).await;
            }
            Reply { answer: Answer::Change, text } => self.submit(&format!("About the saved task \"{task}\": {text}")).await,
            _ => {
                if !self.paused() {
                    self.s.borrow_mut().no_trust = false;
                }
                self.state(if self.paused() { State::Paused } else { State::Idle });
            }
        }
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

    /// The time of a reminder has come. Dost says it and waits until the user has seen it. No answer starts anything.
    pub async fn remind(&self, what: &str, settled: impl Future<Output = ()>) {
        if !self.turn().await {
            return;
        }
        let (run, finish) = self.begin();
        // As a step: every reply closes it, and a reply is not read as a permission.
        let _ = self.confirm_with(("OK", "Close"), &format!("Reminder: {what}."), "", true, &run.abort).await;
        settled.await;
        drop(finish);
        if !run.abort.is_cancelled() {
            self.state(if self.paused() { State::Paused } else { State::Idle });
        }
    }

    /// The language of the user: the setting, or the last language that Dost heard.
    pub fn language(&self) -> String {
        self.s.borrow().language.clone()
    }

    /// An English sentence in the language of the user, or as it is when there is no translation.
    pub async fn translated(&self, sentence: &str) -> String {
        self.translate(sentence).await
    }

    /// Says something that no task asked for. While a task runs, Dost stays quiet.
    pub async fn announce(&self, words: &str) {
        if self.busy() {
            return;
        }
        self.deps.show(Show::Dost(words.to_owned()));
        self.say(words, &|| {}).await;
        if !self.busy() {
            self.state(if self.paused() { State::Paused } else { State::Idle });
        }
    }

    /// The Yes and No buttons.
    pub fn press(&self, answer: Answer) {
        self.settle(None, answer.into());
    }

    pub async fn stop(&self) {
        self.stops.set(self.stops.get() + 1);
        self.deps.hush();
        self.stop_run().await;
        {
            let mut s = self.s.borrow_mut();
            s.end_task();
            s.paused = false;
        }
        self.state(State::Idle);
    }

    fn begin(&self) -> (Run, impl Drop + '_) {
        let run = Run { id: self.id(), abort: Signal::new(), done: Signal::new() };
        self.s.borrow_mut().run = Some(run.clone());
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

    async fn work(&self, text: &str, signal: &Signal, started: f64) {
        let first = Cell::new(true);
        let mark = |name| {
            if first.replace(false) {
                self.deps.show(Show::Timing(name, (self.deps.clock() - started).round() as u64));
            }
        };
        let lesson = self.lesson();
        // In the state "guiding" the app keeps the hands of the driver off, and the clicks of the user pause nothing.
        self.state(if lesson { State::Guiding } else { State::Thinking });
        let place = self.deps.place().await;
        let request = self.s.borrow().request.clone();
        let memory = self.deps.memory();
        // Without its memory, Dost still does the task.
        let known = match &memory {
            Some(memory) => memory.recall(&request).await.unwrap_or_default(),
            None => Vec::new(),
        };
        let mut messages = mem::take(&mut self.s.borrow_mut().messages);
        close_open_calls(&mut messages);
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

        let user = User { session: self, signal };
        let on_step = |step: Step| {
            if step.state == StepState::Running && step.name != PLAN {
                mark("first action");
            }
            self.deps.show(Show::Step(step));
        };
        let chat: &dyn Chat = &*self.deps;
        let decide = &Stoppable { deps: &*self.deps, signal };
        let gate = SafetyGate::new(decide, &user);
        let planner = self.deps.plans().then(|| Planner { chat, decide, tools: &self.tools, signal, request: request.clone(), place, memory: remembered });
        let trail = RefCell::new(Trail::default());
        let agent = Agent {
            tools: &self.tools,
            chat,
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
        self.s.borrow_mut().messages = messages;

        match answer {
            Ok(answer) => {
                {
                    let mut s = self.s.borrow_mut();
                    s.end_task();
                    // The reply to a question of a lesson must not make Dost do the task.
                    if lesson && answer.trim_end().ends_with(['?', '？']) {
                        (s.lesson, s.asked_at) = (true, self.deps.clock());
                    }
                }
                self.deps.show(Show::Dost(answer.clone()));
                let learn = async {
                    // A lesson has no way of Dost to remember.
                    if let Some(memory) = memory.as_ref().filter(|_| !lesson) {
                        learn(memory, decide, &request, &known, &trail.take(), &answer).await;
                    }
                };
                let heard = || mark("first sound");
                tokio::join!(self.say(&answer, &heard), learn);
                if !signal.is_cancelled() {
                    self.state(State::Idle);
                }
            }
            Err(_) if signal.is_cancelled() => {}
            Err(error) => {
                self.s.borrow_mut().end_task();
                self.deps.show(Show::Error(error.to_string()));
                self.state(State::Idle);
            }
        }
    }

    async fn say(&self, text: &str, on_start: &dyn Fn()) {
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
        self.state(State::Speaking);
        if let Err(error) = self.deps.speak(text, &language, on_start).await {
            // The answer is on the screen already. A missing voice must not undo a finished task.
            self.deps.show(Show::Error(format!("No sound: {error}")));
        }
    }

    async fn translate(&self, sentence: &str) -> String {
        let language = self.s.borrow().language.clone();
        self.deps.translate(sentence, &language).await.unwrap_or_else(|_| sentence.to_owned())
    }

    /// Asks for permission and waits for a button or a spoken reply.
    async fn confirm(&self, sentence: &str, exact: &str, step: bool, signal: &Signal) -> Result<Reply> {
        let buttons = if step { ("Continue", "Stop") } else { ("Yes, do it", "No") };
        self.confirm_with(buttons, sentence, exact, step, signal).await
    }

    async fn confirm_with(&self, (yes, no): (&'static str, &'static str), sentence: &str, exact: &str, step: bool, signal: &Signal) -> Result<Reply> {
        if signal.is_cancelled() {
            return Err(Error::Aborted);
        }
        let question = crate::until(signal, async { Ok(self.translate(sentence).await) }).await?;
        let question = if exact.is_empty() { question } else { format!("{question}\n{exact}") };
        let id = self.id();
        let (settle, mut reply) = oneshot::channel();
        self.s.borrow_mut().waiting = Some(Waiting { id, question: question.as_str().into(), step, settle: Some(settle) });
        self.deps.show(Show::Buttons(yes, no));
        self.deps.show(Show::Ask(Some(question.clone())));

        // Do not wait for the voice: the user can answer before Dost has finished the sentence.
        let result = {
            let ask = async {
                self.say(&question, &|| {}).await;
                if self.is_waiting(id) {
                    self.state(State::Asking);
                }
            };
            tokio::select! {
                biased;
                reply = &mut reply => reply,
                () = ask => reply.await,
            }
        };
        self.s.borrow_mut().waiting = None;
        self.deps.show(Show::Ask(None));
        self.deps.hush();
        if !signal.is_cancelled() {
            self.state(if self.lesson() { State::Guiding } else { State::Thinking });
        }
        if !step && !matches!(result, Ok(Reply { answer: Answer::Yes, .. })) {
            self.s.borrow_mut().no_trust = true;
        }
        result.map_err(|_| Error::Aborted)
    }

    /// Shows and says one step of a lesson, and waits until the user has done it. A stop ends it at once.
    async fn guide(&self, lesson: &Lesson, screen: &dyn Screen, signal: &Signal) -> Result<Taught> {
        if signal.is_cancelled() {
            return Err(Error::Aborted);
        }
        self.state(State::Guiding);
        self.deps.show(Show::Guide(Some(lesson.card())));
        let _over = Finally(|| {
            self.deps.hush();
            self.deps.show(Show::Guide(None));
        });
        let voice = Teacher(self);
        crate::until(signal, teach(lesson, screen, &voice)).await
    }

    async fn reply(&self, text: &str) {
        let Some((id, question, step)) = self.s.borrow().waiting.as_ref().map(|w| (w.id, w.question.clone(), w.step)) else { return };
        let decide: &dyn Decide = &*self.deps;
        let answer = if is_no(text) {
            Answer::No
        } else if step {
            // Nothing is allowed here, so words that Prism cannot read go to the model.
            read_step_reply(decide, &question, text).await.unwrap_or(Answer::Change)
        } else {
            read_reply(decide, &question, text).await.unwrap_or(Answer::Unclear)
        };
        if answer != Answer::Unclear {
            return self.settle(Some(id), Reply { answer, text: text.to_owned() });
        }
        if !self.is_waiting(id) {
            return;
        }
        // Without Prism nothing can read a reply for sure, so only the buttons give permission.
        let sure = self.deps.allows(Model::Prism);
        let again = self
            .translate(if step {
                "Tell me when I can continue."
            } else if sure {
                "Please say yes or no."
            } else {
                "Please press Yes or No in the Dost window."
            })
            .await;
        if self.is_waiting(id) {
            if !sure || !self.deps.allows(Model::Bulbul) {
                self.deps.show(Show::Ask(Some(format!("{question}\n{again}"))));
            }
            self.say(&again, &|| {}).await;
            if self.is_waiting(id) {
                self.state(State::Asking);
            }
        }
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
struct Teacher<'a>(&'a Session);

impl Voice for Teacher<'_> {
    fn say<'a>(&'a self, text: &'a str) -> LocalBoxFuture<'a, ()> {
        Box::pin(async move {
            self.0.say(text, &|| {}).await;
            self.0.state(State::Guiding);
        })
    }
}

/// The user, as the safety gate sees them.
struct User<'a> {
    session: &'a Session,
    signal: &'a Signal,
}

impl Confirm for User<'_> {
    fn confirm(&self, sentence: String) -> LocalBoxFuture<'_, Result<Reply>> {
        Box::pin(async move { self.session.confirm(&sentence, "", false, self.signal).await })
    }

    fn confirm_exact(&self, sentence: String, exact: String) -> LocalBoxFuture<'_, Result<Reply>> {
        Box::pin(async move { self.session.confirm(&sentence, &exact, false, self.signal).await })
    }

    fn trusts(&self, action: &str) -> bool {
        let s = self.session.s.borrow();
        self.session.deps.trusts_requests() && !s.no_trust && !s.spent.contains(action)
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
            let reply = self.session.confirm(&format!("{need} Tell me when I can continue."), "", true, self.signal).await?;
            self.session.s.borrow_mut().no_step = matches!(reply.answer, Answer::No | Answer::Unclear);
            Ok(reply)
        })
    }

    fn request(&self) -> String {
        self.session.s.borrow().request.clone()
    }

    fn lesson(&self) -> bool {
        self.session.lesson()
    }

    fn guide<'a>(&'a self, lesson: &'a Lesson, screen: &'a dyn Screen) -> LocalBoxFuture<'a, Result<Taught>> {
        Box::pin(self.session.guide(lesson, screen, self.signal))
    }
}
