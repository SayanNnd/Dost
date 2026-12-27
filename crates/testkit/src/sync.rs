//! A small server for the sync of devices: for the tests, and for two devices in one home network. It is not made for the internet.
//! It keeps closed letters and gives them out. It has no key for them. `docs/SYNC.md` says what a real one needs.
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs,
    hash::{BuildHasher, Hasher, RandomState},
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::{io::BufReader, net::TcpListener, task::AbortHandle};

use crate::http;

/// How long a code for a new device works.
const CODE: Duration = Duration::from_secs(600);
const DEVICES: usize = 10;
/// The most letters in one answer, in bytes. The device asks again for the rest.
const PARCEL: usize = 4_000_000;
const LETTER: usize = 1_000_000;

#[derive(Default, Serialize, Deserialize)]
struct Device {
    id: String,
    /// Closed like a letter.
    name: Value,
    token: String,
}

#[derive(Default, Serialize, Deserialize)]
struct Account {
    /// A new device shows that it knows this. Then it has the secret too.
    door: String,
    devices: Vec<Device>,
    /// The number of the last change.
    rev: u64,
    /// The last version of each thing, and the number of that change.
    things: BTreeMap<String, (u64, String)>,
}

#[derive(Default, Serialize, Deserialize)]
struct Kept {
    accounts: BTreeMap<String, Account>,
    /// Accounts whose last device left. A device that comes back late learns it.
    closed: BTreeSet<String>,
}

/// A code that a linked device made for a new one.
struct Link {
    /// The secret, closed with the code.
    letter: Value,
    account: String,
    made: Instant,
}

#[derive(Default)]
pub struct State {
    kept: Kept,
    links: HashMap<String, Link>,
    /// Who took a letter may bring one device into this account.
    passes: HashMap<String, (String, Instant)>,
    /// What each device sent to come in with a code.
    pub entries: Vec<Value>,
    file: Option<PathBuf>,
    /// Nothing arrives.
    pub offline: bool,
    /// The next exchanges end without an answer, but the work is done.
    pub lose: usize,
    /// Each letter comes again in the next exchange.
    pub twice: bool,
    /// All that arrived, to see that no word of the user is in it.
    pub seen: String,
    /// The number of exchanges.
    pub rounds: usize,
}

impl State {
    pub fn accounts(&self) -> usize {
        self.kept.accounts.len()
    }

    /// The number of things in the only account, and the number of its last change.
    pub fn size(&self) -> (usize, u64) {
        self.kept.accounts.values().next().map_or((0, 0), |account| (account.things.len(), account.rev))
    }

    /// Something that no device wrote takes the place of all letters.
    pub fn spoil(&mut self) {
        for account in self.kept.accounts.values_mut() {
            for (rev, letter) in account.things.values_mut() {
                account.rev += 1;
                (*rev, *letter) = (account.rev, "bm90IGEgbGV0dGVyIG9mIGEgZGV2aWNl".into());
            }
        }
    }

    /// The time for all open codes is over.
    pub fn end_codes(&mut self) {
        self.links.clear();
        self.passes.clear();
    }

    fn save(&self) {
        if let Some(file) = &self.file {
            let new = file.with_extension("new");
            let done = serde_json::to_vec(&self.kept)
                .map_err(|e| e.to_string())
                .and_then(|text| fs::write(&new, text).and_then(|()| fs::rename(&new, file)).map_err(|e| e.to_string()));
            if let Err(error) = done {
                eprintln!("The file was not saved: {error}");
            }
        }
    }
}

/// The keys of a new hash map are random. This is enough here: a real server takes the random numbers of its system.
fn random() -> String {
    (0..4).map(|_| format!("{:016x}", RandomState::new().build_hasher().finish())).collect()
}

fn no(status: u16, problem: &str) -> (u16, Value) {
    (status, json!({ "problem": problem }))
}

fn enter(kept: &mut Kept, account: &str, device: &Value) -> (u16, Value) {
    let Some(id) = device["id"].as_str().filter(|id| !id.is_empty() && id.len() < 80) else { return no(400, "The device has no name.") };
    let Some(home) = kept.accounts.get_mut(account) else { return no(404, "The server does not know this account.") };
    home.devices.retain(|device| device.id != id); // It comes back, and its old key ends.
    if home.devices.len() >= DEVICES {
        return no(409, "There are 10 devices already. Unlink one first.");
    }
    let token = format!("{account}.{}", random());
    home.devices.push(Device { id: id.to_owned(), name: device["name"].clone(), token: token.clone() });
    (200, json!({ "token": token }))
}

fn exchange(account: &mut Account, body: &Value, twice: bool) -> (u16, Value) {
    let since = body["since"].as_u64().unwrap_or_default();
    let mut accepted = serde_json::Map::new();
    for push in body["push"].as_array().into_iter().flatten() {
        let (Some(id), Some(base), Some(letter)) = (push["id"].as_str(), push["base"].as_u64(), push["letter"].as_str()) else { continue };
        let known = account.things.get(id).map_or(0, |(rev, _)| *rev);
        // A device that does not know the last version gets that one first.
        if known == base && letter.len() <= LETTER {
            account.rev += 1;
            account.things.insert(id.to_owned(), (account.rev, letter.to_owned()));
            accepted.insert(id.to_owned(), account.rev.into());
        }
    }
    let mut new: Vec<_> = account.things.iter().filter(|(id, (rev, _))| *rev > since && !accepted.contains_key(*id)).collect();
    new.sort_by_key(|(_, (rev, _))| *rev);
    let (mut things, mut size, mut last, mut more) = (Vec::new(), 0, account.rev, false);
    for (id, (rev, letter)) in new {
        size += letter.len();
        if size > PARCEL && !things.is_empty() {
            more = true;
            break;
        }
        last = *rev;
        things.push(json!({ "id": id, "rev": rev, "letter": letter }));
    }
    // After a whole answer the device knows everything until now.
    let rev = if more { last } else { account.rev };
    if twice {
        things.extend(things.clone());
    }
    let devices: Vec<_> = account.devices.iter().map(|device| json!({ "id": device.id, "name": device.name })).collect();
    (200, json!({ "rev": if twice { since } else { rev }, "things": things, "accepted": accepted, "more": more, "devices": devices }))
}

