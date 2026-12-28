//! A real Linux desktop on a virtual screen, with real programs. One command gives the screen, the session bus with
//! the accessibility bus, and the tests, one after the other because all of them use the window in front:
//! xvfb-run -a -s "-screen 0 1280x800x24" dbus-run-session -- cargo test -p dost-driver --test linux -- --ignored --test-threads=1
#![cfg(target_os = "linux")]
use std::{
    cell::RefCell,
    process::{Child, Command, Stdio},
    rc::Rc,
    time::Instant,
};

use dost_desktop::Driver;
use dost_testkit::{browser::ChromiumWindow, pages::Site, root, sarvam::View, sleep, wait_for};
use serde_json::{Value, json};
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

/// A menu of the desktop with one program in it, the practice window. The window ends with the test.
struct Menu(std::path::PathBuf);

impl Menu {
    fn new() -> Self {
        let menu = std::env::temp_dir().join(format!("dost-menu-{}", std::process::id()));
        std::fs::create_dir_all(menu.join("applications")).unwrap();
        let exec = format!("gtk-builder-tool preview \"{}\"", root().join("tests/pages/window.ui").display());
        std::fs::write(menu.join("applications/dost-hostel.desktop"), format!("[Desktop Entry]\nType=Application\nName=Hostel Window\nExec={exec}\n")).unwrap();
        Self(menu)
    }
}

