//! Real Windows, real programs. Runs on a Windows computer or on GitHub's Windows machines.
//! One test after the other, because all of them use the window in front. Do not touch the mouse while they run:
//! cargo test -p dost-driver --test windows -- --ignored --test-threads=1
#![cfg(windows)]
use std::{
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
    time::{Duration, Instant},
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

/// Where the mouse of the user is.
fn mouse() -> (i32, i32) {
    let mut at = windows::Win32::Foundation::POINT::default();
    unsafe { windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut at) }.unwrap();
    (at.x, at.y)
}

/// Looks at the mouse all the time until the end of the test. Gives how often it was at another place, and how often it looked.
fn watch_mouse(home: (i32, i32)) -> impl Fn() -> (u32, u32) {
    let seen = Arc::new((AtomicU32::new(0), AtomicU32::new(0)));
    let (weak, all) = (Arc::downgrade(&seen), seen);
    std::thread::spawn(move || {
        while let Some(seen) = weak.upgrade() {
            seen.0.fetch_add(u32::from(mouse() != home), Ordering::Relaxed);
            seen.1.fetch_add(1, Ordering::Relaxed);
            std::thread::sleep(Duration::from_millis(1));
        }
    });
    move || (all.0.load(Ordering::Relaxed), all.1.load(Ordering::Relaxed))
}

fn driver() -> Driver {
    Driver::new(env!("CARGO_BIN_EXE_dost-driver"), &["--driver", "0"])
}

/// Reads the screen until it contains the words. The first start of Edge on a new computer of GitHub can take more than 15 seconds.
async fn see(driver: &Driver, words: &str) -> View {
    let text = wait_for(words, 60_000, async || {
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
            let place = driver.call("locate", json!({ "text": "electricity bill" })).await.unwrap();
            assert!(place["box"]["width"].as_i64().is_some_and(|w| w > 50), "{place}");
            assert!(driver.call("locate", json!({ "text": "no such words" })).await.unwrap()["box"].is_null());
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
            assert!(fails(&driver, "press", json!({ "keys": "win+r" })).await.contains("command box"));
            taskkill(&["/im", "notepad.exe", "/f"]);
        })
        .await;
}

#[tokio::test]
#[ignore = "it uses the screen and the keyboard"]
async fn presses_every_mouse_button_and_the_keys_that_are_not_letters() {
    LocalSet::new()
        .run_until(async {
            let (driver, site) = (driver(), Site::serve().await);
            let _edge = Edge::open(&format!("{}/input.html", site.url));
            let page = see(&driver, "Target here").await;
            let target = page.item("Target here");
            let heard = async |what: &str, fits: &dyn Fn(&Value) -> bool| {
                wait_for(what, 5000, async || {
                    let all = site.all("input");
                    if all.iter().any(fits) { Ok(Some(())) } else { Err(format!("{all:?}")) }
                })
                .await;
            };
            // Dost has its own cursor. The mouse of the user stays where it is.
            let home = mouse();
            let away = watch_mouse(home);
            // On and off again, so the computer stays as it was.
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
            let (moved, looks) = away();
            println!("The mouse was at another place in {moved} of {looks} looks");
            // Four presses so far. One look takes a millisecond or more, and one picture of the screen takes 16.
            assert!(mouse() == home && moved <= 4 * 20, "{moved} of {looks}");
            // The press of a game has to stay, and then the mouse comes back.
            driver.call("mouse", json!({ "button": "left", "hold_ms": 500 })).await.unwrap();
            assert_eq!(mouse(), home);
            heard("a long press", &|e| e["button"] == 0 && e["ms"].as_f64().is_some_and(|ms| ms > 400.0)).await;
            driver.call("scroll", json!({ "direction": "right" })).await.unwrap();
            heard("a scroll to the right", &|e| e["right"] == true).await;
            driver.call("scroll", json!({ "direction": "left", "amount": 20 })).await.unwrap();
            assert_eq!(mouse(), home);

            // Letters one by one do not get into a password field either.
            driver.call("click", json!({ "ref": page.item("Portal password") })).await.unwrap();
            assert!(fails(&driver, "press", json!({ "keys": "a" })).await.contains("never fills these"));

            driver.call("click", json!({ "ref": target, "button": "right" })).await.unwrap();
            let menu = see(&driver, "Inspect").await;
            assert!(!menu.item("Inspect").is_null(), "{}", menu.0);
            driver.call("press", json!({ "keys": "escape" })).await.unwrap();
        })
        .await;
}

