//! Sync between the devices of one user: the chats, the reminders, and how tasks go. It is off until the user links a second device.
//!
//! What it promises:
//! - Each device works on its own copy, also without the internet. Later the copies become one: see `things::merge`.
//! - Sync brings only knowledge. Nothing in here starts a task, sends something or answers a question of Dost. A task belongs to the device
//!   where it began, and a yes counts only there.
//! - The server cannot read anything: see `seal`. It keeps closed letters in an order, and it knows which devices belong together.
//! - No key, no private field, no picture and no recording goes in. The parts of Dost that share something leave them out.
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, HashMap},
    time::Duration,
};

use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::{Mutex, Notify};
use url::{Host, Url};

pub mod board;
#[cfg(any(target_arch = "wasm32", test))]
mod browser_lock;
pub mod list;
#[cfg(not(target_arch = "wasm32"))]
mod native_lock;
mod seal;
mod things;

use seal::{Secret, Ticket};
pub use things::{Kind, Thing, merge};

use crate::{
    Error, Result, Signal,
    agent::web::is_public_ip,
    rt::{ms, now_ms, sleep, unique, within},
    sarvam::http::client,
};

/// How often a device looks for news. A change here goes out at once.
const LOOK: Duration = Duration::from_secs(5);
/// The longest time between two tries when the server is away.
const REST: Duration = Duration::from_secs(120);
const PATIENCE: Duration = Duration::from_secs(20);
/// A closed letter above this stays on this device. It is a chat with more than 80,000 words.
const LARGEST: usize = 700_000;
/// The most that goes out in one request.
const PARCEL: usize = 4_000_000;
/// The exchanges of one round. What is left waits for the next round.
const EXCHANGES: usize = 30;
/// How long the others see a task that is over.
const OLD_TASK_MS: i64 = 24 * 3600 * 1000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Device {
    pub id: String,
    pub name: String,
}

/// A thing, and what this device knows about the copy at the server.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Kept {
    thing: Thing,
    /// The number of the last version at the server that this device knows. 0 when there is none.
    rev: u64,
    /// The server does not have this version yet.
    new: bool,
}

/// All that a device keeps about sync.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    pub server: String,
    /// This device, or None when it is not linked.
    pub me: Option<Device>,
    pub others: Vec<Device>,
    /// The secret of the account and the token of this device. The disk locks this part.
    pub keys: String,
    clock: u64,
    since: u64,
    things: BTreeMap<String, Kept>,
    /// Chats that an unlink took away here. The page has its own copy of them, and it did not say yet that they are gone.
    left: Vec<String>,
    /// The last account, and the number of this device in it. After a new link to the same account, what began here still belongs here.
    before: Option<(String, String)>,
}

pub trait Disk {
    fn load(&self) -> Saved;
    fn save(&self, saved: &Saved) -> Result<()>;
}

/// What the app hears.
#[derive(Debug, Clone, PartialEq)]
pub enum News {
    /// These things changed on another device.
    Things(Vec<Thing>),
    /// The devices are other ones now, or the way to the server is.
    State,
    /// The link of this device ended. These things came from the others, and are not here any more.
    Unlinked(Vec<Thing>),
}

struct Keys {
    secret: Secret,
    token: String,
}

/// The devices of the user, seen from this one.
pub struct Devices {
    disk: Box<dyn Disk>,
    tell: Box<dyn Fn(News)>,
    all: RefCell<Saved>,
    /// What went wrong the last time, for the user. Empty when all is well.
    problem: RefCell<String>,
    /// The time of the last good exchange.
    at: Cell<i64>,
    /// This device has a place for chats.
    chats: bool,
    /// Two exchanges at the same time would send the same things.
    one: Mutex<()>,
    wake: Notify,
    closed: Signal,
}

enum Failed {
    /// No answer, or one that says "later".
    Away,
    /// The server does not know this device any more.
    Unlinked,
    No(Error),
}

/// What one answer of the server brought.
#[derive(Default)]
struct Taken {
    things: Vec<Thing>,
    devices: bool,
    more: bool,
}

