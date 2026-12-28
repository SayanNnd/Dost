//! Dost for Chrome. The side panel makes one `Dost`, and the settings page uses `tables` and `sample`.
#![cfg(target_arch = "wasm32")]

mod browser;
mod devices;
mod tools;
mod web;

use std::{cell::RefCell, rc::Rc};

use dost_core::{
    Error, LocalBoxFuture, Result,
    agent::{
        own_settings::{OwnSettings, setting_tool},
        safety::Answer,
    },
    engine::{Engine, Event},
    languages,
    later::{Later, Store, Task},
    memory::{self, Memo, Memory},
    sarvam::tts::open_speech,
    settings::Settings,
    sync::board::Tasks,
};
use js_sys::{Function, Int16Array, Uint8Array};
use serde::Serialize;
use serde_json::{Value, json};
use wasm_bindgen::prelude::*;

use browser::{Browser, problem};

fn to_js(value: &impl Serialize) -> JsValue {
    value.serialize(&serde_wasm_bindgen::Serializer::json_compatible()).unwrap_or_default()
}

fn to_error(error: Error) -> JsValue {
    js_sys::Error::new(&error.to_string()).into()
}

/// The page gives 16-bit samples to the speaker.
fn samples(block: &[u8]) -> Int16Array {
    Int16Array::new(&Uint8Array::from(block).buffer())
}

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = ["chrome", "storage", "local"], js_name = get, catch)]
    async fn storage_get(key: &str) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_namespace = ["chrome", "storage", "local"], js_name = set, catch)]
    async fn storage_set(values: &JsValue) -> Result<JsValue, JsValue>;
}

/// The list of saved tasks, as Chrome keeps it.
fn read_tasks(list: JsValue) -> Vec<Task> {
    serde_wasm_bindgen::from_value(list).unwrap_or_default()
}

struct ChromeStore;

impl Store for ChromeStore {
    fn load(&self) -> LocalBoxFuture<'_, Result<Vec<Task>>> {
        Box::pin(async {
            let found = storage_get("later").await.map_err(problem)?;
            Ok(read_tasks(js_sys::Reflect::get(&found, &"later".into()).unwrap_or_default()))
        })
    }

    fn save(&self, list: Vec<Task>) -> LocalBoxFuture<'_, Result<()>> {
        Box::pin(async move { storage_set(&to_js(&json!({ "later": list }))).await.map(drop).map_err(problem) })
    }
}

impl memory::Store for ChromeStore {
    fn load(&self) -> LocalBoxFuture<'_, Result<Vec<Memo>>> {
        Box::pin(async {
            let found = storage_get("memories").await.map_err(problem)?;
            let list = js_sys::Reflect::get(&found, &"memories".into()).unwrap_or_default();
            Ok(serde_wasm_bindgen::from_value(list).unwrap_or_default())
        })
    }

    fn save(&self, list: Vec<Memo>) -> LocalBoxFuture<'_, Result<()>> {
        Box::pin(async move { storage_set(&to_js(&json!({ "memories": list }))).await.map(drop).map_err(problem) })
    }
}

/// For "Dost, memory band karo". `emit` tells the panel about it first, because the panel starts again after a change of the storage.
struct Own {
    settings: RefCell<Settings>,
    emit: Function,
}

impl OwnSettings for Own {
    fn now(&self) -> Settings {
        self.settings.borrow().clone()
    }

    fn change(&self, change: Value) -> LocalBoxFuture<'_, Result<Settings>> {
        Box::pin(async move {
            let mut all = serde_json::to_value(self.now())?;
            for (key, value) in change.as_object().into_iter().flatten() {
                all[key.as_str()] = value.clone();
            }
            let next: Settings = serde_json::from_value(all)?;
            let _ = self.emit.call2(&JsValue::NULL, &"own".into(), &JsValue::NULL);
            storage_set(&to_js(&change)).await.map_err(problem)?;
            self.settings.replace(next.clone());
            Ok(next)
        })
    }

    /// The settings page of the extension does not show these.
    fn lacks(&self) -> &'static [&'static str] {
        &[
            "chatModel",
            "freefall",
            "replyReader",
            "pictures",
            "screens",
            "backgroundJobs",
            "jobWorker",
            "jobLimit",
            "runCommands",
            "useTerminals",
            "mcpGate",
            "callGuard",
            "holdToTalk",
            "dictation",
            "startWithComputer",
            "size",
            "userName",
        ]
    }
}

#[wasm_bindgen]
pub struct Dost(Rc<Engine>, Rc<Later>, Rc<Own>);

#[wasm_bindgen]
impl Dost {
    /// `emit(type, payload)` shows things. `in_page(tab, name, args)` runs a function of page.js in a tab.
    #[wasm_bindgen(constructor)]
    pub fn new(settings: JsValue, emit: Function, in_page: Function) -> Self {
        // The settings page saves every value, so one that is missing is from an older version.
        let settings = Settings::from_saved(serde_wasm_bindgen::from_value(settings).unwrap_or_default());
        // How a task goes here, for the other devices of the user. The panel gives it to the service worker.
        let tell = emit.clone();
        let tasks = Tasks::new(move |id, body| {
            let _ = tell.call2(&JsValue::NULL, &"task".into(), &to_js(&json!({ "id": id, "body": body })));
        });
        let own = Rc::new(Own { settings: settings.clone().into(), emit: emit.clone() });
        let show = move |event: Event| {
            tasks.see(&event);
            let voice = |payload: js_sys::Object| ("voice".into(), payload.into());
            let set = |object: &js_sys::Object, key: &str, value: JsValue| {
                let _ = js_sys::Reflect::set(object, &key.into(), &value);
            };
            let (kind, payload): (JsValue, JsValue) = match &event {
                Event::Halt => return, // Dost has no hands of its own in the browser.
                Event::Voice { id, block } => {
                    let part = js_sys::Object::new();
                    set(&part, "id", (*id).into());
                    set(&part, "block", samples(block).into());
                    voice(part)
                }
                Event::Hush => {
                    let part = js_sys::Object::new();
                    set(&part, "stop", true.into());
                    voice(part)
                }
                Event::Soft(on) => {
                    let part = js_sys::Object::new();
                    set(&part, "soft", (*on).into());
                    voice(part)
                }
                event => {
                    let event = to_js(event);
                    let get = |key: &str| js_sys::Reflect::get(&event, &key.into()).unwrap_or_default();
                    (get("type"), get("payload"))
                }
            };
            let _ = emit.call2(&JsValue::NULL, &kind, &payload);
        };
        let mut hands = Browser::hands(in_page, &settings);
        hands.tools.push(setting_tool(own.clone()));
        let later = Rc::new(Later::new(ChromeStore));
        Self(Engine::new(settings, hands, later.clone(), Rc::new(Memory::new(ChromeStore)), Rc::new(show)), later, own)
    }