#[tokio::test]
#[ignore = "it uses the screen and the keyboard"]
async fn a_held_key_drives_a_game_and_goes_up_when_dost_stops_or_closes() {
    LocalSet::new()
        .run_until(async {
            let (driver, site) = (driver(), Site::serve().await);
            let _edge = Edge::open(&format!("{}/drive.html", site.url));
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
            println!("Two keys: {both:?}");
            assert!(both.iter().all(|d| d["together"] == true && d["ms"].as_f64().unwrap() > 700.0), "{both:?}");
            assert!(both.iter().any(|d| d["key"] == "ArrowRight" && d["way"].as_f64().unwrap() > 30.0), "the car moved: {both:?}");

            // The user stops Dost in the middle of a long press.
            let long = || driver.call("press", json!({ "keys": "right", "hold_ms": 8000 }));
            let half = || tokio::time::sleep(Duration::from_millis(600));
            driver.watch(true);
            driver.call("view", json!({})).await.unwrap();
            let (stopped, ()) = tokio::join!(long(), async {
                half().await;
                driver.watch(false);
            });
            assert!(stopped.is_err());
            let after_stop = drives(3).await.pop().unwrap();
            assert!(after_stop["ms"].as_f64().unwrap() < 3000.0, "{after_stop}");

            // Dost closes in the middle of a long press.
            driver.watch(true);
            driver.call("view", json!({})).await.unwrap();
            tokio::select! {
                _ = long() => panic!("the press ended too early"),
                () = half() => driver.stop(),
            }
            let after_close = drives(4).await.pop().unwrap();
            println!("After a stop: {after_stop}, after the end: {after_close}");
            assert!(after_close["ms"].as_f64().unwrap() < 3000.0, "{after_close}");
        })
        .await;
}

#[tokio::test]
#[ignore = "it uses the screen and the keyboard"]
async fn paints_lines_on_a_canvas_and_brings_the_mouse_back() {
    LocalSet::new()
        .run_until(async {
            let (driver, site) = (driver(), Site::serve().await);
            let _edge = Edge::open(&format!("{}/paint.html", site.url));
            see(&driver, "Erase all").await;
            let home = mouse();
            let place = driver.call("drawing_place", json!({})).await.unwrap();
            let side = |key: &str| place["canvas"][key].as_f64().unwrap();
            let at = |x: f64, y: f64| json!([side("x") + side("width") * x, side("y") + side("height") * y]);
            driver.call("strokes", json!({ "lines": [[at(0.2, 0.2), at(0.8, 0.2), at(0.8, 0.8)], [at(0.5, 0.5), at(0.6, 0.9)]] })).await.unwrap();
            assert_eq!(mouse(), home);
            let lines = wait_for("two lines", 5000, async || Ok(Some(site.all("painted")).filter(|all| all.len() == 2))).await;
            println!("{} on {}", json!(lines), place["canvas"]);
            // The canvas of the page has 700 x 380 points, and the first line goes from one corner to the opposite one.
            let (first, last) = (&lines[0][0], lines[0].as_array().unwrap().last().unwrap());
            let near = |value: &Value, wanted: f64| (value.as_f64().unwrap() - wanted).abs() < 15.0;
            assert!(near(&first[0], 140.0) && near(&first[1], 76.0) && near(&last[0], 560.0) && near(&last[1], 304.0), "{first} {last}");
            assert!(lines[0].as_array().unwrap().len() > 20, "a hand moves in small steps");
        })
        .await;
}

/// Changes the scale of the main display, in steps from what Windows recommends. False when Windows refuses.
fn set_scale(steps: i32) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{SYSTEM_PARAMETERS_INFO_ACTION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW};
    // Windows has no public name for it. The settings of Windows use the same number.
    unsafe { SystemParametersInfoW(SYSTEM_PARAMETERS_INFO_ACTION(0x9F), steps as u32, None, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(1)) }.is_ok()
}

