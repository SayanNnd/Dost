//! Counts what Dost sends to Sarvam, for the dashboard. Only numbers, never words, sound or pictures.
//! All of Dost runs on one thread, so the clients need no way to a counter: they call `count`.
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The day on which somebody read the prices on https://docs.sarvam.ai/api/getting-started/pricing
pub const PRICES_FROM: &str = "25 December 2026";

/// What one model did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Count {
    pub requests: u64,
    /// Tokens that went in, with the cached ones.
    pub input: u64,
    pub cached: u64,
    pub output: u64,
    /// Letters of text, for the voice and the translation.
    pub letters: u64,
    /// Milliseconds of sound from the microphone or from a recording.
    pub ms: u64,
    /// Requests whose answer had no numbers. The tokens and the price are too low by these.
    pub unknown: u64,
    /// Pages of files that Document AI read. Their price is not in `rupees`.
    pub pages: u64,
}

impl Count {
    /// Reads the `usage` of an answer. Prism has other names for the same numbers.
    pub fn tokens(usage: &Value) -> Self {
        let known = |names: [&str; 2]| names.iter().find_map(|name| usage[*name].as_u64());
        let (input, output) = (known(["prompt_tokens", "input_tokens"]), known(["completion_tokens", "output_tokens"]));
        Self {
            requests: 1,
            input: input.unwrap_or_default(),
            cached: usage["prompt_tokens_details"]["cached_tokens"].as_u64().unwrap_or_default(),
            output: output.unwrap_or_default(),
            unknown: u64::from(input.is_none()),
            ..Self::default()
        }
    }

    pub fn letters(text: &str) -> Self {
        Self { requests: 1, letters: text.chars().count() as u64, ..Self::default() }
    }

    pub fn add(&mut self, more: &Self) {
        self.requests += more.requests;
        self.input += more.input;
        self.cached += more.cached;
        self.output += more.output;
        self.letters += more.letters;
        self.ms += more.ms;
        self.unknown += more.unknown;
        self.pages += more.pages;
    }

    /// The price from the public list, without tax. The real bill can differ: a plan has other prices.
    pub fn rupees(&self, model: &str) -> f64 {
        let million = |tokens: u64, price: f64| tokens as f64 * price / 1e6;
        let fresh = self.input.saturating_sub(self.cached);
        match model {
            CHAT => million(fresh, 10.0) + million(self.cached, 0.25) + million(self.output, 25.0),
            GLM => million(fresh, 13.5) + million(self.cached, 2.5) + million(self.output, 45.0),
            GEMMA => million(fresh, 35.0) + million(self.cached, 10.0) + million(self.output, 90.0),
            PRISM => million(self.input, 4.0),
            BULBUL | MAYURA => self.letters as f64 * 2.0 / 1000.0,
            SAARAS => self.ms as f64 * 0.49 / 60_000.0,
            // With a label for each voice.
            MEETINGS => self.ms as f64 * 0.59 / 60_000.0,
            DICTATE => self.ms as f64 * 0.5 / 60_000.0,
            _ => 0.0,
        }
    }
}

/// Sarvam 105B. Files from before the choice of a model have the same name for it.
pub const CHAT: &str = "chat";
pub const GLM: &str = "glm";
pub const GEMMA: &str = "gemma";
pub const PRISM: &str = "prism";
pub const BULBUL: &str = "bulbul";
pub const MAYURA: &str = "mayura";
pub const SAARAS: &str = "saaras";
pub const DOCUMENTS: &str = "documents";
/// Saaras again, but for a whole recording.
pub const MEETINGS: &str = "meetings";
pub const DICTATE: &str = "dictate";

/// One day of work with Dost.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Day {
    pub models: BTreeMap<String, Count>,
    /// How often the user told Dost something.
    pub asked: u64,
    pub words: u64,
    /// Actions that worked: a click, a text, a page that opened.
    pub steps: u64,
}

type Counter = Rc<dyn Fn(&'static str, Count)>;
thread_local!(static COUNTER: RefCell<Option<Counter>> = const { RefCell::new(None) });

pub fn listen(counter: impl Fn(&'static str, Count) + 'static) {
    COUNTER.with(|c| c.replace(Some(Rc::new(counter))));
}

pub fn count(model: &'static str, count: Count) {
    let counter = COUNTER.with(|c| c.borrow().clone());
    if let Some(counter) = counter {
        counter(model, count);
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn reads_both_kinds_of_usage_and_knows_the_price() {
        let chat = Count::tokens(&json!({ "prompt_tokens": 1_000_000, "completion_tokens": 1_000_000, "prompt_tokens_details": { "cached_tokens": 400_000 } }));
        assert_eq!((chat.requests, chat.input, chat.cached, chat.output), (1, 1_000_000, 400_000, 1_000_000));
        assert!((chat.rupees(CHAT) - 31.1).abs() < 1e-9);
        // 600k fresh at 13.5, 400k cached at 2.5 and 1M out at 45.
        assert!((chat.rupees(GLM) - 54.1).abs() < 1e-9);
        assert!((Count::tokens(&json!({ "input_tokens": 500_000, "output_tokens": 0 })).rupees(PRISM) - 2.0).abs() < 1e-9);
        assert_eq!(Count::letters("नमस्ते").letters, 6);
        assert!((Count { ms: 60_000, ..Count::default() }.rupees(SAARAS) - 0.49).abs() < 1e-9);
    }

    #[test]
    fn an_answer_without_usage_counts_as_a_request_without_numbers() {
        assert_eq!(Count::tokens(&Value::Null), Count { requests: 1, unknown: 1, ..Count::default() });
        assert_eq!(Count::tokens(&json!({ "input_tokens": 0 })).unknown, 0);
    }
}
