use std::{cell::RefCell, rc::Rc};

use dost_core::{Error, LocalBoxFuture, Result, agent::computer_tools::Computer, settings::Settings};
use dost_desktop::{
    Desktop, Driver, World,
    store::{SettingsStore, Vault},
    web::{PAGES, is_public_ip},
};
use serde_json::{Value, json};
use tokio::task::LocalSet;

struct Log(Rc<RefCell<Vec<String>>>);

impl World for Log {
    fn open_external(&self, url: url::Url) -> LocalBoxFuture<'_, Result<()>> {
        self.0.borrow_mut().push(url.into());
        Box::pin(async { Ok(()) })
    }

    fn open_folder(&self, _: String) -> LocalBoxFuture<'_, Result<()>> {
        unreachable!()
    }

    fn look(&self, _: String) -> LocalBoxFuture<'_, Result<String>> {
        unreachable!()
    }

    fn ring(&self, _: Value, _: (i32, i32)) -> LocalBoxFuture<'_, ()> {
        Box::pin(async {})
    }
}

#[tokio::test]
async fn opens_web_addresses_and_nothing_else() {
    let opened = Rc::<RefCell<Vec<String>>>::default();
    let computer = Desktop::new(Rc::new(Driver::new("none", &[])), Log(opened.clone()));
    computer.website("example.in/a".into()).await.unwrap();
    assert_eq!(*opened.borrow(), ["https://example.in/a"]);
    for bad in ["file:///C:/Windows", "ms-settings:", "javascript:alert(1)"] {
        assert!(computer.website(bad.into()).await.unwrap_err().to_string().contains("only http"), "{bad}");
    }
    assert!(computer.folder("C:\\Windows".into()).await.unwrap_err().to_string().starts_with("Folders:"));
    assert_eq!(opened.borrow().len(), 1);
}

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
async fn the_api_key_is_not_readable_in_the_settings_file() {
    let folder = tempfile::tempdir().unwrap();
    let store = SettingsStore::new(folder.path(), Some(Box::new(Mirror)));
    store
        .save(&json!({ "apiKey": "sk-secret", "language": "ta-IN", "startWithComputer": false, "spokenReplies": false, "apiBase": "http://bad.example" }))
        .await
        .unwrap();
    let file = std::fs::read_to_string(folder.path().join("settings.json")).unwrap();
    assert!(!file.contains("sk-secret") && !file.contains("terces-ks"));
    let loaded = store.load().await;
    assert_eq!((loaded.api_key.as_str(), loaded.language.as_str(), loaded.start_with_computer), ("sk-secret", "ta-IN", false));

    assert!(!loaded.spoken_replies && loaded.tasks && loaded.api_base == Settings::default().api_base);

    // An empty key field keeps the old key, and a change of one thing keeps the rest.
    let kept = store.save(&json!({ "apiKey": "", "spokenReplies": true })).await.unwrap();
    assert_eq!((kept.api_key.as_str(), kept.language.as_str(), kept.spoken_replies), ("sk-secret", "ta-IN", true));
}

#[tokio::test]
async fn the_system_vault_gives_the_key_back() {
    let folder = tempfile::tempdir().unwrap();
    let store = SettingsStore::new(folder.path(), dost_desktop::store::system_vault());
    store.save(&json!({ "apiKey": "sk-secret" })).await.unwrap();
    assert_eq!(store.load().await.api_key, "sk-secret");
    if cfg!(windows) {
        assert!(!std::fs::read_to_string(folder.path().join("settings.json")).unwrap().contains("sk-secret"));
    }
}

#[tokio::test]
async fn a_driver_that_is_not_there_is_reported() {
    let local = LocalSet::new();
    let error = local.run_until(async { Driver::new("/no/such/driver", &[]).call("view", json!({})).await }).await;
    assert!(matches!(error, Err(Error::Other(m)) if m.starts_with("The driver did not start")));
}

/// A web in which some addresses ask for a human.
struct Web {
    blocked: &'static [&'static str],
    seen: Rc<RefCell<Vec<String>>>,
}

impl World for Web {
    fn open_external(&self, _: url::Url) -> LocalBoxFuture<'_, Result<()>> {
        unreachable!()
    }

    fn open_folder(&self, _: String) -> LocalBoxFuture<'_, Result<()>> {
        unreachable!()
    }

    fn look(&self, _: String) -> LocalBoxFuture<'_, Result<String>> {
        unreachable!()
    }

    fn ring(&self, _: Value, _: (i32, i32)) -> LocalBoxFuture<'_, ()> {
        unreachable!()
    }

    fn reads_web(&self) -> bool {
        true
    }

    fn read_web(&self, url: url::Url) -> LocalBoxFuture<'_, Result<Value>> {
        let host = url.host_str().unwrap().to_owned();
        let searches = ["duckduckgo.com", "in.search.yahoo.com", "www.bing.com"].contains(&host.as_str());
        if searches {
            let india = host.starts_with("in.") || url.query_pairs().any(|(k, v)| (k == "kl" && v == "in-en") || (k == "mkt" && v == "en-IN"));
            assert!(india, "results for India: {url}");
            assert!(url.query_pairs().any(|(k, v)| ["q", "p"].contains(&&*k) && v == "last metro Jaipur"), "{url}");
        }
        self.seen.borrow_mut().push(host.clone());
        let end = if host == "moved.example.in" { "http://192.168.1.1/admin".to_owned() } else { url.to_string() };
        let text = match (self.blocked.contains(&host.as_str()), searches) {
            (true, _) if host.ends_with("yahoo.com") => "Unexpected error. Please try again.",
            (true, _) => "Unfortunately, bots use DuckDuckGo too.",
            // Bing sometimes takes only one word of the search.
            (false, true) if host.ends_with("bing.com") => "Last: the meaning of the word last in a dictionary.",
            _ => "The last metro leaves at 11 PM.",
        };
        let links = json!([{ "name": "Settings of the search", "url": format!("https://{host}/settings") }, { "name": "Times of the metro", "url": "https://metro.example.in/times" }]);
        Box::pin(async move { Ok(json!({ "url": end, "title": "A page", "text": text, "links": links })) })
    }
}

