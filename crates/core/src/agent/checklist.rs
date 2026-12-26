//! The parts of a request, and which of them are really done. The model keeps the list. Code checks it: a part counts as
//! done only when the words that the model gives as proof were on the screen or in a result.
use serde_json::{Value, json};

use super::tool::{Args, Output, Tool};

pub const CHECKLIST: &str = "checklist";
/// Shorter proof than this, such as "ok", is in almost every view.
const PROOF_LETTERS: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Open,
    Done,
    Blocked,
}

#[derive(Debug, Clone)]
struct Item {
    what: String,
    state: State,
    problem: Option<&'static str>,
}

#[derive(Debug, Default)]
pub struct Checklist {
    items: Vec<Item>,
    /// What the tools showed since the list began.
    seen: String,
}

/// Letters and numbers only, so that quotes and spaces make no difference.
fn plain(text: &str) -> String {
    text.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

impl Checklist {
    /// The tool only shows the list to the model. `update` writes the result.
    pub fn tool() -> Tool {
        Tool::new(
            CHECKLIST,
            "Keep the list of the results that the user asked for. Send the whole list each time.",
            json!({ "items": { "type": "array", "items": { "type": "object", "properties": {
                "what": { "type": "string", "description": "One result, in the words of the user." },
                "state": { "type": "string", "enum": ["open", "done", "blocked"], "description": "blocked: it cannot be done, or the user said no." },
                "proof": { "type": "string", "description": "For done: some words copied from the screen that show it." },
            }, "required": ["what", "state"] } } }),
            &["items"],
            |_| std::future::ready(Ok(Output::default())),
        )
    }

    pub fn saw(&mut self, result: &str) {
        self.seen.push_str(result);
        self.seen.push('\n');
    }

    /// Reads the new list and returns the text for the model.
    pub fn update(&mut self, args: &Args) -> String {
        let old = std::mem::take(&mut self.items);
        let seen = plain(&self.seen);
        let word = |item: &Value, key: &str| item[key].as_str().unwrap_or_default().trim().to_owned();
        for item in args.get("items").and_then(Value::as_array).into_iter().flatten() {
            let what = item.as_str().map_or_else(|| word(item, "what"), str::to_owned);
            if what.is_empty() {
                continue;
            }
            let proof = plain(&word(item, "proof"));
            let (state, problem) = match word(item, "state").as_str() {
                "blocked" => (State::Blocked, None),
                "done" if old.iter().any(|o| o.state == State::Done && plain(&o.what) == plain(&what)) => (State::Done, None),
                "done" if proof.chars().count() < PROOF_LETTERS => (State::Open, Some("give the words on the screen that show it")),
                "done" if !seen.contains(&proof) => (State::Open, Some("these words were not on the screen. Look again")),
                "done" => (State::Done, None),
                _ => (State::Open, None),
            };
            self.items.push(Item { what, state, problem });
        }
        // A shorter list must not lose a part of the request.
        if self.items.len() < old.len() {
            let missing: Vec<_> = old.into_iter().filter(|o| o.state == State::Open && !self.items.iter().any(|i| plain(&i.what) == plain(&o.what))).collect();
            self.items.extend(missing);
        } else if old.is_empty() {
            self.seen.clear(); // What was there before the list proves nothing about the work after it.
        }
        self.words()
    }

    fn words(&self) -> String {
        let line = |(i, item): (usize, &Item)| {
            let state = match item.state {
                State::Open => "open",
                State::Done => "done",
                State::Blocked => "blocked",
            };
            let problem = item.problem.map(|p| format!(" ({p})")).unwrap_or_default();
            format!("{}. {state}: {}{problem}", i + 1, item.what)
        };
        format!("Checklist:\n{}", self.items.iter().enumerate().map(line).collect::<Vec<_>>().join("\n"))
    }

    /// The parts that nobody saw done.
    pub fn open(&self) -> Vec<&str> {
        self.items.iter().filter(|i| i.state == State::Open).map(|i| i.what.as_str()).collect()
    }
}