impl Drop for Menu {
    fn drop(&mut self) {
        let window = format!("preview {}", root().join("tests/pages/window.ui").display());
        let _ = Command::new("pkill").args(["-f", &window]).status();
        let _ = std::fs::remove_dir_all(&self.0);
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

/// A page in Chromium as a user has it: the browser starts after Dost, which turns on the accessibility switch.
async fn chromium(driver: &Driver, url: &str) -> ChromiumWindow {
    driver.call("windows", json!({})).await.unwrap();
    ChromiumWindow::open(url)
}

async fn fails(driver: &Driver, name: &str, args: Value) -> String {
    driver.call(name, args).await.unwrap_err().to_string()
}

async fn typed(driver: &Driver, view: &View, label: &str, text: &str, replace: bool) {
    driver.call("type", json!({ "ref": view.item(label), "text": text, "replace": replace })).await.unwrap();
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

#[tokio::test]
#[ignore = "it needs a screen, see the command at the top"]
async fn types_and_clicks_in_a_gtk_window() {
    LocalSet::new()
        .run_until(async {
            let (_desktop, _window, driver) = (Program::desktop(), Program::window(), driver());
            let view = see(&driver, "Hostel office").await;
            typed(&driver, &view, "textbox \"Full name\"", "Ravi", false).await;
            typed(&driver, &view, "textbox \"Full name\"", "Ravi Das", true).await;
            typed(&driver, &view, "textbox \"Message\"", "नमस्ते दोस्त\nकल 5 बजे मिलते हैं", false).await;
            assert!(fails(&driver, "type", json!({ "ref": view.item("Portal password"), "text": "hunter2" })).await.contains("never fills these"));
            assert!(fails(&driver, "type", json!({ "ref": view.item("Enter OTP"), "text": "123456" })).await.contains("never fills these"));
            driver.call("click", json!({ "ref": view.item("I am a student") })).await.unwrap();
            driver.call("click", json!({ "ref": view.item("Show the fees") })).await.unwrap();
            let view = see(&driver, "The fees are Rs 1,240 for one term.").await;
            assert!(line(&view, "textbox \"Full name\"").contains("value=\"Ravi Das\""));
            assert!(line(&view, "textbox \"Message\"").contains("value=\"नमस्ते दोस्त कल 5 बजे मिलते हैं\""));
            assert!(line(&view, "checkbox \"I am a student\"").contains("(on)") && line(&view, "button \"Show the fees\"").contains("(on)"));
            // A text field takes the pointer, and the keys go where the cursor is.
            driver.call("click", json!({ "ref": view.item("textbox \"Full name\"") })).await.unwrap();
            driver.call("press", json!({ "keys": "ctrl+a" })).await.unwrap();
            driver.call("press", json!({ "keys": "backspace" })).await.unwrap();
            assert!(line(&see(&driver, "textbox \"Full name\" (empty)").await, "Full name\"").contains("(cursor is here)"));
            assert!(fails(&driver, "press", json!({ "keys": "win+r" })).await.contains("command box"));
            assert!(fails(&driver, "click", json!({ "ref": 99999 })).await.contains("Read the screen again"));
        })
        .await;
}

#[tokio::test]
#[ignore = "it needs a screen, see the command at the top"]
async fn writes_and_sends_a_mail_in_chromium() {
    LocalSet::new()
        .run_until(async {
            let (_desktop, driver, site) = (Program::desktop(), driver(), Site::serve().await);
            let _chromium = chromium(&driver, &format!("{}/mail.html", site.url)).await;
            let page = see(&driver, "Compose").await;
            assert!(page.has("electricity bill is Rs 1,240"), "{}", page.0);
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
#[ignore = "it needs a screen, see the command at the top"]
async fn fills_a_form_but_refuses_the_password() {
    LocalSet::new()
        .run_until(async {
            let (_desktop, driver, site) = (Program::desktop(), driver(), Site::serve().await);
            let _chromium = chromium(&driver, &format!("{}/form.html", site.url)).await;
            let page = see(&driver, "Portal password").await;
            assert!(line(&page, "Portal password\"").contains("private field"), "{}", page.0);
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
#[ignore = "it needs a screen, see the command at the top"]
async fn never_types_in_a_terminal() {
    LocalSet::new()
        .run_until(async {
            let (_desktop, driver) = (Program::desktop(), driver());
            // The same terminal under a name that no list has: only the role of its control shows what it is.
            let sakura = String::from_utf8(Command::new("which").arg("sakura").output().unwrap().stdout).unwrap();
            let renamed = std::env::temp_dir().join(format!("dost-notes-{}", std::process::id()));
            std::fs::copy(sakura.trim(), &renamed).expect("sakura, a small terminal");
            for program in ["sakura", &renamed.display().to_string()] {
                let _terminal = Program::start(program, &["-x", "sleep 60"]);
                let app = program.rsplit('/').next().unwrap().to_owned();
                let window = wait_for("the terminal", 15_000, async || {
                    let all = driver.call("windows", json!({})).await.map_err(|e| e.to_string())?;
                    Ok(all.as_array().unwrap().iter().find(|w| w["app"] == app.as_str()).cloned())
                })
                .await;
                driver.call("focus", json!({ "window": window["window"] })).await.unwrap();
                let refusal = fails(&driver, "press", json!({ "keys": "enter" })).await;
                assert!(refusal.contains("never types there"), "{app}: {refusal}");
            }
            let _ = std::fs::remove_file(renamed);
        })
        .await;
}

#[tokio::test]
#[ignore = "it needs a screen, see the command at the top"]
async fn fills_private_fields_only_with_the_value_of_the_user() {
    LocalSet::new()
        .run_until(async {
            let (_desktop, _window, driver) = (Program::desktop(), Program::window(), driver());
            let view = see(&driver, "Hostel office").await;
            assert!(fails(&driver, "private", json!({ "ref": view.item("Full name") })).await.contains("not a private field"));
            for (label, value) in [("Portal password", "hunter2"), ("Enter OTP", "482913")] {
                let place = driver.call("private", json!({ "ref": view.item(label) })).await.unwrap();
                assert_eq!(
                    (&place["name"], &place["title"], &place["site"], &place["browser"]),
                    (&json!(label), &json!("Test Window"), &json!(""), &json!(false))
                );
                let mut fill = json!({ "ref": view.item(label), "value": value, "window": place["window"], "title": "Another window", "site": "" });
                assert!(fails(&driver, "fill_private", fill.clone()).await.contains("Nothing was filled"));
                fill["title"] = place["title"].clone();
                driver.call("fill_private", fill).await.unwrap();
            }
            // The password shows dots, and the code is plain text in its field.
            assert_eq!(driver.call("private_shown", json!({})).await.unwrap(), json!(true));
            assert!(!see(&driver, "Hostel office").await.has("482913"));
        })
        .await;
}

#[tokio::test]
#[ignore = "it needs a screen, see the command at the top"]
async fn fills_a_password_on_a_web_page_for_its_site() {
    LocalSet::new()
        .run_until(async {
            let (_desktop, driver, site) = (Program::desktop(), driver(), Site::serve().await);
            let _chromium = chromium(&driver, &format!("{}/form.html", site.url)).await;
            let page = see(&driver, "Portal password").await;
            let place = driver.call("private", json!({ "ref": page.item("Portal password") })).await.unwrap();
            assert_eq!((&place["site"], &place["browser"]), (&json!(site.url), &json!(true)));
            let fill =
                json!({ "ref": page.item("Portal password"), "value": "hunter2", "window": place["window"], "title": place["title"], "site": place["site"] });
            driver.call("fill_private", fill).await.unwrap();
            assert_eq!(driver.call("private_shown", json!({})).await.unwrap(), json!(false));
            driver.call("press", json!({ "keys": "tab" })).await.unwrap(); // The form tells the page when the field loses the cursor.

            wait_for("the password in the form", 5000, async || {
                let draft = site.last("draft");
                if draft.as_ref().is_some_and(|d| d["pw"] == "hunter2") { Ok(Some(())) } else { Err(format!("{draft:?}")) }
            })
            .await;
        })
        .await;
}

#[tokio::test]
#[ignore = "it needs a screen, see the command at the top"]
async fn opens_a_program_by_its_name_in_the_menu() {
    LocalSet::new()
        .run_until(async {
            let (_desktop, menu) = (Program::desktop(), Menu::new());
            let data = format!("XDG_DATA_HOME={}", menu.0.display());
            let driver = Driver::new("env", &[&data, env!("CARGO_BIN_EXE_dost-driver"), "--driver", "0"]);
            assert!(fails(&driver, "open", json!({ "name": "zzz no such app" })).await.contains("no program named"));
            assert_eq!(driver.call("open", json!({ "name": "hostel window" })).await.unwrap(), json!("Opened Hostel Window."));
            assert!(see(&driver, "Hostel office").await.has("Window: Test Window"));
        })
        .await;
}

/// The user's hand, with xdotool, which gives input as a program does.
fn user(args: &[&str]) {
    assert!(Command::new("xdotool").args(args).status().expect("xdotool").success());
}

#[tokio::test]
#[ignore = "it needs a screen, see the command at the top"]
async fn pauses_when_the_user_takes_the_mouse_or_the_keyboard() {
    LocalSet::new()
        .run_until(async {
            let (_desktop, _window, driver) = (Program::desktop(), Program::window(), driver());
            let taken = Rc::new(RefCell::new(Vec::new()));
            let heard = taken.clone();
            driver.on_takeover(move |what| heard.borrow_mut().push(what.to_owned()));
            let view = see(&driver, "Hostel office").await;
            driver.watch(true);
            sleep(1500).await; // The hand is still on the mouse just after a click on Continue.
            // The pointer and the keys of Dost do not count.
            driver.call("click", json!({ "ref": view.item("textbox \"Full name\"") })).await.unwrap();
            driver.call("press", json!({ "keys": "end" })).await.unwrap();
            sleep(500).await;
            assert!(taken.borrow().is_empty(), "{:?}", taken.borrow());
            // Dost has a cursor of its own, so the user can move the mouse. A click is a takeover.
            for _ in 0..6 {
                user(&["mousemove_relative", "--", "8", "6"]);
                sleep(50).await;
            }
            sleep(300).await;
            assert!(taken.borrow().is_empty(), "{:?}", taken.borrow());
            user(&["click", "1"]);
            wait_for("the pause", 5000, async || Ok((*taken.borrow() == ["mouse"]).then_some(()))).await;
            assert!(fails(&driver, "click", json!({ "ref": view.item("I am a student") })).await.contains("took over"));
            // After Continue, Dost reads the screen again before it acts.
            driver.watch(false);
            driver.watch(true);
            assert!(fails(&driver, "click", json!({ "ref": view.item("I am a student") })).await.contains("Read the screen again first"));
            see(&driver, "Hostel office").await;
            // A key alone changes nothing. A key and then another window in front is the user's own work.
            user(&["key", "shift"]);
            let _second = Program::window();
            wait_for("the second window in front", 9000, async || {
                let all = driver.call("windows", json!({})).await.map_err(|e| e.to_string())?;
                Ok((all.as_array().unwrap().len() == 2).then_some(()))
            })
            .await;
            sleep(500).await;
            assert!(fails(&driver, "click", json!({ "ref": view.item("I am a student") })).await.contains("took over"));
            assert_eq!(*taken.borrow(), ["mouse", "window"]);
        })
        .await;
}

/// Where the mouse of the user is.
fn mouse() -> String {
    let out = Command::new("xdotool").args(["getmouselocation", "--shell"]).output().expect("xdotool").stdout;
    String::from_utf8_lossy(&out).lines().take(2).collect::<Vec<_>>().join(" ")
}

#[tokio::test]
#[ignore = "it needs a screen, see the command at the top"]
async fn presses_every_mouse_button_and_the_keys_that_are_not_letters() {
    LocalSet::new()
        .run_until(async {
            let (_desktop, driver, site) = (Program::desktop(), driver(), Site::serve().await);
            let _chromium = chromium(&driver, &format!("{}/input.html", site.url)).await;
            let page = see(&driver, "Target here").await;
            let target = page.item("Target here");
            let heard = async |what: &str, fits: &dyn Fn(&Value) -> bool| {
                wait_for(what, 5000, async || {
                    let all = site.all("input");
                    if all.iter().any(fits) { Ok(Some(())) } else { Err(format!("{all:?}")) }
                })
                .await;
            };
            let home = mouse();
            driver.call("press", json!({ "keys": "Caps Lock", "times": 2 })).await.unwrap();
            heard("caps lock", &|e| e["key"] == "CapsLock").await;
            driver.call("press", json!({ "keys": "w", "hold_ms": 600 })).await.unwrap();
            heard("a long W", &|e| e["key"] == "KeyW" && e["ms"].as_f64().is_some_and(|ms| ms > 500.0)).await;
            driver.call("click", json!({ "ref": target, "hold_keys": "ctrl" })).await.unwrap();
            heard("a click with ctrl", &|e| e["button"] == 0 && e["on"] == "target" && e["ctrl"] == true).await;
            driver.call("click", json!({ "ref": target, "button": "middle" })).await.unwrap();
            heard("the middle button", &|e| e["button"] == 1 && e["on"] == "target").await;
            for (name, number) in [("back", 3), ("forward", 4)] {
                assert_eq!(driver.call("under", json!({})).await.unwrap()["name"], "Target here");
                driver.call("mouse", json!({ "button": name })).await.unwrap();
                heard(name, &|e| e["button"] == number).await;
            }
            driver.call("mouse", json!({ "button": "left", "hold_ms": 500 })).await.unwrap();
            heard("a long press", &|e| e["button"] == 0 && e["ms"].as_f64().is_some_and(|ms| ms > 400.0)).await;
            driver.call("scroll", json!({ "direction": "right" })).await.unwrap();
            heard("a scroll to the right", &|e| e["right"] == true).await;
            assert_eq!(mouse(), home, "the mouse of the user stays where it is");
            assert!(fails(&driver, "mouse", json!({ "button": "left", "move_x": 5 })).await.contains("move first"));

            // Letters one by one do not get into a password field either.
            driver.call("click", json!({ "ref": page.item("Portal password") })).await.unwrap();
            assert!(fails(&driver, "press", json!({ "keys": "a" })).await.contains("never fills these"));

            driver.call("click", json!({ "ref": target, "button": "right" })).await.unwrap();
            // The menu is a window of its own, or a part of the browser, by the version of Chromium.
            see(&driver, "menu item \"Reload").await;
            driver.call("press", json!({ "keys": "escape" })).await.unwrap();
        })
        .await;
}

#[tokio::test]
#[ignore = "it needs a screen, see the command at the top"]
async fn a_held_key_goes_up_when_dost_stops_or_closes() {
    LocalSet::new()
        .run_until(async {
            let (_desktop, driver, site) = (Program::desktop(), driver(), Site::serve().await);
            let _chromium = chromium(&driver, &format!("{}/drive.html", site.url)).await;
            see(&driver, "Drive the car").await;
            let drives = async |count: usize| {
                wait_for("the keys are up", 3000, async || {
                    let all = site.all("drive");
                    if all.len() >= count { Ok(Some(all)) } else { Err(format!("{all:?}")) }
                })
                .await
            };
            driver.call("press", json!({ "keys": "right+space", "hold_ms": 800 })).await.unwrap();
            let both = drives(2).await;
            assert!(both.iter().all(|d| d["together"] == true && d["ms"].as_f64().unwrap() > 700.0), "{both:?}");
            let long = || driver.call("press", json!({ "keys": "right", "hold_ms": 8000 }));
            driver.watch(true);
            driver.call("view", json!({})).await.unwrap();
            let (stopped, ()) = tokio::join!(long(), async {
                sleep(600).await;
                driver.watch(false);
            });
            assert!(stopped.is_err());
            assert!(drives(3).await[2]["ms"].as_f64().unwrap() < 3000.0);
            driver.watch(true);
            driver.call("view", json!({})).await.unwrap();
            tokio::select! {
                _ = long() => panic!("the press ended too early"),
                () = sleep(600) => driver.stop(),
            }
            assert!(drives(4).await[3]["ms"].as_f64().unwrap() < 3000.0);
        })
        .await;
}

#[tokio::test]
#[ignore = "it needs a screen, see the command at the top"]
async fn paints_lines_on_a_canvas_and_brings_the_mouse_back() {
    LocalSet::new()
        .run_until(async {
            let (_desktop, driver, site) = (Program::desktop(), driver(), Site::serve().await);
            let _chromium = chromium(&driver, &format!("{}/paint.html", site.url)).await;
            see(&driver, "Erase all").await;
            let home = mouse();
            let place = driver.call("drawing_place", json!({})).await.unwrap();
            let side = |key: &str| place["canvas"][key].as_f64().unwrap();
            let at = |x: f64, y: f64| json!([side("x") + side("width") * x, side("y") + side("height") * y]);
            driver.call("strokes", json!({ "lines": [[at(0.2, 0.2), at(0.8, 0.2), at(0.8, 0.8)], [at(0.5, 0.5), at(0.6, 0.9)]] })).await.unwrap();
            assert_eq!(mouse(), home);
            let lines = wait_for("two lines", 5000, async || Ok(Some(site.all("painted")).filter(|all| all.len() == 2))).await;
            // Chromium tells a page of one move for each picture, so a slow computer counts fewer.
            let steps = lines[0].as_array().unwrap().len();
            assert!(steps > 8, "a hand moves in small steps, and the page saw {steps}");
        })
        .await;
}

#[tokio::test]
#[ignore = "it needs a screen, see the command at the top"]
async fn hits_places_in_a_picture_and_stops_when_another_window_comes() {
    LocalSet::new()
        .run_until(async {
            let (_desktop, driver, site) = (Program::desktop(), driver(), Site::serve().await);
            let _chromium = chromium(&driver, &format!("{}/target.html", site.url)).await;
            let page = see(&driver, "B48").await;
            for name in ["B01", "B24", "B48"] {
                let item = page.item(&format!("button \"{name}\""));
                let area = driver.call("describe", json!({ "ref": item })).await.unwrap()["box"].take();
                let middle = |at: &str, size: &str| area[at].as_i64().unwrap() + area[size].as_i64().unwrap() / 2;
                driver.call("picture_place", json!({})).await.unwrap();
                driver.call("click_at", json!({ "x": middle("x", "width"), "y": middle("y", "height") })).await.unwrap();
                wait_for(name, 5000, async || {
                    let hits = site.all("hit");
                    if hits.contains(&json!(name)) { Ok(Some(())) } else { Err(format!("{hits:?}")) }
                })
                .await;
                assert_eq!(driver.call("locate", json!({ "text": name })).await.unwrap()["box"], area);
            }
            assert_eq!(site.all("hit").len(), 3, "nothing else was hit");
            let displays = driver.call("displays", json!({})).await.unwrap();
            assert_eq!((&displays["front"], &displays["all"][0]["box"]["width"]), (&json!(1), &json!(1280)), "{displays}");

            // Another window comes to the front while a task runs. The old number must not act in it.
            driver.watch(true);
            see(&driver, "B48").await;
            let _second = Program::window();
            wait_for("the other window", 15_000, async || {
                let all = driver.call("windows", json!({})).await.map_err(|e| e.to_string())?;
                Ok(all[0]["title"].as_str().is_some_and(|t| t == "Test Window").then_some(()))
            })
            .await;
            let refusal = fails(&driver, "type", json!({ "ref": page.item("textbox"), "text": "wrong place" })).await;
            assert!(refusal.contains("Read the screen again"), "{refusal}");
        })
        .await;
}

#[tokio::test]
#[ignore = "it needs a screen, see the command at the top"]
async fn writes_dictated_words_only_in_the_field_with_the_cursor() {
    LocalSet::new()
        .run_until(async {
            let (_desktop, _window, driver) = (Program::desktop(), Program::window(), driver());
            let view = see(&driver, "Hostel office").await;
            driver.call("click", json!({ "ref": view.item("textbox \"Full name\"") })).await.unwrap();
            let place = driver.call("field", json!({})).await.unwrap();
            assert_eq!((&place["private"], &place["terminal"]), (&json!(false), &json!(false)));
            assert_ne!(place["field"], "", "{place}");
            let words = |text: &str| json!({ "window": place["window"], "field": place["field"], "text": text });
            driver.call("dictate", words("Ravi दास, 5 baje\n")).await.unwrap();
            // A form with a password shows only that the field is filled, and not with what.
            assert!(line(&see(&driver, "(filled)").await, "textbox \"Full name\"").contains("(filled)"));
            driver.call("click", json!({ "ref": view.item("textbox \"Portal password\"") })).await.unwrap();
            assert_eq!(driver.call("field", json!({})).await.unwrap()["private"], true);
            assert!(fails(&driver, "dictate", words("no")).await.contains("never fills these"));
            driver.call("click", json!({ "ref": view.item("textbox \"Message\"") })).await.unwrap();
            assert!(fails(&driver, "dictate", words("no")).await.contains("left the field"));
        })
        .await;
}

#[tokio::test]
#[ignore = "it needs a screen, see the command at the top"]
async fn enters_one_command_in_a_terminal_after_a_yes_to_this_window() {
    LocalSet::new()
        .run_until(async {
            let (_desktop, driver) = (Program::desktop(), driver());
            let file = std::env::temp_dir().join(format!("dost-command-{}", std::process::id()));
            let _terminal = Program::start("sakura", &["-x", "bash --norc"]);
            let place = wait_for("the terminal", 15_000, async || driver.call("command_place", json!({})).await.map(Some).map_err(|e| e.to_string())).await;
            sleep(800).await; // The shell starts.
            // What the user had begun to type must not run.
            user(&["type", "echo wrong; "]);
            let command = format!("echo 'नमस्ते' > {}", file.display());
            let mut order = json!({ "text": command, "window": place["window"], "title": "Another window" });
            assert!(fails(&driver, "enter_command", order.clone()).await.contains("Nothing was entered"));
            order["title"] = driver.call("command_place", json!({})).await.unwrap()["title"].clone();
            driver.call("enter_command", order).await.unwrap();
            wait_for("the file", 5000, async || Ok(std::fs::read_to_string(&file).ok().filter(|text| text == "नमस्ते\n"))).await;
            let _ = std::fs::remove_file(file);
        })
        .await;
}
