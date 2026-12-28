//! Tasks for later. The app gives a store, so the desktop and the browser can keep them in their own way.
use std::fmt;

use chrono::{DateTime, Days, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta, TimeZone};
use serde::{Deserialize, Serialize};
use tokio::sync::{Mutex, Notify};

use crate::{Error, LocalBoxFuture, Result};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Repeat {
    #[default]
    None,
    Daily,
    Weekly,
}

impl Repeat {
    fn days(self) -> Option<Days> {
        match self {
            Self::None => None,
            Self::Daily => Some(Days::new(1)),
            Self::Weekly => Some(Days::new(7)),
        }
    }
}

impl fmt::Display for Repeat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::None => "none",
            Self::Daily => "daily",
            Self::Weekly => "weekly",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Task {
    pub id: String,
    pub task: String,
    /// Milliseconds since 1970.
    pub at: i64,
    #[serde(default)]
    pub repeat: Repeat,
    /// Dost only says it at its time. It does not offer to do it.
    #[serde(default)]
    pub remind: bool,
    /// The name of the other device that can start it. Empty when it is a task of this one.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub on: String,
}

pub trait Store {
    fn load(&self) -> LocalBoxFuture<'_, Result<Vec<Task>>>;
    fn save(&self, list: Vec<Task>) -> LocalBoxFuture<'_, Result<()>>;
}

pub struct Later {
    /// The lock keeps two changes from mixing.
    store: Mutex<Box<dyn Store>>,
    changed: Notify,
}

impl Later {
    pub fn new(store: impl Store + 'static) -> Self {
        Self { store: Mutex::new(Box::new(store)), changed: Notify::new() }
    }

    pub async fn list(&self) -> Result<Vec<Task>> {
        sorted(&**self.store.lock().await).await
    }

    pub async fn add(&self, task: &str, at: &str, repeat: Option<&str>, now: i64) -> Result<Task> {
        self.plan(task, at, repeat, false, now).await
    }

    /// The same for something that Dost only says at its time.
    pub async fn add_reminder(&self, what: &str, at: &str, repeat: Option<&str>, now: i64) -> Result<Task> {
        self.plan(what, at, repeat, true, now).await
    }

    async fn plan(&self, task: &str, at: &str, repeat: Option<&str>, remind: bool, now: i64) -> Result<Task> {
        let at = parse(at).ok_or_else(|| Error::new("The time is not valid. Use the form 2026-12-26T18:30."))?;
        if at <= now {
            return Err(Error::new("That time is in the past. Ask the user for a new time."));
        }
        let repeat = match repeat {
            None | Some("none") => Repeat::None,
            Some("daily") => Repeat::Daily,
            Some("weekly") => Repeat::Weekly,
            Some(_) => return Err(Error::new("repeat must be none, daily or weekly.")),
        };
        self.keep(task, at, repeat, remind).await
    }

    /// "Baad mein": this time of the reminder is over, and the same words come again at `at`.
    pub async fn snooze(&self, task: &Task, at: i64, now: i64) -> Result<()> {
        self.settle(task, now).await?;
        self.remind(&task.task, at).await.map(drop)
    }

    /// A reminder at `at`, in milliseconds. Nothing starts when its time comes.
    pub async fn remind(&self, what: &str, at: i64) -> Result<Task> {
        self.keep(what, at, Repeat::None, true).await
    }

    async fn keep(&self, task: &str, at: i64, repeat: Repeat, remind: bool) -> Result<Task> {
        let mut id = uuid::Uuid::new_v4().simple().to_string();
        id.truncate(8);
        let item = Task { id, task: task.to_owned(), at, repeat, remind, on: String::new() };
        let store = self.store.lock().await;
        let mut all = sorted(&**store).await?;
        all.push(item.clone());
        store.save(all).await?;
        Ok(item)
    }

    pub async fn remove(&self, id: &str) -> Result<()> {
        let store = self.store.lock().await;
        let mut all = sorted(&**store).await?;
        let before = all.len();
        all.retain(|t| t.id != id);
        if all.len() == before {
            return Err(Error::new("There is no saved task with that id."));
        }
        store.save(all).await?;
        self.changed.notify_waiters();
        Ok(())
    }

