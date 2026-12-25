//! A real Linux desktop on a virtual screen, with real programs. One command gives the screen, the session bus with
//! the accessibility bus, and the tests, one after the other because all of them use the window in front:
//! xvfb-run -a -s "-screen 0 1280x800x24" dbus-run-session -- cargo test -p dost-driver --test linux -- --ignored --test-threads=1
#![cfg(target_os = "linux")]
use std::{
    process::{Child, Command, Stdio},
    time::Instant,
};

use dost_desktop::Driver;
use dost_testkit::{root, sarvam::View, wait_for};
use serde_json::json;
use tokio::task::LocalSet;

fn driver() -> Driver {
    Driver::new(env!("CARGO_BIN_EXE_dost-driver"), &["--driver", "0"])
}

/// A program for one test. It ends with the test, also when the test fails.
struct Program(Child);

impl Program {
    fn start(program: &str, args: &[&str]) -> Self {
        let child = Command::new(program).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
        Self(child.unwrap_or_else(|e| panic!("{program} does not start: {e}. docs/LINUX.md lists what the tests need.")))
    }

    /// A window manager, as every desktop has one.
    fn desktop() -> Self {
        Self::start("openbox", &[])
    }

    /// The practice window: a GTK program without code.
    fn window() -> Self {
        Self::start("gtk-builder-tool", &["preview", &root().join("tests/pages/window.ui").display().to_string()])
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Reads the screen until it contains the words.
async fn see(driver: &Driver, words: &str) -> View {
    let text = wait_for(words, 15_000, async || {
        let text = driver.call("view", json!({})).await.map_err(|e| e.to_string())?["text"].as_str().unwrap_or_default().to_owned();
        if text.contains(words) { Ok(Some(text)) } else { Err(text) }
    });
    View(text.await)
}

fn line<'a>(view: &'a View, label: &str) -> &'a str {
    view.0.lines().find(|l| l.contains(label)).unwrap_or_else(|| panic!("no line with {label}:\n{}", view.0))
}

#[tokio::test]
#[ignore = "it needs a screen, see the command at the top"]
async fn reads_a_gtk_window() {
    LocalSet::new()
        .run_until(async {
            let (_desktop, _window, driver) = (Program::desktop(), Program::window(), driver());
            let view = see(&driver, "Hostel office").await;
            assert!(view.has("Program: gtk-builder-tool\nWindow: Test Window"), "{}", view.0);
            assert!(line(&view, "Hostel office").ends_with("The mess is closed on 26 December."));
            assert!(line(&view, "textbox \"Full name\"").contains("(empty)"));
            assert!(line(&view, "textbox \"Portal password\"").contains("private field"));
            assert!(line(&view, "textbox \"Enter OTP\"").contains("private field"));
            assert!(!view.item("checkbox \"I am a student\"").is_null() && !view.item("textbox \"Message\"").is_null(), "{}", view.0);
            assert!(!view.has("Rs 1,240"), "a hidden label: {}", view.0);
            let facts = driver.call("describe", json!({ "ref": view.item("Show the fees") })).await.unwrap();
            assert_eq!((&facts["role"], &facts["name"], &facts["title"]), (&json!("button"), &json!("Show the fees"), &json!("Test Window")));
            assert!(facts["box"]["width"].as_i64().unwrap() > 10);
            let windows = driver.call("windows", json!({})).await.unwrap();
            assert!(windows.as_array().unwrap().iter().any(|w| w["title"] == "Test Window" && w["app"] == "gtk-builder-tool"), "{windows}");
            let started = Instant::now();
            driver.call("view", json!({})).await.unwrap();
            println!("One view of a GTK window: {} ms", started.elapsed().as_millis());
        })
        .await;
}
