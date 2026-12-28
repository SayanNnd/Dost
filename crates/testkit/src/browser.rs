//! Starts Chromium with the extension and talks to it over the DevTools protocol. On Windows it also opens pages in Edge.
use std::{
    collections::HashMap,
    path::PathBuf,
    process::Stdio,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::{
    process::{Child, Command},
    sync::{mpsc, oneshot},
    time::timeout,
};
use tokio_tungstenite::{connect_async, tungstenite::Message};

use crate::{Page, Result, pages::Site, root, wait_for};

/// The address of the practice pages as a public website. Dost reads no 127.0.0.1 in the background, and it has no switch
/// for that. So the tests change where this name leads, in the command line of their browser, and nothing in Dost.
const PUBLIC: &str = "metro.example.in";

type Waiting = Arc<Mutex<HashMap<u64, oneshot::Sender<Value>>>>;

pub struct Chromium {
    child: Child,
    requests: mpsc::UnboundedSender<Message>,
    waiting: Waiting,
    next: AtomicU64,
    _profile: TempDir,
}

/// DOST_CHROMIUM, or the one that Playwright downloaded, or the one of the system. Google Chrome does not load extensions this way.
fn chromium() -> PathBuf {
    if let Some(path) = std::env::var_os("DOST_CHROMIUM") {
        return path.into();
    }
    let home = std::env::home_dir().unwrap_or_default();
    let caches = [home.join(".cache/ms-playwright"), home.join("Library/Caches/ms-playwright"), home.join("AppData/Local/ms-playwright")];
    let mut found: Vec<PathBuf> = caches
        .iter()
        .filter_map(|cache| std::fs::read_dir(cache).ok())
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.file_name().is_some_and(|n| n.to_string_lossy().starts_with("chromium-")))
        .flat_map(|path| ["chrome-linux64/chrome", "chrome-linux/chrome", "chrome-win64/chrome.exe", "chrome-win/chrome.exe"].map(|p| path.join(p)))
        .chain(["/usr/bin/chromium", "/usr/bin/chromium-browser"].map(PathBuf::from))
        .filter(|path| path.exists())
        .collect();
    found.sort_by_key(|path| std::cmp::Reverse(path.to_string_lossy().contains("ms-playwright").then(|| path.clone())));
    found.into_iter().next().expect("Chromium. Install it, or set DOST_CHROMIUM to its path")
}

