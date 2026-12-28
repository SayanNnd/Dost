//! What the other devices see of the work here: the words of a task and how it goes. Never what Dost read, typed, asked or answered.
use std::{cell::RefCell, collections::BTreeSet};

use serde_json::{Value, json};

use super::{Devices, Kind, Thing};
use crate::{
    agent::session::Waits,
    engine::Event,
    rt::{now_ms, unique},
};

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

/// What `Kind::Task` holds.
pub fn body(text: &str, state: &str, over: bool, at: i64) -> Value {
    let text: String = text.chars().take(200).collect();
    json!({ "text": text, "state": state, "over": over, "at": at })
}

type Tell = dyn Fn(&str, Option<Value>);

/// Makes tasks from what the engine shows. `tell(id, body)` gets each change, and None when a task is not there any more.
pub struct Tasks {
    tell: Box<Tell>,
    open: RefCell<Option<Open>>,
    /// The tasks that wait for their turn.
    waits: RefCell<BTreeSet<String>>,
    /// A number of a waiting task counts only for one start of Dost.
    run: String,
}

impl Tasks {
    pub fn new(tell: impl Fn(&str, Option<Value>) + 'static) -> Self {
        Self { tell: Box::new(tell), open: RefCell::default(), waits: RefCell::default(), run: unique() }
    }

    fn put(&self, id: &str, text: &str, state: &str, over: bool) {
        (self.tell)(id, Some(body(text, state, over, now_ms())));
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
                self.put(&task.id, &task.text, state, over);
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
                    self.put(&task.id, &task.text, task.state, false);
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
                self.put(&id, &task.task, "waits", false);
            }
            now.insert(id);
        }
        for id in self.waits.replace(now.clone()).difference(&now) {
            (self.tell)(id, None);
        }
    }
}

/// Dost ended in the middle of these tasks. `job-` is for the jobs in the background: they go on after a start.
pub fn stopped(devices: &Devices) {
    let me = devices.me().map(|me| me.id).unwrap_or_default();
    for task in devices.list(Kind::Task).iter().filter(|task| task.home == me && task.body["over"] != true && !task.id.starts_with("job-")) {
        let _ = devices.put(Kind::Task, &task.id, body(task.body["text"].as_str().unwrap_or_default(), "stopped", true, now_ms()));
    }
}

/// The tasks of the other devices, the newest first.
pub fn others(devices: &Devices) -> Value {
    let mut all = devices.list(Kind::Task);
    all.retain(|task| devices.is_other(&task.home));
    all.sort_by_key(|task| (task.body["over"] == true, std::cmp::Reverse(task.body["at"].as_i64())));
    let show = |task: &Thing| {
        let mut one = task.body.clone();
        one["device"] = devices.name(&task.home).into();
        one
    };
    Value::Array(all.iter().map(show).collect())
}
