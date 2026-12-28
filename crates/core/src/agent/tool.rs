//! What a tool is. The computer, the browser and the saved tasks each give the agent some.
use std::rc::Rc;

use serde_json::{Map, Value, json};

use url::Url;

use super::guide::Screen;
use crate::{Error, LocalBoxFuture, Result};

pub type Args = Map<String, Value>;

/// What a tool shows to the model. `view` marks a view of the screen, because only the newest one is useful.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Output {
    pub text: String,
    pub view: bool,
}

impl Output {
    pub fn text(text: impl Into<String>) -> Self {
        Self { text: text.into(), view: false }
    }

    pub fn view(text: impl Into<String>) -> Self {
        Self { text: text.into(), view: true }
    }
}

/// What the safety gate needs to know about an action. It comes from the screen and not from the model.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Facts {
    pub action: String,
    pub app: String,
    pub place: String,
}

type Run = Box<dyn Fn(Args) -> LocalBoxFuture<'static, Result<Output>>>;
type Risky = Box<dyn Fn(Args) -> LocalBoxFuture<'static, Result<Option<Facts>>>>;
type About = Box<dyn Fn(&str) -> bool>;
type Ordered = Box<dyn Fn(&Args) -> Option<String>>;

pub struct Tool {
    pub name: &'static str,
    pub(super) description: &'static str,
    parameters: Value,
    pub required: &'static [&'static str],
    /// The model is told that it must give this too. The tool also works without it.
    wanted: Option<&'static str>,
    run: Run,
    risky: Option<Risky>,
    /// The user must agree to the exact action each time, whatever the risk check says.
    pub always_ask: bool,
    /// For `always_ask`: what a call does, when a clear order of the user is enough for it because it takes no care away.
    ordered: Option<Ordered>,
    /// What Dost is about to do in that question, before the name of the place.
    pub(super) asks: &'static str,
    /// The computer of a lesson. Only `guide` has one.
    screen: Option<Rc<dyn Screen>>,
    /// Only some conversations need this tool. With fewer tools the model chooses better.
    about: Option<About>,
}

