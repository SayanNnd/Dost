//! The voice of a family member on this computer: who gave the permission, if Dost uses the voice now, and which voices must still go away at Sarvam.
//! The recording comes from the microphone inside Dost, goes to Sarvam and is never on the disk.
use std::{
    cell::RefCell,
    fs,
    path::{Path, PathBuf},
};

use dost_core::{
    Error, Result,
    rt::unique,
    sarvam::voices::{Permission, account, create, delete, hear, named, recording},
    settings::Settings,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::Mutex;

use crate::store::put;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct One {
    /// Empty: Dost asked for this voice and does not know if Sarvam made it. The name finds it.
    id: String,
    name: String,
    /// The mark of the key that made it. Another key can belong to another workspace, and there "not found" says nothing.
    account: String,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    voice: Option<One>,
    on: bool,
    /// Voices that Dost does not use any more. They stay here until Sarvam says that they are gone.
    gone: Vec<One>,
}

pub struct Family {
    file: PathBuf,
    saved: RefCell<Saved>,
    /// The sentence on the screen. One recording belongs to it.
    asked: RefCell<Option<Permission>>,
    /// Only one of these talks to Sarvam at a time, so nothing deletes the voice that is just being made.
    work: Mutex<()>,
}

impl Family {
    pub fn open(folder: &Path) -> Self {
        let file = folder.join("family.json");
        let saved = fs::read(&file).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
        Self { file, saved: RefCell::new(saved), asked: RefCell::default(), work: Mutex::default() }
    }

    fn change(&self, change: impl FnOnce(&mut Saved)) -> Result<()> {
        let mut saved = self.saved.borrow_mut();
        change(&mut saved);
        put(&self.file, &*saved).map_err(|error| Error::new(format!("Dost cannot save this on the computer: {error}")))
    }

    /// The id of the voice, also when it is off: for the user who wants to hear it first.
    pub fn voice(&self, settings: &Settings) -> Option<String> {
        self.saved.borrow().voice.as_ref().filter(|voice| voice.account == account(settings)).map(|voice| voice.id.clone())
    }

    /// The id of the voice that says the answers now, or an empty text.
    pub fn in_use(&self, settings: &Settings) -> String {
        if self.saved.borrow().on { self.voice(settings).unwrap_or_default() } else { String::new() }
    }

    /// For the page, without an id or a name.
    pub fn state(&self, settings: &Settings) -> Value {
        let saved = self.saved.borrow();
        json!({
            "there": saved.voice.is_some(),
            "on": !self.in_use(settings).is_empty(),
            // The user has another key now, and this voice needs the old one.
            "otherKey": saved.voice.is_some() && self.voice(settings).is_none(),
            "leaving": saved.gone.iter().filter(|one| !one.id.is_empty()).count(),
        })
    }

    /// The sentence that the person must read. It is a new one for each recording.
    pub fn ask(&self, language: &str) -> Result<String> {
        if self.saved.borrow().voice.is_some() {
            return Err(Error::new("There is a voice already. Take it away first."));
        }
        let permission = Permission::new(language);
        let text = permission.text.clone();
        self.asked.replace(Some(permission));
        Ok(text)
    }

    /// Makes the voice, when the person really said the sentence. It stays off until the user turns it on.
    pub async fn enrol(&self, settings: &Settings, sound: &[u8]) -> Result<()> {
        let permission = self.asked.take().ok_or_else(|| Error::new("Show the sentence first, and then record it."))?;
        let file = recording(sound)?;
        let _alone = self.work.lock().await;
        if !permission.is_in(&hear(settings, &file, permission.language).await?) {
            return Err(Error::new("Dost did not hear the whole sentence, so it made no voice. Read the new sentence, slowly and near the microphone."));
        }
        let one = One { id: String::new(), name: format!("dost-{}", unique()), account: account(settings) };
        // On the disk before the request: after a crash Dost still finds this voice and deletes it.
        self.change(|saved| saved.gone.push(one.clone()))?;
        let id = create(settings, &one.name, &file, permission.language).await?;
        let made = One { id, ..one };
        // The entry without an id stays for `clean`: a request that Dost sent again can have made a second voice.
        self.change(|saved| (saved.voice, saved.on) = (Some(made), false))?;
        self.clean_up(settings).await;
        Ok(())
    }

    pub fn turn(&self, on: bool) -> Result<()> {
        self.change(|saved| saved.on = on && saved.voice.is_some())
    }

    /// Dost forgets the voice at once, whatever Sarvam says. Then call `clean`.
    pub fn take_away(&self) -> Result<()> {
        self.asked.take();
        self.change(|saved| {
            saved.on = false;
            saved.gone.extend(saved.voice.take());
        })
    }

    /// Deletes at Sarvam what must go. What Sarvam does not confirm stays on the list, for the next start.
    pub async fn clean(&self, settings: &Settings) {
        let _alone = self.work.lock().await;
        self.clean_up(settings).await;
    }

    async fn clean_up(&self, settings: &Settings) {
        let list = self.saved.borrow().gone.clone();
        for one in list.into_iter().filter(|one| one.account == account(settings)) {
            if self.remove(settings, &one).await.is_ok() {
                let _ = self.change(|saved| saved.gone.retain(|other| *other != one)); // Without a file it comes again, and Sarvam says that it is gone.
            }
        }
    }

    async fn remove(&self, settings: &Settings, one: &One) -> Result<()> {
        if !one.id.is_empty() {
            return delete(settings, &one.id).await;
        }
        let ours = self.voice(settings);
        for id in named(settings, &one.name).await?.into_iter().filter(|id| Some(id) != ours.as_ref()) {
            delete(settings, &id).await?;
        }
        Ok(())
    }
}
