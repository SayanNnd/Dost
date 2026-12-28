//! Real commands in the real shell of this computer: PowerShell on Windows, bash on the others.
use std::{cell::RefCell, rc::Rc, time::Instant};

use dost_core::agent::tool::{Args, Tool};
use dost_desktop::terminal::{Shell, command_tool};
use serde_json::{Value, json};

/// It only looks, so Dost does not ask.
const LOOK: &str = if cfg!(windows) { "Get-ChildItem" } else { "ls -l" };

fn args(value: Value) -> Args {
    if let Value::Object(args) = value { args } else { Args::new() }
}

fn tool() -> Tool {
    command_tool(Shell::system(), |_| {})
}

async fn run(tool: &Tool, value: Value) -> Result<String, String> {
    tool.run(args(value)).await.map(|output| output.text).map_err(|error| error.to_string())
}

#[tokio::test]
async fn gives_back_what_the_command_wrote() {
    let heard = Rc::<RefCell<Vec<bool>>>::default();
    let log = heard.clone();
    let tool = command_tool(Shell::system(), move |on| log.borrow_mut().push(on));
    let text = run(&tool, json!({ "command": "echo \"नमस्ते  दोस्त\" # a note" })).await.unwrap();
    assert!(text.starts_with("The command ended without an error.") && text.contains("नमस्ते  दोस्त"), "{text}");
    assert_eq!(*heard.borrow(), [true, false]);
}

#[tokio::test]
async fn a_failed_command_is_an_error_with_its_code_and_its_words() {
    let error = run(&tool(), json!({ "command": "echo before\nexit 3" })).await.unwrap_err();
    assert!(error.contains("ended with code 3") && error.contains("before"), "{error}");
    let error = run(&tool(), json!({ "command": "no-such-program-of-dost" })).await.unwrap_err();
    assert!(error.contains("no-such-program-of-dost") && error.contains("Errors and warnings"), "{error}");
}

#[tokio::test]
async fn a_command_that_does_not_end_is_stopped() {
    let begin = Instant::now();
    let error = run(&tool(), json!({ "command": "echo started\nsleep 60", "seconds": 4 })).await.unwrap_err();
    assert!(error.contains("still ran after 4 seconds") && error.contains("started"), "{error}");
    assert!(begin.elapsed().as_secs() < 30);
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn a_stop_also_ends_what_the_command_started() {
    let error = run(&tool(), json!({ "command": "sleep 77 &\necho \"number $!\"\nwait", "seconds": 1 })).await.unwrap_err();
    let number: u32 = error.lines().find_map(|line| line.strip_prefix("number ")).expect(&error).parse().unwrap();
    // Until the system collects it, an ended program has the state Z.
    let runs = || std::fs::read_to_string(format!("/proc/{number}/stat")).is_ok_and(|stat| !stat.contains(") Z "));
    for _ in 0..40 {
        if !runs() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("the program {number} still runs");
}

#[tokio::test]
async fn remembers_the_folder_and_takes_only_a_real_one() {
    let place = tempfile::tempdir().unwrap();
    std::fs::write(place.path().join("bill.txt"), "x").unwrap();
    let tool = tool();
    for value in [json!({ "command": "ls", "folder": place.path() }), json!({ "command": "ls" })] {
        let text = run(&tool, value).await.unwrap();
        assert!(text.contains("bill.txt"), "{text}");
    }
    for bad in [r"\\evil.example\share", "relative", "/no/such/folder"] {
        assert!(run(&tool, json!({ "command": "ls", "folder": bad })).await.unwrap_err().contains("There is no folder"), "{bad}");
    }
}

#[tokio::test]
async fn asks_with_the_exact_text_unless_the_command_only_looks() {
    let place = tempfile::tempdir().unwrap();
    let tool = tool();
    assert!(tool.always_ask);
    assert_eq!(tool.facts(&args(json!({ "command": LOOK }))).await.unwrap(), None);
    let facts = tool.facts(&args(json!({ "command": "npm install", "folder": place.path() }))).await.unwrap().unwrap();
    assert_eq!(facts.action, format!("{}> npm install", place.path().display()));
    // A window stays open, so the user hears about it also when the command only looks.
    assert!(tool.facts(&args(json!({ "command": LOOK, "window": true }))).await.unwrap().is_some());
    // The user would see another text than the one that runs.
    let gap = format!("echo hi{}; calc", " ".repeat(40));
    for bad in ["", "echo a\u{202e}b", "echo a\u{200b}", "echo a\u{8}", gap.as_str(), &"x".repeat(2000)] {
        assert!(tool.facts(&args(json!({ "command": bad }))).await.is_err(), "{bad:?}");
    }
}
