//! Mayura for the 11 main languages, Sarvam Translate for the rest.
use serde_json::{Value, json};

use super::http::post;
use crate::{
    Error, Result,
    languages::{can_speak, speech_language, to_text_code},
    settings::{Model, Settings},
    usage::{self, Count},
    within,
};

/// After this time the user gets the question in English.
const LIMIT_MS: u64 = 5000;

pub async fn translate(settings: &Settings, text: &str, target: &str) -> Result<String> {
    settings.need(Model::Mayura)?;
    let code = to_text_code(target);
    if code == "en-IN" || code == "auto" {
        return Ok(text.to_owned());
    }
    send(settings, text, "en-IN", code).await
}

/// The same for a text in any language, such as an answer that the user wants to hear again in another one.
pub async fn retell(settings: &Settings, text: &str, target: &str) -> Result<String> {
    settings.need(Model::Mayura)?;
    let code = to_text_code(target);
    // Only Mayura finds the language of a text itself.
    let from = if can_speak(code) { "auto" } else { speech_language(text, "hi-IN").unwrap_or("en-IN") };
    send(settings, text, from, code).await
}

async fn send(settings: &Settings, text: &str, from: &str, code: &str) -> Result<String> {
    let body = json!({
        "input": text,
        "source_language_code": from,
        "target_language_code": code,
        "model": if can_speak(code) { "mayura:v1" } else { "sarvam-translate:v1" },
    });
    let answer: Value = within(LIMIT_MS, async { post(settings, "/translate", &body, None, None).await?.json().await }).await?;
    usage::count(usage::MAYURA, Count::letters(text));
    answer["translated_text"].as_str().map(str::to_owned).ok_or_else(|| Error::new("Sarvam sent no translation."))
}
