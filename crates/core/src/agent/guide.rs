//! "Mujhe sikhao": Dost teaches and the user does the steps. For each step the model calls `guide`. Dost circles the item,
//! says one sentence and waits until the screen shows what the step should bring. Code checks that, not the model.
//! In a lesson Dost itself clicks, types and sends nothing (`may_teach`, enforced by the safety gate).
//! The gate answers the call of `guide`, so the tool itself never runs.
use std::rc::Rc;

use serde::Serialize;
use serde_json::json;
use tokio::sync::Notify;

use super::{
    checklist::CHECKLIST,
    handoff::WAIT_FOR_USER,
    session::words,
    tool::{Args, Output, Tool, cut, text},
};
use crate::{
    Error, LocalBoxFuture, Result,
    rt::{ms, sleep},
};

pub const GUIDE: &str = "guide";
/// After this many lessons to the end, Dost says that the user can do it alone.
pub const KNOWS: u32 = 3;
/// How often a reminder is also said aloud. After that only the circle is drawn again.
const SAID_AGAIN: u32 = 3;

/// How often a lesson looks at the screen, and how long it waits. The last two count looks.
#[derive(Debug, Clone, Copy)]
pub struct Pace {
    pub look_ms: u64,
    pub remind_after: u32,
    pub give_up_after: u32,
}

impl Default for Pace {
    /// A reminder after about half a minute, and the end after about ten minutes.
    fn default() -> Self {
        Self { look_ms: 700, remind_after: 40, give_up_after: 850 }
    }
}

/// How much Dost helps with a step. It counts looks until the sentence and until the circle.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Help {
    pub say_after: u32,
    pub circle_after: u32,
}

impl Help {
    /// Each lesson that the user did to its end takes a little help away. `times`: how often that was.
    /// First everything comes at once, then the circle waits about 8 seconds, and then the sentence waits too.
    pub fn after(times: u32) -> Self {
        match times {
            0 => Self::default(),
            1 => Self { say_after: 0, circle_after: 12 },
            _ => Self { say_after: 12, circle_after: 24 },
        }
    }
}

/// The computer, as a lesson sees it. It can only look and draw.
pub trait Screen {
    /// The text of the window in front.
    fn read_now(&self) -> LocalBoxFuture<'_, Result<String>>;
    /// Circles the item with this number. Without a number nothing happens, and the same place again changes nothing.
    fn circle(&self, item: Option<u64>) -> LocalBoxFuture<'_, Result<()>>;
    /// Takes the circle away at once.
    fn wipe(&self);
    fn pace(&self) -> Pace {
        Pace::default()
    }
}

/// Says a sentence of the lesson. Resolves when the user has heard it.
pub trait Voice {
    fn say<'a>(&'a self, text: &'a str) -> LocalBoxFuture<'a, ()>;
    /// What the user hears at the start of a step that they should try without help.
    fn cheer(&self) -> LocalBoxFuture<'_, ()> {
        Box::pin(async {})
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Until {
    There,
    Gone,
    Value(String),
}

/// What must be true after a step.
#[derive(Debug, Clone, PartialEq)]
pub struct Goal {
    pub until: Until,
    /// The name of an item.
    pub target: String,
    /// A part of the name of the program or window, when the step opens another one.
    pub window: String,
}

/// The value of a line of the header of a view, such as "Window: ".
fn head<'a>(view: &'a str, key: &str) -> &'a str {
    view.lines().find_map(|line| line.strip_prefix(key)).unwrap_or_default()
}

/// The name and the value of each item of a view.
fn items(view: &str) -> impl Iterator<Item = (&str, Option<&str>)> {
    view.lines().filter_map(|line| {
        let (number, rest) = line.strip_prefix('[')?.split_once("] ")?;
        number.parse::<u32>().ok()?;
        let (_, rest) = rest.split_once(" \"")?;
        if let Some((name, value)) = rest.split_once("\" value=\"") {
            return Some((name, value.rsplit_once('"').map(|(value, _)| value)));
        }
        let (name, more) = rest.rsplit_once('"')?;
        Some((name, more.starts_with(" (empty)").then_some("")))
    })
}