#[tokio::test]
#[ignore = "it uses the screen and the keyboard"]
async fn hits_the_right_target_at_every_scale_and_after_another_window() {
    // Nobody wants a test to change the scale of their own display.
    let scales: &[i32] = if std::env::var_os("CI").is_some() { &[0, 1, 2] } else { &[0] };
    LocalSet::new()
        .run_until(async {
            let mut seen = Vec::new();
            for steps in scales {
                if *steps > 0 && !set_scale(*steps) {
                    println!("Windows refused the scale +{steps}");
                    continue;
                }
                tokio::time::sleep(Duration::from_millis(1500)).await;
                let (driver, site, other) = (driver(), Site::serve().await, Site::serve().await);
                let _edge = Edge::open(&format!("{}/target.html", site.url));
                see(&driver, "B48").await;
                let first = driver.call("view", json!({})).await.unwrap()["text"].clone();
                for _ in 0..4 {
                    assert_eq!(driver.call("view", json!({})).await.unwrap()["text"], first, "the same window reads the same");
                }
                let page = View(first.as_str().unwrap().to_owned());
                let home = mouse();
                for name in ["B01", "B24", "B48"] {
                    let item = page.item(&format!("button \"{name}\""));
                    // The real mouse, once at the item and once at the place where Dost shows its own cursor.
                    driver.call("click", json!({ "ref": item, "button": "middle" })).await.unwrap();
                    let area = driver.call("describe", json!({ "ref": item })).await.unwrap()["box"].take();
                    let middle = |at: &str, size: &str| area[at].as_i64().unwrap() + area[size].as_i64().unwrap() / 2;
                    driver.call("picture_place", json!({})).await.unwrap();
                    driver.call("click_at", json!({ "x": middle("x", "width"), "y": middle("y", "height") })).await.unwrap();
                    wait_for(name, 5000, async || {
                        let hits = site.all("hit");
                        if hits.iter().filter(|hit| **hit == name).count() == 2 { Ok(Some(())) } else { Err(format!("{hits:?}")) }
                    })
                    .await;
                }
                assert_eq!(mouse(), home);
                assert_eq!(site.all("hit").len(), 6, "nothing else was hit");

                // Another window comes to the front while a task runs. The old number must not act in it.
                driver.watch(true);
                see(&driver, "B48").await;
                let _second = Edge::open(&format!("{}/mail.html", other.url));
                wait_for("the other window", 15_000, async || {
                    let all = driver.call("windows", json!({})).await.map_err(|e| e.to_string())?;
                    Ok(all[0]["title"].as_str().is_some_and(|t| t.contains("Test Mail")).then_some(()))
                })
                .await;
                let refusal = fails(&driver, "type", json!({ "ref": page.item("textbox"), "text": "wrong place" })).await;
                assert!(refusal.contains("Read the screen again"), "{refusal}");
                driver.watch(false);
                driver.stop();

                // Back to the field, in two scripts.
                let driver = self::driver();
                let all = driver.call("windows", json!({})).await.unwrap();
                let back = all.as_array().unwrap().iter().find(|w| w["title"].as_str().unwrap().contains("Test Target")).unwrap()["window"].clone();
                driver.call("focus", json!({ "window": back })).await.unwrap();
                let page = see(&driver, "B48").await;
                typed(&driver, &page, "textbox", "नमस्ते Ravi, कल 5 baje", true).await;
                wait_for("the note", 5000, async || {
                    let last = site.last("typing");
                    if last == Some(json!("नमस्ते Ravi, कल 5 baje")) { Ok(Some(())) } else { Err(format!("{last:?}")) }
                })
                .await;
                assert!(other.events().is_empty(), "an edit in the wrong window: {:?}", other.events());
                seen.push(site.last("scale"));
            }
            if scales.len() > 1 {
                set_scale(0);
            }
            println!("Right at these scales: {}", json!(seen));
        })
        .await;
}

