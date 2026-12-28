//! The voice of a family member, in the voice library of Sarvam. Only the desktop app makes one, from a recording inside Dost.
//! Everybody who uses the same Sarvam workspace can see and use a voice there, so its name says nothing about the person.
use std::collections::HashSet;

use serde_json::Value;

use super::{
    documents::form,
    http::{Reply, delete as remove, get, post_as},
    meetings::{HEAD, RATE, head},
    tts::{PcmBlocks, SAMPLE_RATE},
};
use crate::{
    Error, Result,
    languages::speech_language,
    settings::{Model, Settings},
    usage::{self, Count},
    within,
};

/// Sarvam wants at least five seconds. Its Saaras takes at most thirty.
const LEAST_SECONDS: usize = 5;
pub const MOST_SECONDS: usize = 28;
/// Sarvam refuses a longer text. An answer of Dost has one or two sentences.
const MAX_CHARS: usize = 1000;
/// Then Bulbul says the sentence, so this is short.
const LIMIT_MS: u64 = 4000;
/// A new voice needs about three seconds.
const MAKE_MS: u64 = 60_000;
const SHORT_MS: u64 = 20_000;
/// How many of the words Saaras must have heard. It writes some words in another way than the page.
const ENOUGH: f64 = 0.7;

/// What the person reads aloud: this is their permission. No word in it says if a man or a woman speaks.
const HINDI: &str = "यह मेरी अपनी आवाज़ है। दोस्त इस कंप्यूटर पर मेरी आवाज़ में बोल सकता है, यह मेरी इजाज़त है। यह इजाज़त कभी भी वापस ली जा सकती है। \
    आज के मेरे तीन शब्द हैं:";
const ENGLISH: &str = "This is my own voice. Dost may speak in my voice on this computer, and I give my permission for that. I can take it back at any time. \
    My three words for today are:";
const HINDI_WORDS: [&str; 12] = ["आम", "नदी", "चाँद", "किताब", "घोड़ा", "बारिश", "पहाड़", "फूल", "रोटी", "पतंग", "मछली", "खिड़की"];
const ENGLISH_WORDS: [&str; 12] = ["mango", "river", "moon", "garden", "horse", "window", "mountain", "flower", "yellow", "kitchen", "tiger", "table"];

/// The sentence for one recording. Its last three words are new each time, so an old recording of the same person does not have them.
#[derive(Debug, Clone, PartialEq)]
pub struct Permission {
    pub language: &'static str,
    pub text: String,
    fresh: [&'static str; 3],
}

impl Permission {
    /// In Hindi, or in English for every other language.
    pub fn new(language: &str) -> Self {
        let hindi = language.starts_with("hi");
        let (language, text, all) = if hindi { ("hi-IN", HINDI, HINDI_WORDS) } else { ("en-IN", ENGLISH, ENGLISH_WORDS) };
        let dice = uuid::Uuid::new_v4().into_bytes(); // Its first bytes are random.
        let mut rest = all.to_vec();
        let fresh = [0, 1, 2].map(|i| rest.remove(usize::from(dice[i]) % rest.len()));
        Self { language, text: format!("{text} {}{}", fresh.join(", "), if hindi { "।" } else { "." }), fresh }
    }