/// A name without capitals and marks. A name of marks only, such as "+", stays as it is.
fn plain(name: &str) -> String {
    let words = words(name).join(" ");
    if words.is_empty() { name.trim().to_owned() } else { words }
}

/// A value keeps its marks: "=A1+B1" is not "=A1-B1".
fn tidy(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

impl Goal {
    /// Does `now` show what the step should bring? `before` is the view from the start of the step.
    /// Another program in front proves nothing, unless the step is to open it.
    pub fn met(&self, before: &str, now: &str) -> bool {
        let program = head(now, "Program: ");
        if self.window.is_empty() {
            if program != head(before, "Program: ") {
                return false;
            }
        } else if !plain(&format!("{program} {}", head(now, "Window: "))).contains(&plain(&self.window)) {
            return false;
        }
        let target = plain(&self.target);
        let mut named = items(now).filter(|(name, _)| plain(name) == target);
        match &self.until {
            Until::There => named.next().is_some(),
            Until::Value(wanted) => named.any(|(_, value)| value.is_some_and(|value| tidy(value) == tidy(wanted))),
            // An item is also not there in another window, or when the view is too long to show all.
            Until::Gone => {
                head(now, "Window: ") == head(before, "Window: ")
                    && items(now).next().is_some()
                    && !now.contains("more lines. Scroll to see them.)")
                    && named.next().is_none()
            }
        }
    }
}

/// One step of a lesson.
#[derive(Debug, Clone, PartialEq)]
pub struct Lesson {
    pub say: String,
    pub step: u64,
    pub steps: u64,
    pub item: Option<u64>,
    pub goal: Goal,
}

/// What the window shows of a step.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Card {
    pub step: u64,
    pub steps: u64,
    pub say: String,
}

impl Lesson {
    pub fn read(args: &Args) -> Result<Self> {
        let number = |key: &str| text(args, key).trim().trim_matches(['[', ']']).parse::<u64>().ok();
        let (say, target) = (text(args, "say").trim().to_owned(), text(args, "target").trim().to_owned());
        if say.is_empty() || target.is_empty() {
            return Err(Error::new("Give the sentence in say, and the name of an item in target."));
        }
        let (Some(step), Some(steps)) = (number("step"), number("steps")) else {
            return Err(Error::new("step and steps are numbers."));
        };
        if step == 0 || step > steps {
            return Err(Error::new("step counts from 1 to steps."));
        }
        let item = number("ref");
        if item.is_none() && !matches!(text(args, "ref").as_str(), "" | "null") {
            return Err(Error::new("ref is the number of an item from the view."));
        }
        let until = match text(args, "until").as_str() {
            "there" => Until::There,
            "gone" => Until::Gone,
            "value" if args.contains_key("value") => Until::Value(text(args, "value")),
            _ => return Err(Error::new("until is there, gone or value. With value, give the wanted text in value.")),
        };
        let goal = Goal { until, target, window: text(args, "window").trim().to_owned() };
        Ok(Self { say: cut(&say, 200), step, steps, item, goal })
    }

    pub fn card(&self) -> Card {
        Card { step: self.step, steps: self.steps, say: self.say.clone() }
    }
}

/// How a step ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Taught {
    Done,
    /// The last step of a lesson that the user did often enough to know it.
    Knows,
    /// It was true before the user did anything, so it cannot show that they did the step.
    Already,
    GaveUp,
}

/// Takes the circle away also when a stop drops the lesson.
struct Wipe<'a>(&'a dyn Screen);

impl Drop for Wipe<'_> {
    fn drop(&mut self) {
        self.0.wipe();
    }
}

