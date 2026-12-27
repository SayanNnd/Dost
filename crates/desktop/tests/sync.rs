//! Two devices of one user, with the small server of the test kit between them.
use std::{cell::RefCell, path::Path, rc::Rc};

use dost_core::{
    Result,
    agent::{
        run::{Step, StepState},
        session::Waits,
    },
    engine::Event,
    later::{Later, Repeat, Task},
    rt::now_ms,
    sync::{
        Devices, Kind, News,
        list::{SharedList, apply, meet},
    },
};
use dost_desktop::{
    store::{ListStore, Vault},
    sync::{Board, SyncFile},
};
use dost_testkit::sync::Server;
use serde_json::{Value, json};

struct Side {
    devices: Rc<Devices>,
    later: Later,
    news: Rc<RefCell<Vec<News>>>,
}

impl Side {
    /// Dost starts on a device. Its files are in `folder`.
    fn start(folder: &Path) -> Self {
        let news = Rc::new(RefCell::new(Vec::new()));
        let heard = news.clone();
        let devices = Rc::new(Devices::new(SyncFile::new(folder, None), move |one| heard.borrow_mut().push(one)));
        let later = Later::new(SharedList::new(ListStore::new(folder, "later"), devices.clone()));
        Self { devices, later, news }
    }

    /// One exchange, and what the app does with the news. Gives the things that changed.
    async fn round(&self) -> Vec<String> {
        let _ = self.devices.round().await;
        self.hear().await
    }

    async fn hear(&self) -> Vec<String> {
        let mut changed = Vec::new();
        for news in self.news.take() {
            match news {
                News::Things(things) | News::Unlinked(things) => {
                    changed.extend(things.iter().map(|thing| thing.id.clone()));
                    self.later.set(|list| Ok(apply(&self.devices, list, &things))).await.unwrap();
                }
                News::State => self.later.set(|list| meet(&self.devices, list)).await.unwrap(),
            }
        }
        changed
    }

    fn write(&self, chat: &str, title: &str, lines: &[(&str, i64)]) {
        let lines: Vec<_> = lines.iter().map(|(words, at)| json!({ "id": words, "at": at, "role": "user", "content": words })).collect();
        self.devices.put(Kind::Chat, chat, json!({ "title": title, "lines": lines, "dropped": [] })).unwrap();
    }

    fn read(&self, chat: &str) -> Vec<String> {
        let all = self.devices.list(Kind::Chat);
        let Some(chat) = all.iter().find(|one| one.id == chat) else { return Vec::new() };
        chat.body["lines"].as_array().unwrap().iter().map(|line| line["content"].as_str().unwrap().to_owned()).collect()
    }

    /// The chats that a page takes away when it opens.
    fn deleted(&self) -> Vec<String> {
        self.devices.chats_for_page().into_iter().filter(|chat| chat.gone).map(|chat| chat.id).collect()
    }

    async fn tasks(&self) -> Vec<(String, String)> {
        self.later.list().await.unwrap().into_iter().map(|task| (task.task, task.on)).collect()
    }
}

struct Home {
    server: Server,
    pc: Side,
    phone: Side,
    folders: (tempfile::TempDir, tempfile::TempDir),
}

async fn home() -> Home {
    let folders = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let server = Server::start().await;
    let (pc, phone) = (Side::start(folders.0.path()), Side::start(folders.1.path()));
    pc.devices.begin(&server.url, "Asha laptop").await.unwrap();
    link(&server, &pc, &phone, "Asha phone").await.unwrap();
    pc.round().await;
    Home { server, pc, phone, folders }
}

async fn link(server: &Server, old: &Side, new: &Side, name: &str) -> Result<()> {
    let code = old.devices.code().await?;
    new.devices.join(&server.url, &code.to_lowercase().replace('-', " "), name).await?;
    new.round().await;
    Ok(())
}

fn soon() -> String {
    dost_core::later::local(now_ms() + 3_600_000).format("%Y-%m-%dT%H:%M").to_string()
}

