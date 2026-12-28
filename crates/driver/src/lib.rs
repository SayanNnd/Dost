//! Dost's hands. The app starts this as a separate process, so that a program that hangs cannot stop Dost.
//!
//! It talks over standard input and output, one JSON object on each line:
//!   in:  {"id": 1, "do": "view", "args": {}}
//!   out: {"id": 1, "ok": true, "result": {...}}  or  {"id": 1, "ok": false, "error": "..."}
//! {"do": "watch", "args": {"on": true}} begins a task. When the user takes over, the driver says by itself:
//!   out: {"event": "takeover", "what": "mouse"}
use std::{
    io::{self, BufRead, Write},
    sync::mpsc,
    thread,
};

use serde_json::{Map, Value, json};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub mod outside;
pub mod practice;
pub mod rules;
pub mod space;
pub mod takeover;
#[cfg(windows)]
mod windows;

/// For a program that takes pictures itself: its places are then the same as the ones of the driver, also on a screen with a scale.
#[cfg(windows)]
pub use self::windows::use_real_pixels;

/// What the app needs on Linux besides the driver.
#[cfg(target_os = "linux")]
pub use self::linux::{displays, hear_shortcuts, is_wayland, picture};

pub type Result<T, E = String> = std::result::Result<T, E>;

pub trait Commands {
    fn run(&mut self, name: &str, args: &Args) -> Result<Value>;
}

/// What the app sent. A model wrote it, so a number can arrive as text.
pub struct Args(Map<String, Value>);

impl Args {
    pub fn text(&self, key: &str) -> String {
        match self.0.get(key) {
            Some(Value::String(s)) => s.clone(),
            None | Some(Value::Null) => String::new(),
            Some(value) => value.to_string(),
        }
    }

    pub fn number(&self, key: &str) -> i32 {
        self.text(key).trim().parse().unwrap_or(0)
    }

    /// Lines of places on the screen: [[[x, y], [x, y]], …].
    pub fn lines(&self, key: &str) -> Vec<Vec<(i32, i32)>> {
        let number = |value: &Value| value.as_f64().unwrap_or(0.0).round() as i32;
        let list = |value: &Value| value.as_array().cloned().unwrap_or_default();
        let all = self.0.get(key).map(list).unwrap_or_default();
        all.iter().map(|line| list(line).iter().map(|at| (number(&at[0]), number(&at[1]))).collect()).collect()
    }

    pub fn yes(&self, key: &str) -> bool {
        self.0.get(key).and_then(Value::as_bool).unwrap_or(false)
    }
}

/// Runs the driver when the arguments ask for it: `--driver <pid of the app>` or `--practice-driver`.
/// Returns false when they do not, and then the caller is the app.
pub fn main(args: &[String]) -> bool {
    match args.first().map(String::as_str) {
        Some("--practice-driver") => serve(&mut practice::Practice::default(), |_| {}),
        #[cfg(windows)]
        Some("--driver") => serve(&mut windows::Desk::new(args.get(1).and_then(|pid| pid.parse().ok()).unwrap_or(0)), windows::watch),
        #[cfg(target_os = "linux")]
        Some("--driver") => serve(&mut linux::Lazy::new(args.get(1).and_then(|pid| pid.parse().ok()).unwrap_or(0)), linux::watch),
        _ => return false,
    }
    true
}

/// Writes one line to the app. Any thread can do it.
fn say(line: &Value) {
    let mut out = io::stdout().lock();
    let _ = writeln!(out, "{line}").and_then(|()| out.flush());
}

/// Reads on a thread of its own, so that "stop" gets through while a command still runs.
/// The app closes the pipe when it ends, and then the driver ends too.
/// `watch` turns the hooks for the real mouse and keyboard on and off. The practice computer must not look at them.
fn serve(commands: &mut dyn Commands, watch: fn(bool)) {
    let (sender, lines) = mpsc::channel();
    thread::spawn(move || {
        for line in io::stdin().lock().lines().map_while(io::Result::ok) {
            let request: Value = serde_json::from_str(&line).unwrap_or_default();
            if request["do"] == "watch" {
                let on = request["args"]["on"] == true;
                takeover::set(on);
                watch(on);
                say(&json!({ "id": request["id"], "ok": true, "result": null }));
            } else if sender.send((takeover::turn(), line)).is_err() {
                return;
            }
        }
        // The app is gone. An action that still runs must let go of its keys and buttons now.
        if takeover::is_on() {
            takeover::set(false);
        }
    });
    for (turn, line) in lines {
        say(&answer(commands, turn, &line));
    }
}

fn answer(commands: &mut dyn Commands, turn: u64, line: &str) -> Value {
    let mut request: Value = match serde_json::from_str(line) {
        Ok(request) => request,
        Err(error) => return json!({ "id": null, "ok": false, "error": error.to_string() }),
    };
    let args = if let Value::Object(args) = request["args"].take() { args } else { Map::new() };
    let name = request["do"].as_str().unwrap_or_default();
    match takeover::begin(turn, name).and_then(|()| commands.run(name, &Args(args))) {
        Ok(result) => json!({ "id": request["id"], "ok": true, "result": result }),
        Err(error) => json!({ "id": request["id"], "ok": false, "error": error }),
    }
}