    /// Did somebody read this sentence? Each new word must be there, and most of the others.
    pub fn is_in(&self, heard: &str) -> bool {
        let heard: HashSet<String> = words(heard).collect();
        let wanted: Vec<_> = words(&self.text).collect();
        let there = wanted.iter().filter(|word| heard.contains(*word)).count();
        self.fresh.iter().flat_map(|word| words(word)).all(|word| heard.contains(&word)) && there as f64 >= wanted.len() as f64 * ENOUGH
    }
}

/// The words without the marks that Saaras writes in more than one way: "चाँद" and "चांद", "आवाज़" and "आवाज".
fn words(text: &str) -> impl Iterator<Item = String> {
    let plain = text.to_lowercase().replace('\u{901}', "\u{902}").replace('\u{93C}', "");
    let words: Vec<_> = plain.split(|c: char| c.is_whitespace() || c.is_ascii_punctuation() || c == '।').filter(|w| !w.is_empty()).map(str::to_owned).collect();
    words.into_iter()
}

/// A form with a file, or only with short parts.
async fn send(settings: &Settings, path: &str, sound: Option<&[u8]>, parts: &[(&str, &str)]) -> Result<Reply> {
    let boundary = format!("dost-{}", uuid::Uuid::new_v4().simple());
    let body = match sound {
        Some(sound) => form(&boundary, ("voice.wav", "audio/wav", sound), parts),
        None => {
            let part = |(name, value): &(&str, &str)| format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n");
            format!("{}--{boundary}--\r\n", parts.iter().map(part).collect::<String>()).into_bytes()
        }
    };
    post_as(settings, path, &format!("multipart/form-data; boundary={boundary}"), body).await
}

/// The file for Sarvam, from the sound of the microphone (16 kHz, 16 bits). It is only in the memory.
pub fn recording(sound: &[u8]) -> Result<Vec<u8>> {
    let second = RATE as usize * 2;
    if sound.len() < LEAST_SECONDS * second {
        return Err(Error::new("The recording is too short. Read the whole sentence, slowly."));
    }
    if sound.len() > (MOST_SECONDS + 1) * second {
        return Err(Error::new("The recording is too long. Read only the sentence."));
    }
    let mut file = Vec::with_capacity(HEAD + sound.len());
    file.extend(head(sound.len()));
    file.extend(sound);
    Ok(file)
}

/// Saaras writes down what the person said.
pub async fn hear(settings: &Settings, file: &[u8], language: &str) -> Result<String> {
    if !settings.allows(Model::Saaras) {
        return Err(Error::new("Speech input is off in Dost settings, so Dost cannot check the sentence. Turn it on first."));
    }
    let parts = [("model", "saaras:v4"), ("mode", "transcribe"), ("language_code", language)];
    let answer: Value = within(MAKE_MS, async { send(settings, "/speech-to-text", Some(file), &parts).await?.json().await }).await?;
    let ms = (file.len() - HEAD) as u64 * 1000 / u64::from(RATE * 2);
    usage::count(usage::SAARAS, Count { requests: 1, ms, ..Count::default() });
    Ok(answer["transcript"].as_str().unwrap_or_default().to_owned())
}

/// Makes the voice and returns its id. After an error there can still be a voice with this name: see `named`.
pub async fn create(settings: &Settings, name: &str, file: &[u8], language: &str) -> Result<String> {
    let work = async { send(settings, "/voices/create", Some(file), &[("name", name), ("language", language)]).await?.json::<Value>().await };
    let answer = within(MAKE_MS, work).await.map_err(|error| match error {
        Error::Sarvam { status: 422, .. } => Error::new("Sarvam cannot use this recording. Read the sentence again in a quiet place, near the microphone."),
        Error::Sarvam { status: 403, .. } => Error::new("Sarvam made no voice. The key is wrong, or the workspace has 50 voices already."),
        error => error,
    })?;
    id(&answer["data"]["voice_id"]).ok_or_else(|| Error::new("Sarvam did not say which voice it made. Please try again."))
}

/// It goes in an address, so it must be a plain word.
fn id(value: &Value) -> Option<String> {
    let id = value.as_str()?;
    (!id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')).then(|| id.to_owned())
}

/// The ids of the voices with this name. A request that got lost on the way can have made one, or even two. The answer has more, and Dost reads only this.
pub async fn named(settings: &Settings, name: &str) -> Result<Vec<String>> {
    let path = format!("/voices?search={name}");
    let answer: Value = within(SHORT_MS, async { get(settings, &path).await?.json().await }).await?;
    let voices = answer["data"]["voices"].as_array().ok_or_else(|| Error::new("Sarvam did not say which voices there are."))?;
    Ok(voices.iter().filter(|voice| voice["name"] == name).filter_map(|voice| id(&voice["id"])).collect())
}

/// Ok only when Sarvam said that the voice is gone, now or before.
pub async fn delete(settings: &Settings, id: &str) -> Result<()> {
    match within(SHORT_MS, remove(settings, &format!("/voices/delete/{id}"))).await {
        Ok(_) | Err(Error::Sarvam { status: 404, .. }) => Ok(()),
        Err(error) => Err(error),
    }
}

/// A mark for the key, so Dost knows with which one it made a voice. Nobody can get the key from it.
#[cfg(not(target_arch = "wasm32"))]
pub fn account(settings: &Settings) -> String {
    let mark = ring::digest::digest(&ring::digest::SHA256, settings.api_key.as_bytes());
    mark.as_ref()[..8].iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The sentence in the voice of `settings.family`, in the same form as Bulbul gives it.
pub async fn open_family(settings: &Settings, text: &str, hint: &str) -> Result<PcmBlocks> {
    settings.need(Model::Bulbul)?;
    if text.chars().count() > MAX_CHARS {
        return Err(Error::new("The text is too long for this voice."));
    }
    let rate = SAMPLE_RATE.to_string();
    let pace = if settings.slow { "0.8" } else { "1.0" };
    let mut parts =
        vec![("voice_id", settings.family.as_str()), ("text", text), ("output_audio_codec", "linear16"), ("speech_sample_rate", rate.as_str()), ("pace", pace)];
    parts.extend(speech_language(text, hint).map(|code| ("language_code", code)));
    let reply = within(LIMIT_MS, send(settings, "/voices/clone/stream", None, &parts)).await?;
    usage::count(usage::BULBUL, Count::letters(text)); // The price is the same.
    Ok(PcmBlocks::new(reply.into_stream()))
}
