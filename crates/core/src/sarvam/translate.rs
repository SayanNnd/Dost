//! Mayura for the 11 main languages, Sarvam Translate for the rest.
use serde_json::{Value, json};

use super::http::post;
use crate::{
    Error, Result,
    languages::{can_speak, to_text_code},
    settings::{Model, Settings},
    usage::{self, Count},
};

pub async fn translate(settings: &Settings, text: &str, target: &str) -> Result<String> {
    settings.need(Model::Mayura)?;
    let code = to_text_code(target);
    if code == "en-IN" || code == "auto" {
        return Ok(text.to_owned());
    }
    let body = json!({
        "input": text,
        "source_language_code": "en-IN",
        "target_language_code": code,
        "model": if can_speak(code) { "mayura:v1" } else { "sarvam-translate:v1" },
    });
    let answer: Value = post(settings, "/translate", &body, None, None).await?.json().await?;
    usage::count(usage::MAYURA, Count::letters(text));
    answer["translated_text"].as_str().map(str::to_owned).ok_or_else(|| Error::new("Sarvam sent no translation."))
}