/// Only an encrypted way, or a server on this computer or in the home network, for a test.
fn check_server(server: &str) -> Result<String> {
    let bad = || Error::new("The address of the server must begin with https://");
    let url = Url::parse(server.trim()).map_err(|_| bad())?;
    let near = match url.host() {
        Some(Host::Ipv4(ip)) => !is_public_ip(ip.into()),
        Some(Host::Ipv6(ip)) => ip.is_loopback(),
        Some(Host::Domain(name)) => name == "localhost",
        None => false,
    };
    if url.scheme() == "https" || (url.scheme() == "http" && near) { Ok(url.as_str().trim_end_matches('/').to_owned()) } else { Err(bad()) }
}

fn check_name(name: &str) -> String {
    let name: String = name.chars().filter(|c| !c.is_control()).take(40).collect();
    if name.trim().is_empty() { "A device".into() } else { name.trim().to_owned() }
}

/// The server must not know what a user calls a device, so a name is a letter too.
fn name_place(device: &str) -> String {
    format!("device {device}")
}

fn keys_of(all: &Saved) -> Option<Keys> {
    let (secret, token) = all.keys.split_once(' ')?;
    Some(Keys { secret: Secret::read(secret)?, token: token.to_owned() })
}

impl Devices {
    pub fn new(disk: impl Disk + 'static, tell: impl Fn(News) + 'static) -> Self {
        let mut all = disk.load();
        if keys_of(&all).is_none() {
            // The file came from another computer or user, and the lock does not open here. The user links this device again.
            all = Saved { server: all.server, left: all.left, before: all.before, ..Saved::default() };
        }
        Self {
            disk: Box::new(disk),
            tell: Box::new(tell),
            all: RefCell::new(all),
            problem: RefCell::default(),
            at: Cell::default(),
            chats: true,
            one: Mutex::default(),
            wake: Notify::new(),
            closed: Signal::new(),
        }
    }

    /// For the extension: it shows no chats, and Chrome gives it little room.
    pub fn without_chats(mut self) -> Self {
        self.chats = false;
        self
    }

    pub fn on(&self) -> bool {
        self.all.borrow().me.is_some()
    }

    pub fn me(&self) -> Option<Device> {
        self.all.borrow().me.clone()
    }

    pub fn is_other(&self, id: &str) -> bool {
        self.all.borrow().others.iter().any(|device| device.id == id)
    }

    /// What the user calls a device.
    pub fn name(&self, id: &str) -> String {
        let all = self.all.borrow();
        all.me
            .iter()
            .chain(&all.others)
            .find(|device| device.id == id)
            .map_or_else(|| "A device that is not linked any more".into(), |device| device.name.clone())
    }

    /// For the settings page.
    pub fn state(&self) -> Value {
        let all = self.all.borrow();
        let waiting = all.things.values().filter(|kept| kept.new).count();
        json!({ "server": all.server, "me": all.me, "others": all.others, "problem": *self.problem.borrow(), "at": self.at.get(), "waiting": waiting })
    }

    fn keys(&self) -> Result<Keys> {
        keys_of(&self.all.borrow()).ok_or_else(|| Error::new("This device is not linked."))
    }

    // ---------------------------------------------------------------- the copy on this device

    /// Everything of one kind that is not deleted.
    pub fn list(&self, kind: Kind) -> Vec<Thing> {
        self.all.borrow().things.values().map(|kept| &kept.thing).filter(|thing| thing.kind == kind && !thing.gone).cloned().collect()
    }

    /// All chats for a page that opens, also the deleted ones: the page has its own copy, and it can have missed the news.
    pub fn chats_for_page(&self) -> Vec<Thing> {
        let all = self.all.borrow();
        let mut chats: Vec<_> = all.things.values().map(|kept| &kept.thing).filter(|thing| thing.kind == Kind::Chat).cloned().collect();
        for id in all.left.iter().filter(|id| !all.things.contains_key(*id)) {
            chats.push(Thing { id: id.clone(), kind: Kind::Chat, home: String::new(), clock: 0, by: String::new(), gone: true, body: Value::Null });
        }
        chats
    }