fn answer(state: &mut State, request: &http::Request) -> (u16, Value) {
    let body: Value = serde_json::from_slice(&request.body).unwrap_or_default();
    let text = |key: &str| body[key].as_str().unwrap_or_default().to_owned();
    let parts: Vec<&str> = request.path.trim_start_matches('/').split('/').collect();
    let call = (request.method.as_str(), parts.as_slice());
    let account = text("account");
    match call {
        ("GET", [""]) => return (200, json!({ "dost": "sync", "version": 1 })),
        ("POST", ["v1", "accounts"]) => {
            if account.len() != 32 || text("door").len() != 64 || state.kept.closed.contains(&account) || state.kept.accounts.contains_key(&account) {
                return no(409, "This account is there already.");
            }
            state.kept.accounts.insert(account.clone(), Account { door: text("door"), ..Account::default() });
            return enter(&mut state.kept, &account, &body["device"]);
        }
        ("POST", ["v1", "links", "take"]) => {
            // One time only, also when the answer gets lost.
            let Some(link) = state.links.remove(&text("place")).filter(|link| link.made.elapsed() < CODE) else {
                return no(404, "This code does not work any more. Make a new one on your other device.");
            };
            let pass = random();
            state.passes.insert(pass.clone(), (link.account, Instant::now()));
            return (200, json!({ "letter": link.letter, "pass": pass }));
        }
        ("POST", ["v1", "devices"]) => {
            state.entries.push(body.clone());
            // The secret never changes, so knowing it is not enough: a linked device must ask for this one.
            let asked = state.passes.remove(&text("pass")).is_some_and(|(place, made)| place == account && made.elapsed() < CODE);
            if !asked || state.kept.accounts.get(&account).is_none_or(|known| known.door != text("door")) {
                return no(403, "This code does not work any more. Make a new one on your other device.");
            }
            return enter(&mut state.kept, &account, &body["device"]);
        }
        _ => {}
    }
    // The rest is only for a linked device.
    let token = request.headers.get("authorization").and_then(|line| line.strip_prefix("Bearer ")).unwrap_or_default().to_owned();
    let name = token.split('.').next().unwrap_or_default().to_owned();
    if state.kept.closed.contains(&name) {
        return (401, json!({ "unlinked": true }));
    }
    let Some(account) = state.kept.accounts.get_mut(&name) else {
        return no(404, "The server does not know these devices. Unlink this device, and link it again.");
    };
    if !account.devices.iter().any(|device| device.token == token) {
        return (401, json!({ "unlinked": true }));
    }
    match call {
        ("POST", ["v1", "links"]) => {
            state.links.retain(|_, link| link.made.elapsed() < CODE);
            state.passes.retain(|_, (_, made)| made.elapsed() < CODE);
            state.links.insert(text("place"), Link { letter: body["letter"].clone(), account: name, made: Instant::now() });
            (200, json!({}))
        }
        ("POST", ["v1", "sync"]) => {
            state.rounds += 1;
            exchange(account, &body, state.twice)
        }
        ("DELETE", ["v1", "devices", id]) => {
            account.devices.retain(|device| device.id != *id);
            // It can have made a code for itself just before.
            state.links.retain(|_, link| link.account != name);
            state.passes.retain(|_, (place, _)| *place != name);
            if account.devices.is_empty() {
                // Nobody can read these letters any more.
                state.kept.accounts.remove(&name);
                state.kept.closed.insert(name);
            }
            (200, json!({}))
        }
        _ => no(404, "There is no such place."),
    }
}

pub struct Server {
    pub url: String,
    state: Arc<Mutex<State>>,
    work: AbortHandle,
}

impl Server {
    pub async fn start() -> Self {
        Self::open("127.0.0.1:0", None).await.expect("a free port")
    }

    /// With a file, the accounts are still there after a new start.
    pub async fn open(address: &str, file: Option<PathBuf>) -> std::io::Result<Self> {
        let listener = TcpListener::bind(address).await?;
        let url = format!("http://{}", listener.local_addr()?);
        let kept = file.as_ref().and_then(|file| serde_json::from_slice(&fs::read(file).ok()?).ok()).unwrap_or_default();
        let state = Arc::new(Mutex::new(State { kept, file, ..State::default() }));
        let shared = state.clone();
        let work = tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let state = shared.clone();
                tokio::spawn(async move {
                    let mut stream = BufReader::new(stream);
                    let Some(request) = http::read(&mut stream).await else { return };
                    let (status, body) = {
                        let mut state = state.lock().expect("no panic before");
                        if state.offline {
                            return;
                        }
                        state.seen += &String::from_utf8_lossy(&request.body);
                        if state.file.is_some() {
                            state.seen.clear(); // Only a test looks at it.
                        }
                        let answer = answer(&mut state, &request);
                        state.save();
                        if state.lose > 0 && request.path == "/v1/sync" {
                            state.lose -= 1;
                            return;
                        }
                        answer
                    };
                    http::write(&mut stream, http::Response { status, kind: "application/json", body: body.to_string().into_bytes() }).await;
                });
            }
        })
        .abort_handle();
        Ok(Self { url, state, work })
    }

    pub fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().expect("no panic before")
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.work.abort();
    }
}
