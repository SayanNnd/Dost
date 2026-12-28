//! The engine on its own thread, with one queue in and one queue out. Kotlin only moves bytes, so nothing here needs Java.
//!
//! Out: `0` and a JSON object `{type, payload}`, or `1`, the number of a sentence (u32, little-endian) and 16-bit samples at 24 kHz.
//! The type `call` asks the phone to do something, and the answer comes back with the same id.
//! In: a JSON object with `do`, or 16-bit samples at 16 kHz. `ask` is a question of the app's own pages: it has an id, the
//! name of a command of ui/bridge.js and its value, and `reply` answers it.
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    path::PathBuf,
    rc::Rc,
    sync::{
        Arc, Mutex,
        mpsc::{Receiver, Sender, channel},
    },
    time::Duration,
};

use dost_core::{Error, LocalBoxFuture, Result, engine::Event};
use dost_desktop::store::Vault;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::{
    sync::{mpsc, oneshot},
    task::LocalSet,
    time::timeout,
};

use crate::{dost, tools::Phone};

/// A website in the background needs the longest.
const PHONE_LIMIT: Duration = Duration::from_secs(20);

#[derive(Deserialize)]
pub(crate) struct Config {
    /// The private folder of the app.
    pub folder: PathBuf,
    /// Settings that a test wants, whatever the file says.
    #[serde(default)]
    pub fixed: Value,
    /// The size of the screen, for the report of a problem.
    #[serde(default)]
    pub display: String,
    /// The model of the phone.
    #[serde(default)]
    pub device: String,
}

/// Locks the API key and the token of GitHub. The keystore of the phone does it: see Vault.kt.
pub type Safe = Arc<dyn Vault + Send + Sync>;

pub(crate) enum Ask {
    Audio(Vec<u8>),
    Message(Value),
    Close,
}

/// One running engine. Every method works from every thread.
pub struct Bridge {
    asks: mpsc::UnboundedSender<Ask>,
    shown: Mutex<Receiver<Vec<u8>>>,
}

impl Bridge {
    pub fn open(config: &[u8], safe: Option<Safe>) -> Option<Self> {
        let config: Config = serde_json::from_slice(config).ok()?;
        let (asks, inbox) = mpsc::unbounded_channel();
        let (show, shown) = channel();
        let work = move || {
            let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("a runtime");
            LocalSet::new().block_on(&runtime, dost::run(config, safe, inbox, Screen(show)));
        };
        std::thread::Builder::new().name("dost-engine".into()).spawn(work).ok()?;
        Some(Self { asks, shown: Mutex::new(shown) })
    }

    /// Waits for the next thing to show. None after the end of the engine.
    pub fn next(&self) -> Option<Vec<u8>> {
        self.shown.lock().ok()?.recv().ok()
    }

    pub fn send(&self, message: &[u8]) {
        if let Ok(message) = serde_json::from_slice(message) {
            let _ = self.asks.send(Ask::Message(message));
        }
    }

    pub fn audio(&self, pcm: Vec<u8>) {
        let _ = self.asks.send(Ask::Audio(pcm));
    }

    pub fn close(&self) {
        let _ = self.asks.send(Ask::Close);
    }
}

#[derive(Clone)]
pub(crate) struct Screen(Sender<Vec<u8>>);

impl Screen {
    pub fn show(&self, value: &Value) {
        let mut frame = vec![0];
        let _ = serde_json::to_writer(&mut frame, value);
        let _ = self.0.send(frame);
    }

    fn voice(&self, id: u32, block: &[u8]) {
        let mut frame = Vec::with_capacity(block.len() + 5);
        frame.push(1);
        frame.extend(id.to_le_bytes());
        frame.extend(block);
        let _ = self.0.send(frame);
    }

    pub fn emit(&self, event: &Event) {
        match event {
            Event::Voice { id, block } => self.voice(*id, block),
            Event::Hush => self.show(&json!({ "type": "hush" })),
            Event::Soft(on) => self.show(&json!({ "type": "soft", "payload": on })),
            // Some events are only for the engine itself, such as the one for a stop in the middle of an action. They have no form for the screen.
            event => {
                if let Ok(event) = serde_json::to_value(event) {
                    self.show(&event);
                }
            }
        }
    }

    pub fn reply(&self, id: &Value, answer: Result<Value>) {
        let payload = match answer {
            Ok(value) => json!({ "id": id, "value": value }),
            Err(error) => json!({ "id": id, "error": error.to_string() }),
        };
        self.show(&json!({ "type": "reply", "payload": payload }));
    }
}

/// The phone, on the other side of the queues.
pub(crate) struct Remote {
    screen: Screen,
    next: Cell<u64>,
    waiting: RefCell<HashMap<u64, oneshot::Sender<Result<Value>>>>,
}

impl Remote {
    pub fn new(screen: Screen) -> Rc<Self> {
        Rc::new(Self { screen, next: Cell::new(1), waiting: RefCell::default() })
    }

    pub fn answer(&self, message: &mut Value) {
        let waiting = message["id"].as_u64().and_then(|id| self.waiting.borrow_mut().remove(&id));
        if let Some(reply) = waiting {
            let _ = reply.send(match message["error"].as_str() {
                Some(error) => Err(Error::Other(error.to_owned())),
                None => Ok(message["value"].take()),
            });
        }
    }

    fn send(&self, name: &str, args: &Value) -> u64 {
        let id = self.next.replace(self.next.get() + 1);
        self.screen.show(&json!({ "type": "call", "payload": { "id": id, "name": name, "args": args } }));
        id
    }
}

impl Phone for Remote {
    fn call(&self, name: &'static str, args: Value) -> LocalBoxFuture<'_, Result<Value>> {
        Box::pin(async move {
            /// A stop drops the work, and then nobody waits for the answer.
            struct Forget<'a>(&'a Remote, u64);
            impl Drop for Forget<'_> {
                fn drop(&mut self) {
                    self.0.waiting.borrow_mut().remove(&self.1);
                }
            }
            let (reply, answer) = oneshot::channel();
            // The answer comes through the same thread as this, so it cannot be here before the next line.
            let id = self.send(name, &args);
            self.waiting.borrow_mut().insert(id, reply);
            let _forget = Forget(self, id);
            match timeout(PHONE_LIMIT, answer).await {
                Ok(Ok(answer)) => answer,
                _ => Err(Error::new("The phone did not answer.")),
            }
        })
    }

    fn tell(&self, name: &'static str, args: Value) {
        self.send(name, &args);
    }
}