#[tokio::test]
async fn a_chat_goes_on_at_the_other_device_and_the_server_cannot_read_it() {
    let Home { server, pc, phone, folders } = home().await;
    pc.write("chat-1", "Trip to Jaipur", &[("Jaipur kab jaun", 1), ("November theek hai", 2)]);
    pc.round().await;
    assert_eq!(phone.round().await, ["chat-1"]);
    assert_eq!(phone.read("chat-1"), ["Jaipur kab jaun", "November theek hai"]);
    phone.write("chat-1", "Trip to Jaipur", &[("Jaipur kab jaun", 1), ("November theek hai", 2), ("Hotel bhi batao", 3)]);
    phone.round().await;
    assert_eq!(pc.round().await, ["chat-1"]);
    assert_eq!(pc.read("chat-1").len(), 3);
    assert_eq!(
        (pc.devices.state()["others"][0]["name"].as_str(), phone.devices.state()["others"][0]["name"].as_str()),
        (Some("Asha phone"), Some("Asha laptop"))
    );

    // The same letters again, and an answer that got lost: no second message, no second change.
    let before = server.state().size();
    server.state().twice = true;
    assert!(phone.round().await.is_empty() && pc.round().await.is_empty());
    server.state().twice = false;
    pc.write("chat-2", "Bill", &[("Bijli ka bill", 5)]);
    server.state().lose = 1;
    assert!(pc.devices.round().await.is_err());
    assert_eq!(pc.devices.state()["waiting"], 1);
    pc.round().await;
    assert_eq!((pc.devices.state()["waiting"].as_u64(), pc.devices.state()["problem"].as_str()), (Some(0), Some("")));
    assert_eq!(phone.round().await, ["chat-2"]);
    assert_eq!(server.state().size(), (before.0 + 1, before.1 + 1));

    // Nothing that a person wrote is at the server, and the key is not either.
    let saved = std::fs::read_to_string(folders.0.path().join("sync.json")).unwrap();
    let keys = serde_json::from_str::<Value>(&saved).unwrap()["keys"].as_str().unwrap().to_owned();
    let secret = keys.split(' ').next().unwrap();
    for word in ["Jaipur", "Hotel", "bill", "Asha", "chat\"", secret] {
        assert!(!server.state().seen.contains(word), "{word}");
    }

    // A new start of Dost has everything, and asks only for what is new.
    let pc = Side::start(folders.0.path());
    assert_eq!((pc.read("chat-1").len(), pc.read("chat-2").len()), (3, 1));
    assert!(pc.round().await.is_empty());
}

#[tokio::test]
async fn both_devices_change_things_without_the_internet() {
    let Home { server, pc, phone, folders: _folders } = home().await;
    pc.write("chat-1", "Plan", &[("one", 1), ("two", 2)]);
    pc.write("chat-2", "Old", &[("old", 1)]);
    pc.round().await;
    phone.round().await;

    server.state().offline = true;
    pc.write("chat-1", "Plan", &[("one", 1), ("two", 2), ("from the laptop", 10)]);
    phone.write("chat-1", "Plan", &[("one", 1), ("two", 2), ("from the phone", 9)]);
    phone.write("chat-1", "Plan", &[("one", 1), ("two", 2), ("from the phone", 9), ("and again", 11)]);
    pc.write("chat-2", "Old", &[("old", 1), ("one more word", 4)]);
    phone.devices.remove(Kind::Chat, "chat-2").unwrap();
    assert!(pc.devices.round().await.is_err() && phone.devices.round().await.is_err());
    assert!(pc.devices.state()["problem"].as_str().unwrap().contains("Your changes are safe here"));

    server.state().offline = false;
    for side in [&pc, &phone, &pc] {
        side.round().await;
    }
    let all = ["one", "two", "from the phone", "from the laptop", "and again"];
    assert_eq!((pc.read("chat-1"), phone.read("chat-1")), (all.map(String::from).to_vec(), all.map(String::from).to_vec()));
    // Deleted is deleted, also when the other device wrote in it.
    assert!(pc.read("chat-2").is_empty() && phone.read("chat-2").is_empty());
    assert_eq!((pc.deleted(), pc.devices.chats_for_page().len()), (vec!["chat-2".to_owned()], 2));
    let size = server.state().size();
    for side in [&phone, &pc, &phone] {
        assert!(side.round().await.is_empty());
    }
    assert_eq!(server.state().size(), size, "they agree, so nothing goes out any more");
}