impl Chromium {
    async fn start(mic: bool) -> Self {
        let extension = root().join("dist/extension");
        assert!(extension.join("manifest.json").exists(), "Make the extension first: cargo xtask extension");
        let extension = extension.display().to_string();
        let profile = tempfile::Builder::new().prefix("dost-").tempdir().unwrap();
        let mut command = Command::new(chromium());
        command
            .args([
                "--headless=new",
                "--remote-debugging-port=0",
                "--no-first-run",
                "--no-default-browser-check",
                "--disable-background-networking",
                "--window-size=1280,800",
            ])
            .args(["--disable-background-timer-throttling", "--disable-renderer-backgrounding", "--disable-backgrounding-occluded-windows", "--mute-audio"])
            .args(["--autoplay-policy=no-user-gesture-required", "--disable-features=DisableLoadExtensionCommandLineSwitch,HttpsUpgrades"])
            // The practice pages under the name of a website. Only this Chromium knows that name.
            .arg(format!("--host-resolver-rules=MAP {PUBLIC} 127.0.0.1"))
            .arg(format!("--user-data-dir={}", profile.path().display()))
            .arg(format!("--disable-extensions-except={extension}"))
            .arg(format!("--load-extension={extension}"));
        if mic {
            command.args(["--use-fake-ui-for-media-stream", "--use-fake-device-for-media-stream"]);
        }
        if std::env::var_os("CI").is_some() {
            command.arg("--no-sandbox"); // The machines of GitHub do not allow the sandbox of Chromium.
        }
        let child =
            command.arg("about:blank").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).kill_on_drop(true).spawn().expect("Chromium starts");
        let file = profile.path().join("DevToolsActivePort");
        let address = wait_for("Chromium", 15_000, async || {
            let text = std::fs::read_to_string(&file).map_err(|e| e.to_string())?;
            Ok(text.split_once('\n').map(|(port, path)| format!("ws://127.0.0.1:{port}{path}")))
        })
        .await;
        let (socket, _) = connect_async(address).await.expect("DevTools answers");
        let (mut sink, mut stream) = socket.split();
        let (requests, mut to_send) = mpsc::unbounded_channel::<Message>();
        let waiting = Waiting::default();
        let answered = waiting.clone();
        tokio::spawn(async move {
            while let Some(message) = to_send.recv().await {
                if sink.send(message).await.is_err() {
                    return;
                }
            }
        });
        tokio::spawn(async move {
            while let Some(Ok(message)) = stream.next().await {
                let Ok(answer) = serde_json::from_str::<Value>(message.to_text().unwrap_or_default()) else { continue };
                if let Some(reply) = answer["id"].as_u64().and_then(|id| answered.lock().unwrap().remove(&id)) {
                    let _ = reply.send(answer);
                }
            }
            answered.lock().unwrap().clear();
        });
        Self { child, requests, waiting, next: AtomicU64::new(1), _profile: profile }
    }

    async fn call(&self, session: Option<&str>, method: &str, params: Value) -> Result<Value> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (reply, answer) = oneshot::channel();
        self.waiting.lock().unwrap().insert(id, reply);
        let mut request = json!({ "id": id, "method": method, "params": params });
        if let Some(session) = session {
            request["sessionId"] = session.into();
        }
        self.requests.send(Message::text(request.to_string())).map_err(|_| "Chromium closed")?;
        let mut answer = timeout(Duration::from_secs(10), answer).await.map_err(|_| format!("{method} takes too long"))?.map_err(|_| "Chromium closed")?;
        if answer["error"].is_object() { Err(answer["error"].to_string()) } else { Ok(answer["result"].take()) }
    }

    /// Waits for a page or a worker whose address contains this text.
    async fn find(&self, kind: &str, address: &str) -> Tab<'_> {
        let id = wait_for(address, 15_000, async || {
            let targets = self.call(None, "Target.getTargets", json!({})).await?;
            let all = targets["targetInfos"].as_array().cloned().unwrap_or_default();
            let found = all.iter().find(|t| t["type"] == kind && t["url"].as_str().is_some_and(|u| u.contains(address)));
            Ok(found.and_then(|t| t["targetId"].as_str().map(str::to_owned)))
        })
        .await;
        self.attach(id).await
    }

    async fn attach(&self, id: String) -> Tab<'_> {
        let attached = self.call(None, "Target.attachToTarget", json!({ "targetId": id, "flatten": true })).await.unwrap();
        Tab { browser: self, id, session: attached["sessionId"].as_str().unwrap().to_owned() }
    }

    async fn new_tab(&self, url: &str) -> Tab<'_> {
        let made = self.call(None, "Target.createTarget", json!({ "url": url })).await.unwrap();
        self.attach(made["targetId"].as_str().unwrap().to_owned()).await
    }
}

/// A page, or the service worker of the extension.
pub struct Tab<'a> {
    browser: &'a Chromium,
    id: String,
    session: String,
}

impl Page for Tab<'_> {
    async fn eval(&self, script: &str) -> Result<Value> {
        let params = json!({ "expression": script, "awaitPromise": true, "returnByValue": true, "userGesture": true });
        let mut answer = self.browser.call(Some(&self.session), "Runtime.evaluate", params).await?;
        if answer["exceptionDetails"].is_object() { Err(answer["exceptionDetails"].to_string()) } else { Ok(answer["result"]["value"].take()) }
    }
}

impl Tab<'_> {
    pub async fn close(self) {
        self.browser.call(None, "Target.closeTarget", json!({ "targetId": self.id })).await.unwrap();
    }
}

/// Chromium with the extension, and a server for the practice pages.
pub struct Extension {
    pub site: Site,
    browser: Chromium,
}

impl Extension {
    pub async fn launch(settings: Value, mic: bool) -> Self {
        let (site, browser) = tokio::join!(Site::serve(), Chromium::start(mic));
        let dost = Self { site, browser };
        // The first install opens the settings page. Wait for that, then nothing else moves.
        dost.browser.find("page", "setup.html").await;
        // Chromium can start the worker again during the install, so look for it each time.
        wait_for("chrome.storage", 15_000, async || dost.worker().await.eval("globalThis.chrome?.storage ? true : null").await.map(|v| v.as_bool())).await;
        let worker = dost.worker().await;
        worker.eval(&format!("chrome.storage.local.set({settings}).then(() => true)")).await.unwrap();
        dost
    }

