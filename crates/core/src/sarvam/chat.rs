//! Sarvam 105B with tool calling, on the v2 chat endpoint.
use std::borrow::Cow;

use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::http::post;
use crate::{
    Error, Result, Signal,
    settings::{Model, Settings},
    usage::{self, Count},
};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Function {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub arguments: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ToolCall {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub function: Function,
    /// Everything else that Sarvam sent, so that it gets the same call back.
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// A message on its way to the model. It borrows from the history, which can be long.
#[derive(Debug, Clone, Serialize)]
pub struct Outgoing<'a> {
    pub role: &'static str,
    pub content: Cow<'a, str>,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    pub tool_calls: &'a [ToolCall],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<&'a str>,
}

pub struct ChatRequest<'a> {
    pub messages: Vec<Outgoing<'a>>,
    /// Null for a request without tools.
    pub tools: &'a Value,
    pub signal: &'a Signal,
    /// The last step did not work, so the model thinks longer.
    pub stuck: bool,
}

#[derive(Debug, Default, Deserialize)]
pub struct Incoming {
    pub content: Option<String>,
    pub tool_calls: Option<Vec<ToolCall>>,
}

#[derive(Debug, Default, Deserialize)]
pub struct ChatReply {
    pub message: Incoming,
    #[serde(rename = "finish_reason")]
    pub finish: Option<String>,
}

#[derive(Serialize)]
struct Request<'a> {
    model: &'a str,
    messages: &'a [Outgoing<'a>],
    #[serde(skip_serializing_if = "Value::is_null")]
    tools: &'a Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    tool_choice: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    parallel_tool_calls: Option<bool>,
    /// Sarvam takes no value as its own level, and null as no thinking, so this always goes.
    reasoning_effort: Option<&'a str>,
    temperature: f64,
    max_tokens: u32,
}

#[derive(Deserialize)]
struct Response {
    #[serde(default)]
    choices: Vec<ChatReply>,
    #[serde(default)]
    usage: Value,
}

pub async fn chat(settings: &Settings, request: ChatRequest<'_>, session: &str) -> Result<ChatReply> {
    settings.need(Model::Chat)?;
    let has_tools = !request.tools.is_null();
    let body = Request {
        model: &settings.chat_model,
        messages: &request.messages,
        tools: request.tools,
        tool_choice: has_tools.then_some("auto"),
        parallel_tool_calls: has_tools.then_some(false),
        reasoning_effort: settings.effort(request.stuck),
        temperature: 0.2,
        // The thinking counts too, so a longer one needs room.
        max_tokens: 4096,
    };
    let reply = post(settings, "/v2/chat/completions", &body, Some(request.signal), Some(session)).await?;
    let response: Response = crate::until(request.signal, reply.json()).await?;
    usage::count(usage::CHAT, Count::tokens(&response.usage));
    response.choices.into_iter().next().ok_or_else(|| Error::new("Sarvam 105B sent an empty answer."))
}

/// One message of the chat window. The role is "user" or "assistant".
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub role: String,
    pub content: String,
}

/// The chat window sends its whole conversation each time, so a long one loses its oldest part.
const CHAT_LETTERS: usize = 60_000;

/// The newest messages that fit, and the first of them is from the user.
pub fn newest(lines: &[Line]) -> &[Line] {
    let mut letters = 0;
    let from = lines.iter().rposition(|line| {
        letters += line.content.chars().count();
        letters > CHAT_LETTERS
    });
    // The last message always goes, also when it is very long.
    let lines = &lines[from.map_or(0, |i| (i + 1).min(lines.len().saturating_sub(1)))..];
    let first = lines.iter().position(|line| line.role == "user").unwrap_or(0);
    &lines[first..]
}

/// Reads the lines of a stream. A piece from the network can end in the middle of a line, or of a letter.
#[derive(Default)]
pub struct Pieces {
    rest: Vec<u8>,
    pub usage: Value,
}

impl Pieces {
    /// The new words in this piece.
    pub fn read(&mut self, bytes: &[u8]) -> Result<String> {
        self.rest.extend(bytes);
        let mut words = String::new();
        while let Some(end) = self.rest.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = self.rest.drain(..=end).collect();
            let line = String::from_utf8_lossy(&line);
            let Some(data) = line.trim().strip_prefix("data:") else { continue };
            let Ok(mut data) = serde_json::from_str::<Value>(data.trim()) else { continue }; // The last line is [DONE].
            if let Some(message) = data["error"]["message"].as_str() {
                return Err(Error::new(message));
            }
            if data["usage"].is_object() {
                self.usage = data["usage"].take();
            }
            words.push_str(data["choices"][0]["delta"]["content"].as_str().unwrap_or_default());
        }
        Ok(words)
    }
}

/// A conversation without tools. `show` gets the words while the model writes them.
pub async fn converse(settings: &Settings, system: &str, lines: &[Line], signal: &Signal, session: &str, mut show: impl FnMut(String)) -> Result<()> {
    settings.need(Model::Chat)?;
    let mut messages = vec![json!({ "role": "system", "content": system })];
    messages.extend(newest(lines).iter().map(|line| json!(line)));
    let body = json!({
        "model": settings.chat_model,
        "messages": messages,
        "reasoning_effort": settings.effort(false),
        "temperature": 0.5,
        "max_tokens": 4096,
        "stream": true,
        "stream_options": { "include_usage": true },
    });
    let mut stream = post(settings, "/v2/chat/completions", &body, Some(signal), Some(session)).await?.into_stream();
    let mut pieces = Pieces::default();
    let mut empty = true;
    let work = async {
        while let Some(chunk) = stream.next().await {
            let words = pieces.read(&chunk?)?;
            if !words.is_empty() {
                empty = false;
                show(words);
            }
        }
        Ok(())
    };
    let result = crate::until(signal, work).await;
    // Sarvam sends the numbers at the end. After a stop there are none, so then only the request counts.
    usage::count(usage::CHAT, Count::tokens(&pieces.usage));
    result?;
    if empty { Err(Error::new("Sarvam 105B sent an empty answer.")) } else { Ok(()) }
}