#[tokio::test]
async fn a_reminder_is_answered_once_and_a_task_stays_with_its_device() {
    let Home { server: _server, pc, phone, folders: _folders } = home().await;
    let bill = pc.later.remind("Pay the bijli bill", now_ms() - 1000).await.unwrap();
    let weekly = pc.later.add("check the bill and write a draft", &soon(), Some("weekly"), now_ms()).await.unwrap();
    pc.round().await;
    phone.round().await;
    // The phone knows that only the laptop can start it.
    assert_eq!(phone.tasks().await, [("Pay the bijli bill".into(), String::new()), ("check the bill and write a draft".into(), "Asha laptop".into())]);
    assert_eq!(pc.tasks().await[1].1, "");

    // The user closes the reminder on the phone. The question on the laptop has no sense any more.
    let open = phone.later.list().await.unwrap()[0].clone();
    phone.later.settle(&open, now_ms()).await.unwrap();
    phone.round().await;
    let gone = pc.later.gone(&bill);
    let ((), changed) = tokio::join!(gone, pc.round());
    assert_eq!((changed, pc.tasks().await.len()), (vec![bill.id], 1));

    // The time of the weekly task comes, and both devices close it: one week goes by, and not two.
    let now = weekly.at + 1000;
    for side in [&pc, &phone] {
        let task = side.later.list().await.unwrap()[0].clone();
        side.later.settle(&task, now).await.unwrap();
    }
    for side in [&pc, &phone, &pc] {
        side.round().await;
    }
    let next = |tasks: Vec<Task>| (tasks.len(), tasks[0].at, tasks[0].repeat);
    let week = 7 * 24 * 3_600_000;
    assert_eq!(next(pc.later.list().await.unwrap()), (1, weekly.at + week, Repeat::Weekly));
    assert_eq!(next(phone.later.list().await.unwrap()), (1, weekly.at + week, Repeat::Weekly));
    assert_eq!((pc.tasks().await[0].1.as_str(), phone.tasks().await[0].1.as_str()), ("", "Asha laptop"));

    // The phone can take it away for both.
    phone.later.remove(&weekly.id).await.unwrap();
    phone.round().await;
    pc.round().await;
    assert!(pc.tasks().await.is_empty());
}

#[tokio::test]
async fn what_was_there_before_the_link_comes_along_and_two_users_stay_apart() {
    let folders = [(); 4].map(|()| tempfile::tempdir().unwrap());
    let server = Server::start().await;
    let [pc, phone, other, late] = [0, 1, 2, 3].map(|n| Side::start(folders[n].path()));
    pc.later.remind("Call the bank", now_ms() + 100_000).await.unwrap();
    phone.later.remind("Buy milk", now_ms() + 200_000).await.unwrap();
    assert!(!folders[0].path().join("sync.json").exists(), "without a link nothing is shared, not even on the disk");
    pc.devices.begin(&server.url, "Laptop").await.unwrap();
    pc.round().await;
    link(&server, &pc, &phone, "Phone").await.unwrap();
    for side in [&pc, &phone, &pc] {
        side.round().await;
    }
    let both = [("Call the bank".to_owned(), String::new()), ("Buy milk".to_owned(), String::new())];
    assert_eq!((pc.tasks().await, phone.tasks().await), (both.to_vec(), both.to_vec()));

    // Somebody else on the same server.
    other.devices.begin(&server.url, "Laptop").await.unwrap();
    other.write("secret", "Mine", &[("only mine", 1)]);
    other.round().await;
    pc.round().await;
    assert_eq!((other.tasks().await.len(), pc.read("secret").len(), server.state().accounts()), (0, 0, 2));
    assert!(other.devices.unlink(pc.devices.me().unwrap().id.as_str()).await.is_err());

    // A code works for one device and for a short time. A wrong one says nothing about the right one.
    let code = pc.devices.code().await.unwrap();
    for wrong in ["", "7K3M-0QXV", "0000-0000-0000-0000"] {
        assert!(late.devices.join(&server.url, wrong, "Late").await.is_err());
    }
    server.state().end_codes();
    assert!(late.devices.join(&server.url, &code, "Late").await.unwrap_err().to_string().contains("Make a new one"));
    let code = pc.devices.code().await.unwrap();
    late.devices.join(&server.url, &code, "Tablet").await.unwrap();
    assert!(other.devices.on() && Side::start(folders[0].path()).devices.join(&server.url, &code, "Again").await.is_err());
    late.round().await;
    assert_eq!(late.tasks().await.len(), 2);
}