    /// Call one time when the page is ready to show things.
    pub async fn start(self: &Dost) {
        self.0.clone().start().await;
    }

    /// The user changed only the tone. The talk goes on, and the next answer has it.
    pub fn restyle(&self, settings: JsValue) {
        let settings = Settings::from_saved(serde_wasm_bindgen::from_value(settings).unwrap_or_default());
        self.0.restyle(&settings);
        self.2.settings.replace(settings);
    }

    pub fn talk(&self) {
        let engine = self.0.clone();
        wasm_bindgen_futures::spawn_local(async move { engine.talk().await });
    }

    pub fn listen(&self) {
        let engine = self.0.clone();
        wasm_bindgen_futures::spawn_local(async move { engine.listen().await });
    }

    pub fn submit(&self, text: String) {
        let engine = self.0.clone();
        wasm_bindgen_futures::spawn_local(async move { engine.typed(&text).await });
    }

    pub fn press(&self, answer: &str) {
        self.0.press(Answer::parse(answer));
    }

    /// A button in the list of tasks that wait for their turn.
    #[wasm_bindgen(js_name = changeList)]
    pub fn change_list(&self, change: JsValue) {
        let change: Value = serde_wasm_bindgen::from_value(change).unwrap_or_default();
        let engine = self.0.clone();
        wasm_bindgen_futures::spawn_local(async move { engine.change_list(&change).await });
    }

    /// The user changed a setting with words. This ends when their task and its answer are over, and gives what waits in the list. `goes`: it may go on.
    #[wasm_bindgen(js_name = windDown)]
    pub async fn wind_down(&self) -> JsValue {
        let engine = self.0.clone();
        let goes = engine.wind_down().await;
        let tasks: Vec<_> = engine.list().into_iter().map(|task| task.task).collect();
        to_js(&json!({ "tasks": tasks, "goes": goes }))
    }

    /// What waited before the panel started again.
    #[wasm_bindgen(js_name = keepList)]
    pub fn keep_list(&self, tasks: Vec<String>) {
        self.0.keep_list(tasks);
    }

    pub fn audio(&self, pcm: Vec<u8>) {
        self.0.audio(pcm);
    }

    #[wasm_bindgen(js_name = stopListening)]
    pub fn stop_listening(&self) {
        self.0.stop_listening();
    }

    /// The list of saved tasks changed outside this page. When the open question is about a task that is gone, it closes.
    #[wasm_bindgen(js_name = lookLater)]
    pub fn look_later(&self) {
        self.1.look();
    }

    #[wasm_bindgen(js_name = removeLater)]
    pub async fn remove_later(&self, id: String) -> Result<(), JsValue> {
        self.0.clone().remove_later(&id).await.map_err(to_error)
    }
}

/// What the settings page offers.
#[wasm_bindgen]
pub fn tables() -> JsValue {
    // What the settings page of the extension does not show stays off, and it offers only Prism and the test models of `training/`.
    let new = Settings { reply_reader: "prism".into(), freefall: false, screens: false, use_terminals: false, background_jobs: false, ..Settings::default() };
    to_js(&json!({ "defaults": new, "earlier": Settings::earlier(), "languages": languages::LANGUAGES, "voices": languages::voices() }))
}

/// Reads the list of what Dost remembers (null), or changes it.
#[wasm_bindgen(js_name = remembered)]
pub async fn change_memory(change: JsValue) -> Result<JsValue, JsValue> {
    let change: Value = serde_wasm_bindgen::from_value(change).unwrap_or_default();
    Memory::new(ChromeStore).change(&change).await.map(|list| to_js(&list)).map_err(to_error)
}

/// The voice that these settings give in the language of the user.
#[wasm_bindgen]
pub fn voice(settings: JsValue) -> JsValue {
    let settings: Settings = serde_wasm_bindgen::from_value(settings).unwrap_or_default();
    to_js(&settings.voice_shown())
}

/// Says one sentence with a voice, block by block.
#[wasm_bindgen]
pub async fn sample(settings: JsValue, play: Function) -> Result<(), JsValue> {
    let settings: Settings = serde_wasm_bindgen::from_value(settings).unwrap_or_default();
    let work = async {
        let (text, hint) = languages::sample(&settings.language).ok_or_else(|| Error::new("Sarvam has no voice for this language yet."))?;
        let mut speech = open_speech(&settings, text, hint).await?;
        while let Some(block) = speech.next().await? {
            let _ = play.call1(&JsValue::NULL, &samples(&block));
        }
        Ok(())
    };
    work.await.map_err(to_error)
}