    pub async fn worker(&self) -> Tab<'_> {
        self.browser.find("service_worker", "/extension/background.js").await
    }

    /// The settings page, which opened by itself at the install.
    pub async fn setup(&self) -> Tab<'_> {
        let page = self.browser.find("page", "setup.html").await;
        // Its buttons work only after the script is there.
        wait_for("the settings page", 15_000, async || Ok((page.eval("Boolean(document.getElementById('form')?.onsubmit)").await? == true).then_some(())))
            .await;
        page
    }

    /// Opens a practice page in a tab that the user looks at.
    pub async fn page(&self, name: &str) -> Tab<'_> {
        let tab = self.browser.new_tab(&format!("{}/{name}", self.site.url)).await;
        wait_for(name, 10_000, async || {
            Ok((tab.eval(&format!("document.readyState === 'complete' && location.href.endsWith('{name}')")).await? == true).then_some(()))
        })
        .await;
        tab
    }

    /// The address of a practice page that looks like a public website.
    pub fn public(&self, name: &str) -> String {
        format!("{}/{name}", self.site.url.replace("127.0.0.1", PUBLIC))
    }

    /// Opens Dost in its own small window, as a click on a notification does.
    pub async fn open_dost(&self) -> Tab<'_> {
        let open = "chrome.windows.create({ url: 'extension/panel/panel.html', type: 'popup', width: 400, height: 700 }).then(() => true)";
        self.worker().await.eval(open).await.unwrap();
        let panel = self.browser.find("page", "panel.html").await;
        // The buttons work only after the engine is there.
        wait_for("the panel", 15_000, async || Ok((panel.eval("Boolean(document.getElementById('talk')?.onclick)").await? == true).then_some(()))).await;
        panel
    }

    pub async fn close(mut self) {
        let _ = self.browser.call(None, "Browser.close", json!({})).await;
        if timeout(Duration::from_secs(5), self.browser.child.wait()).await.is_err() {
            let _ = self.browser.child.kill().await;
        }
    }
}

/// A practice page in Microsoft Edge, in its own window and with an empty profile.
pub struct Edge {
    child: Child,
    _profile: TempDir,
}

impl Edge {
    pub fn open(url: &str) -> Self {
        let places = ["ProgramFiles(x86)", "ProgramFiles"].into_iter().filter_map(std::env::var_os);
        let edge = places.map(|dir| PathBuf::from(dir).join("Microsoft/Edge/Application/msedge.exe")).find(|p| p.exists()).expect("Microsoft Edge");
        let profile = tempfile::Builder::new().prefix("dost-edge-").tempdir().unwrap();
        let child = Command::new(edge)
            .arg(format!("--app={url}"))
            .arg(format!("--user-data-dir={}", profile.path().display()))
            .args(["--no-first-run", "--window-size=1000,800"])
            .spawn()
            .expect("Edge starts");
        Self { child, _profile: profile }
    }
}

impl Drop for Edge {
    fn drop(&mut self) {
        // Edge has many processes.
        if let Some(pid) = self.child.id() {
            taskkill(&["/pid", &pid.to_string(), "/t", "/f"]);
        }
    }
}

/// A practice page in a Chromium window of its own, with an empty profile. On Linux Chromium shows its pages to
/// screen readers only when the accessibility switch of the desktop was on at its start, as the driver turns it on.
#[cfg(target_os = "linux")]
pub struct ChromiumWindow {
    child: Child,
    _profile: TempDir,
}

#[cfg(target_os = "linux")]
impl ChromiumWindow {
    pub fn open(url: &str) -> Self {
        let profile = tempfile::Builder::new().prefix("dost-chromium-").tempdir().unwrap();
        let mut command = Command::new(chromium());
        command.arg(format!("--app={url}")).arg(format!("--user-data-dir={}", profile.path().display())).args([
            "--no-first-run",
            "--no-default-browser-check",
            "--password-store=basic",
            "--window-size=1000,800",
        ]);
        if std::env::var_os("CI").is_some() {
            command.arg("--no-sandbox");
        }
        // A group of its own, so that the end of the test ends all of its processes.
        let child = command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).process_group(0).spawn().expect("Chromium starts");
        Self { child, _profile: profile }
    }
}

#[cfg(target_os = "linux")]
impl Drop for ChromiumWindow {
    fn drop(&mut self) {
        if let Some(pid) = self.child.id() {
            let _ = std::process::Command::new("kill").args(["-KILL", "--", &format!("-{pid}")]).status();
        }
    }
}

pub fn taskkill(args: &[&str]) {
    let _ = std::process::Command::new("taskkill").args(args).stdout(Stdio::null()).stderr(Stdio::null()).status();
}
