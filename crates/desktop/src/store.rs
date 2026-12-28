//! Settings and saved tasks: two small JSON files in the user's app folder. Windows encrypts the API key for this user.
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
    time::Duration,
};

use base64::{Engine, prelude::BASE64_STANDARD};
use dost_core::{
    Error, LocalBoxFuture, Result,
    later::{Store, Task},
    memory,
    settings::Settings,
    usage::{Count, Day},
};
use serde_json::{Map, Value, json};

use crate::linkedin::Account;

/// Encrypts the API key and other secrets of the user.
pub trait Vault {
    fn lock(&self, text: &str) -> Option<Vec<u8>>;
    fn open(&self, bytes: &[u8]) -> Option<String>;
}

async fn read(file: &Path) -> Option<Value> {
    serde_json::from_slice(&tokio::fs::read(file).await.ok()?).ok()
}

/// On Windows a virus scanner can hold a file for a moment after it was written. Then the swap works a little later.
const SWAPS: usize = 8;
const SWAP: Duration = Duration::from_millis(25);

/// Writes a new file and then swaps it in, so a crash cannot leave half a file.
async fn write(file: &Path, value: &Value) -> Result<()> {
    let new = file.with_extension("json.new");
    let text = serde_json::to_vec_pretty(value)?;
    let work = async {
        let mut options = tokio::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        options.mode(0o600);
        let mut out = options.open(&new).await?;
        tokio::io::AsyncWriteExt::write_all(&mut out, &text).await?;
        out.sync_all().await?;
        drop(out);
        let mut tries = 1;
        while let Err(error) = tokio::fs::rename(&new, file).await {
            if error.kind() != io::ErrorKind::PermissionDenied || tries == SWAPS {
                return Err(error);
            }
            tries += 1;
            tokio::time::sleep(SWAP).await;
        }
        Ok(())
    };
    work.await.map_err(|e: io::Error| Error::new(format!("Dost could not save the file: {e}")))
}

/// The same without waiting for others, for a file that must be on the disk before the next step.
pub(crate) fn put(file: &Path, value: &impl serde::Serialize) -> io::Result<()> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let new = file.with_extension("json.new");
    let mut options = std::fs::File::options();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut out = options.open(&new)?;
    io::Write::write_all(&mut out, &serde_json::to_vec_pretty(value)?)?;
    out.sync_all()?;
    drop(out);
    let mut tries = 1;
    loop {
        match std::fs::rename(&new, file) {
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied && tries < SWAPS => std::thread::sleep(SWAP),
            result => return result,
        }
        tries += 1;
    }
}

/// What the settings window can change. Everything else stays as it is in the file.
const CHANGES: [&str; 36] = [
    "chatModel",
    "callGuard",
    "mcpGate",
    "freefall",
    "dictation",
    "reasoning",
    "replyReader",
    "planning",
    "memory",
    "language",
    "mascot",
    "sounds",
    "custom",
    "profanity",
    "funny",
    "size",
    "startWithComputer",
    "speechInput",
    "spokenReplies",
    "pictures",
    "translation",
    "riskCheck",
    "tasks",
    "holdToTalk",
    "runCommands",
    "fillPrivate",
    "useTerminals",
    "trustRequests",
    "screens",
    "backgroundLookup",
    "userName",
    "backgroundJobs",
    "jobWorker",
    "jobLimit",
    "elder",
    "trusted",
];

pub struct SettingsStore {
    file: PathBuf,
    vault: Option<Box<dyn Vault>>,
}

impl SettingsStore {
    /// Without a vault the key stays plain text: in tests, and on systems where Dost is only for development.
    pub fn new(folder: &Path, vault: Option<Box<dyn Vault>>) -> Self {
        Self { file: folder.join("settings.json"), vault }
    }

    pub async fn load(&self) -> Settings {
        let mut saved = match read(&self.file).await {
            Some(Value::Object(saved)) => saved,
            // Without a file, this is a new user. A broken file belongs to somebody who made choices.
            _ if tokio::fs::try_exists(&self.file).await.is_ok_and(|there| !there) => return Settings::default(),
            _ => Map::new(),
        };
        let key = saved.remove("key").and_then(|k| k.as_str().map(str::to_owned)).unwrap_or_default();
        // Without an answer from the vault, the file came from another user or computer. Then ask for the key again.
        let api_key = match &self.vault {
            Some(vault) => BASE64_STANDARD.decode(key).ok().and_then(|k| vault.open(&k)).unwrap_or_default(),
            None => key,
        };
        Settings { api_key, ..Settings::from_saved(saved) }
    }

