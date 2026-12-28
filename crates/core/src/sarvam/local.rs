//! The reply readers from `training/`, on this computer. They are a test, next to Sarvam Prism: a yes needs both, and Prism reads alone when they do not answer.
use std::{cell::Cell, rc::Rc, time::Duration};

use serde_json::{Value, json};

use super::http::client;
use crate::{
    LocalBoxFuture,
    agent::safety::Answer,
    rt,
    settings::{Model, Settings},
};

/// `training/serve.py` listens here, for this computer only.
const ADDRESS: &str = "http://127.0.0.1:8425/read";
/// The user waits for this answer.
const LIMIT: Duration = Duration::from_secs(2);
/// Windows needs two seconds to say that nobody listens at an address. So after no answer, Dost asks there again only after this time, in ms.
const REST_MS: i64 = 60_000;
/// The least probability for a yes, from the hold-out replies: see `training/results/compare.md`, and for version 2 `bench.md` on the branch
/// `trideep-training`. A new training run needs new numbers.
const YES_ABOVE: [(&str, f64); 5] = [("sarvam-1", 0.99), ("sarvam-1-lora", 0.5), ("muril", 0.3), ("sarvam-1-lora-v2", 0.3), ("muril-v2", 0.3)];

/// The model that runs inside Dost itself, with no server: `crates/desktop/src/reply.rs`.
pub const INSIDE: &str = "muril-v2";
/// Reads the reply (the second text) to a question (the first). None when its file is not there.
pub type Reader = Rc<dyn Fn(String, String) -> LocalBoxFuture<'static, Option<Answer>>>;

thread_local! {
    /// When the server did not answer the last time.
    static SILENT: Cell<Option<i64>> = const { Cell::new(None) };
}

/// The user tries the model in the settings, so the next reply asks the server again.
pub fn wake() {
    SILENT.set(None);
}

/// The answer of the model that the user chose. None means that Prism reads the reply alone.
pub async fn read_reply(settings: &Settings, inside: Option<&Reader>, question: &str, reply: &str) -> Option<Answer> {
    let (model, yes_above) = YES_ABOVE.into_iter().find(|(name, _)| *name == settings.reply_reader)?;
    // Without the risk check, only the buttons give permission.
    if !settings.allows(Model::Prism) {
        return None;
    }
    if let Some(inside) = inside.filter(|_| model == INSIDE)
        && let Some(answer) = rt::within(LIMIT, inside(question.to_owned(), reply.to_owned())).await.flatten()
    {
        return Some(answer);
    }
    // A phone has no `training/serve.py`, and another app could listen at this address.
    if cfg!(target_os = "android") || SILENT.get().is_some_and(|since| rt::now_ms() - since < REST_MS) {
        return None;
    }
    let body = serde_json::to_vec(&json!({ "model": model, "question": question, "reply": reply })).ok()?;
    // No API key here: this request does not go to Sarvam.
    let work = async {
        let response = client().post(ADDRESS).header("content-type", "application/json").body(body).send().await.ok()?;
        if !response.status().is_success() {
            return None;
        }
        serde_json::from_slice::<Value>(&response.bytes().await.ok()?).ok()
    };
    let answer = rt::within(LIMIT, work).await.flatten();
    SILENT.set(if answer.is_none() { Some(rt::now_ms()) } else { None });
    choose(&answer?, model, yes_above)
}

/// The most likely answer, but a yes below the limit is unclear. An answer from another model, or without all four numbers, does not count.
fn choose(answer: &Value, model: &str, yes_above: f64) -> Option<Answer> {
    if answer["model"] != model {
        return None;
    }
    let mut best = (Answer::Unclear, -1.0);
    for (name, kind) in [("yes", Answer::Yes), ("no", Answer::No), ("change", Answer::Change), ("unclear", Answer::Unclear)] {
        let p = answer["probabilities"][name].as_f64().filter(|p| (0.0..=1.0).contains(p))?;
        if p > best.1 {
            best = (kind, p);
        }
    }
    Some(if best.0 == Answer::Yes && best.1 < yes_above { Answer::Unclear } else { best.0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_yes_needs_the_limit_of_its_model() {
        let answer = |yes: f64| json!({ "model": "muril", "probabilities": { "yes": yes, "no": 0.2, "change": 0.1, "unclear": 0.1 } });
        assert_eq!(choose(&answer(0.6), "muril", 0.3), Some(Answer::Yes));
        assert_eq!(choose(&answer(0.6), "muril", 0.7), Some(Answer::Unclear));
        assert_eq!(choose(&answer(0.1), "muril", 0.3), Some(Answer::No));
        assert_eq!(choose(&answer(0.6), "sarvam-1", 0.3), None);
        assert_eq!(choose(&answer(0.6), "muril-v2", 0.3), None); // The old version may not answer for the new one.
        assert_eq!(choose(&json!({ "model": "muril", "probabilities": { "yes": 1.0 } }), "muril", 0.3), None);
    }
}
