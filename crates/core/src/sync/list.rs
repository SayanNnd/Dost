//! The reminders and saved tasks of all devices. `Later` changes its list as always, and this file shares the difference.
use std::rc::Rc;

use serde_json::{Value, json};

use super::{Devices, Kind, Thing};
use crate::{
    LocalBoxFuture, Result,
    later::{Store, Task},
};

/// The list on the disk. What changes in it goes to the other devices too.
pub struct SharedList<S> {
    inner: S,
    devices: Rc<Devices>,
}

fn body(task: &Task) -> Value {
    json!({ "task": task.task, "at": task.at, "repeat": task.repeat, "remind": task.remind })
}

/// A shared thing as a task here. Only the device that saved a task can start it. The others remind the user of it.
fn task(devices: &Devices, thing: &Thing) -> Option<Task> {
    let mut given = thing.body.clone();
    given["id"] = thing.id.as_str().into();
    let task: Task = serde_json::from_value(given).ok()?;
    let mine = devices.me().is_some_and(|me| me.id == thing.home);
    Some(Task { on: if mine || task.remind { String::new() } else { devices.name(&thing.home) }, ..task })
}

impl<S: Store> SharedList<S> {
    pub fn new(inner: S, devices: Rc<Devices>) -> Self {
        Self { inner, devices }
    }
}

impl<S: Store> Store for SharedList<S> {
    fn load(&self) -> LocalBoxFuture<'_, Result<Vec<Task>>> {
        self.inner.load()
    }

    fn save(&self, list: Vec<Task>) -> LocalBoxFuture<'_, Result<()>> {
        Box::pin(async move {
            let old = self.inner.load().await?;
            // First the list that Dost works with. When Dost ends between the two, `meet` shares it at the next start.
            self.inner.save(list.clone()).await?;
            share(&self.devices, &old, &list)
        })
    }
}

/// The user changed the list from `old` to `new`.
pub fn share(devices: &Devices, old: &[Task], new: &[Task]) -> Result<()> {
    for task in old.iter().filter(|old| !new.iter().any(|new| new.id == old.id)) {
        devices.remove(Kind::Reminder, &task.id)?;
    }
    // Only what changed here: a task that came from another device can have a newer version on its way to this list.
    for task in new.iter().filter(|new| !old.contains(new)) {
        devices.put(Kind::Reminder, &task.id, body(task))?;
    }
    Ok(())
}

/// The list after news from another device: a new task, another time, or a task that is over.
pub fn apply(devices: &Devices, mut list: Vec<Task>, news: &[Thing]) -> Vec<Task> {
    for thing in news.iter().filter(|thing| thing.kind == Kind::Reminder) {
        list.retain(|task| task.id != thing.id);
        if !thing.gone {
            list.extend(task(devices, thing));
        }
    }
    list
}

/// Brings the list and the shared copy together: when the link begins, and when Dost starts again after a sudden end.
pub fn meet(devices: &Devices, list: Vec<Task>) -> Result<Vec<Task>> {
    if !devices.on() {
        return Ok(list);
    }
    let shared = devices.all.borrow().things.values().map(|kept| kept.thing.clone()).filter(|thing| thing.kind == Kind::Reminder).collect::<Vec<_>>();
    for task in &list {
        let known = shared.iter().find(|thing| thing.id == task.id);
        // The later time is the right one: it only goes on when the user has answered.
        if known.is_none_or(|known| known.body["at"].as_i64().is_some_and(|at| at < task.at)) {
            devices.put(Kind::Reminder, &task.id, body(task))?;
        }
    }
    let shared = devices.all.borrow().things.values().map(|kept| kept.thing.clone()).collect::<Vec<_>>();
    Ok(apply(devices, list, &shared))
}
