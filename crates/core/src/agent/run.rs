//! The agent loop: ask the model, run the tool it picks, show it the result, until it answers in words.
use std::{
    borrow::Cow,
    cell::RefCell,
    collections::HashSet,
    hash::{DefaultHasher, Hash, Hasher},
    sync::{
        LazyLock,
        atomic::{AtomicUsize, Ordering},
    },
};

use regex_lite::Regex;
use serde::Serialize;
use serde_json::Value;

use super::{
    checklist::{CHECKLIST, Checklist},
    computer_tools::{SAME_PICTURE, click_word},
    detour::{Detours, ROUND, ROUNDS, allowed_rounds},
    doubt::{Doubt, STARTED, Watch, admits, claims_act, view_of, window_of},
    follow::asks_fact,
    own_settings::CHANGE_SETTING,
    planner::{PLAN, Planner, Planning, Trace},
    safety::{Decide, did_work},
    sums::{self, CALCULATE, NOT_TYPED},
    tool::{Args, Output, Tool, cut, text, to_schema, yes},
};
use crate::{
    Error, LocalBoxFuture, Result, Signal,
    rt::{ms, sleep},
    sarvam::chat::{ChatReply, ChatRequest, Function, Incoming, Outgoing, Think, ToolCall},
    settings::Habits,
};

const MAX_STEPS: usize = 60;
/// The limit without the habit `step_budget`, as it was before.
const FEW_STEPS: usize = 25;
/// The tool that looks at everything: in the desktop app and in the browser.
const LOOKS: [&str; 2] = ["read_screen", "read_page"];
const MAX_REPEATS: usize = 3;
/// The same, when each one changes the screen: "add six of them".
const MAX_ADDS: usize = 10;
const KEEP_MESSAGES: usize = 60;
/// How many other windows and pages stay, and how much of each.
const PLACES: usize = 3;
const OTHER_LETTERS: usize = 4000;
/// Scrolls without progress before the model gets a hint, and before the work stops.
const LOST_HINT: usize = 3;
const LOST_LIMIT: usize = 6;
/// Steps in a row that changed nothing, before the planner looks again.
const STALLED: usize = 2;
/// Steps in a row that changed nothing, before the model has to say what blocks it.
const BLOCKED: usize = 8;
/// How long a program that still starts gets, before Dost looks again.
const START_TIME: u64 = 3000;
/// How often an action can get that time in one task.
const MAX_WAITS: usize = 2;
/// The tool of the desktop app for PowerShell.
pub const RUN_COMMAND: &str = "run_command";
/// The result of an action that a stop or a correction ended in the middle.
const UNSURE: &str = "The user spoke while this ran, and it was stopped. Nobody knows if it worked. Look at the screen before you do it again.";
const STUCK: &str = "I got stuck: I tried many steps and could not finish. The task is not done.";
/// The model said two times that it is done, and nothing happened.
const NOT_DONE: &str = "I have not done this. No action ran for it, and the screen does not show it. Please ask me again.";

#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    System(String),
    User(String),
    Assistant {
        content: String,
        calls: Vec<ToolCall>,
    },
    Tool {
        id: String,
        content: String,
        view: bool,
    },
    /// Words from Dost itself for the model, such as a plan. They count only for the present task.
    Aside(String),
}

impl Message {
    pub fn role(&self) -> &'static str {
        match self {
            Self::System(_) => "system",
            // Sarvam knows no better role. The text says that it is not from the user.
            Self::User(_) | Self::Aside(_) => "user",
            Self::Assistant { .. } => "assistant",
            Self::Tool { .. } => "tool",
        }
    }
}

/// What the model still sees of a view.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Keep {
    All,
    /// The words, without the numbers of the items: nobody can use them from another place.
    Words,
    Nothing,
}

/// The newest screen view counts, and older ones cost tokens and confuse the model. The last view of each other window or page stays too, for
/// the newest `PLACES` of them: a task that takes facts from one place to another needs both, and the model often makes no note.
/// Without it, Dost took the amount of another bill that stood on the page where it wrote.
pub fn for_model(messages: &[Message]) -> Vec<Outgoing<'_>> {
    let mut places: Vec<String> = Vec::new();
    let mut keep = vec![Keep::Nothing; messages.len()];
    for (i, message) in messages.iter().enumerate().rev() {
        let Message::Tool { content, view: true, .. } = message else { continue };
        let place = window_of(content);
        if places.is_empty() {
            keep[i] = Keep::All;
        } else if places.len() > PLACES || place.is_empty() || places.contains(&place) {
            continue;
        } else {
            keep[i] = Keep::Words;
        }
        places.push(place);
    }
    messages.iter().zip(keep).map(|(message, keep)| outgoing(message, keep)).collect()
}

/// The words of a view from another place.
fn words_of(view: &str) -> String {
    static NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^(\s*)\[\d+\] ").unwrap());
    format!(
        "{}\n\n(This place is not in front now. Its words stay here for facts, and its items cannot be used from where you are.)\n{}",
        view.lines().next().unwrap_or_default(),
        cut(&NUMBER.replace_all(view_of(view), "$1"), OTHER_LETTERS),
    )
}