    /// The page does not have these chats any more.
    pub fn page_forgot(&self, ids: &[&str]) -> Result<()> {
        let all = &mut *self.all.borrow_mut();
        let known = all.left.len();
        all.left.retain(|id| !ids.contains(&id.as_str()));
        if all.left.len() == known { Ok(()) } else { self.disk.save(all) }
    }

    fn change(&self, kind: Kind, id: &str, body: Option<Value>) -> Result<()> {
        let all = &mut *self.all.borrow_mut();
        let Some(me) = all.me.as_ref().map(|me| me.id.clone()) else { return Ok(()) };
        let old = all.things.get(id);
        let same = match (old, &body) {
            (None, body) => body.is_none(),
            // A deleted thing does not come back.
            (Some(old), body) => old.thing.gone || old.thing.kind != kind || body.as_ref() == Some(&old.thing.body),
        };
        let (home, rev) = old.map_or_else(|| (me.clone(), 0), |old| (old.thing.home.clone(), old.rev));
        // Only its own device knows how a task goes.
        if same || (kind == Kind::Task && all.others.iter().any(|device| device.id == home)) {
            return Ok(());
        }
        all.clock += 1;
        let thing = Thing { id: id.to_owned(), kind, home, clock: all.clock, by: me, gone: body.is_none(), body: body.unwrap_or_default() };
        all.things.insert(id.to_owned(), Kept { thing, rev, new: true });
        // How a task goes changes often, and nobody misses it after a crash.
        if kind != Kind::Task {
            self.disk.save(all)?;
        }
        self.wake.notify_one();
        Ok(())
    }

    /// The user changed something here. It is on the disk when this returns, and it goes to the others when there is a way.
    pub fn put(&self, kind: Kind, id: &str, body: Value) -> Result<()> {
        self.change(kind, id, Some(body))
    }

    pub fn remove(&self, kind: Kind, id: &str) -> Result<()> {
        self.change(kind, id, None)
    }

    // ---------------------------------------------------------------- the exchange

    async fn ask(&self, method: Method, path: &str, body: Value, token: &str) -> Result<Value, Failed> {
        let server = self.all.borrow().server.clone();
        let mut request = client().request(method, format!("{server}{path}")).header("content-type", "application/json").body(body.to_string());
        if !token.is_empty() {
            request = request.header("authorization", format!("Bearer {token}"));
        }
        let work = async {
            let response = request.send().await.ok()?;
            let status = response.status().as_u16();
            Some((status, response.bytes().await.ok()?))
        };
        let Some(Some((status, bytes))) = within(PATIENCE, work).await else { return Err(Failed::Away) };
        let body: Value = serde_json::from_slice(&bytes).unwrap_or_default();
        match status {
            200..=299 => Ok(body),
            401 => Err(Failed::Unlinked),
            429 | 500..=599 => Err(Failed::Away),
            _ => Err(Failed::No(Error::new(body["problem"].as_str().map_or_else(|| format!("The server answered with the error {status}."), str::to_owned)))),
        }
    }

    /// The same for something that the user waits for.
    async fn now(&self, method: Method, path: &str, body: Value, token: &str) -> Result<Value> {
        self.ask(method, path, body, token).await.map_err(|failed| match failed {
            Failed::Away => Error::new("Dost cannot reach the server for your devices. Try again later."),
            Failed::Unlinked => Error::new("This device is not linked any more."),
            Failed::No(error) => error,
        })
    }

