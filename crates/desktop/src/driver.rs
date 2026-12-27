//! Starts the native driver and talks to it: one JSON line for each request and each answer.
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    path::PathBuf,
    process::Stdio,
    rc::Rc,
    time::Duration,
};

use dost_core::{
    Error, LocalBoxFuture, Result,
    dictation::{Field, Keys},
    rt,
};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::Command,
    select,
    sync::{mpsc, oneshot},
    time::timeout,
};

const TIMEOUT: Duration = Duration::from_secs(20);

fn watch_line(on: bool) -> String {
    format!("{}\n", json!({ "id": 0, "do": "watch", "args": { "on": on } }))
}

type Waiting = Rc<RefCell<HashMap<u64, oneshot::Sender<Result<Value>>>>>;

struct Running {
    requests: mpsc::UnboundedSender<String>,
    kill: mpsc::UnboundedSender<()>,
    waiting: Waiting,
}

type OnTakeover = Rc<RefCell<Option<Box<dyn Fn(&str)>>>>;

pub struct Driver {
    program: PathBuf,
    args: Vec<String>,
    running: RefCell<Option<Rc<Running>>>,
    next: Cell<u64>,
    watching: Cell<bool>,
    on_takeover: OnTakeover,
}

impl Driver {
    pub fn new(program: impl Into<PathBuf>, args: &[&str]) -> Self {
        Self {
            program: program.into(),
            args: args.iter().map(|a| (*a).to_owned()).collect(),
            running: RefCell::new(None),
            next: Cell::new(1),
            watching: Cell::new(false),
            on_takeover: Rc::default(),
        }
    }

    /// Calls back with "mouse" or "window" when the user takes over during a task.
    pub fn on_takeover(&self, callback: impl Fn(&str) + 'static) {
        self.on_takeover.replace(Some(Box::new(callback)));
    }

    /// A task runs (true), or nothing may be clicked or typed (false). It does not wait.
    pub fn watch(&self, on: bool) {
        if self.watching.replace(on) == on {
            return;
        }
        if let Some(running) = &*self.running.borrow() {
            let _ = running.requests.send(watch_line(on));
        }
    }

    fn start(&self) -> Result<Rc<Running>> {
        let mut command = Command::new(&self.program);
        command.args(&self.args).stdin(Stdio::piped()).stdout(Stdio::piped()).kill_on_drop(true);
        #[cfg(windows)]
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        let mut child = command.spawn().map_err(|e| Error::new(format!("The driver did not start: {e}")))?;
        let mut stdin = child.stdin.take().expect("a pipe");
        let mut answers = BufReader::new(child.stdout.take().expect("a pipe")).lines();
        let (requests, mut to_send) = mpsc::unbounded_channel::<String>();
        let (kill, mut killed) = mpsc::unbounded_channel();
        if self.watching.get() {
            let _ = requests.send(watch_line(true)); // It starts in the middle of a task.
        }
        let on_takeover = self.on_takeover.clone();
        let waiting = Waiting::default();
        let answered = waiting.clone();
        rt::spawn(async move {
            // Reading and writing do not wait for each other.
            let read = async {
                while let Ok(Some(line)) = answers.next_line().await {
                    let Ok(mut answer) = serde_json::from_str::<Value>(&line) else { continue };
                    if answer["event"] == "takeover" {
                        if let Some(callback) = &*on_takeover.borrow() {
                            callback(answer["what"].as_str().unwrap_or_default());
                        }
                        continue;
                    }
                    let Some(reply) = answer["id"].as_u64().and_then(|id| answered.borrow_mut().remove(&id)) else { continue };
                    let _ = reply.send(if answer["ok"] == true {
                        Ok(answer["result"].take())
                    } else {
                        Err(Error::new(answer["error"].as_str().unwrap_or("The driver failed.")))
                    });
                }
            };
            let write = async {
                while let Some(line) = to_send.recv().await {
                    if stdin.write_all(line.as_bytes()).await.is_err() || stdin.flush().await.is_err() {
                        std::future::pending::<()>().await; // The end of the answers reports it.
                    }
                }
            };
            let stopped = select! {
                () = read => false,
                () = write => true,
                Some(()) = killed.recv() => false, // None only means that nobody needs the driver any more, and then it ends by itself.
            };
            drop(stdin); // The driver ends when its input ends.
            if !stopped || timeout(Duration::from_secs(2), child.wait()).await.is_err() {
                let _ = child.kill().await;
            }
            for (_, reply) in answered.borrow_mut().drain() {
                let _ = reply.send(Err(Error::new("The driver stopped. Try again.")));
            }
        });
        Ok(Rc::new(Running { requests, kill, waiting }))
    }

    pub async fn call(&self, name: &str, args: Value) -> Result<Value> {
        let id = self.next.replace(self.next.get() + 1);
        let request = format!("{}\n", json!({ "id": id, "do": name, "args": args }));
        let running = {
            let mut running = self.running.borrow_mut();
            running.take_if(|r| r.requests.is_closed());
            match &*running {
                Some(running) => running.clone(),
                None => running.insert(self.start()?).clone(),
            }
        };
        let (reply, mut answer) = oneshot::channel();
        running.waiting.borrow_mut().insert(id, reply);
        let lost = || Error::new("The driver stopped. Try again.");
        if running.requests.send(request).is_err() {
            return Err(lost());
        }
        if let Ok(answer) = timeout(TIMEOUT, &mut answer).await {
            return answer.map_err(|_| lost())?;
        }
        // A driver that hangs is useless, so stop it. The next call starts a new one.
        let _ = running.kill.send(());
        answer.await.map_err(|_| lost())?
    }

    pub fn stop(&self) {
        self.running.borrow_mut().take();
    }
}

impl Keys for Driver {
    fn field(&self) -> LocalBoxFuture<'_, Result<Field>> {
        Box::pin(async {
            let field = self.call("field", json!({})).await?;
            Ok::<_, Error>(serde_json::from_value(field)?)
        })
    }

    fn insert<'a>(&'a self, field: &'a Field, text: &'a str) -> LocalBoxFuture<'a, Result<()>> {
        Box::pin(async move { self.call("dictate", json!({ "window": field.window, "field": field.field, "text": text })).await.map(drop) })
    }

    /// Also without a task: `watch` only tells the driver about a change.
    fn halt(&self) {
        if let Some(running) = &*self.running.borrow() {
            let _ = running.requests.send(watch_line(false));
        }
    }
}