fn outgoing(message: &Message, keep: Keep) -> Outgoing<'_> {
    let (content, tool_calls, tool_call_id): (Cow<'_, str>, &[ToolCall], Option<&str>) = match message {
        Message::System(text) | Message::User(text) | Message::Aside(text) => (text.into(), &[], None),
        Message::Assistant { content, calls } => (content.into(), calls, None),
        Message::Tool { id, content, view: true } if keep == Keep::Words => (words_of(content).into(), &[], Some(id)),
        Message::Tool { id, content, view: true } if keep == Keep::Nothing => {
            (format!("{} (old screen view removed)", content.lines().next().unwrap_or_default()).into(), &[], Some(id))
        }
        Message::Tool { id, content, .. } => (content.into(), &[], Some(id)),
    };
    Outgoing { role: message.role(), content, tool_calls, tool_call_id }
}

/// Drops the oldest turns. Cuts only before a user message, so tool calls keep their results.
pub fn trim(messages: &mut Vec<Message>) {
    if messages.len() <= KEEP_MESSAGES {
        return;
    }
    let from = messages.len() - KEEP_MESSAGES + 1;
    if let Some(n) = messages[from..].iter().position(|m| matches!(m, Message::User(_))) {
        messages.drain(1..from + n);
    }
}

/// An interrupted run can leave a tool call without a result. The API refuses such a history.
/// `running`: the first of them had begun, so nobody knows if it worked. It must not happen a second time without a look.
pub fn close_open_calls(messages: &mut Vec<Message>, running: bool) {
    let answered: HashSet<&str> = messages.iter().filter_map(|m| if let Message::Tool { id, .. } = m { Some(id.as_str()) } else { None }).collect();
    let mut open = Vec::new();
    for (i, message) in messages.iter().enumerate() {
        if let Message::Assistant { calls, .. } = message {
            open.extend(calls.iter().filter(|c| !answered.contains(c.id.as_str())).map(|c| (i + 1, c.id.clone())));
        }
    }
    for (i, (at, id)) in open.into_iter().enumerate().rev() {
        let content = if running && i == 0 { UNSURE } else { "Not done: the user spoke before this began." };
        messages.insert(at, Message::Tool { id, content: content.into(), view: false });
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum StepState {
    Running,
    Done,
    Failed,
    Refused,
}

/// One action of the agent, for the screen.
#[derive(Debug, Clone, Serialize)]
pub struct Step {
    pub name: String,
    pub args: Args,
    pub state: StepState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

/// The first step of nearly every task, without a request to the model. The history has it like a call of the model.
fn first_look(tool: &str) -> ChatReply {
    static NUMBER: AtomicUsize = AtomicUsize::new(1); // Each call in a history needs a name of its own.
    let call = ToolCall {
        id: format!("first-look-{}", NUMBER.fetch_add(1, Ordering::Relaxed)),
        function: Function { name: tool.into(), arguments: "{}".into() },
        rest: Args::from_iter([("type".to_owned(), "function".into())]),
    };
    ChatReply { message: Incoming { content: None, tool_calls: Some(vec![call]) }, finish: None }
}

/// These bring a window or a page to the front. To do that again breaks nothing, so a plan can still come after it.
fn only_opens(name: &str) -> bool {
    name.starts_with("open_") || name.starts_with("switch_")
}

/// Tools that only look or remember. The same view after one of them is no problem.
pub(super) fn only_looks(name: &str) -> bool {
    ["note", CHECKLIST, CALCULATE, "see"].contains(&name) || ["read_", "look_", "list_"].iter().any(|start| name.starts_with(start))
}

/// A call that does more than look.
fn did_something(message: &Message) -> bool {
    matches!(message, Message::Assistant { calls, .. } if calls.iter().any(|call| !only_looks(&call.function.name)))
}

/// The text of a window can stay the same after these, also when they worked: a game, a volume, a drawing.
fn may_work_unseen(name: &str) -> bool {
    ["press_key", "mouse", "drag", "moves", "media", "click_picture", "tap_picture", "swipe", "sling", "play_chess", "paint"].contains(&name)
}

/// An action on an item that only its number says. After another action that number can belong to something else.
fn has_no_name(call: &ToolCall) -> bool {
    let args: Value = serde_json::from_str(&call.function.arguments).unwrap_or_default();
    // A text field does not change into another one, and "type" looks if it still is one.
    call.function.name != "type" && !args["ref"].is_null() && args["name"].as_str().is_none_or(|name| name.trim().is_empty())
}

/// The first line of a view says which app or window it is. Dost puts what it did before that.
fn same_place(before: &str, after: &str) -> bool {
    let place = |view: &str| view_of(view).lines().next().map(str::to_owned);
    place(before) == place(after)
}

/// The call itself was wrong, or the screen changed before the yes. So nothing ran.
fn never_ran(text: &str) -> bool {
    ["Missing: ", "There is no tool named", "The tool arguments were not", "Not done yet.", STARTED, NOT_TYPED].iter().any(|start| text.starts_with(start))
}

/// Watches the scrolling. Each call differs from the one before when a model scrolls up and down in turn,
/// so the limit for repeated calls does not see that nothing happens.
#[derive(Default)]
struct Scrolls {
    way: String,
    last: Option<u64>,
    seen: HashSet<u64>,
    lost: usize,
}

/// A name for a view, without the sentence about the action above it.
fn view_id(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.split_once("\n\n").map_or(text, |(_, view)| view).hash(&mut hasher);
    hasher.finish()
}

impl Scrolls {
    /// Reads the result of a tool and says how many scrolls brought nothing new.
    fn after(&mut self, call: &ToolCall, output: &Output) -> usize {
        let view = output.view.then(|| view_id(&output.text));
        let new = view.is_some_and(|view| self.seen.insert(view));
        match call.function.name.as_str() {
            "scroll" => {
                let turned = !self.way.is_empty() && self.way != call.function.arguments;
                if turned || view.is_none() || view == self.last {
                    self.lost += 1;
                } else if new {
                    self.lost = 0;
                }
                self.way.clone_from(&call.function.arguments);
            }
            // To look again is not progress.
            name if only_looks(name) => {}
            _ if new => *self = Self { seen: std::mem::take(&mut self.seen), ..Self::default() },
            _ => {}
        }
        self.last = view.or(self.last);
        self.lost
    }
}

/// The question at the end of an answer, in small letters.
fn question(text: &str) -> Option<String> {
    let text = text.trim_end().to_lowercase();
    let last = text.trim_end_matches(['?', '？']);
    (last.len() < text.len()).then(|| last.rsplit(['.', '!', '।', '\n']).next().unwrap_or_default().to_owned())
}

/// "Should I continue?" is no answer: the user already asked for the task.
fn asks_to_go_on(text: &str) -> bool {
    const GO_ON: [&str; 8] = ["continue", "go on", "keep going", "keep trying", "aage badh", "jaari rakh", "आगे बढ़", "जारी रख"];
    question(text).is_some_and(|question| GO_ON.iter().any(|words| question.contains(words)))
}

/// "Send kar doon?" The app asks this itself, with the exact action, when the button is pressed. A yes to these words would only bring the same
/// question a second time.
fn asks_for_a_yes(text: &str) -> bool {
    const I: [&str; 13] = ["should i ", "shall i ", "want me to ", "may i ", "can i ", " doon", " dun", " du ", " karoon", " karun", " दूँ", " दूं", " करूँ"];
    const ACT: [&str; 16] =
        ["send", "bhej", "order", "submit", "click", "press", "book", "pay", "delete", "post", "भेज", "सेंड", "ऑर्डर", "सबमिट", "डिलीट", "क्लिक"];
    question(text).is_some_and(|question| {
        let question = format!(" {} ", question.trim());
        I.iter().any(|word| question.contains(word)) && ACT.iter().any(|word| question.contains(word))
    })
}

/// "Compose button kidhar hai?" The user wants to see the place.
fn asks_where(request: &str) -> bool {
    const PLACE: [&str; 9] = ["kahan", "kahaan", "kidhar", "kidar", "where", "where's", "कहाँ", "कहां", "किधर"];
    let request = request.to_lowercase();
    let words: Vec<_> = request.split(|c: char| c.is_whitespace() || "?!.,।".contains(c)).filter(|w| !w.is_empty()).collect();
    words.iter().any(|w| PLACE.contains(w)) || words.ends_with(&["kaha", "hai"]) || words.ends_with(&["kaha", "hain"])
}

/// "Yahan paint mein ghar banao": the user means the window in front, also when a program has the same name. "Yahan Notepad kholo" is another thing.
fn means_this_window(request: &str) -> bool {
    const HERE: [&str; 12] = ["here", "yahan", "yahaan", "yaha", "yahin", "isme", "ismein", "isi", "यहाँ", "यहां", "यहीं", "इसमें"];
    const OPEN: [&str; 12] = ["open", "start", "launch", "khol", "kholo", "kholna", "chalu", "chalao", "खोल", "खोलो", "चालू", "चलाओ"];
    let request = request.to_lowercase();
    let words: Vec<_> = request.split(|c: char| c.is_whitespace() || "?!.,।".contains(c)).collect();
    words.iter().any(|word| HERE.contains(word)) && !words.iter().any(|word| OPEN.contains(word))
}

/// The line of a view that says that something still starts, such as "Preparing to launch...".
pub(super) fn still_starts(view: &str) -> Option<&str> {
    const WAIT: [&str; 8] = ["launching", "preparing", "loading", "starting", "updating", "connecting", "opening", "please wait"];
    view.lines().map(str::trim).find(|line| {
        let small = line.to_lowercase();
        (small.contains("...") || small.contains('…') || small.contains("please wait")) && WAIT.iter().any(|word| small.contains(word))
    })
}

/// What the memory can learn from a run.
#[derive(Debug, Default)]
pub struct Trail {
    /// The steps that changed something. Never what Dost typed.
    pub steps: Vec<String>,
    /// A click, a key or a text went out, and no line of `steps` has it: the call gave no name, or the screen stayed the same.
    pub unseen: bool,
    /// The last view of the screen.
    pub view: String,
    /// The model gave its answer by itself, and the user stopped nothing.
    pub ended: bool,
    /// The run got stuck, or a part of the request is open.
    pub stuck: bool,
    /// What Prism said about the last view, when it was asked: did the task work?
    pub worked: Option<Option<bool>>,
}

/// A step for the memory: what was used, without the text that Dost typed there.
fn way(call: &ToolCall) -> Option<String> {
    let args: Args = serde_json::from_str(&call.function.arguments).ok()?;
    let word = |key: &str| cut(text(&args, key).lines().next().unwrap_or_default(), 60);
    Some(match call.function.name.as_str() {
        // A step of a lesson is the work of the user, not a way of Dost.
        "scroll" | "remember" | "forget" | "do_later" | "cancel_later" | "wait_for_user" | "guide" | CHANGE_SETTING => return None,
        "click" if word("name").is_empty() => return None,
        "click" => format!("{} \"{}\"", click_word(&args), word("name")),
        "type" if yes(&args, "submit") => "type the text and press Enter".into(),
        "type" => "type the text".into(),
        "choose" => "choose the option".into(),
        "open_app" => format!("open_app {}", word("name")),
        "open_website" | "open_url" => format!("{} {}", call.function.name, url::Url::parse(&text(&args, "url")).ok()?.host_str()?),
        "find" => "search with find".into(),
        "tap_picture" => format!("tap in the picture: {}", word("target")),
        // The tool of the phone has one key, and names it "enter".
        "press_key" => match Some(word("keys")).filter(|keys| !keys.is_empty()).unwrap_or_else(|| word("key")) {
            key if key.eq_ignore_ascii_case("enter") => "press Enter".into(),
            keys => format!("press {keys}"),
        },
        "click_picture" => format!("click in the picture: {}", word("target")),
        "draw" => "draw on the screen (a view never shows this)".into(),
        "paint" => "paint the shapes".into(),
        "drag" => format!("drag {} to {}", word("from"), word("to")),
        "moves" => "do the moves in the picture".into(),
        RUN_COMMAND => format!("run the command {}", word("command")),
        name => name.to_owned(),
    })
}

/// One step in one line, for the planner.
fn line(call: &ToolCall, result: &str) -> String {
    format!("{} {}: {}", call.function.name, cut(&call.function.arguments, 120), cut(result.lines().next().unwrap_or_default(), 160))
}

pub enum Verdict {
    Go,
    Refused(String),
    /// Something is missing. The model gets the text and can try again. The user sees nothing.
    Look(String),
    /// The user did this step. The text is for the model, which also gets a new view.
    Answered(String),
}

pub trait Chat {
    fn chat<'a>(&'a self, request: ChatRequest<'a>) -> LocalBoxFuture<'a, Result<ChatReply>>;
}

pub trait Gate {
    fn check<'a>(&'a self, tool: &'a Tool, args: &'a Args) -> LocalBoxFuture<'a, Result<Verdict>>;
    /// The action that was just checked begins now.
    fn begins(&self) {}
    /// Waits while the user says something and Dost finds out what it means. Nothing begins in that time, and no answer goes out.
    fn ready(&self) -> LocalBoxFuture<'_, ()> {
        Box::pin(async {})
    }
    /// Everything that a tool showed.
    fn read(&self, _tool: &str, _output: &Output) {}
    /// A new view of the screen, before the next action.
    fn saw(&self, _view: &str) {}
    /// Dost teaches and does not act, so there is no result of its own to check.
    fn lesson(&self) -> bool {
        false
    }
}

pub struct Agent<'a> {
    pub tools: &'a [Tool],
    pub chat: &'a dyn Chat,
    pub gate: Option<&'a dyn Gate>,
    pub on_step: &'a dyn Fn(Step),
    pub signal: &'a Signal,
    /// Without one, the agent works alone.
    pub planner: Option<&'a Planner<'a>>,
    pub habits: Habits,
    /// Look at the screen before the first request, because the model asks for it first in nearly every task.
    pub freefall: bool,
    pub trail: &'a RefCell<Trail>,
    /// Who looks at the result, and the request of the user.
    pub check: Option<(&'a dyn Decide, &'a str)>,
}