/// Circles the item, says the sentence and waits until the screen shows the goal. A stop drops this work.
pub async fn teach(lesson: &Lesson, screen: &dyn Screen, voice: &dyn Voice, help: Help) -> Result<Taught> {
    let pace = screen.pace();
    let before = screen.read_now().await?;
    if lesson.goal.met(&before, &before) {
        return Ok(Taught::Already);
    }
    let _wipe = Wipe(screen);
    if help.circle_after == 0 {
        screen.circle(lesson.item).await?;
    }
    let again = Notify::new();
    let talk = async {
        if help.say_after > 0 {
            voice.cheer().await;
            again.notified().await;
        }
        loop {
            voice.say(&lesson.say).await;
            again.notified().await;
        }
    };
    let watch = async {
        let (mut seen, mut told) = (false, help.say_after == 0);
        for look in 1..=pace.give_up_after {
            sleep(ms(pace.look_ms)).await;
            // A view that cannot be read now is no proof. The next one comes soon.
            let met = screen.read_now().await.is_ok_and(|now| lesson.goal.met(&before, &now));
            // Two looks in a row, because a window that loads can show anything for a moment.
            if met && seen {
                return Ok(Taught::Done);
            }
            seen = met;
            if met {
                continue;
            }
            if !told && look >= help.say_after {
                told = true;
                again.notify_one();
            }
            if look.is_multiple_of(pace.remind_after) {
                screen.wipe();
                if look / pace.remind_after <= SAID_AGAIN {
                    again.notify_one();
                }
            }
            // The item can move, and it can be out of view for a while.
            if look >= help.circle_after && screen.circle(lesson.item).await.is_err() {
                screen.wipe();
            }
        }
        Ok(Taught::GaveUp)
    };
    tokio::select! {
        biased;
        taught = watch => taught,
        never = talk => never,
    }
}

/// The tools of a lesson. All others can change something.
pub fn may_teach(name: &str) -> bool {
    [GUIDE, WAIT_FOR_USER, CHECKLIST, "note", "draw"].contains(&name) || ["read_", "look_", "list_"].iter().any(|start| name.starts_with(start))
}

fn says(request: &str, phrases: &[&str]) -> bool {
    let request = format!(" {} ", words(request).join(" "));
    phrases.iter().any(|phrase| request.contains(&format!(" {} ", words(phrase).join(" "))))
}

/// "Mujhe sikhao", "show me how to ...", "sikha do": the user wants to do it themselves.
pub fn asks_to_learn(request: &str) -> bool {
    const LEARN: [&str; 15] = [
        "sikhao",
        "sikhado",
        "sikha do",
        "sikha de",
        "sikha dena",
        "sikha dijiye",
        "sikhaiye",
        "sikhaye",
        "show me how to",
        "show me how i",
        "show me how do i",
        "सिखाओ",
        "सिखा दो",
        "सिखाइए",
        "सिखा दीजिए",
    ];
    says(request, &LEARN)
}

/// "Tum kar do": the user ends the lesson and wants Dost to do it.
pub fn asks_to_do(request: &str) -> bool {
    const DO: [&str; 12] = [
        "tum karo",
        "tum kar do",
        "aap karo",
        "aap kar do",
        "khud karo",
        "khud kar do",
        "do it for me",
        "do it yourself",
        "you do it",
        "तुम कर दो",
        "आप कर दो",
        "खुद कर दो",
    ];
    says(request, &DO)
}

pub fn guide_tool(screen: Rc<dyn Screen>) -> Tool {
    Tool::new(
        GUIDE,
        "Teach one step to a user who wants to learn (mujhe sikhao, show me how to, sikha do). Dost circles the item, says your sentence, and waits until the user has done the step. You get the new view then. Never use it when the user wants you to do the task, or only asks where something is.",
        json!({
            "ref": { "type": "integer", "description": "The number of the item to circle, from the last view. Leave it out only for a step without an item, such as a key to press." },
            "say": { "type": "string", "description": "One short sentence that tells the user what to do, in the language of the user." },
            "step": { "type": "integer", "description": "The number of this step, from 1." },
            "steps": { "type": "integer", "description": "The number of all steps." },
            "until": { "type": "string", "enum": ["there", "gone", "value"], "description": "What must be true after the step. there: an item with the name in target is on the screen. gone: that item is not there any more, in the same window. value: the field with the name in target has the text in value." },
            "target": { "type": "string", "description": "The exact name of that item, as a view shows it. For there, take an item that shows only after the step." },
            "value": { "type": "string", "description": "Only with until value: the text that the field must have." },
            "window": { "type": "string", "description": "Only when the step opens another program or window: a part of its name." },
        }),
        &["say", "step", "steps", "until", "target"],
        async |_| Ok(Output::default()),
    )
    .wants("ref")
    .teaches(screen)
}