    pub async fn save(&self, change: &Value) -> Result<Settings> {
        let old = self.load().await;
        let mut next = serde_json::to_value(&old)?;
        for key in CHANGES {
            if let Some(value) = change.get(key) {
                next[key] = value.clone();
            }
        }
        let mut next = Settings { api_key: old.api_key, ..serde_json::from_value(next)? };
        if let Some(key) = change["apiKey"].as_str().filter(|k| !k.is_empty()) {
            next.api_key = key.to_owned();
        }
        let key = match &self.vault {
            _ if next.api_key.is_empty() => String::new(),
            Some(vault) => BASE64_STANDARD.encode(vault.lock(&next.api_key).ok_or_else(|| Error::new("Dost could not encrypt the API key."))?),
            None => next.api_key.clone(),
        };
        let mut file = serde_json::to_value(Settings { api_key: String::new(), ..next.clone() })?;
        file["key"] = json!(key);
        write(&self.file, &file).await?;
        Ok(next)
    }
}

/// The GitHub account that the user connected.
#[derive(Clone)]
pub struct GithubAccount {
    pub repo: String,
    /// The name of the account, for the settings page.
    pub account: String,
    pub token: String,
}

/// The connections to other services, in a file of their own. A token is locked like the API key. It never goes in the settings, to a page or to a model.
pub struct ConnectionStore {
    file: PathBuf,
    vault: Option<Box<dyn Vault>>,
}

const GITHUB: &str = "github";
const LINKEDIN: &str = "linkedin";

impl ConnectionStore {
    pub fn new(folder: &Path, vault: Option<Box<dyn Vault>>) -> Self {
        Self { file: folder.join("connections.json"), vault }
    }

    async fn all(&self) -> Map<String, Value> {
        match read(&self.file).await {
            Some(Value::Object(all)) => all,
            _ => Map::new(),
        }
    }

    /// What is there about one service, and its token.
    async fn get(&self, service: &str) -> Option<(Value, String)> {
        let saved = self.all().await.remove(service)?;
        let locked = saved["token"].as_str()?;
        let token = match &self.vault {
            Some(vault) => vault.open(&BASE64_STANDARD.decode(locked).ok()?)?,
            None => locked.to_owned(),
        };
        Some((saved, token))
    }

    async fn put(&self, service: &str, mut about: Value, token: &str) -> Result<()> {
        about["token"] = match &self.vault {
            Some(vault) => BASE64_STANDARD.encode(vault.lock(token).ok_or_else(|| Error::new("Dost could not encrypt the token."))?),
            None => token.to_owned(),
        }
        .into();
        let mut all = self.all().await;
        all.insert(service.to_owned(), about);
        write(&self.file, &Value::Object(all)).await
    }

    /// The token is gone from this computer after this. Without any connection the file goes too.
    async fn remove(&self, service: &str) -> Result<()> {
        let mut all = self.all().await;
        all.remove(service);
        if !all.is_empty() {
            return write(&self.file, &Value::Object(all)).await;
        }
        match tokio::fs::remove_file(&self.file).await {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(Error::new(format!("Dost could not delete the connection: {e}"))),
            _ => Ok(()),
        }
    }

    pub async fn github(&self) -> Option<GithubAccount> {
        let (saved, token) = self.get(GITHUB).await?;
        let word = |key: &str| saved[key].as_str().map(str::to_owned);
        Some(GithubAccount { repo: word("repo")?, account: word("account")?, token })
    }

    pub async fn connect_github(&self, account: &GithubAccount) -> Result<()> {
        self.put(GITHUB, json!({ "repo": account.repo, "account": account.account }), &account.token).await
    }

    pub async fn disconnect_github(&self) -> Result<()> {
        self.remove(GITHUB).await
    }

    /// The LinkedIn account and its token.
    pub async fn linkedin(&self) -> Option<(Account, String)> {
        let (saved, token) = self.get(LINKEDIN).await?;
        Some((serde_json::from_value(saved["account"].clone()).ok()?, token))
    }