impl Tool {
    pub fn new<F>(
        name: &'static str,
        description: &'static str,
        parameters: Value,
        required: &'static [&'static str],
        run: impl Fn(Args) -> F + 'static,
    ) -> Self
    where
        F: Future<Output = Result<Output>> + 'static,
    {
        let run: Run = Box::new(move |args| Box::pin(run(args)));
        Self {
            name,
            description,
            parameters,
            required,
            wanted: None,
            run,
            risky: None,
            always_ask: false,
            ordered: None,
            asks: "enter this in",
            screen: None,
            about: None,
        }
    }

    /// The gate teaches with this screen when the tool is called.
    pub fn teaches(self, screen: Rc<dyn Screen>) -> Self {
        Self { screen: Some(screen), ..self }
    }

    pub fn screen(&self) -> Option<&dyn Screen> {
        self.screen.as_deref()
    }

    pub fn wants(self, name: &'static str) -> Self {
        Self { wanted: Some(name), ..self }
    }

    /// `check` returns the facts that the safety gate needs, or None when there is nothing to check.
    pub fn risky<F>(mut self, check: impl Fn(Args) -> F + 'static) -> Self
    where
        F: Future<Output = Result<Option<Facts>>> + 'static,
    {
        self.risky = Some(Box::new(move |args| Box::pin(check(args))));
        self
    }

    /// Like `risky`, but nothing skips the question, and it shows `Facts::action` word for word.
    pub fn always_ask<F>(self, check: impl Fn(Args) -> F + 'static) -> Self
    where
        F: Future<Output = Result<Option<Facts>>> + 'static,
    {
        Self { always_ask: true, ..self.risky(check) }
    }

    /// Goes with `always_ask`. When `easy` says what a call does, the user gets no question if their own words order exactly this.
    pub fn ordered(self, easy: impl Fn(&Args) -> Option<String> + 'static) -> Self {
        Self { ordered: Some(Box::new(easy)), ..self }
    }

    pub fn easy(&self, args: &Args) -> Option<String> {
        self.ordered.as_ref().and_then(|easy| easy(args))
    }

    /// Other words for the question of `always_ask`, such as "send this request to".
    pub fn asks(self, words: &'static str) -> Self {
        Self { asks: words, ..self }
    }

    /// The model gets this tool only when `fits` finds its subject in the words of the user. They come in small letters.
    pub fn about(self, fits: impl Fn(&str) -> bool + 'static) -> Self {
        Self { about: Some(Box::new(fits)), ..self }
    }

    pub fn fits(&self, said: &str) -> bool {
        self.about.as_ref().is_none_or(|fits| fits(said))
    }

    pub async fn run(&self, args: Args) -> Result<Output> {
        (self.run)(args).await
    }

    pub async fn facts(&self, args: &Args) -> Result<Option<Facts>> {
        match &self.risky {
            Some(check) => check(args.clone()).await,
            None => Ok(None),
        }
    }
}

/// A notepad for long tasks. The result stays in the history, unlike an old view of the screen.
pub fn note() -> Tool {
    Tool::new(
        "note",
        "Your own scratchpad: write down a fact from the screen that you need on another page, exactly as it is there, such as a price, a date or a name. The user never sees it, and it saves nothing for them. Never a password, OTP, PIN or card number.",
        json!({ "text": { "type": "string" } }),
        &["text"],
        |args| std::future::ready(Ok(Output::text(format!("Noted: {}", cut(&text(&args, "text"), 1000))))),
    )
}

/// The shape Sarvam's chat API expects.
pub fn to_schema<'a>(tools: impl IntoIterator<Item = &'a Tool>) -> Value {
    tools
        .into_iter()
        .map(|t| {
            let required: Vec<_> = t.required.iter().copied().chain(t.wanted).collect();
            json!({ "type": "function", "function": {
                "name": t.name, "description": t.description,
                "parameters": { "type": "object", "properties": t.parameters, "required": required },
            } })
        })
        .collect()
}

/// An argument as text. Models sometimes send a number where a text belongs.
pub fn text(args: &Args, key: &str) -> String {
    match args.get(key) {
        Some(Value::String(s)) => s.clone(),
        Some(value) => value.to_string(),
        None => String::new(),
    }
}

pub fn yes(args: &Args, key: &str) -> bool {
    args.get(key).and_then(Value::as_bool).unwrap_or(false)
}

/// Models sometimes take the number of the line above or below. The name that comes with the number shows it, before
/// anything is clicked. A part of the name is enough, and without a name there is nothing to compare.
pub fn same_item(args: &Args, real: &str) -> Result<()> {
    let plain = |name: &str| name.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    let given = text(args, "name");
    let (a, b) = (plain(&given), plain(real));
    if a.is_empty() || b.is_empty() || a.contains(&b) || b.contains(&a) {
        return Ok(());
    }
    Err(Error::new(format!(
        "Nothing was clicked. Number {} is \"{}\" and not \"{given}\". Take the right number from the view.",
        text(args, "ref"),
        cut(real, 120)
    )))
}

/// The first `n` characters, with a mark when something is missing.
pub fn cut(text: &str, n: usize) -> String {
    match text.char_indices().nth(n) {
        None => text.to_owned(),
        Some(_) => text.chars().take(n - 1).chain(['…']).collect(),
    }
}

/// An address for the browser. Without a scheme it gets https. Everything that is not a website is refused.
pub fn web_address(address: &str) -> Result<Url> {
    let address = address.trim();
    let has_scheme = address.split_once(':').is_some_and(|(scheme, _)| {
        scheme.starts_with(|c: char| c.is_ascii_alphabetic()) && scheme.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'))
    });
    let url = if has_scheme { Url::parse(address) } else { Url::parse(&format!("https://{address}")) };
    let url = url.map_err(|_| Error::new("Invalid URL"))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(Error::new("Dost opens only http and https addresses."));
    }
    Ok(url)
}