    /// Sends what is new here, and takes what is new there. Each part of it can happen twice without a difference.
    pub async fn round(&self) -> Result<()> {
        let _one = self.one.lock().await;
        let Ok(keys) = self.keys() else { return Ok(()) };
        let (mut news, mut devices, mut result) = (Vec::new(), false, Ok(()));
        // One exchange is enough, but for a long list, and for things that changed on two devices.
        for _ in 0..EXCHANGES {
            let (push, clocks) = self.outbox(&keys.secret);
            let since = self.all.borrow().since;
            let answer = match self.ask(Method::POST, "/v1/sync", json!({ "since": since, "push": push }), &keys.token).await {
                Ok(answer) => answer,
                Err(Failed::Unlinked) => {
                    self.forget();
                    return Err(Error::new("This device was unlinked."));
                }
                Err(failed) => {
                    result = Err(match failed {
                        Failed::No(error) => error,
                        _ => Error::new("The server for your devices does not answer. Your changes are safe here and go out later."),
                    });
                    break;
                }
            };
            let taken = self.take(&answer, &clocks, &keys.secret);
            news.extend(taken.things);
            devices |= taken.devices;
            result = self.disk.save(&self.all.borrow());
            if result.is_err() || (!taken.more && self.outbox(&keys.secret).0.is_empty()) {
                break;
            }
        }
        let problem = result.as_ref().err().map(ToString::to_string).unwrap_or_default();
        let first = result.is_ok() && self.at.get() == 0;
        if result.is_ok() {
            self.at.set(now_ms());
        }
        let changed = self.problem.replace(problem.clone()) != problem;
        if !news.is_empty() {
            (self.tell)(News::Things(news));
        }
        if changed || first || devices {
            (self.tell)(News::State);
        }
        result
    }

    /// The closed letters that the server does not have, and the clock of each one when it went out.
    fn outbox(&self, secret: &Secret) -> (Vec<Value>, HashMap<String, u64>) {
        let all = self.all.borrow();
        let (mut push, mut clocks, mut size) = (Vec::new(), HashMap::new(), 0);
        for (id, kept) in all.things.iter().filter(|(_, kept)| kept.new) {
            let Ok(words) = serde_json::to_vec(&kept.thing) else { continue };
            let letter = secret.seal(id, &words);
            if letter.len() > LARGEST {
                continue;
            }
            size += letter.len();
            if size > PARCEL {
                break;
            }
            clocks.insert(id.clone(), kept.thing.clock);
            push.push(json!({ "id": id, "base": kept.rev, "letter": letter }));
        }
        (push, clocks)
    }

    /// Brings the answer of the server into the copy here.
    fn take(&self, answer: &Value, clocks: &HashMap<String, u64>, secret: &Secret) -> Taken {
        let all = &mut *self.all.borrow_mut();
        let mut taken = Taken { more: answer["more"] == true, ..Taken::default() };
        for (id, rev) in answer["accepted"].as_object().into_iter().flatten() {
            if let (Some(kept), Some(rev)) = (all.things.get_mut(id), rev.as_u64()) {
                kept.rev = rev;
                // The user can have changed it again while the letter was on its way.
                kept.new = clocks.get(id) != Some(&kept.thing.clock);
            }
        }
        for given in answer["things"].as_array().into_iter().flatten() {
            let (Some(id), Some(rev)) = (given["id"].as_str(), given["rev"].as_u64()) else { continue };
            let old = all.things.get(id).cloned();
            if old.as_ref().is_some_and(|old| old.rev >= rev) {
                continue; // It came twice.
            }
            let words = secret.open(id, given["letter"].as_str().unwrap_or_default());
            let theirs = words.and_then(|words| serde_json::from_slice::<Thing>(&words).ok()).filter(|thing| thing.id == id);
            let Some(theirs) = theirs else {
                // No device of the user wrote this. What is here stays, and goes out again.
                if let Some(old) = old {
                    all.things.insert(id.to_owned(), Kept { rev, new: true, ..old });
                }
                continue;
            };
            all.clock = all.clock.max(theirs.clock);
            if theirs.kind == Kind::Chat && !self.chats {
                continue;
            }
            let one = old.as_ref().map_or_else(|| theirs.clone(), |old| merge(&old.thing, &theirs));
            if old.as_ref().map_or(!one.gone, |old| old.thing.gone != one.gone || old.thing.body != one.body) {
                taken.things.push(one.clone());
            }
            all.things.insert(id.to_owned(), Kept { new: one != theirs, thing: one, rev });
        }
        all.since = answer["rev"].as_u64().unwrap_or_default().max(all.since);
        if let Some(devices) = answer["devices"].as_array() {
            let me = all.me.as_ref().map(|me| me.id.as_str()).unwrap_or_default();
            let read = |device: &Value| {
                let id = device["id"].as_str().filter(|id| *id != me)?;
                let name = secret.open(&name_place(id), device["name"].as_str().unwrap_or_default()).and_then(|name| String::from_utf8(name).ok());
                Some(Device { id: id.to_owned(), name: name.unwrap_or_else(|| "An unknown device".into()) })
            };
            let others: Vec<_> = devices.iter().filter_map(read).collect();
            taken.devices = others != all.others;
            all.others = others;
        }
        taken
    }

