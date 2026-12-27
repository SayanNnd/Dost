//! What tests need. It works only when DOST_TEST_FOLDER is set at the start of the app: then a test
//! sends scripts for the windows on standard input, one JSON object on each line.
use std::{
    io::{BufRead, Write},
    path::PathBuf,
};

use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use crate::{
    dost::{Ask, Mail},
    windows,
};

pub struct Test {
    pub folder: PathBuf,
    pub settings: Value,
}

impl Test {
    pub fn from_environment() -> Option<Self> {
        let folder = std::env::var_os("DOST_TEST_FOLDER")?.into();
        let settings = std::env::var("DOST_TEST_SETTINGS").ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_else(|| json!({}));
        Some(Self { folder, settings })
    }
}

/// The address of the practice pages, for a test of the real reader. Then every name that ends in .example leads there.
pub fn web() -> Option<String> {
    std::env::var_os("DOST_TEST_FOLDER")?;
    std::env::var("DOST_TEST_WEB").ok()
}

pub fn answer(answer: &Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{answer}").and_then(|()| out.flush());
}

pub fn listen(app: AppHandle) {
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            let Ok(request) = serde_json::from_str::<Value>(&line) else { continue };
            if request["quit"] == true {
                break;
            }
            let id = request["id"].as_u64().unwrap_or_default();
            if let Some(command) = request["driver"].as_str() {
                app.state::<Mail>().send(Ask::Drive(id, command.to_owned()));
                continue;
            }
            if let Some(places) = request["glide"].as_array() {
                let places = places.iter().map(|at| (at[0].as_i64().unwrap_or(0) as i32, at[1].as_i64().unwrap_or(0) as i32)).collect();
                app.state::<Mail>().send(Ask::Glide(id, places));
                continue;
            }
            if let Some(down) = request["key"].as_bool() {
                app.state::<Mail>().send(Ask::Key(down));
                answer(&json!({ "id": id, "ok": true }));
                continue;
            }
            if let Some(down) = request["dictate"].as_bool() {
                app.state::<Mail>().send(Ask::DictateKey(down));
                answer(&json!({ "id": id, "ok": true }));
                continue;
            }
            if request["type"] == true {
                app.state::<Mail>().send(Ask::Type);
                answer(&json!({ "id": id, "ok": true }));
                continue;
            }
            if let Some(place) = request["place"].as_str() {
                answer(&json!({ "id": id, "ok": true, "result": windows::describe(&app, place) }));
                continue;
            }
            let (window, script) = (request["window"].as_str().unwrap_or_default(), request["eval"].as_str().unwrap_or_default());
            let script = format!(
                "(async () => {{ const say = (ok, value) => window.__TAURI__.core.invoke('test_result', {{ id: {id}, ok, value: value ?? null }}); \
                 try {{ say(true, await ({script})); }} catch (error) {{ say(false, String(error)); }} }})()"
            );
            let sent = app.get_webview_window(window).is_some_and(|w| w.eval(script).is_ok());
            if !sent {
                answer(&json!({ "id": id, "ok": false, "error": format!("the window {window} is not open") }));
            }
        }
        app.exit(0);
    });
}