    pub async fn connect_linkedin(&self, account: &Account, token: &str) -> Result<()> {
        self.put(LINKEDIN, json!({ "account": account }), token).await
    }

    pub async fn disconnect_linkedin(&self) -> Result<()> {
        self.remove(LINKEDIN).await
    }
}

pub struct ListStore(PathBuf);

impl ListStore {
    pub fn new(folder: &Path, name: &str) -> Self {
        Self(folder.join(format!("{name}.json")))
    }
}

impl Store for ListStore {
    fn load(&self) -> LocalBoxFuture<'_, Result<Vec<Task>>> {
        Box::pin(async { Ok(read(&self.0).await.and_then(|list| serde_json::from_value(list).ok()).unwrap_or_default()) })
    }

    fn save(&self, list: Vec<Task>) -> LocalBoxFuture<'_, Result<()>> {
        Box::pin(async move { write(&self.0, &serde_json::to_value(list)?).await })
    }
}

/// What Dost remembers, as a plain file. The user can read it, and the settings change it.
pub struct MemoStore(PathBuf);

impl MemoStore {
    pub fn new(folder: &Path) -> Self {
        Self(folder.join("memory.json"))
    }
}

impl memory::Store for MemoStore {
    fn load(&self) -> LocalBoxFuture<'_, Result<Vec<memory::Memo>>> {
        Box::pin(async { Ok(read(&self.0).await.and_then(|list| serde_json::from_value(list).ok()).unwrap_or_default()) })
    }

    fn save(&self, list: Vec<memory::Memo>) -> LocalBoxFuture<'_, Result<()>> {
        Box::pin(async move { write(&self.0, &serde_json::to_value(list)?).await })
    }
}

/// The numbers for the dashboard, for each day. Only counts, never words.
pub struct UsageStore {
    file: PathBuf,
    days: RefCell<BTreeMap<String, Day>>,
    changed: Cell<bool>,
}

/// A little more than a year.
const DAYS: usize = 400;

impl UsageStore {
    pub async fn load(folder: &Path) -> Self {
        let file = folder.join("usage.json");
        let days = read(&file).await.and_then(|days| serde_json::from_value(days).ok()).unwrap_or_default();
        Self { file, days: RefCell::new(days), changed: Cell::new(false) }
    }

    /// `day` is a date such as 2026-12-25.
    pub fn change(&self, day: &str, change: impl FnOnce(&mut Day)) {
        let mut days = self.days.borrow_mut();
        change(days.entry(day.to_owned()).or_default());
        while days.len() > DAYS {
            days.pop_first();
        }
        self.changed.set(true);
    }

    pub fn count(&self, day: &str, model: &str, count: &Count) {
        self.change(day, |day| day.models.entry(model.to_owned()).or_default().add(count));
    }

    /// Each day with its price in rupees, for each model.
    pub fn show(&self) -> Value {
        let days = self.days.borrow();
        let shown = days.iter().map(|(date, day)| {
            let mut all = json!(day);
            for (model, count) in &day.models {
                all["models"][model]["rupees"] = count.rupees(model).into();
            }
            (date.clone(), all)
        });
        Value::Object(shown.collect())
    }

    /// Writes the file when something changed. After a problem it tries again the next time.
    pub async fn save(&self) {
        if !self.changed.replace(false) {
            return;
        }
        let days = json!(*self.days.borrow());
        if let Err(error) = write(&self.file, &days).await {
            self.changed.set(true);
            eprintln!("{error}");
        }
    }
}

/// The encryption of the operating system, when it has one that Dost uses.
pub fn system_vault() -> Option<Box<dyn Vault>> {
    #[cfg(windows)]
    return Some(Box::new(dpapi::Dpapi));
    #[cfg(not(windows))]
    None
}

