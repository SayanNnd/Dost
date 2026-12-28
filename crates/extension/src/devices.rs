//! Sync in the browser: the reminders and saved tasks, and how tasks go. Chats are not in the extension.
//!
//! Only the service worker makes a `Shared`. So one place knows what goes out, also when the panel and the settings page are both open, or
//! none of them is. Chrome ends the worker when it rests, and the next one begins with what is in the storage.
use std::{cell::RefCell, rc::Rc};

use dost_core::{
    LocalBoxFuture, Result,
    later::{Later, Store, Task},
    rt::spawn,
    sync::{
        Devices, Disk, Kind, News, Saved, board,
        list::{apply, meet, share},
    },
};
use serde_json::{Value, json};
use wasm_bindgen::prelude::*;

use crate::{ChromeStore, browser::problem, read_tasks, storage_set, to_error, to_js};

/// The copy of this device. The keys are in the storage of the extension, like the API key: other extensions and pages cannot read it.
struct Shelf {
    saved: Saved,
    /// Why Chrome did not keep the last change.
    trouble: Rc<RefCell<String>>,
}

impl Disk for Shelf {
    fn load(&self) -> Saved {
        self.saved.clone()
    }

    fn save(&self, saved: &Saved) -> Result<()> {
        let values = to_js(&json!({ "devices": serde_json::to_string(saved)?, "linked": saved.me.is_some() }));
        let trouble = self.trouble.clone();
        spawn(async move {
            trouble.replace(storage_set(&values).await.err().map(|error| problem(error).to_string()).unwrap_or_default());
        });
        Ok(())
    }
}

/// The list of saved tasks. It notes what the worker itself writes: that is no change by the user, and must not go out as one.
struct Noted(Rc<RefCell<Vec<Vec<Task>>>>);

impl Store for Noted {
    fn load(&self) -> LocalBoxFuture<'_, Result<Vec<Task>>> {
        Store::load(&ChromeStore)
    }

    fn save(&self, list: Vec<Task>) -> LocalBoxFuture<'_, Result<()>> {
        self.0.borrow_mut().push(list.clone());
        Store::save(&ChromeStore, list)
    }
}

#[wasm_bindgen]
pub struct Shared {
    devices: Devices,
    news: Rc<RefCell<Vec<News>>>,
    later: Later,
    mine: Rc<RefCell<Vec<Vec<Task>>>>,
    trouble: Rc<RefCell<String>>,
}

#[wasm_bindgen]
impl Shared {
    /// `saved` is what the last worker kept.
    #[wasm_bindgen(constructor)]
    pub fn new(saved: Option<String>) -> Self {
        let saved = saved.and_then(|saved| serde_json::from_str(&saved).ok()).unwrap_or_default();
        let news = Rc::new(RefCell::new(Vec::new()));
        let (mine, trouble) = (Rc::default(), Rc::<RefCell<String>>::default());
        let heard = news.clone();
        let devices = Devices::new(Shelf { saved, trouble: trouble.clone() }, move |one| heard.borrow_mut().push(one)).without_chats();
        Self { devices, news, later: Later::new(Noted(Rc::clone(&mine))), mine, trouble }
    }

    /// The list of saved tasks is another one now.
    pub async fn changed(&self, old: JsValue, new: JsValue) -> Result<(), JsValue> {
        let (old, new) = (read_tasks(old), read_tasks(new));
        let mine = self.mine.borrow().iter().position(|mine| *mine == new);
        if let Some(place) = mine {
            self.mine.borrow_mut().drain(..=place); // An older one that never came is a write that Chrome refused.
            return Ok(());
        }
        share(&self.devices, &old, &new).map_err(to_error)?;
        self.exchange().await.map_err(to_error)
    }

    /// A button in the settings, how a task goes in the panel, or only a look at what is new.
    pub async fn act(&self, change: JsValue) -> Result<JsValue, JsValue> {
        let change: Value = serde_wasm_bindgen::from_value(change).unwrap_or_default();
        let done = self.work(&change).await;
        self.devices.tidy();
        self.exchange().await.map_err(to_error)?;
        let code = done.map_err(to_error)?;
        let mut state = self.devices.state();
        state["name"] = "Chrome".into(); // What the settings suggest as the name of this device.
        if !self.trouble.borrow().is_empty() {
            state["problem"] = self.trouble.borrow().as_str().into();
        }
        Ok(to_js(&json!({ "state": state, "tasks": board::others(&self.devices), "code": code })))
    }
}

impl Shared {
    async fn work(&self, change: &Value) -> Result<Option<String>> {
        let text = |key: &str| change[key].as_str().unwrap_or_default();
        let devices = &self.devices;
        match text("do") {
            "begin" => devices.begin(text("server"), text("name")).await?,
            "join" => devices.join(text("server"), text("code"), text("name")).await?,
            "code" => return devices.code().await.map(Some),
            "unlink" => devices.unlink(text("id")).await?,
            "leave" => devices.leave().await?,
            "task" if change["body"].is_null() => devices.remove(Kind::Task, text("id"))?,
            "task" => devices.put(Kind::Task, text("id"), change["body"].clone())?,
            // A panel opened, so nothing works any more that an earlier one began.
            "open" => board::stopped(devices),
            _ => {}
        }
        Ok(None)
    }

    /// Sends and takes what is new, and brings it into the list. The list can have news for the others too, so there is a second time.
    async fn exchange(&self) -> Result<()> {
        for _ in 0..2 {
            let _ = self.devices.round().await; // `state` says what went wrong. The changes wait here.
            let news = self.news.take();
            if news.is_empty() {
                break;
            }
            for one in news {
                match one {
                    News::Things(things) | News::Unlinked(things) => self.later.set(|list| Ok(apply(&self.devices, list, &things))).await?,
                    News::State => self.later.set(|list| meet(&self.devices, list)).await?,
                }
            }
        }
        Ok(())
    }
}
