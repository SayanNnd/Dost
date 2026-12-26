//! The engine on its own thread, with one queue in and one queue out. Kotlin only moves bytes, so nothing here needs Java.
//!
//! Out: `0` and a JSON object `{type, payload}`, or `1`, the number of a sentence (u32, little-endian) and 16-bit samples at 24 kHz.
//! The type `call` asks the phone to do something, and the answer comes back with the same id.
//! In: a JSON object with `do`, or 16-bit samples at 16 kHz.
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Mutex,
        mpsc::{Receiver, Sender, channel},
    },
    time::Duration,
};

use dost_core::{
    Error, LocalBoxFuture, Result,
    agent::safety::Answer,
    engine::{Emit, Engine, Event},
    languages::{LANGUAGES, sample},
    later::{Later, Store, Task},
    memory::{Memo, Memory},
    sarvam::tts::open_speech,
    settings::Settings,
};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::{
    sync::{mpsc, oneshot},
    task::{LocalSet, spawn_local},
    time::timeout,
};

use crate::tools::{Phone, hands};

const PHONE_LIMIT: Duration = Duration::from_secs(20);

#[derive(Deserialize)]
struct Config {
    /// The private folder of the app.
    folder: PathBuf,
    #[serde(flatten)]
    settings: Settings,
}

enum Ask {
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
    pub fn open(config: &[u8]) -> Option<Self> {
        let config: Config = serde_json::from_slice(config).ok()?;
        let (asks, inbox) = mpsc::unbounded_channel();
        let (show, shown) = channel();
        let work = move || {
            let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("a runtime");
            LocalSet::new().block_on(&runtime, run(config, inbox, Screen(show)));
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

/// What the settings offer.
pub fn tables() -> Value {
    json!({ "languages": LANGUAGES, "language": Settings::default().language })
}

#[derive(Clone)]
struct Screen(Sender<Vec<u8>>);

impl Screen {
    fn show(&self, value: &Value) {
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

    fn emit(&self, event: &Event) {
        match event {
            Event::Voice { id, block } => self.voice(*id, block),
            Event::Hush => self.show(&json!({ "type": "hush" })),
            event => self.show(&json!(event)),
        }
    }
}

/// The phone, on the other side of the queues.
struct Remote {
    screen: Screen,
    next: Cell<u64>,
    waiting: RefCell<HashMap<u64, oneshot::Sender<Result<Value>>>>,
}

impl Remote {
    fn answer(&self, message: &mut Value) {
        let waiting = message["id"].as_u64().and_then(|id| self.waiting.borrow_mut().remove(&id));
        if let Some(reply) = waiting {
            let _ = reply.send(match message["error"].as_str() {
                Some(error) => Err(Error::Other(error.to_owned())),
                None => Ok(message["value"].take()),
            });
        }
    }
}

impl Phone for Remote {
    fn call(&self, name: &'static str, args: Value) -> LocalBoxFuture<'_, Result<Value>> {
        Box::pin(async move {
            let id = self.next.replace(self.next.get() + 1);
            let (reply, answer) = oneshot::channel();
            self.waiting.borrow_mut().insert(id, reply);
            self.screen.show(&json!({ "type": "call", "payload": { "id": id, "name": name, "args": args } }));
            let answer = timeout(PHONE_LIMIT, answer).await;
            self.waiting.borrow_mut().remove(&id);
            match answer {
                Ok(Ok(answer)) => answer,
                _ => Err(Error::new("The phone did not answer.")),
            }
        })
    }
}

/// Saved tasks in one small file. Android keeps the folder private.
struct FileStore(PathBuf);

impl FileStore {
    fn write(&self, list: &[Task]) -> std::io::Result<()> {
        // First a new file, then a swap, so a crash cannot leave half a file.
        let new: &Path = &self.0.with_extension("json.new");
        std::fs::write(new, serde_json::to_vec(list)?)?;
        std::fs::rename(new, &self.0)
    }
}

impl Store for FileStore {
    fn load(&self) -> LocalBoxFuture<'_, Result<Vec<Task>>> {
        Box::pin(async { Ok(std::fs::read(&self.0).ok().and_then(|list| serde_json::from_slice(&list).ok()).unwrap_or_default()) })
    }

    fn save(&self, list: Vec<Task>) -> LocalBoxFuture<'_, Result<()>> {
        Box::pin(async move { self.write(&list).map_err(|e| Error::new(format!("Dost could not save the file: {e}"))) })
    }
}

async fn say_sample(screen: &Screen, mut settings: Settings, wanted: &Value) -> Result<()> {
    // What the settings screen shows now can be different from what is saved.
    for (field, name) in [(&mut settings.language, "language"), (&mut settings.mascot, "mascot"), (&mut settings.api_key, "apiKey")] {
        if let Some(text) = wanted[name].as_str().filter(|t| !t.is_empty()) {
            *field = text.into();
        }
    }
    let (words, hint) = sample(&settings.language).ok_or_else(|| Error::new("Bulbul has no voice for this language yet."))?;
    let mut speech = open_speech(&settings, words, hint).await?;
    let id = u32::try_from(wanted["id"].as_u64().unwrap_or_default()).unwrap_or_default();
    while let Some(block) = speech.next().await? {
        screen.voice(id, &block);
    }
    Ok(())
}

async fn run(config: Config, mut inbox: mpsc::UnboundedReceiver<Ask>, screen: Screen) {
    let Config { folder, mut settings } = config;
    // The phone has no screen yet where the user can see and delete what Dost remembers, or follow a plan.
    settings.memory = false;
    settings.planning = false;
    let memory = Rc::new(Memory::new(RefCell::<Vec<Memo>>::default()));
    let remote = Rc::new(Remote { screen: screen.clone(), next: Cell::new(1), waiting: RefCell::default() });
    let shown = screen.clone();
    let emit: Emit = Rc::new(move |event| shown.emit(&event));
    let later = Rc::new(Later::new(FileStore(folder.join("later.json"))));
    let engine = Engine::new(settings.clone(), hands(remote.clone(), settings.clone()), later, memory, emit);
    let starting = engine.clone();
    spawn_local(async move { starting.start().await });

    // Never waits for the work of a message, because the next one can be the user who stops it.
    while let Some(ask) = inbox.recv().await {
        let mut message = match ask {
            Ask::Audio(pcm) => {
                engine.audio(pcm);
                continue;
            }
            Ask::Close => break,
            Ask::Message(message) => message,
        };
        let text = message["text"].as_str().unwrap_or_default().to_owned();
        let engine = engine.clone();
        match message["do"].as_str().unwrap_or_default() {
            "answer" => remote.answer(&mut message),
            "talk" => {
                spawn_local(async move { engine.talk().await });
            }
            "submit" => {
                spawn_local(async move { engine.submit(&text).await });
            }
            "press" => engine.press(Answer::parse(&text)),
            "stop" => {
                spawn_local(async move { engine.stop().await });
            }
            "stop_listening" => engine.stop_listening(),
            "mic_failed" => {
                engine.stop_listening();
                screen.emit(&Event::Error(text));
            }
            "remove_later" => {
                let screen = screen.clone();
                spawn_local(async move {
                    if let Err(error) = engine.remove_later(&text).await {
                        screen.emit(&Event::Error(error.to_string()));
                    }
                });
            }
            "sample" => {
                let (screen, settings) = (screen.clone(), settings.clone());
                spawn_local(async move {
                    let result = say_sample(&screen, settings, &message).await;
                    screen.show(&json!({ "type": "sample", "payload": result.err().map(|e| e.to_string()) }));
                });
            }
            _ => {}
        }
    }
    engine.close().await;
}
