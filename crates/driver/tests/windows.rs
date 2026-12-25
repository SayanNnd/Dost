//! Real Windows, real programs. Runs on a Windows computer or on GitHub's Windows machines.
//! One test after the other, because all of them use the window in front. Do not touch the mouse while they run:
//! cargo test -p dost-driver --test windows -- --ignored --test-threads=1
#![cfg(windows)]
use std::{
    process::{Command, Stdio},
    time::Instant,
};

use dost_desktop::Driver;
use dost_testkit::{
    browser::{Edge, taskkill},
    pages::Site,
    sarvam::View,
    wait_for,
};
use serde_json::{Value, json};
use tokio::task::LocalSet;

fn driver() -> Driver {
    Driver::new(env!("CARGO_BIN_EXE_dost-driver"), &["--driver", "0"])
}

/// Reads the screen until it contains the words.
async fn see(driver: &Driver, words: &str) -> View {
    let text = wait_for(words, 15_000, async || {
        let text = driver.call("view", json!({})).await.map_err(|e| e.to_string())?["text"].as_str().unwrap_or_default().to_owned();
        if text.contains(words) { Ok(Some(text)) } else { Err(text) }
    });
    View(text.await)
}

async fn fails(driver: &Driver, name: &str, args: Value) -> String {
    driver.call(name, args).await.unwrap_err().to_string()
}

async fn typed(driver: &Driver, view: &View, label: &str, text: &str, replace: bool) {
    driver.call("type", json!({ "ref": view.item(label), "text": text, "replace": replace })).await.unwrap();
}

#[tokio::test]
#[ignore = "it uses the screen and the keyboard"]
async fn opens_notepad_by_name_types_hindi_and_reads_it_back() {
    LocalSet::new()
        .run_until(async {
            let driver = driver();
            assert!(driver.call("open", json!({ "name": "notepad" })).await.unwrap().as_str().unwrap().contains("Opened Notepad"));
            see(&driver, "Notepad").await;
            let view = see(&driver, "textbox").await;
            let started = Instant::now();
            driver.call("view", json!({})).await.unwrap();
            println!("One view of Notepad: {} ms", started.elapsed().as_millis());
            assert!(!view.has("textbox \"Ln 1"), "{}", view.0);
            assert!(!view.item("textbox").is_null(), "{}", view.0);
            typed(&driver, &view, "textbox", "नमस्ते दोस्त\nकल 5 बजे मिलते हैं", false).await;
            // Notepad can show the first line before the last one.
            assert!(see(&driver, "कल 5 बजे मिलते हैं").await.has("नमस्ते दोस्त"));
            taskkill(&["/im", "notepad.exe", "/f"]);
        })
        .await;
}

#[tokio::test]
#[ignore = "it uses the screen and the keyboard"]
async fn writes_and_sends_a_mail_in_edge() {
    LocalSet::new()
        .run_until(async {
            let (driver, site) = (driver(), Site::serve().await);
            let _edge = Edge::open(&format!("{}/mail.html", site.url));
            let page = see(&driver, "Compose").await;
            assert!(page.has("electricity bill is Rs 1,240"));
            driver.call("click", json!({ "ref": page.item("Compose") })).await.unwrap();
            let page = see(&driver, "Subject").await;
            typed(&driver, &page, "textbox \"To", "asha@example.in", false).await;
            typed(&driver, &page, "textbox \"Subject", "Wrong", false).await;
            typed(&driver, &page, "textbox \"Subject", "Kal ki meeting", true).await;
            typed(&driver, &page, "Message body", "नमस्ते आशा", false).await;
            let started = Instant::now();
            driver.call("view", json!({})).await.unwrap();
            println!("One view of a web page: {} ms", started.elapsed().as_millis());
            let send = page.item("button \"Send\"");
            let facts = driver.call("describe", json!({ "ref": send })).await.unwrap();
            assert_eq!((&facts["role"], &facts["name"]), (&json!("button"), &json!("Send")));
            assert!(facts["box"]["width"].as_i64().unwrap() > 10);
            driver.call("click", json!({ "ref": send })).await.unwrap();
            see(&driver, "Message sent to asha@example.in").await;
            assert_eq!(site.last("sent"), Some(json!({ "to": "asha@example.in", "subject": "Kal ki meeting", "body": "नमस्ते आशा" })));
        })
        .await;
}

#[tokio::test]
#[ignore = "it uses the screen and the keyboard"]
async fn fills_a_form_but_refuses_the_password() {
    LocalSet::new()
        .run_until(async {
            let (driver, site) = (driver(), Site::serve().await);
            let _edge = Edge::open(&format!("{}/form.html", site.url));
            let page = see(&driver, "Portal password").await;
            assert!(page.0.lines().any(|l| l.contains("Portal password") && l.contains("private field")), "{}", page.0);
            typed(&driver, &page, "Full name", "Ravi Das", false).await;
            driver.call("click", json!({ "ref": page.item("I am a student") })).await.unwrap();
            assert!(fails(&driver, "type", json!({ "ref": page.item("Portal password"), "text": "hunter2" })).await.contains("never fills these"));
            let expected = json!({ "name": "Ravi Das", "city": "Choose", "student": true, "pw": "" });
            wait_for("the checked form with an empty password", 5000, async || {
                let draft = site.last("draft");
                if draft.as_ref() == Some(&expected) { Ok(Some(())) } else { Err(format!("{draft:?}")) }
            })
            .await;
        })
        .await;
}

#[tokio::test]
#[ignore = "it uses the screen and the keyboard"]
async fn never_types_in_a_terminal() {
    LocalSet::new()
        .run_until(async {
            let driver = driver();
            let mut cmd = Command::new("cmd.exe")
                .args(["/c", "start", "dost-terminal-test", "/wait", "cmd.exe", "/k", "title dost-terminal"])
                .stdout(Stdio::null())
                .spawn()
                .unwrap();
            let window = wait_for("the terminal", 9000, async || {
                let all = driver.call("windows", json!({})).await.map_err(|e| e.to_string())?;
                Ok(all.as_array().unwrap().iter().find(|w| w["title"].as_str().unwrap().contains("dost-terminal")).cloned())
            })
            .await;
            driver.call("focus", json!({ "window": window["window"] })).await.unwrap();
            let refusal = fails(&driver, "press", json!({ "keys": "enter" })).await;
            taskkill(&["/fi", "WINDOWTITLE eq dost-terminal*", "/f"]);
            let _ = cmd.kill();
            let _ = cmd.wait();
            assert!(refusal.contains("never types there"), "{refusal}");
        })
        .await;
}

#[tokio::test]
#[ignore = "it uses the screen and the keyboard"]
async fn explains_what_it_cannot_do() {
    LocalSet::new()
        .run_until(async {
            let driver = driver();
            assert!(fails(&driver, "open", json!({ "name": "zzz no such app" })).await.contains("no program named"));
            assert!(fails(&driver, "click", json!({ "ref": 99999 })).await.contains("Read the screen again"));
            // Keys go to the window in front, and a terminal refuses all of them.
            driver.call("open", json!({ "name": "notepad" })).await.unwrap();
            assert!(fails(&driver, "press", json!({ "keys": "win+r" })).await.contains("does not know the key"));
            taskkill(&["/im", "notepad.exe", "/f"]);
        })
        .await;
}
