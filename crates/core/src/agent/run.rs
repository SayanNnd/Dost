//! The agent loop: ask the model, run the tool it picks, show it the result, until it answers in words.
use std::{
    borrow::Cow,
    collections::HashSet,
    hash::{DefaultHasher, Hash, Hasher},
};

use serde::Serialize;

use super::tool::{Args, Output, Tool, to_schema};
use crate::{
    Error, LocalBoxFuture, Result, Signal,
    sarvam::chat::{ChatReply, ChatRequest, Outgoing, ToolCall},
};

const MAX_STEPS: usize = 25;
const MAX_REPEATS: usize = 3;
const KEEP_MESSAGES: usize = 60;
/// Scrolls without progress before the model gets a hint, and before the work stops.
const LOST_HINT: usize = 3;
const LOST_LIMIT: usize = 6;
/// Stands above a view that is the same as before the action.
pub const UNCHANGED: &str = "Nothing on the screen changed after this action. Do not say that it worked.\n";

#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    System(String),
    User(String),
    Assistant { content: String, calls: Vec<ToolCall> },
    Tool { id: String, content: String, view: bool },
}

impl Message {
    pub fn role(&self) -> &'static str {
        match self {
            Self::System(_) => "system",
            Self::User(_) => "user",
            Self::Assistant { .. } => "assistant",
            Self::Tool { .. } => "tool",
        }
    }
}

/// Only the newest screen view is useful. Older ones cost tokens and confuse the model.
pub fn for_model(messages: &[Message]) -> Vec<Outgoing<'_>> {
    let last_view = messages.iter().rposition(|m| matches!(m, Message::Tool { view: true, .. }));
    messages.iter().enumerate().map(|(i, m)| outgoing(m, Some(i) == last_view)).collect()
}

fn outgoing(message: &Message, newest: bool) -> Outgoing<'_> {
    let (content, tool_calls, tool_call_id): (Cow<'_, str>, &[ToolCall], Option<&str>) = match message {
        Message::System(text) | Message::User(text) => (text.into(), &[], None),
        Message::Assistant { content, calls } => (content.into(), calls, None),
        Message::Tool { id, content, view: true } if !newest => {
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
pub fn close_open_calls(messages: &mut Vec<Message>) {
    let answered: HashSet<&str> = messages.iter().filter_map(|m| if let Message::Tool { id, .. } = m { Some(id.as_str()) } else { None }).collect();
    let mut open = Vec::new();
    for (i, message) in messages.iter().enumerate() {
        if let Message::Assistant { calls, .. } = message {
            open.extend(calls.iter().filter(|c| !answered.contains(c.id.as_str())).map(|c| (i + 1, c.id.clone())));
        }
    }
    for (at, id) in open.into_iter().rev() {
        messages.insert(at, Message::Tool { id, content: "Stopped by the user before it was done.".into(), view: false });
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
    text.split_once("\n\n").map_or(text, |(_, view)| view).replace(UNCHANGED, "").hash(&mut hasher);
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
            name if name.starts_with("read_") || name.starts_with("look_") || name.starts_with("list_") => {}
            _ if new => *self = Self { seen: std::mem::take(&mut self.seen), ..Self::default() },
            _ => {}
        }
        self.last = view.or(self.last);
        self.lost
    }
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
    /// A new view of the screen, before the next action.
    fn saw(&self, _view: &str) {}
    /// Compares the reply with what really happened. Returns a hint for the model when the reply claims more.
    fn claim<'a>(&'a self, _reply: &'a str, _steps: &'a [String], _view: &'a str) -> LocalBoxFuture<'a, Option<String>> {
        Box::pin(async { None })
    }
}

pub struct Agent<'a> {
    pub tools: &'a [Tool],
    pub chat: &'a dyn Chat,
    pub gate: Option<&'a dyn Gate>,
    pub on_step: &'a dyn Fn(Step),
    pub signal: &'a Signal,
}

impl Agent<'_> {
    fn go_on(&self) -> Result<()> {
        if self.signal.is_cancelled() { Err(Error::Aborted) } else { Ok(()) }
    }

    /// Appends the new messages to the conversation, and returns the text to say to the user.
    pub async fn run(&self, messages: &mut Vec<Message>) -> Result<String> {
        let schema = to_schema(self.tools);
        let mut last = (String::new(), String::new());
        let mut repeats = 0;
        let mut scrolls = Scrolls::default();
        let mut steps = Vec::new();
        let mut view = String::new();
        let mut checked = false;

        for _ in 0..MAX_STEPS {
            self.go_on()?;
            let request = ChatRequest { messages: for_model(messages), tools: &schema, signal: self.signal };
            let ChatReply { message, finish } = crate::until(self.signal, self.chat.chat(request)).await?;
            let content = message.content.unwrap_or_default();
            let calls = message.tool_calls.unwrap_or_default();

            if calls.is_empty() {
                let text = content.trim();
                if text.is_empty() {
                    return Err(Error::new(if finish.as_deref() == Some("length") {
                        "The answer was too long. Please ask again."
                    } else {
                        "Sarvam 105B sent an empty answer."
                    }));
                }
                // One check for each task. A second hint would only make the model argue.
                if let Some(gate) = self.gate.filter(|_| !checked && !steps.is_empty()) {
                    checked = true;
                    let hint = crate::until(self.signal, async { Ok(gate.claim(text, &steps, &view).await) }).await?;
                    if let Some(hint) = hint {
                        messages.push(Message::Assistant { content: text.to_owned(), calls: Vec::new() });
                        messages.push(Message::User(hint));
                        continue;
                    }
                }
                return Ok(answer(messages, text));
            }

            messages.push(Message::Assistant { content, calls: calls.clone() });
            for call in calls {
                self.go_on()?;
                let signature = (call.function.name.clone(), call.function.arguments.clone());
                repeats = if signature == last { repeats + 1 } else { 1 };
                last = signature;
                // A long page needs many equal scrolls. They have their own limit.
                let mut output = if repeats > MAX_REPEATS && call.function.name != "scroll" {
                    Output::text("You did the same action many times and nothing changed. Try another way or tell the user.")
                } else {
                    self.run_tool(&call).await?
                };
                if let Some(gate) = self.gate.filter(|_| output.view) {
                    gate.saw(&output.text);
                }
                steps.push(format!("{} {} -> {}", call.function.name, call.function.arguments, output.text.lines().next().unwrap_or_default()));
                if output.view {
                    view.clone_from(&output.text);
                }
                let lost = scrolls.after(&call, &output);
                if call.function.name == "scroll" && lost >= LOST_HINT {
                    output.text.insert_str(
                        0,
                        "Scrolling shows nothing new. What you look for is not here. Take another way: a link, a search, another page, or ask the user. ",
                    );
                }
                messages.push(Message::Tool { id: call.id, content: output.text, view: output.view });
                if lost >= LOST_LIMIT {
                    return Ok(answer(
                        messages,
                        "I scrolled up and down and found nothing new, so I stopped. The task is not done. Tell me where to look or what to try.",
                    ));
                }
            }
        }
        Ok(answer(messages, "This is taking too many steps, so I stopped. Tell me how to continue."))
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
        let args = if let serde_json::Value::Object(args) = args { args } else { Args::new() };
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
