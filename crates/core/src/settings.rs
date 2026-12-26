use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{Error, Result};

/// How the user wants one bird to sound.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sound {
    /// Words such as "calm, warm and clear".
    pub wish: String,
    /// One voice of Bulbul for everything, or empty for the right voice in each language.
    pub speaker: String,
}

/// The bird that the user makes. The colours are for the pages only.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Custom {
    pub name: String,
    /// The bird that gives the shape and the voice.
    pub bird: String,
    pub head: String,
    pub wing: String,
    pub chest: String,
    pub beak: String,
    /// How it talks and behaves, in the words of the user. Empty means the manner of `bird`.
    pub manner: String,
}

impl Default for Custom {
    fn default() -> Self {
        let [name, bird, head, wing, chest, beak] = ["Mera Dost", "neeli", "#e0457b", "#2a9d8f", "#ffe08a", "#ff7a1a"].map(str::to_owned);
        Self { name, bird, head, wing, chest, beak, manner: String::new() }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub api_key: String,
    pub language: String,
    /// The voice from before the birds. Dost only reads it: see `Settings::sound`.
    pub voice: String,
    pub mascot: String,
    /// The changes of the user, for each bird on its own.
    pub sounds: BTreeMap<String, Sound>,
    pub custom: Custom,
    /// How large the floating window is: small, medium or large. Everything else counts as medium.
    pub size: String,
    pub start_with_computer: bool,
    pub api_base: String,
    pub chat_model: String,
    /// How long Sarvam 105B thinks: low, medium or high. Everything else counts as low.
    pub reasoning: String,
    /// "Multi-agent planning": a second request to Sarvam 105B plans beside the one that acts.
    pub planning: bool,
    pub speech_input: bool,
    pub spoken_replies: bool,
    pub pictures: bool,
    pub translation: bool,
    pub risk_check: bool,
    pub tasks: bool,
    /// Hold the shortcut to talk, instead of one press to start and one to stop.
    pub hold_to_talk: bool,
    /// The three below make Dost less careful. They are off until the user reads a warning and confirms.
    pub fill_private: bool,
    pub use_terminals: bool,
    pub trust_requests: bool,
    /// Dost knows the displays of this computer and can look at the one where the work is.
    pub screens: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            api_key: String::new(),
            language: "auto".into(),
            voice: "simran_enhi_customer".into(),
            mascot: "bulbul".into(),
            sounds: BTreeMap::new(),
            custom: Custom::default(),
            size: "medium".into(),
            start_with_computer: true,
            api_base: "https://api.sarvam.ai".into(),
            chat_model: "sarvam-105b".into(),
            reasoning: "low".into(),
            planning: true,
            speech_input: true,
            spoken_replies: true,
            pictures: true,
            translation: true,
            risk_check: true,
            tasks: true,
            hold_to_talk: false,
            fill_private: false,
            use_terminals: false,
            trust_requests: false,
            screens: false,
        }
    }
}

/// The models of Sarvam that the user can turn off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Model {
    Saaras,
    Bulbul,
    Gemma,
    Mayura,
    Prism,
    Chat,
}

impl Settings {
    /// The `reasoning_effort` of a request. A step after a problem gets one level more.
    pub fn effort(&self, harder: bool) -> &'static str {
        const LEVELS: [&str; 3] = ["low", "medium", "high"];
        let at = LEVELS.iter().position(|level| *level == self.reasoning).unwrap_or(0);
        LEVELS[(at + usize::from(harder)).min(2)]
    }

    pub fn allows(&self, model: Model) -> bool {
        match model {
            Model::Saaras => self.speech_input,
            Model::Bulbul => self.spoken_replies,
            Model::Gemma => self.pictures,
            Model::Mayura => self.translation,
            Model::Prism => self.risk_check,
            Model::Chat => self.tasks,
        }
    }

    /// Every client calls this before it sends anything, so a model that is off never gets a request.
    /// The text goes to the user, or to the agent, which then takes another way.
    pub fn need(&self, model: Model) -> Result<()> {
        if self.allows(model) {
            return Ok(());
        }
        Err(Error::new(match model {
            Model::Saaras => "Speech input is off in Dost settings. Type your request.",
            Model::Bulbul => "Spoken replies are off in Dost settings.",
            Model::Gemma => "Pictures of the screen are off in Dost settings. Use the text of the window. If the task needs a picture, tell the user that.",
            Model::Mayura => "Translation is off in Dost settings.",
            Model::Prism => "The risk check is off in Dost settings.",
            Model::Chat => "Sarvam 105B is off in Dost settings, so Dost cannot do tasks. Turn it on to continue.",
        }))
    }
}
