//! The practice computer over its real pipe, as the app uses it.
use std::{
    io::{BufRead, BufReader, Write},
    process::{Command, Stdio},
};

use serde_json::{Value, json};

#[test]
fn the_practice_computer_answers_line_by_line() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_dost-driver")).arg("--practice-driver").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut call = |name: &str, args: Value| {
        writeln!(input, "{}", json!({ "id": 7, "do": name, "args": args })).unwrap();
        let answer: Value = serde_json::from_str(&output.next().unwrap().unwrap()).unwrap();
        assert_eq!(answer["id"], 7);
        if answer["ok"] == true { Ok(answer["result"].clone()) } else { Err(answer["error"].as_str().unwrap().to_owned()) }
    };
    assert!(call("view", json!({})).unwrap()["text"].as_str().unwrap().contains("[1] button \"Compose\""));
    call("click", json!({ "ref": 1 })).unwrap();
    let text = call("view", json!({})).unwrap()["text"].clone();
    assert!(text.as_str().unwrap().contains("[2] textbox \"To\""), "{text}");
    call("type", json!({ "ref": "2", "text": "asha@example.in" })).unwrap();
    call("click", json!({ "ref": 5 })).unwrap();
    assert_eq!(call("done", json!({})).unwrap()["sent"][0]["to"], "asha@example.in");
    call("open", json!({ "name": "My Bank" })).unwrap();
    call("view", json!({})).unwrap();
    assert!(call("type", json!({ "ref": 7, "text": "hunter2" })).unwrap_err().contains("never fills these"));
    assert!(call("click", json!({ "ref": 99 })).unwrap_err().contains("Read the screen again"));
    assert!(call("dance", json!({})).is_err());

    // Dictation: into the field with the cursor, and never into another or a private one.
    call("cursor_body", json!({})).unwrap();
    let body = call("field", json!({})).unwrap();
    let write = |field: &Value| json!({ "window": field["window"], "field": field["field"], "text": "send it" });
    call("dictate", write(&body)).unwrap();
    assert!(call("view", json!({})).unwrap()["text"].as_str().unwrap().contains("value=\"send it\""));
    assert_eq!(call("done", json!({})).unwrap()["sent"].as_array().unwrap().len(), 1, "words send nothing");
    call("cursor_subject", json!({})).unwrap();
    assert!(call("dictate", write(&body)).unwrap_err().contains("another field"));
    call("cursor_password", json!({})).unwrap();
    let password = call("field", json!({})).unwrap();
    assert_eq!(password["private"], true);
    assert!(call("dictate", write(&password)).unwrap_err().contains("never fills these"));

    // After "stop" nothing is clicked, and the next task begins with a look at the screen or not, as it needs.
    call("watch", json!({ "on": true })).unwrap();
    call("click", json!({ "ref": 6 })).unwrap();
    call("watch", json!({ "on": false })).unwrap();
    assert!(call("click", json!({ "ref": 6 })).unwrap_err().contains("stopped"));
    drop(input);
    assert!(child.wait().unwrap().success());
}