    /// Changes the whole list at once: what another device of the user knows comes in here.
    pub async fn set(&self, change: impl FnOnce(Vec<Task>) -> Result<Vec<Task>>) -> Result<()> {
        let store = self.store.lock().await;
        let old = store.load().await?;
        let new = change(old.clone())?;
        if new != old {
            store.save(new).await?;
            self.changed.notify_waiters();
        }
        Ok(())
    }

    /// Something outside this program changed the list.
    pub fn look(&self) {
        self.changed.notify_waiters();
    }

    /// Waits until this occurrence is not in the list any more: the user took it away, or answered on another device.
    pub async fn gone(&self, task: &Task) {
        loop {
            let changed = self.changed.notified();
            if self.list().await.is_ok_and(|all| !all.iter().any(|t| t.id == task.id && t.at == task.at)) {
                return;
            }
            changed.await;
        }
    }

    /// The tasks whose time has come. They stay saved until `settle`, so a task that nobody answered comes again after a restart.
    pub async fn due(&self, now: i64) -> Result<Vec<Task>> {
        Ok(self.list().await?.into_iter().filter(|t| t.at <= now).collect())
    }

    /// The user has answered. Removes this occurrence, or moves a repeating task to its next time.
    pub async fn settle(&self, task: &Task, now: i64) -> Result<()> {
        let next = || {
            let step = task.repeat.days()?;
            let mut next = local(task.at).naive_local();
            while to_ms(next)? <= now {
                next = next.checked_add_days(step)?; // The clock on the wall stays the same.
            }
            Some(Task { at: to_ms(next)?, ..task.clone() })
        };
        let store = self.store.lock().await;
        let mut all = sorted(&**store).await?;
        // The user can remove it while the question is open. Then it does not come back.
        let Some(place) = all.iter().position(|t| t.id == task.id && t.at == task.at) else { return Ok(()) };
        all.remove(place);
        all.extend(next());
        store.save(all).await
    }
}

async fn sorted(store: &dyn Store) -> Result<Vec<Task>> {
    let mut all = store.load().await?;
    all.sort_by_key(|t| t.at);
    Ok(all)
}

pub fn local(ms: i64) -> DateTime<Local> {
    Local.timestamp_millis_opt(ms).single().unwrap_or_default()
}

/// For a day without a time.
const MORNING: NaiveTime = NaiveTime::from_hms_opt(9, 0, 0).unwrap();

/// The day before `due` at 9:00. When that is over, one minute from `now`.
pub fn day_before(due: NaiveDate, now: i64) -> i64 {
    let planned = due.pred_opt().and_then(|day| to_ms(day.and_time(MORNING)));
    planned.filter(|at| *at > now).unwrap_or(now + 60_000)
}

/// A time that daylight saving skips moves one hour on.
fn to_ms(time: NaiveDateTime) -> Option<i64> {
    let found = Local.from_local_datetime(&time).earliest().or_else(|| Local.from_local_datetime(&(time + TimeDelta::hours(1))).earliest());
    found.map(|t| t.timestamp_millis())
}

/// A date and time without a zone is local. A date alone means that morning at 9:00.
fn parse(text: &str) -> Option<i64> {
    let text = text.trim();
    if let Ok(date) = NaiveDate::parse_from_str(text, "%Y-%m-%d") {
        return to_ms(date.and_time(MORNING));
    }
    if let Some(time) =
        ["%Y-%m-%dT%H:%M", "%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%d %H:%M", "%Y-%m-%d %H:%M:%S%.f"].iter().find_map(|f| NaiveDateTime::parse_from_str(text, f).ok())
    {
        return to_ms(time);
    }
    let zoned = text.strip_suffix(['Z', 'z']).map(|t| format!("{t}+00:00"));
    let zoned = zoned.as_deref().unwrap_or(text);
    ["%Y-%m-%dT%H:%M%:z", "%Y-%m-%dT%H:%M:%S%.f%:z"].iter().find_map(|f| DateTime::parse_from_str(zoned, f).ok()).map(|t| t.timestamp_millis())
}
