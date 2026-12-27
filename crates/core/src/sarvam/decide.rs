//! Sarvam Prism: typed questions in, probabilities out. Dost uses it where a wrong guess is expensive.
use serde_json::{Value, json};

use super::http::post;
use crate::{
    Result,
    settings::{Model, Settings},
    usage::{self, Count},
    within,
};

/// Prism answers in about 0.1 s. After this time Dost asks the user, as after every other error.
const LIMIT_MS: u64 = 5000;

pub async fn decide(settings: &Settings, state: Value, questions: Value) -> Result<Value> {
    settings.need(Model::Prism)?;
    let body = json!({ "model": "sarvam-prism", "state": state, "questions": questions });
    let mut answer: Value = within(LIMIT_MS, async { post(settings, "/v2/systemone", &body, None, None).await?.json().await }).await?;
    usage::count(usage::PRISM, Count::tokens(&answer["usage"]));
    Ok(answer["answers"].take())
}
