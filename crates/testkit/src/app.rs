//! Starts the real app with an empty folder, an imitation of Sarvam and a false microphone.
//! In a test the app takes scripts for its windows on standard input, one JSON object on each line.
use std::{cell::Cell, path::PathBuf, process::Stdio};

use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines},
    process::{Child, ChildStdin, ChildStdout, Command},
    sync::Mutex,
    time::{Duration, timeout},
};

use crate::{Page, Result, wait_for};

pub struct App {
    child: Child,
    pipe: Mutex<(ChildStdin, Lines<BufReader<ChildStdout>>)>,
    next: Cell<u64>,
    _folder: TempDir,
}

/// One window of the app.
pub struct Window<'a> {
    app: &'a App,
    name: &'static str,
}

impl App {
    /// `built` is the program that cargo made. DOST_APP is the path of an installed Dost, to test that one.
    /// `driver` is "practice" or "windows". Without a key in the settings, it is the first start of a new user. With one, somebody used Dost before,
    /// so the switches that only a new user gets are off.
    pub async fn launch(built: &str, settings: Value, driver: &str, later: Value) -> Self {
        Self::launch_with_web(built, settings, driver, later, "").await
    }

    /// `web` is the host and port of the practice pages. In the reader of Dost, every name that ends in .example then leads there.
    pub async fn launch_with_web(built: &str, settings: Value, driver: &str, later: Value, web: &str) -> Self {
        let folder = tempfile::Builder::new().prefix("dost-app-").tempdir().unwrap();
        std::fs::write(folder.path().join("later.json"), later.to_string()).unwrap();
        if settings["apiKey"].is_string() {
            std::fs::write(folder.path().join("settings.json"), "{}").unwrap();
        }
        let program = std::env::var_os("DOST_APP").map_or_else(|| PathBuf::from(built), PathBuf::from);
        let mut command = Command::new(&program);
        if !web.is_empty() {
            command.env("DOST_TEST_WEB", web);
        }
        let mut child = command
            .env("DOST_TEST_FOLDER", folder.path())
            .env("DOST_TEST_SETTINGS", settings.to_string())
            .env("DOST_DRIVER", driver)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .unwrap_or_else(|e| panic!("{} did not start: {e}", program.display()));
        let pipe = Mutex::new((child.stdin.take().unwrap(), BufReader::new(child.stdout.take().unwrap()).lines()));
        let app = Self { child, pipe, next: Cell::new(1), _folder: folder };
        // A cold WebView2 launch on CI can take time. Wait for the click handler,
        // which is installed after the window opens.
        let ready = "document.readyState === 'complete' && Boolean(document.getElementById('talk')?.onclick)";
        wait_for("the floating window", 45_000, async || Ok((app.overlay().eval(ready).await? == true).then_some(()))).await;
        app
    }

    pub fn overlay(&self) -> Window<'_> {
        Window { app: self, name: "overlay" }
    }

    pub fn settings(&self) -> Window<'_> {
        Window { app: self, name: "app" }
    }

    async fn call(&self, request: Value) -> Result<Value> {
        let mut pipe = self.pipe.lock().await;
        let id = self.next.replace(self.next.get() + 1);
        let mut request = request;
        request["id"] = id.into();
        pipe.0.write_all(format!("{request}\n").as_bytes()).await.map_err(|e| e.to_string())?;
        loop {
            let line = timeout(Duration::from_secs(10), pipe.1.next_line()).await.map_err(|_| "the app does not answer".to_owned())?;
            let line = line.map_err(|e| e.to_string())?.ok_or("the app ended")?;
            let Ok(mut answer) = serde_json::from_str::<Value>(&line) else { continue };
            if answer["id"] == id {
                return if answer["ok"] == true { Ok(answer["result"].take()) } else { Err(answer["error"].to_string()) };
            }
        }
    }

    /// What really happened on the practice computer.
    pub async fn done(&self) -> Value {
        self.call(json!({ "driver": "done" })).await.unwrap()
    }

    /// The user of the practice computer opens a new mail.
    pub async fn user_composes(&self) {
        self.call(json!({ "driver": "compose" })).await.unwrap();
    }

    /// The user of the practice computer clicks.
    pub async fn user_clicks(&self) {
        self.call(json!({ "driver": "move" })).await.unwrap();
    }

    /// Presses the shortcut or lets it go.
    pub async fn key(&self, down: bool) {
        self.call(json!({ "key": down })).await.unwrap();
    }

    /// Presses the shortcut for dictation or lets it go.
    pub async fn dictate_key(&self, down: bool) {
        self.call(json!({ "dictate": down })).await.unwrap();
    }

    /// A command for the practice computer, such as one that puts the cursor of the user somewhere.
    pub async fn driver(&self, command: &str) -> Value {
        self.call(json!({ "driver": command })).await.unwrap()
    }

    /// The user wants to type and has no mouse: the menu of the tray.
    pub async fn start_typing(&self) {
        self.call(json!({ "type": true })).await.unwrap();
    }

    /// The place of the floating window: visible, window and area as [x, y, width, height], and the scale of its screen.
    pub async fn place(&self) -> Value {
        self.call(json!({ "place": "overlay" })).await.unwrap()
    }

    /// The same for another window. Null while Dost has not made it.
    pub async fn place_of(&self, window: &str) -> Value {
        self.call(json!({ "place": window })).await.unwrap()
    }

    pub async fn shown(&self, visible: bool) {
        wait_for(&format!("the floating window: visible {visible}"), 5_000, async || Ok((self.place().await["visible"] == visible).then_some(()))).await;
    }

    pub async fn answer(&self, text: &str) -> String {
        self.overlay().see(".dost", text).await
    }

    pub async fn close(mut self) {
        let _ = self.pipe.lock().await.0.write_all(b"{\"quit\":true}\n").await;
        if timeout(Duration::from_secs(5), self.child.wait()).await.is_err() {
            println!("Dost did not quit in 5 s, so the test stopped it.");
            let _ = self.child.kill().await;
        }
    }
}

impl Page for Window<'_> {
    async fn eval(&self, script: &str) -> Result<Value> {
        self.app.call(json!({ "window": self.name, "eval": script })).await
    }
}

impl Window<'_> {
    pub async fn gone(&self, selector: &str) {
        let script = format!("document.querySelector({}).getClientRects().length === 0", Value::from(selector));
        wait_for(&format!("{selector} hides"), 10_000, async || Ok((self.eval(&script).await? == true).then_some(()))).await;
    }
}
