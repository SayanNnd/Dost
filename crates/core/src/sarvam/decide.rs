//! Sarvam Prism: typed questions in, probabilities out. Dost uses it where a wrong guess is expensive.
use serde_json::{Value, json};

use super::http::post;
use crate::{
    Result,
    settings::{Model, Settings},
    usage::{self, Count},
};

pub async fn decide(settings: &Settings, state: Value, questions: Value) -> Result<Value> {
    settings.need(Model::Prism)?;
    let body = json!({ "model": "sarvam-prism", "state": state, "questions": questions });
    let mut answer: Value = post(settings, "/v2/systemone", &body, None, None).await?.json().await?;
    usage::count(usage::PRISM, Count::tokens(&answer["usage"]));
    Ok(answer["answers"].take())
}