impl Agent<'_> {
    fn go_on(&self) -> Result<()> {
        if self.signal.is_cancelled() { Err(Error::Aborted) } else { Ok(()) }
    }

    /// The next moment in which something may begin.
    async fn ready(&self) -> Result<()> {
        if let Some(gate) = self.gate {
            crate::until(self.signal, async {
                gate.ready().await;
                Ok(())
            })
            .await?;
        }
        self.go_on()
    }

    /// Gives a program time to start. A stop ends it at once.
    async fn wait(&self) -> Result<()> {
        crate::until(self.signal, async {
            sleep(ms(START_TIME)).await;
            Ok(())
        })
        .await
    }

    /// Appends the new messages to the conversation, and returns the text to say to the user.
    pub async fn run(&self, messages: &mut Vec<Message>) -> Result<String> {
        let said = messages.iter().filter_map(|m| if let Message::User(text) = m { Some(text.to_lowercase()) } else { None }).collect::<Vec<_>>().join("\n");
        let schema = to_schema(self.tools.iter().filter(|tool| tool.fits(&said)));
        let mut last = (String::new(), Value::Null);
        let mut repeats = 0;
        // The last action changed the screen.
        let mut moved = false;
        let mut scrolls = Scrolls::default();
        let mut stuck = false;
        let mut idle = 0;
        let mut trace = Trace::default();
        let mut checklist = Checklist::default();
        let mut reminded = false;
        let mut refused = false;
        let mut told = false;
        let mut checked = false;
        let mut waited = false;
        let mut waits = 0;
        let mut shown = false;
        let mut watch = Watch::default();
        // The model heard what the screen says against a "done".
        let mut doubted = false;
        // The next answer is the last one.
        let mut closing = false;
        // The checks of an answer tell the model to act, and in a lesson it must not.
        let lesson = self.gate.is_some_and(|gate| gate.lesson());
        let max = if self.habits.step_budget { MAX_STEPS } else { FEW_STEPS };
        let mut planning = Planning::start(self.planner);
        let can_calculate = self.tools.iter().any(|tool| tool.name == CALCULATE);
        let mut counted = false;
        let mut detours = Detours::default();
        let enough = self.check.map_or(ROUNDS, |(_, request)| allowed_rounds(request));
        // "Save this note", and the model wrote only on its own scratchpad and said "Done".
        let (mut noted, mut used) = (false, false);
        // A tool did something that worked, and the model already heard that its "done" has nothing behind it.
        let (mut acted, mut claimed) = (false, false);
        // In an earlier request of this talk. A step of this one that failed is no reason to believe a "done".
        let earlier = messages.iter().any(did_something);
        let asks_fact = self.check.is_some_and(|(_, request)| asks_fact(request));
        let mut here = self.check.is_some_and(|(_, request)| means_this_window(request));
        // A lesson has its own way to look.
        let mut first = self.tools.iter().find(|tool| self.freefall && !lesson && LOOKS.contains(&tool.name)).map(|tool| first_look(tool.name));

        for step in 0..max {
            self.go_on()?;
            if let Some(plan) = planning.take(trace.progress) {
                messages.retain(|m| !matches!(m, Message::Aside(text) if text.contains("<plan>"))); // A new plan replaces the old one.
                messages.push(Message::Aside(plan.advice()));
                let args = Args::from_iter([("again".to_owned(), plan.again.into()), ("ms".to_owned(), plan.ms.into())]);
                for (state, text) in [(StepState::Running, None), (StepState::Done, Some(plan.text))] {
                    (self.on_step)(Step { name: PLAN.into(), args: args.clone(), state, text });
                }
            }
            let ChatReply { message, finish } = if let Some(look) = first.take() {
                look
            } else {
                // New words can make this request useless.
                self.ready().await?;
                let think = if stuck && self.habits.think_harder { Think::Longer } else { Think::Usual };
                let request = ChatRequest { messages: for_model(messages), tools: &schema, signal: self.signal, think, picture: None, several: false };
                planning.beside(crate::until(self.signal, self.chat.chat(request))).await?
            };
            self.ready().await?;
            let content = message.content.unwrap_or_default();
            let calls = message.tool_calls.unwrap_or_default();

            if calls.is_empty() {
                let text = content.trim();
                if text.is_empty() {
                    return Err(Error::new(if finish.as_deref() == Some("length") {
                        "The answer was too long. Please ask again."
                    } else {
                        "The chat model sent an empty answer."
                    }));
                }
                // After a no from the user, an open part is no mistake. A question to the user is no "done".
                let open = checklist.open();
                if !(open.is_empty() || reminded || refused || text.ends_with(['?', '？']) || closing || lesson) {
                    reminded = true;
                    messages.push(Message::Aside(format!(
                        "(Not from the user: a check by Dost. Nobody heard your answer yet.) Your checklist has open parts: {}. \
                         Look at the screen. Do what is missing, or send the checklist with the proof. If a part cannot be done, tell the user which one and why. Do not say that it is done.",
                        open.join("; ")
                    )));
                    continue;
                }
                if self.habits.step_budget && asks_to_go_on(text) && !(told || refused || closing) {
                    told = true;
                    messages.push(Message::Aside(
                        "(Not from the user: a check by Dost. Nobody heard your answer yet.) Do not ask whether to continue. \
                         Go on in a safe way. If no way works, say what blocks you, what is done and what is not."
                            .into(),
                    ));
                    continue;
                }
                if self.habits.step_budget && asks_for_a_yes(text) && !(told || refused || closing || lesson) && !self.trail.borrow().steps.is_empty() {
                    told = true;
                    messages.push(Message::Aside(
                        "(Not from the user: a check by Dost. Nobody heard your answer yet.) Do not ask for permission in words. \
                         When the user asked for this action and all is filled in, press the button now: the app asks the user before anything is sent, bought or deleted. \
                         When they did not ask for it, or when a detail is missing, give your question again."
                            .into(),
                    ));
                    continue;
                }
                if self.habits.verify && noted && !(used || refused || closing || lesson || text.ends_with(['?', '？'])) {
                    (used, claimed) = (true, true); // One time is enough.
                    messages.push(Message::Aside(
                        "(Not from the user: a check by Dost. Nobody heard your answer yet.) Until now you wrote only on your own scratchpad. The user never sees it, \
                         and nothing is saved or done on the screen. If the user asked for an action, such as to save a note, look at the screen and do it now. \
                         If they asked for none, give your answer again."
                            .into(),
                    ));
                    continue;
                }
                // "Sent!", and nothing in this task did that.
                if self.habits.verify && !(acted || refused || closing || lesson) && claims_act(text, asks_fact) {
                    if !claimed {
                        claimed = true;
                        messages.push(Message::Aside(
                            "(Not from the user: a check by Dost. Nobody heard your answer yet.) You say that something is done, but in this task no tool did anything that worked. \
                             If the user asked for an action, do it now with the tools. If you cannot, say what is not done. \
                             If you only tell what the screen shows, or what you did for an earlier request, give your answer again."
                                .into(),
                        ));
                        continue;
                    }
                    // It says so again. In the first task of a talk there is no earlier action that it can mean, so only the screen can prove it.
                    if !earlier && self.shows_nothing_of(text).await? {
                        let mut trail = self.trail.borrow_mut();
                        (trail.ended, trail.stuck) = (true, true);
                        return Ok(answer(messages, NOT_DONE));
                    }
                }
                if let Some(hint) = detours.forgotten(text).filter(|_| !(refused || closing || lesson)) {
                    messages.push(Message::Aside(hint));
                    continue;
                }
                if can_calculate && !(counted || closing || lesson) {
                    let strange = sums::unknown(&sums::amounts(text), messages);
                    if !strange.is_empty() {
                        counted = true;
                        messages.push(Message::Aside(sums::not_said(&strange)));
                        continue;
                    }
                }
                if self.habits.verify && !(refused || lesson || text.ends_with(['?', '？'])) {
                    // What the screen itself says against a "done". An answer that says that it did not work is fine.
                    let doubt = watch.doubt().filter(|_| !admits(text));
                    let mut worked = None;
                    if let Some((decide, request)) = self.check.filter(|_| !(checked || closing)) {
                        let (steps, view) = {
                            let trail = self.trail.borrow();
                            (trail.steps.clone(), trail.view.clone())
                        };
                        // The words alone do not show the place.
                        let can_draw = self.tools.iter().any(|tool| tool.name == "draw");
                        if can_draw && !shown && !view.is_empty() && asks_where(request) && !steps.iter().any(|step| step.starts_with("draw ")) {
                            shown = true;
                            messages.push(Message::Aside(
                                "(Not from the user: a check by Dost. Nobody heard your answer yet.) The user asked where something is. If it is in the view, \
                                 circle it with draw now, and then answer. Do not click it. If the question is not about the screen, give your answer again."
                                    .into(),
                            ));
                            continue;
                        }
                        if let Some(line) = still_starts(&view).filter(|_| !waited && !steps.is_empty()) {
                            waited = true;
                            doubted |= matches!(doubt, Some(Doubt::Starting { .. }));
                            self.wait().await?;
                            messages.push(Message::Aside(format!(
                                "(Not from the user: a check by Dost. Nobody heard your answer yet.) The last view said \"{}\". Some seconds passed. \
                                 Look again with read_screen or read_page, and tell the user what is true now. If it still starts, say that it is not open yet.",
                                cut(line, 80)
                            )));
                            continue;
                        }
                        // With a doubt, the model hears it first, and Prism judges the answer after that.
                        if !steps.is_empty() && (doubt.is_none() || doubted) {
                            checked = true;
                            let sure = did_work(decide, request, &steps, text, &view).await;
                            self.go_on()?;
                            if sure == Some(false) && doubt.is_none() {
                                messages.push(Message::Aside(
                                    "(Not from the user: a check by Dost. Nobody heard your answer yet.) The last view does not seem to show the result. This check can be wrong. \
                                     Compare the view with the request. If a part is missing, do it now. If it cannot be done, say what is not done. If all of it is done, give your answer again."
                                        .into(),
                                ));
                                continue;
                            }
                            self.trail.borrow_mut().worked = Some(sure);
                            worked = sure;
                        }
                    }
                    if let Some(doubt) = doubt.filter(|_| worked != Some(true)) {
                        if !(doubted || closing) {
                            doubted = true;
                            messages.push(Message::Aside(format!(
                                "(Not from the user: a check by Dost. Nobody heard your answer yet.) {} Do not say that it is done unless the screen now shows it. \
                                 Look again with read_screen or read_page, try another safe way, or say what is not done.",
                                doubt.reason()
                            )));
                            continue;
                        }
                        // It says "done" again, and nothing shows it. The user hears what is true.
                        let mut trail = self.trail.borrow_mut();
                        (trail.ended, trail.stuck) = (true, true);
                        return Ok(answer(messages, &doubt.answer()));
                    }
                }
                let mut trail = self.trail.borrow_mut();
                (trail.ended, trail.stuck) = (!refused, closing || !checklist.open().is_empty());
                return Ok(answer(messages, text));
            }
            if closing {
                self.trail.borrow_mut().stuck = true;
                return Ok(answer(messages, STUCK));
            }

            messages.push(Message::Assistant { content, calls: calls.clone() });
            stuck = false;
            // Several actions in one answer: each next one happens only while all goes as the model thought.
            let mut off = None;
            for (nth, call) in calls.into_iter().enumerate() {
                self.ready().await?;
                if nth > 0 && off.is_none() && !only_looks(&call.function.name) && has_no_name(&call) {
                    off = Some("this action has no name of its item, and the numbers can be old");
                }
                if let Some(why) = off {
                    messages.push(Message::Tool {
                        id: call.id,
                        content: format!("Not done yet: {why}. Look at the newest view and decide again."),
                        view: false,
                    });
                    continue;
                }
                // The order of the arguments does not matter.
                let arguments = serde_json::from_str(&call.function.arguments).unwrap_or_else(|_| Value::String(call.function.arguments.clone()));
                let signature = (call.function.name.clone(), arguments);
                repeats = if signature == last { repeats + 1 } else { 1 };
                last = signature;
                // A long page needs many equal scrolls. They have their own limit.
                let most = if moved { MAX_ADDS } else { MAX_REPEATS };
                let repeated = repeats > most && call.function.name != "scroll";
                let before = self.trail.borrow().view.clone();
                let mut output = if repeated && moved {
                    Output::text(format!(
                        "You did the same action {MAX_ADDS} times in a row. That is enough for now. Tell the user how often you did it, and ask if they want more."
                    ))
                } else if repeated {
                    Output::text("You did the same action many times and nothing changed. Try another way or tell the user.")
                } else if watch.starts_again(&call) {
                    // A second start would open the program two times when it comes.
                    if waits < MAX_WAITS {
                        waits += 1;
                        self.wait().await?;
                    }
                    Output::text(format!(
                        "{STARTED} and can still come, so Dost did not open it a second time. Look with read_screen. If it is still not there, tell the user that it is not open yet."
                    ))
                } else if here && call.function.name == "open_app" {
                    here = false; // One time. When the window in front cannot do it, the model asks for the program again.
                    Output::text(
                        "Not done yet. Dost opened nothing: the user said \"here\", so they mean the window in front, also when a program has the same name. \
                         Look with read_screen and do it there. Open the program only when that window cannot do it.",
                    )
                } else if watch.presses_again(&call) {
                    Output::text(format!(
                        "{STARTED}: you clicked this before, and then something was still starting. A second click can start it two times, so Dost did not click. \
                         Look with read_screen or read_page. If it is still not there, tell the user that it still starts. Click again only when the screen says that the first try failed."
                    ))
                } else if can_calculate
                    && let Some(words) = sums::writes(&call.function.name, &call.function.arguments)
                    && let strange = sums::unknown(&words, messages)
                    && !strange.is_empty()
                {
                    Output::text(sums::not_typed(&strange))
                } else {
                    planning.beside(self.run_tool(&call)).await?
                };
                if let Some(gate) = self.gate {
                    gate.read(&call.function.name, &output);
                    if output.view {
                        gate.saw(&output.text);
                    }
                }
                match call.function.name.as_str() {
                    "note" => noted = true,
                    CHECKLIST => {}
                    _ => used = true,
                }
                if call.function.name == CHECKLIST && self.habits.checklist {
                    if let Ok(args) = serde_json::from_str(&call.function.arguments) {
                        output.text = checklist.update(&args);
                    }
                } else if call.function.name != "note" {
                    checklist.saw(&output.text); // The own words of the model are no proof.
                }
                if output.view {
                    trace.saw(&output.text);
                    self.trail.borrow_mut().view.clone_from(&output.text);
                } else if call.function.name == RUN_COMMAND {
                    // No window shows what a command did. Only its own output does.
                    self.trail.borrow_mut().view.clone_from(&output.text);
                }
                // Before any hint of Dost goes into the text.
                let late = watch.after(&call, &output.text, output.view);
                let unchanged =
                    output.view && !only_looks(&call.function.name) && !may_work_unseen(&call.function.name) && scrolls.last == Some(view_id(&output.text));
                let lost = scrolls.after(&call, &output);
                let starts = output.view && !only_looks(&call.function.name) && still_starts(&output.text).is_some();
                let name = call.function.name.as_str();
                let rounds = if only_looks(name) || may_work_unseen(name) || name == "scroll" { 0 } else { detours.rounds(&call, &before, &output) };
                let failed = repeated
                    || unchanged
                    || rounds >= enough
                    || lost >= LOST_HINT
                    || output.text.lines().next().is_some_and(|line| line.ends_with(SAME_PICTURE))
                    || output.text.starts_with("Failed:");
                stuck |= failed;
                if failed {
                    idle += if rounds >= enough { 2 } else { 1 };
                    trace.failed(line(&call, &output.text));
                } else if output.text.starts_with("Not done.") {
                    refused = true;
                    trace.failed(line(&call, &output.text)); // The user or a rule said no. Another plan must not try it again.
                } else if ["note", CHECKLIST].contains(&call.function.name.as_str()) {
                    trace.noted(&output.text);
                } else if !only_looks(&call.function.name) && !never_ran(&output.text) {
                    (idle, acted) = (0, true);
                    trace.worked(line(&call, &output.text), !only_opens(&call.function.name));
                    let mut trail = self.trail.borrow_mut();
                    if let Some(step) = way(&call).filter(|step| trail.steps.last() != Some(step)) {
                        trail.steps.push(step);
                    }
                }
                let goes_out = ["click", "type", "press_key"].contains(&call.function.name.as_str());
                if goes_out && !repeated && !never_ran(&output.text) && !output.text.starts_with("Not done.") && (failed || way(&call).is_none()) {
                    self.trail.borrow_mut().unseen = true;
                }
                if !repeated {
                    moved = output.view && !unchanged && view_of(&before) != view_of(&output.text);
                    if moved
                        && !failed
                        && let Some(hint) = detours.clicks(&call)
                    {
                        output.text.insert_str(0, &hint);
                    }
                }
                let hint = detours.after(&call, &before, &output);
                if rounds >= enough || rounds > 0 && call.function.name != "click" {
                    output.text.insert_str(0, ROUND);
                } else if let Some(hint) = hint {
                    output.text.insert_str(0, &hint);
                }
                if starts || late {
                    // A model that looks at once sees the same words and starts the game a second time.
                    if waits < MAX_WAITS {
                        waits += 1;
                        self.wait().await?;
                    }
                    output.text.push_str(
                        "\n\nSomething was still starting. Some seconds passed. Do not click it again, and do not choose it again. Look with read_screen or read_page.",
                    );
                }
                if call.function.name == "scroll" && lost >= LOST_HINT {
                    output
                        .text
                        .insert_str(0, "Scrolling shows nothing new. What you look for is not here. Take another way: a link, a search or another page. When there is none, tell the user that it is not here. ");
                }
                let blocked = self.habits.step_budget && idle >= BLOCKED;
                if self.habits.step_budget && failed && !blocked && idle >= STALLED && rounds < enough && call.function.name != "scroll" {
                    output.text.insert_str(0, "This is the wrong way: the last steps changed nothing. Take another safe one: another item, a direct address, a search or another page. ");
                }
                if unchanged && idle < STALLED {
                    output.text.insert_str(0, "Nothing changed on the screen after this. It may need a moment, or it was the wrong item. ");
                }
                // The next request is the last one. The model says itself where it got stuck, in the user's language.
                if blocked || lost >= LOST_LIMIT || step + 2 >= max {
                    closing = true;
                    output.text.insert_str(0, "No more actions are possible. Use no tool. Say what blocks you, what is done and what is not. ");
                }
                if idle >= STALLED {
                    planning.again(&trace);
                }
                off = if failed
                    || starts
                    || late
                    || closing
                    || output.text.starts_with("Not done")
                    || output.text.starts_with("Nothing was")
                    || never_ran(&output.text)
                {
                    Some("the action before it did not go as planned")
                } else if output.view && !before.is_empty() && !same_place(&before, &output.text) {
                    Some("another place is in front now")
                } else {
                    None
                };
                messages.push(Message::Tool { id: call.id, content: output.text, view: output.view });
            }
        }
        self.trail.borrow_mut().stuck = true;
        Ok(answer(messages, STUCK))
    }

    /// Nothing ran, and Prism does not find the result on the screen either. When Prism is not sure or does not answer, the words of the model stay.
    async fn shows_nothing_of(&self, text: &str) -> Result<bool> {
        let Some((decide, request)) = self.check else { return Ok(false) };
        let view = self.trail.borrow().view.clone();
        let sure = did_work(decide, request, &[], text, &view).await;
        self.go_on()?;
        Ok(sure == Some(false))
    }

    /// Fails only when the user stopped the work. Every other problem goes back to the model as text.
    async fn run_tool(&self, call: &ToolCall) -> Result<Output> {
        let name = &call.function.name;
        let Some(tool) = self.tools.iter().find(|t| t.name == name) else {
            return Ok(Output::text(format!("There is no tool named {name}.")));
        };
        let given = call.function.arguments.trim();
        let Ok(args) = serde_json::from_str(if given.is_empty() { "{}" } else { given }) else {
            return Ok(Output::text("The tool arguments were not valid JSON. Send them again."));
        };
        let args = if let Value::Object(args) = args { args } else { Args::new() };
        let missing: Vec<_> = tool.required.iter().copied().filter(|key| !args.contains_key(*key)).collect();
        if !missing.is_empty() {
            return Ok(Output::text(format!("Missing: {}.", missing.join(", "))));
        }

        let step = |state, text| (self.on_step)(Step { name: name.clone(), args: args.clone(), state, text });
        let work = async {
            let verdict = match self.gate {
                Some(gate) => gate.check(tool, &args).await?,
                None => Verdict::Go,
            };
            self.go_on()?;
            if let Verdict::Refused(reason) = verdict {
                step(StepState::Refused, None);
                return Ok(Output::text(format!("Not done. {reason}")));
            }
            if let Verdict::Look(text) = verdict {
                return Ok(Output::text(text));
            }
            if let Verdict::Answered(text) = verdict {
                step(StepState::Done, None);
                // The user changed the screen, so nothing from before counts.
                let Some(read) = self.tools.iter().find(|t| t.name.starts_with("read_") && t.required.is_empty()) else { return Ok(Output::text(text)) };
                let view = crate::until(self.signal, read.run(Args::new())).await?;
                return Ok(Output { text: format!("{text}\n\n{}", view.text), ..view });
            }
            self.ready().await?;
            if let Some(gate) = self.gate {
                gate.begins();
            }
            step(StepState::Running, None);
            // A stop does not wait for a slow action.
            let output = crate::until(self.signal, tool.run(args.clone())).await?;
            step(StepState::Done, output.text.lines().next().map(str::to_owned));
            Ok(output)
        };
        match work.await {
            Err(_) if self.signal.is_cancelled() => Err(Error::Aborted),
            Err(error) => {
                step(StepState::Failed, None);
                Ok(Output::text(format!("Failed: {error}")))
            }
            done => done,
        }
    }
}

fn answer(messages: &mut Vec<Message>, text: &str) -> String {
    messages.push(Message::Assistant { content: text.to_owned(), calls: Vec::new() });
    text.to_owned()
}
