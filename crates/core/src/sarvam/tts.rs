//! Bulbul v4 Flash over HTTP streaming. Raw PCM starts to play before the sentence is complete.
use std::sync::LazyLock;

use futures_util::{StreamExt, stream::LocalBoxStream};
use regex_lite::Regex;
use serde_json::json;

use super::http::post;
use crate::{
    Result,
    languages::speech_language,
    settings::{Model, Settings},
    usage::{self, Count},
    within,
};

pub const SAMPLE_RATE: u32 = 24000;
const MAX_CHARS: usize = 3500;
/// The first sound comes in well under a second.
const LIMIT_MS: u64 = 15_000;
/// How long a stream can say nothing before Dost gives up. Without this, a voice that stalls keeps Dost "speaking" for minutes.
const QUIET_MS: u64 = 10_000;

/// Links, markdown and list marks sound bad when read out.
pub fn speakable(text: &str) -> String {
    static LINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[([^\]]+)\]\([^)]+\)").unwrap());
    static ADDRESS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"https?://\S+").unwrap());
    static MARK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^\s*(?:[-*•]|#+)\s+").unwrap());
    let text = LINK.replace_all(text, "$1");
    let text = ADDRESS.replace_all(&text, "");
    let text = MARK.replace_all(&text, "").replace(['*', '_', '`'], "");
    let mut out = String::with_capacity(text.len());
    for word in text.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    if let Some((end, _)) = out.char_indices().nth(MAX_CHARS) {
        out.truncate(end);
    }
    out
}

/// Blocks of 16-bit little-endian samples. A network chunk can end in the middle of a sample, so carry the odd byte.
pub struct PcmBlocks {
    stream: LocalBoxStream<'static, Result<Vec<u8>>>,
    odd: Option<u8>,
}

impl PcmBlocks {
    pub fn new(stream: LocalBoxStream<'static, Result<Vec<u8>>>) -> Self {
        Self { stream, odd: None }
    }

    pub async fn next(&mut self) -> Result<Option<Vec<u8>>> {
        while let Some(mut bytes) = within(QUIET_MS, async { self.stream.next().await.transpose() }).await? {
            if let Some(odd) = self.odd.take() {
                bytes.insert(0, odd);
            }
            if bytes.len() % 2 == 1 {
                self.odd = bytes.pop();
            }
            if !bytes.is_empty() {
                return Ok(Some(bytes));
            }
        }
        Ok(None)
    }
}

pub async fn open_speech(settings: &Settings, text: &str, hint: &str) -> Result<PcmBlocks> {
    settings.need(Model::Bulbul)?;
    let language = speech_language(text, hint);
    let voice = settings.voice_in(language.unwrap_or("hi-IN"));
    let body = json!({
        "model": "bulbul:v4-flash",
        "text": text,
        "language_code": language,
        "speaker": voice.speaker,
        "pitch": voice.pitch,
        "pace": voice.pace,
        "speech_sample_rate": SAMPLE_RATE,
        "output_audio_codec": "linear16",
    });
    let reply = within(LIMIT_MS, post(settings, "/text-to-speech/stream", &body, None, None)).await?;
    usage::count(usage::BULBUL, Count::letters(text));
    Ok(PcmBlocks::new(reply.into_stream()))
}