#[tokio::test]
async fn a_device_that_was_unlinked_while_it_was_away_keeps_only_its_own_things() {
    let Home { server, pc, phone, folders } = home().await;
    pc.write("from-pc", "Salary", &[("my salary", 1)]);
    pc.later.remind("Pay the rent", now_ms() + 100_000).await.unwrap();
    phone.write("from-phone", "Notes", &[("a note", 2)]);
    pc.write("deleted", "Old", &[("an old one", 1)]);
    for side in [&pc, &phone, &pc] {
        side.round().await;
    }
    pc.devices.remove(Kind::Chat, "deleted").unwrap();
    for side in [&pc, &phone] {
        side.round().await;
    }
    assert_eq!((phone.read("from-pc").len(), pc.read("from-phone").len()), (1, 1));

    // The phone is away. It still works, and the user unlinks it on the laptop.
    phone.write("from-phone", "Notes", &[("a note", 2), ("written on the way", 3)]);
    phone.later.remind("Buy milk", now_ms() + 100_000).await.unwrap();
    let lost = phone.devices.me().unwrap().id;
    pc.devices.unlink(&lost).await.unwrap();
    pc.hear().await;
    assert_eq!(pc.devices.state()["others"], json!([]));

    // It comes back. Nothing of it reaches the laptop, and what came from the laptop goes away.
    let size = server.state().size();
    let mut gone = phone.round().await;
    gone.sort();
    assert_eq!((gone.len(), gone.contains(&"from-pc".to_owned()), phone.devices.on()), (2, true, false));
    assert_eq!(phone.tasks().await, [("Buy milk".into(), String::new())]);
    assert_eq!(server.state().size(), size);
    assert!(!std::fs::read_to_string(folders.1.path().join("sync.json")).unwrap().contains("salary"));
    pc.write("from-pc", "Salary", &[("my salary", 1), ("more", 5)]);
    pc.round().await;
    let phone = Side::start(folders.1.path());
    assert!(phone.round().await.is_empty() && phone.read("from-pc").is_empty());
    // The window was closed, and its page has a copy of the chat. It hears about the end when it opens, until it says that the copy is gone.
    assert_eq!(phone.deleted(), ["deleted", "from-pc"]);
    phone.devices.page_forgot(&["from-pc", "deleted"]).unwrap();
    assert!(phone.deleted().is_empty() && Side::start(folders.1.path()).deleted().is_empty());
    // The laptop still has the shared chat, as it was at the last exchange.
    assert_eq!((pc.read("from-phone"), pc.tasks().await.len()), (vec!["a note".to_owned()], 1));

    // The last device leaves. Then the server has nothing, and the device keeps its things.
    pc.devices.leave().await.unwrap();
    pc.hear().await;
    assert_eq!((pc.tasks().await.len(), pc.devices.on(), server.state().accounts()), (1, false, 0));
}

