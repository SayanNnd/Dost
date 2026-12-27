//! Sync on a computer: the file with the copy of this device, and what the other devices see of the work here.
use std::{
    cell::RefCell,
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
};

use base64::{Engine, prelude::BASE64_STANDARD};
use dost_core::{
    Error, Result,
    agent::session::Waits,
    engine::Event,
    rt::{now_ms, unique},
    sync::{Devices, Disk, Kind, Saved, Thing},
};
use serde_json::{Value, json};

use crate::store::{Vault, put};

/// The copy of this device. The keys in it are locked like the API key.
pub struct SyncFile {
    file: PathBuf,
    vault: Option<Box<dyn Vault>>,
}

impl SyncFile {
    pub fn new(folder: &Path, vault: Option<Box<dyn Vault>>) -> Self {
        Self { file: folder.join("sync.json"), vault }
    }
}

impl Disk for SyncFile {
    fn load(&self) -> Saved {
        let mut saved: Saved = fs::read(&self.file).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
        if let Some(vault) = &self.vault {
            saved.keys = BASE64_STANDARD.decode(&saved.keys).ok().and_then(|keys| vault.open(&keys)).unwrap_or_default();
        }
        saved
    }

    fn save(&self, saved: &Saved) -> Result<()> {
        let mut all = serde_json::to_value(saved)?;
        if let Some(vault) = self.vault.as_ref().filter(|_| !saved.keys.is_empty()) {
            all["keys"] =
                BASE64_STANDARD.encode(vault.lock(&saved.keys).ok_or_else(|| Error::new("Windows could not encrypt the keys for your devices."))?).into();
        }
        put(&self.file, &all).map_err(|e| Error::new(format!("Dost could not save what your devices share: {e}")))
    }
}

/// The request that Dost works on now.
struct Open {
    id: String,
    text: String,
    state: &'static str,
    /// Dost used a tool for it. A question without one is no task, and stays here.
    works: bool,
    /// The hands of Dost stopped before the answer.
    halted: bool,
}

/// Tells the other devices how the tasks here go. They only look: nothing comes back this way.
/// It gives the words of the task, and never what Dost read, typed, asked or answered.
pub struct Board {
    devices: Rc<Devices>,
    open: RefCell<Option<Open>>,
    /// The tasks and jobs that wait or work now.
    waits: RefCell<BTreeSet<String>>,
    jobs: RefCell<BTreeSet<String>>,
    /// A number of a waiting task counts only for one start of Dost.
    run: String,
}

impl Board {
    pub fn new(devices: Rc<Devices>) -> Self {
        let board = Self { devices, open: RefCell::default(), waits: RefCell::default(), jobs: RefCell::default(), run: unique() };
        // Dost ended in the middle of these.
        let me = board.devices.me().map(|me| me.id).unwrap_or_default();
        for task in board.devices.list(Kind::Task).iter().filter(|task| task.home == me && task.body["over"] != true && !task.id.starts_with("job-")) {
            board.put(&task.id, task.body["text"].as_str().unwrap_or_default(), "stopped", true, now_ms());
        }
        board
    }

    fn put(&self, id: &str, text: &str, state: &str, over: bool, at: i64) {
        let text: String = text.chars().take(200).collect();
        // A task that nobody else sees is no reason to stop the work here.
        let _ = self.devices.put(Kind::Task, id, json!({ "text": text, "state": state, "over": over, "at": at }));
    }

    fn change(&self, state: &'static str) {
        let mut open = self.open.borrow_mut();
        let Some(task) = open.as_mut() else { return };
        let over = state == "ended";
        let state = if over && (task.halted || task.state == "paused") { "stopped" } else { state };
        task.halted = false;
        if task.state != state {
            task.state = state;
            if task.works {
                self.put(&task.id, &task.text, state, over, now_ms());
            }
        }
        if over {
            *open = None;
        }
    }

    pub fn see(&self, event: &Event) {
        match event {
            // Words that come while a task is open belong to it.
            Event::User(text) => {
                self.open.borrow_mut().get_or_insert_with(|| Open {
                    id: format!("run-{}", unique()),
                    text: text.clone(),
                    state: "working",
                    works: false,
                    halted: false,
                });
            }
            Event::Step(_) => {
                if let Some(task) = self.open.borrow_mut().as_mut().filter(|task| !task.works) {
                    task.works = true;
                    self.put(&task.id, &task.text, task.state, false, now_ms());
                }
            }
            // It can go on: after a pause, or with a correction.
            Event::Halt => {
                if let Some(task) = self.open.borrow_mut().as_mut() {
                    task.halted = true;
                }
            }
            // Never "done": only the user can say that.
            Event::State("idle") => self.change("ended"),
            Event::State("asking") => self.change("asks"),
            Event::State("paused") => self.change("paused"),
            Event::State(_) => self.change("working"),
            Event::List(list) => self.list(list),
            _ => {}
        }
    }

    fn list(&self, list: &[Waits]) {
        let mut now = BTreeSet::new();
        for task in list {
            let id = format!("wait-{}-{}", self.run, task.id);
            if !self.waits.borrow().contains(&id) {
                self.put(&id, &task.task, "waits", false, now_ms());
            }
            now.insert(id);
        }
        for id in self.waits.replace(now.clone()).difference(&now) {
            let _ = self.devices.remove(Kind::Task, id);
        }
    }

    /// `jobs` is the list of the jobs in the background, as the Work page gets it.
    pub fn jobs(&self, jobs: &Value) {
        let me = self.devices.me().map(|me| me.id).unwrap_or_default();
        let mut now = BTreeSet::new();
        for job in jobs.as_array().into_iter().flatten() {
            let (Some(id), Some(text)) = (job["id"].as_str(), job["request"].as_str()) else { continue };
            let (state, over) = match job["stage"].as_str().unwrap_or_default() {
                "waiting" => ("waits", false),
                "working" => ("working", false),
                "done" => ("ready", true),
                "failed" => ("failed", true),
                _ => ("stopped", true),
            };
            // Two devices can start a job in the same moment.
            let id = format!("job-{me}-{id}");
            let at = ["ended", "began", "at"].iter().filter_map(|key| job[key].as_i64()).find(|at| *at > 0).unwrap_or_default();
            self.put(&id, text, state, over, at);
            now.insert(id);
        }
        for id in self.jobs.replace(now.clone()).difference(&now) {
            let _ = self.devices.remove(Kind::Task, id);
        }
    }

    /// The tasks of the other devices, the newest first.
    pub fn others(&self) -> Value {
        let mut all = self.devices.list(Kind::Task);
        all.retain(|task| self.devices.is_other(&task.home));
        all.sort_by_key(|task| (task.body["over"] == true, std::cmp::Reverse(task.body["at"].as_i64())));
        let show = |task: &Thing| {
            let mut one = task.body.clone();
            one["device"] = self.devices.name(&task.home).into();
            one
        };
        Value::Array(all.iter().map(show).collect())
    }
}