async fn web(blocked: &'static [&'static str], tool: &str, args: Value) -> (Result<String>, Vec<String>) {
    let seen = Rc::<RefCell<Vec<String>>>::default();
    let desktop = Desktop::new(Rc::new(Driver::new("none", &[])), Web { blocked, seen: seen.clone() });
    let hands = desktop.hands(&Settings::default());
    let tool = hands.tools.iter().find(|t| t.name == tool).unwrap();
    let answer = tool.run(args.as_object().unwrap().clone()).await.map(|output| output.text);
    let seen = seen.borrow().clone();
    (answer, seen)
}

#[tokio::test]
async fn looks_things_up_and_takes_another_search_when_one_asks_for_a_human() {
    let query = json!({ "query": "last metro Jaipur" });
    let (answer, seen) = web(&[], "look_up", query.clone()).await;
    let answer = answer.unwrap();
    assert!(answer.contains("11 PM") && answer.contains("https://metro.example.in/times") && !answer.contains("/settings"), "{answer}");
    assert_eq!(seen, ["duckduckgo.com"]);
    let (answer, seen) = web(&["duckduckgo.com"], "look_up", query.clone()).await;
    assert!(answer.unwrap().contains("11 PM"));
    assert_eq!(seen, ["duckduckgo.com", "in.search.yahoo.com"]);
    // Weak results are better than none, but only after the other searches.
    let (answer, seen) = web(&["duckduckgo.com", "in.search.yahoo.com"], "look_up", query.clone()).await;
    assert!(answer.unwrap().contains("dictionary") && seen.len() == 3);
    let (answer, _) = web(&["duckduckgo.com", "in.search.yahoo.com", "www.bing.com"], "look_up", query).await;
    assert!(answer.unwrap_err().to_string().contains("open_website"));
}

#[tokio::test]
async fn reads_only_public_websites() {
    let (answer, _) = web(&[], "read_website", json!({ "url": "metro.example.in/times" })).await;
    assert!(answer.unwrap().contains("11 PM"));
    for bad in [
        "file:///C:/Windows/win.ini",
        "http://localhost:8080",
        "http://127.0.0.1",
        "http://2130706433",
        "http://192.168.1.1/admin",
        "http://10.0.0.5",
        "http://169.254.169.254/",
        "http://[::1]/",
        "http://router/",
        "http://printer.local/",
    ] {
        let (answer, seen) = web(&[], "read_website", json!({ "url": bad })).await;
        assert!(answer.is_err() && seen.is_empty(), "{bad}");
    }
}

#[tokio::test]
async fn does_not_read_a_website_that_leads_into_the_home_network() {
    let (answer, seen) = web(&[], "read_website", json!({ "url": "moved.example.in" })).await;
    let error = answer.unwrap_err().to_string();
    assert!(error.contains("not a public website") && !error.contains("11 PM"), "{error}");
    assert_eq!(seen, ["moved.example.in"]);
    for home in ["10.1.2.3", "127.0.0.1", "169.254.169.254", "100.64.0.1", "::1", "fd00::1", "fe80::1", "::ffff:192.168.1.1", "0.0.0.0"] {
        assert!(!is_public_ip(home.parse().unwrap()), "{home}");
    }
    for open in ["1.1.1.1", "2606:4700::1111", "::ffff:1.1.1.1"] {
        assert!(is_public_ip(open.parse().unwrap()), "{open}");
    }
}

#[tokio::test]
async fn one_request_reads_only_so_many_pages_and_the_user_can_turn_it_off() {
    let desktop = || Desktop::new(Rc::new(Driver::new("none", &[])), Web { blocked: &[], seen: Rc::default() });
    let hands = desktop().hands(&Settings::default());
    let read = hands.tools.iter().find(|t| t.name == "read_website").unwrap();
    let page = json!({ "url": "metro.example.in" }).as_object().unwrap().clone();
    for _ in 0..PAGES {
        read.run(page.clone()).await.unwrap();
    }
    assert!(read.run(page.clone()).await.unwrap_err().to_string().contains("enough pages"));
    drop((hands.place)()); // The next request starts.
    read.run(page).await.unwrap();

    let off = desktop().hands(&Settings { background_lookup: false, ..Settings::default() });
    assert!(off.tools.iter().all(|t| t.name != "look_up" && t.name != "read_website"));
    assert!(off.tools.iter().any(|t| t.name == "open_website"));
}