#[tokio::test]
async fn a_device_that_comes_back_is_the_same_one_and_a_copy_of_its_secret_opens_no_door() {
    let Home { server, pc, phone, folders } = home().await;
    phone.later.add("check the bill and write a draft", &soon(), Some("weekly"), now_ms()).await.unwrap();
    phone.round().await;
    pc.round().await;
    let id = phone.devices.me().unwrap().id;
    let copy = tempfile::tempdir().unwrap();
    std::fs::copy(folders.1.path().join("sync.json"), copy.path().join("sync.json")).unwrap();

    // What a device sent one time opens nothing a second time. Without a code from a linked device, the secret alone does not either.
    let entry = server.state().entries[0].clone();
    let client = reqwest::Client::new();
    let enter = async |pass: &str| {
        let mut body = entry.clone();
        body["pass"] = pass.into();
        client.post(format!("{}/v1/devices", server.url)).body(body.to_string()).send().await.unwrap().status().as_u16()
    };
    assert_eq!((enter(entry["pass"].as_str().unwrap()).await, enter("").await), (403, 403));

    pc.devices.unlink(&id).await.unwrap();
    pc.hear().await;
    phone.round().await;
    assert!(!phone.devices.on());
    link(&server, &pc, &phone, "Asha phone").await.unwrap();
    for side in [&phone, &pc, &phone] {
        side.round().await;
    }
    // The weekly task is still the one of the phone, and only the phone can start it.
    assert_eq!((phone.devices.me().unwrap().id, phone.tasks().await[0].1.as_str()), (id, ""));
    assert_eq!(pc.tasks().await, [("check the bill and write a draft".into(), "Asha phone".into())]);
    // The copy has the old key of the phone.
    let copy = Side::start(copy.path());
    assert!(copy.devices.on());
    copy.round().await;
    assert!(!copy.devices.on() && phone.devices.on() && phone.devices.round().await.is_ok());
}

#[tokio::test]
async fn a_bad_server_can_lose_things_but_not_change_them() {
    let Home { server, pc, phone, folders: _folders } = home().await;
    pc.write("chat-1", "Plan", &[("one", 1)]);
    pc.round().await;
    phone.round().await;
    server.state().spoil();
    assert!(phone.round().await.is_empty() && pc.round().await.is_empty());
    for side in [&pc, &phone, &pc] {
        side.round().await;
    }
    assert_eq!((pc.read("chat-1"), phone.read("chat-1")), (vec!["one".to_owned()], vec!["one".to_owned()]));
    // The good letter is back at the server for the next device.
    let folder = tempfile::tempdir().unwrap();
    let tablet = Side::start(folder.path());
    link(&server, &pc, &tablet, "Tablet").await.unwrap();
    assert_eq!(tablet.read("chat-1"), ["one"]);
}

#[tokio::test]
async fn a_long_list_comes_in_parts() {
    let Home { server, pc, phone, folders: _folders } = home().await;
    let words = "a long story ".repeat(4000);
    for n in 0..70 {
        pc.write(&format!("chat-{n}"), "Long", &[(words.as_str(), n)]);
    }
    pc.write("too-long", "Too long", &[("x".repeat(800_000).as_str(), 1)]);
    let before = server.state().rounds;
    pc.round().await;
    assert_eq!(phone.round().await.len(), 70);
    let rounds = server.state().rounds - before;
    assert_eq!(rounds, 6, "three parts out and three parts in");
    // One that is too large stays on its device, and the state says so.
    assert_eq!((pc.devices.state()["waiting"].as_u64(), phone.read("too-long").len()), (Some(1), 0));
}

/// Turns the words around. Enough to see that the plain ones are not on the disk.
struct Mirror;

impl Vault for Mirror {
    fn lock(&self, text: &str) -> Option<Vec<u8>> {
        Some(text.bytes().rev().collect())
    }

    fn open(&self, bytes: &[u8]) -> Option<String> {
        String::from_utf8(bytes.iter().rev().copied().collect()).ok()
    }
}

#[tokio::test]
async fn the_keys_are_locked_on_the_disk() {
    let (server, folder) = (Server::start().await, tempfile::tempdir().unwrap());
    let open = |vault| Devices::new(SyncFile::new(folder.path(), vault), |_| {});
    let devices = open(Some(Box::new(Mirror) as Box<dyn Vault>));
    devices.begin(&server.url, "Laptop").await.unwrap();
    drop(devices);
    let again = open(Some(Box::new(Mirror)));
    assert!(again.on() && again.round().await.is_ok());
    // On another computer the lock does not open. Then the device is not linked, and Dost does not send wrong letters.
    assert!(!open(None).on());
}