    /// Goes on until `close`. Without a link it only waits.
    pub async fn run(&self) {
        let mut rest = LOOK;
        while !self.closed.is_cancelled() {
            self.tidy();
            rest = if self.round().await.is_ok() { LOOK } else { (rest * 2).min(REST) };
            tokio::select! {
                () = self.closed.cancelled() => return,
                () = self.wake.notified() => sleep(ms(300)).await, // The rest of the same change can follow.
                () = sleep(rest) => {}
            }
        }
    }

    pub fn close(&self) {
        self.closed.cancel();
    }

    /// The others do not need to know for long that a task is over. A task of a device that left has nobody who tells its end.
    pub fn tidy(&self) {
        let me = self.me().map(|me| me.id).unwrap_or_default();
        let old = |thing: &Thing| thing.body["over"] == true && thing.body["at"].as_i64().unwrap_or_default() < now_ms() - OLD_TASK_MS;
        for thing in self.list(Kind::Task) {
            if if thing.home == me { old(&thing) } else { self.at.get() > 0 && !self.is_other(&thing.home) } {
                let _ = self.remove(Kind::Task, &thing.id);
            }
        }
    }

    // ---------------------------------------------------------------- linking

    /// Makes an account for the devices of this user, with this one as the first. It has no name, no mail and no password.
    pub async fn begin(&self, server: &str, name: &str) -> Result<()> {
        if self.on() {
            return Err(Error::new("This device is linked already."));
        }
        self.enter(&check_server(server)?, name, &Secret::new(), "/v1/accounts", "").await
    }

    /// Links this device with the code that another one shows.
    pub async fn join(&self, server: &str, code: &str, name: &str) -> Result<()> {
        if self.on() {
            return Err(Error::new("This device is linked already. Unlink it first."));
        }
        let (server, ticket) = (check_server(server)?, Ticket::read(code)?);
        self.all.borrow_mut().server.clone_from(&server);
        let answer = self.now(Method::POST, "/v1/links/take", json!({ "place": ticket.place() }), "").await?;
        let secret = answer["letter"].as_str().and_then(|letter| ticket.unwrap(letter));
        let secret = secret.ok_or_else(|| Error::new("This code does not work. Make a new one."))?;
        self.enter(&server, name, &secret, "/v1/devices", answer["pass"].as_str().unwrap_or_default()).await
    }

    /// `pass` comes with the code of a linked device and works one time. So a copy of the secret alone opens no door, also not for a device
    /// that was unlinked.
    async fn enter(&self, server: &str, name: &str, secret: &Secret, path: &str, pass: &str) -> Result<()> {
        let (before, left) = (self.all.borrow().before.clone(), self.all.borrow().left.clone());
        let known = before.filter(|(account, _)| *account == secret.account()).map(|(_, id)| id);
        let me = Device { id: known.unwrap_or_else(unique), name: check_name(name) };
        server.clone_into(&mut self.all.borrow_mut().server);
        let device = json!({ "id": me.id, "name": secret.seal(&name_place(&me.id), me.name.as_bytes()) });
        let answer = self.now(Method::POST, path, json!({ "account": secret.account(), "door": secret.door(), "pass": pass, "device": device }), "").await?;
        let token = answer["token"].as_str().filter(|token| !token.is_empty()).ok_or_else(|| Error::new("The server gave an answer that Dost cannot read."))?;
        let all = Saved { server: server.to_owned(), me: Some(me), keys: format!("{} {token}", secret.text()), left, ..Saved::default() };
        self.disk.save(&all)?;
        self.all.replace(all);
        self.at.set(0);
        self.problem.take();
        (self.tell)(News::State);
        self.wake.notify_one();
        Ok(())
    }