/// The second display on a machine of GitHub comes from `.github/second-display.ps1`.
#[tokio::test]
#[ignore = "it uses the screen and the keyboard"]
async fn hits_the_right_target_on_two_displays_with_different_scales() {
    use windows::Win32::{
        Foundation::HWND,
        UI::{
            HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext},
            WindowsAndMessaging::{SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos},
        },
    };
    // Windows gives the test the same numbers for a place as the driver.
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    LocalSet::new()
        .run_until(async {
            let (driver, site) = (driver(), Site::serve().await);
            let displays = driver.call("displays", json!({})).await.unwrap()["all"].take();
            println!("Displays: {displays}");
            if displays[1].is_null() {
                return println!("There is only one display, so this test did nothing.");
            }
            let _edge = Edge::open(&format!("{}/target.html", site.url));
            see(&driver, "B48").await;
            let front = driver.call("windows", json!({})).await.unwrap()[0].take();
            assert!(front["title"].as_str().unwrap().contains("Test Target"), "{front}");
            let window = HWND(front["window"].as_str().unwrap().parse::<isize>().unwrap() as _);
            let (home, mut scales) = (mouse(), Vec::new());
            // To the other display and back, so the same window gets another scale two times.
            for (turn, on) in [0, 1, 0].into_iter().enumerate() {
                driver.call("picture_place", json!({})).await.unwrap();
                let side = |key: &str| displays[on]["box"][key].as_i64().unwrap() as i32;
                // Windows gives the window a new size for the new scale, so the second time sets the size.
                for _ in 0..2 {
                    unsafe { SetWindowPos(window, None, side("x") + 60 + 10 * turn as i32, side("y") + 40, 900, 640, SWP_NOACTIVATE | SWP_NOZORDER) }.unwrap();
                    tokio::time::sleep(Duration::from_millis(800)).await;
                }
                let refusal = fails(&driver, "click_at", json!({ "x": side("x") + 200, "y": side("y") + 200 })).await;
                assert!(refusal.contains("The window moved"), "a place in an old picture: {refusal}");
                let first = driver.call("view", json!({})).await.unwrap()["text"].clone();
                for _ in 0..4 {
                    assert_eq!(driver.call("view", json!({})).await.unwrap()["text"], first, "the same window reads the same");
                }
                assert_eq!(driver.call("displays", json!({})).await.unwrap()["front"], on + 1, "Dost knows the display");
                let page = View(first.as_str().unwrap().to_owned());
                for name in ["B01", "B24", "B48"] {
                    let item = page.item(&format!("button \"{name}\""));
                    driver.call("click", json!({ "ref": item, "button": "middle" })).await.unwrap();
                    let area = driver.call("describe", json!({ "ref": item })).await.unwrap()["box"].take();
                    let middle = |at: &str, size: &str| area[at].as_i64().unwrap() + area[size].as_i64().unwrap() / 2;
                    driver.call("picture_place", json!({})).await.unwrap();
                    driver.call("click_at", json!({ "x": middle("x", "width"), "y": middle("y", "height") })).await.unwrap();
                    wait_for(name, 5000, async || {
                        let hits = site.all("hit");
                        if hits.iter().filter(|hit| **hit == name).count() == 2 * (turn + 1) { Ok(Some(())) } else { Err(format!("{hits:?}")) }
                    })
                    .await;
                }
                assert_eq!(site.all("hit").len(), 6 * (turn + 1), "nothing else was hit");
                assert_eq!(mouse(), home, "the mouse of the user is back on its own display");
                let words = format!("नमस्ते Ravi, turn {turn}");
                typed(&driver, &page, "textbox", &words, true).await;
                wait_for("the note", 5000, async || {
                    let last = site.last("typing");
                    if last == Some(json!(words)) { Ok(Some(())) } else { Err(format!("{last:?}")) }
                })
                .await;
                scales.push(site.last("scale").unwrap());
            }
            println!("Right on displays with these scales: {}", json!(scales));
            assert!(scales[0] == scales[2] && (scales[0] != scales[1] || std::env::var_os("CI").is_none()), "{scales:?}");
        })
        .await;
}