#[tokio::test]
async fn the_other_device_sees_how_a_task_goes_and_no_more() {
    let Home { server, pc, phone, folders } = home().await;
    let (board, there) = (Board::new(pc.devices.clone()), Board::new(phone.devices.clone()));
    let args = || json!({ "text": "a private word" }).as_object().unwrap().clone();
    let step = || Event::Step(Step { name: "type_text".into(), args: args(), state: StepState::Running, text: None });
    let seen = async |events: Vec<Event>| {
        for event in &events {
            board.see(event);
        }
        pc.round().await;
        phone.round().await;
        let all = there.others();
        all.as_array()
            .unwrap()
            .iter()
            .map(|one| format!("{}: {} ({})", one["device"].as_str().unwrap(), one["text"].as_str().unwrap(), one["state"].as_str().unwrap()))
            .collect::<Vec<_>>()
    };

    // A question without a tool is no task.
    assert!(seen(vec![Event::User("Kitne baje hain".into()), Event::State("thinking"), Event::State("idle")]).await.is_empty());
    let mail = |state: &str| vec![format!("Asha laptop: Mail likho ({state})")];
    assert_eq!(seen(vec![Event::User("Mail likho".into()), Event::State("thinking"), step()]).await, mail("working"));
    assert_eq!(seen(vec![Event::Ask(Some("Send a private word?".into())), Event::State("asking")]).await, mail("asks"));
    // An answer on the way is no new task. The end is "ended": Dost does not say that all is well.
    assert_eq!(seen(vec![Event::User("haan".into()), Event::State("thinking")]).await, mail("working"));
    assert_eq!(seen(vec![Event::Halt, Event::State("paused")]).await, mail("paused"));
    assert_eq!(seen(vec![Event::User("aage badho".into()), Event::State("thinking"), Event::State("idle")]).await, mail("ended"));

    let waits = |id, task: &str| Waits { id, task: task.into(), held: false, begun: false };
    let list = seen(vec![Event::List(vec![waits(9, "Bill dekho"), waits(10, "Gaana bajao")])]).await;
    assert_eq!((list.len(), list.contains(&"Asha laptop: Bill dekho (waits)".to_owned())), (3, true));
    let list = seen(vec![Event::List(vec![]), Event::User("Bill dekho".into()), step(), Event::Halt, Event::State("idle")]).await;
    assert_eq!(list, ["Asha laptop: Bill dekho (stopped)", "Asha laptop: Mail likho (ended)"]);

    let made = now_ms() - 60_000;
    board.jobs(&json!([{ "id": "job-1", "request": "Three laptops", "stage": "waiting", "at": made, "began": 0, "ended": 0 }]));
    assert_eq!((seen(vec![]).await[0].as_str(), there.others()[0]["at"].as_i64()), ("Asha laptop: Three laptops (waits)", Some(made)));
    board.jobs(&json!([{ "id": "job-1", "request": "Three laptops", "stage": "working", "began": now_ms(), "ended": 0 }]));
    assert_eq!(seen(vec![]).await[0], "Asha laptop: Three laptops (working)");
    board.jobs(&json!([{ "id": "job-1", "request": "Three laptops", "stage": "done", "began": 1, "ended": now_ms() + 1 }]));
    assert_eq!(seen(vec![]).await[0], "Asha laptop: Three laptops (ready)");

    // The phone cannot change what the laptop says. After a crash the laptop says that the work stopped.
    let work = pc.devices.list(Kind::Task)[0].id.clone();
    phone.devices.put(Kind::Task, &work, json!({ "text": "x", "state": "ready", "over": true, "at": 1 })).unwrap();
    phone.devices.remove(Kind::Task, &work).unwrap();
    assert!(there.others().as_array().unwrap().iter().all(|one| one["text"] != "x"));
    seen(vec![Event::User("Lamba kaam".into()), Event::State("thinking"), step()]).await;
    let again = Side::start(folders.0.path());
    let _board = Board::new(again.devices.clone());
    again.round().await;
    phone.round().await;
    assert_eq!(there.others()[0]["state"], "stopped");
    let all = there.others().to_string() + &server.state().seen;
    assert!(!all.contains("private") && !all.contains("type_text"));
}