    /// A code for one new device. It works one time, in the next ten minutes.
    pub async fn code(&self) -> Result<String> {
        let (keys, ticket) = (self.keys()?, Ticket::new());
        self.now(Method::POST, "/v1/links", json!({ "place": ticket.place(), "letter": ticket.wrap(&keys.secret) }), &keys.token).await?;
        Ok(ticket.text())
    }

    /// Ends the link of another device, also when that one is away. It learns this the next time it asks.
    pub async fn unlink(&self, device: &str) -> Result<()> {
        let keys = self.keys()?;
        if !self.is_other(device) {
            return Err(Error::new("This device is not in the list."));
        }
        self.now(Method::DELETE, &format!("/v1/devices/{device}"), Value::Null, &keys.token).await?;
        self.round().await
    }

    /// Ends the link of this device. Its last changes go out first. Without the server the link ends only here: then the user takes this
    /// device out of the list on another one.
    pub async fn leave(&self) -> Result<()> {
        let sent = self.round().await;
        let (Ok(keys), Some(me)) = (self.keys(), self.me()) else { return Ok(()) };
        let _one = self.one.lock().await;
        if sent.is_ok() {
            let _ = self.ask(Method::DELETE, &format!("/v1/devices/{}", me.id), Value::Null, &keys.token).await;
        }
        self.forget();
        Ok(())
    }

    /// After the end of its link, a device has only what began on it. When there is no other device, it keeps everything.
    fn forget(&self) {
        let account = self.keys().ok().map(|keys| keys.secret.account());
        let old = self.all.take();
        // The page can also have missed that another device deleted a chat.
        let buried = old.things.values().map(|kept| &kept.thing).filter(|thing| thing.gone && thing.kind == Kind::Chat).map(|thing| thing.id.clone());
        let buried: Vec<_> = buried.collect();
        let me = old.me.map(|me| me.id).unwrap_or_default();
        let theirs = old.things.into_values().map(|kept| kept.thing).filter(|thing| !old.others.is_empty() && thing.home != me && !thing.gone);
        let theirs: Vec<_> = theirs.map(|thing| Thing { gone: true, body: Value::Null, ..thing }).collect();
        {
            let all = &mut *self.all.borrow_mut();
            all.server = old.server;
            all.before = account.map(|account| (account, me.clone()));
            // The window can be closed now. Its page hears about them when it opens.
            all.left = old.left;
            all.left.extend(buried);
            all.left.extend(theirs.iter().filter(|thing| thing.kind == Kind::Chat).map(|thing| thing.id.clone()));
        }
        let _ = self.disk.save(&self.all.borrow());
        self.problem.take();
        (self.tell)(News::Unlinked(theirs));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_encrypted_way_or_the_home_network() {
        for good in ["https://sync.dost.example/", "http://127.0.0.1:5200", " http://localhost:5200/ ", "http://192.168.1.20:5200"] {
            assert!(!check_server(good).unwrap().ends_with('/'), "{good}");
        }
        for bad in ["", "sync.dost.example", "http://sync.dost.example", "http://8.8.8.8", "file:///etc/passwd", "ftp://127.0.0.1"] {
            assert!(check_server(bad).is_err(), "{bad}");
        }
        assert_eq!((check_name(" Asha's phone\n"), check_name("\n")), ("Asha's phone".into(), "A device".into()));
    }
}
