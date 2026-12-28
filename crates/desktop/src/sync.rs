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
    engine::Event,
    sync::{
        Devices, Disk, Kind, Saved,
        board::{self, Tasks},
    },
};
use serde_json::Value;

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
                BASE64_STANDARD.encode(vault.lock(&saved.keys).ok_or_else(|| Error::new("Dost could not encrypt the keys for your devices."))?).into();
        }
        put(&self.file, &all).map_err(|e| Error::new(format!("Dost could not save what your devices share: {e}")))
    }
}

/// Tells the other devices how the tasks here go. They only look: nothing comes back this way.
pub struct Board {
    devices: Rc<Devices>,
    tasks: Tasks,
    /// The jobs in the background.
    jobs: RefCell<BTreeSet<String>>,
}

impl Board {
    pub fn new(devices: Rc<Devices>) -> Self {
        board::stopped(&devices);
        let shared = devices.clone();
        let tasks = Tasks::new(move |id, body| {
            // A task that nobody else sees is no reason to stop the work here.
            let _ = match body {
                Some(body) => shared.put(Kind::Task, id, body),
                None => shared.remove(Kind::Task, id),
            };
        });
        Self { devices, tasks, jobs: RefCell::default() }
    }

    pub fn see(&self, event: &Event) {
        self.tasks.see(event);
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
            let _ = self.devices.put(Kind::Task, &id, board::body(text, state, over, at));
            now.insert(id);
        }
        for id in self.jobs.replace(now.clone()).difference(&now) {
            let _ = self.devices.remove(Kind::Task, id);
        }
    }

    /// The tasks of the other devices, the newest first.
    pub fn others(&self) -> Value {
        board::others(&self.devices)
    }
}