#[cfg(windows)]
mod dpapi {
    use windows::{
        Win32::{
            Foundation::{HLOCAL, LocalFree},
            Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData},
        },
        core::PCWSTR,
    };

    use super::Vault;

    /// Only this user on this computer can read what it locks.
    pub struct Dpapi;

    fn blob(bytes: &[u8]) -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB { cbData: bytes.len() as u32, pbData: bytes.as_ptr().cast_mut() }
    }

    fn take(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
        // SAFETY: Windows filled `out`, and Dost has to free it.
        unsafe {
            let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
            LocalFree(Some(HLOCAL(out.pbData.cast())));
            bytes
        }
    }

    impl Vault for Dpapi {
        fn lock(&self, text: &str) -> Option<Vec<u8>> {
            let mut out = CRYPT_INTEGER_BLOB::default();
            unsafe { CryptProtectData(&blob(text.as_bytes()), PCWSTR::null(), None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out) }.ok()?;
            Some(take(out))
        }

        fn open(&self, bytes: &[u8]) -> Option<String> {
            let mut out = CRYPT_INTEGER_BLOB::default();
            unsafe { CryptUnprotectData(&blob(bytes), None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out) }.ok()?;
            String::from_utf8(take(out)).ok()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_size_stays_after_a_restart_and_an_old_profile_gets_medium() {
        let place = tempfile::tempdir().unwrap();
        let folder = place.path();
        std::fs::write(folder.join("settings.json"), r#"{ "language": "ta-IN", "mascot": "mithu" }"#).unwrap();
        let old = SettingsStore::new(folder, None).load().await;
        assert_eq!((old.size.as_str(), old.mascot.as_str()), ("medium", "mithu"));
        SettingsStore::new(folder, None).save(&json!({ "size": "large" })).await.unwrap();
        let new = SettingsStore::new(folder, None).load().await;
        assert_eq!((new.size.as_str(), new.language.as_str()), ("large", "ta-IN"));
    }

    /// The welcome tour saves one thing after the other, and all other switches keep what a new user gets.
    #[tokio::test]
    async fn a_new_user_keeps_the_new_defaults_and_an_old_profile_keeps_its_own() {
        let place = tempfile::tempdir().unwrap();
        let load = async || SettingsStore::new(place.path(), None).load().await;
        assert_eq!(load().await, Settings::default());
        SettingsStore::new(place.path(), None).save(&json!({ "userName": "Asha" })).await.unwrap();
        assert_eq!(load().await, Settings { user_name: "Asha".into(), ..Settings::default() });

        // From version 0.1, which did not have some of the switches. The next change saves them as they were.
        let old = r#"{ "language": "ta-IN", "planning": true, "memory": false, "trustRequests": false }"#;
        std::fs::write(place.path().join("settings.json"), old).unwrap();
        for _ in 0..2 {
            let kept = load().await;
            assert!(kept.planning && !kept.memory && !kept.trust_requests && !kept.freefall && !kept.use_terminals && !kept.screens);
            assert_eq!((kept.language.as_str(), kept.reply_reader.as_str()), ("ta-IN", "prism"));
            SettingsStore::new(place.path(), None).save(&json!({ "size": "large" })).await.unwrap();
        }
        std::fs::write(place.path().join("settings.json"), "{ broken").unwrap();
        assert!(!load().await.trust_requests);
    }

    #[tokio::test]
    async fn every_switch_of_the_settings_stays_after_a_restart() {
        let place = tempfile::tempdir().unwrap();
        let all = serde_json::to_value(Settings::default()).unwrap();
        // The voice is from before the birds, and only a developer changes the address and the model.
        for (key, value) in all.as_object().unwrap().iter().filter(|(_, value)| value.is_boolean()) {
            let other = !value.as_bool().unwrap();
            SettingsStore::new(place.path(), None).save(&json!({ key: other })).await.unwrap();
            let saved = serde_json::to_value(SettingsStore::new(place.path(), None).load().await).unwrap();
            assert_eq!(saved[key], other, "{key}");
        }
    }

    #[tokio::test]
    async fn the_numbers_of_a_day_add_up_and_stay_after_a_restart() {
        let place = tempfile::tempdir().unwrap();
        let store = UsageStore::load(place.path()).await;
        let count = Count { requests: 1, input: 1_000_000, ..Count::default() };
        store.count("2026-12-25", "chat", &count);
        store.count("2026-12-25", "chat", &count);
        store.change("2026-12-26", |day| day.asked += 1);
        store.save().await;
        let shown = UsageStore::load(place.path()).await.show();
        assert_eq!((&shown["2026-12-25"]["models"]["chat"]["requests"], &shown["2026-12-26"]["asked"]), (&json!(2), &json!(1)));
        assert_eq!(shown["2026-12-25"]["models"]["chat"]["rupees"], 20.0);
    }
}
