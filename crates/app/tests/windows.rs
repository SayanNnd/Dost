//! Everything together on Windows: the real app, the real driver and Microsoft Edge. Only Sarvam is an imitation.
#![cfg(windows)]
use std::time::{Duration, Instant};

use dost_desktop::Driver;
use dost_testkit::{
    Page,
    app::App,
    browser::Edge,
    pages::Site,
    sarvam::{Mock, Say, View, step, words},
    sleep, wait_for,
};
use serde_json::json;
use tokio::task::LocalSet;

#[tokio::test]
async fn hears_a_request_writes_a_mail_in_edge_asks_and_sends_it_after_a_spoken_yes() {
    let mock = Mock::start().await;
    let site = Site::serve().await;
    let _edge = Edge::open(&format!("{}/mail.html", site.url));
    let settings = json!({ "apiKey": "test-key", "apiBase": mock.url, "language": "hi-IN" });
    let dost = App::launch(env!("CARGO_BIN_EXE_dost"), settings, "windows", json!([])).await;
    let (tell, first) = std::sync::mpsc::channel();
    mock.plan([
        step(|_| Say::Tool("read_screen", json!({}))),
        step(|v| {
            if !v.has("Compose") {
                println!("Edge did not show the page yet: {}", v.0);
            }
            Say::Tool("click", json!({ "ref": v.item("Compose") }))
        }),
        step(move |v| {
            tell.send(v.0.clone()).unwrap();
            Say::Tool("type", json!({ "ref": v.item("textbox \"To"), "text": "asha@example.in" }))
        }),
        step(|v| Say::Tool("type", json!({ "ref": v.item("Message body"), "text": "कल 5 बजे मिलते हैं" }))),
        step(|v| Say::Tool("click", json!({ "ref": v.item("button \"Send\"") }))),
        step(|v| {
            if v.has("Message sent to") {
                words("आशा को मेल भेज दिया।")
            } else {
                words(&format!("नहीं भेजा। {}", v.0.chars().take(300).collect::<String>()))
            }
        }),
    ]);
    sleep(6000).await; // Edge opens, and a cold start on a runner is slow.
    mock.hear("asha@example.in ko mail karo ki kal 5 baje milte hain");
    let started = Instant::now();
    dost.overlay().click("#talk").await;
    dost.overlay().see_within("#ask", "Send", 30_000).await;
    println!("From the key press to the question: {} ms", started.elapsed().as_millis());
    assert_eq!(site.last("sent"), None);
    let first = first.recv().unwrap();
    assert!(!first.to_lowercase().contains("program: dost"), "Dost must not read its own window: {first}");
    mock.hear("haan");
    let answer = dost.overlay().see(".dost", "").await;
    assert!(answer.contains("आशा को मेल भेज दिया"), "{answer}");
    assert_eq!(site.last("sent"), Some(json!({ "to": "asha@example.in", "subject": "", "body": "कल 5 बजे मिलते हैं" })));
    dost.close().await;
}

/// The second display on a machine of GitHub comes from `.github/second-display.ps1`. With one display this test does nothing.
#[tokio::test]
async fn shows_its_cursor_and_clicks_at_the_right_place_on_two_displays_with_different_scales() {
    use windows::Win32::{
        Foundation::HWND,
        UI::{
            HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext},
            WindowsAndMessaging::{SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos},
        },
    };
    // Windows gives the test the same numbers for a place as Dost.
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    LocalSet::new()
        .run_until(async {
            let desk = Driver::new(env!("CARGO_BIN_EXE_dost"), &["--driver", "0"]);
            let displays = desk.call("displays", json!({})).await.unwrap()["all"].take();
            if displays[1].is_null() {
                return println!("There is only one display, so this test did nothing.");
            }
            let (mock, site) = (Mock::start().await, Site::serve().await);
            let _edge = Edge::open(&format!("{}/target.html", site.url));
            let settings = json!({ "apiKey": "test-key", "apiBase": mock.url, "language": "hi-IN" });
            let dost = App::launch(env!("CARGO_BIN_EXE_dost"), settings, "windows", json!([])).await;
            let page = wait_for("the page", 30_000, async || {
                let all = desk.call("windows", json!({})).await.map_err(|e| e.to_string())?;
                Ok(all.as_array().unwrap().iter().find(|w| w["title"].as_str().unwrap().contains("Test Target")).map(|w| w["window"].clone()))
            })
            .await;
            let window = HWND(page.as_str().unwrap().parse::<isize>().unwrap() as _);
            let mut scales = Vec::new();
            for (turn, on) in [0, 1, 0].into_iter().enumerate() {
                let side = |key: &str| displays[on]["box"][key].as_i64().unwrap() as i32;
                // Windows gives the window a new size for the new scale, so the second time sets the size.
                for _ in 0..2 {
                    unsafe { SetWindowPos(window, None, side("x") + 60, side("y") + 40, 900, 640, SWP_NOACTIVATE | SWP_NOZORDER) }.unwrap();
                    sleep(800).await;
                }
                desk.call("focus", json!({ "window": page })).await.unwrap();
                let view = View(desk.call("view", json!({})).await.unwrap()["text"].as_str().unwrap().to_owned());
                let target = desk.call("describe", json!({ "ref": view.item("button \"B24\"") })).await.unwrap()["box"].take();
                // The imitation of the picture model always gives the same part of a picture: 30 % from the left and 55 % from the top.
                // Dost looks two times: at the whole window, and then at 500 x 320 pixels around that place.
                let part_of = |window: f64, part: f64, near: f64| (window * part - near / 2.0 + near * part) / window;
                let wanted = [part_of(900.0, 0.30, 500.0), part_of(640.0, 0.55, 320.0)];
                mock.plan([
                    step(|_| Say::Tool("read_screen", json!({}))),
                    step(|v| Say::Tool("click", json!({ "ref": v.item("button \"B24\""), "button": "middle" }))),
                    step(|_| Say::Tool("click_picture", json!({ "target": "the green play button", "button": "middle" }))),
                    step(move |_| words(&format!("Theek hai {turn}."))),
                ]);
                dost.overlay().ask("B24 dabao").await;
                // Where Dost shows its own cursor on the way.
                let (mut tips, started) = (Vec::new(), Instant::now());
                while site.all("part").len() < 2 * (turn + 1) && started.elapsed() < Duration::from_secs(40) {
                    let now = dost.place_of("cursor").await;
                    if now["visible"] == true {
                        let at = |n: usize| now["window"][n].as_f64().unwrap();
                        tips.push([at(0) + at(2) / 2.0, at(1) + at(3) / 2.0, at(2), now["scale"].as_f64().unwrap()]);
                    }
                    sleep(8).await;
                }
                dost.answer(&format!("Theek hai {turn}")).await;
                let hits = site.all("hit");
                assert_eq!(hits.get(2 * turn), Some(&json!("B24")), "{hits:?}");
                let part = site.all("part").pop().unwrap();
                let near = |n: usize| (part[n].as_f64().unwrap() - wanted[n]).abs() < 0.025;
                assert!(near(0) && near(1), "a click in a picture of display {}: {part}, not {wanted:?}", on + 1);
                let edge = |key: &str| target[key].as_f64().unwrap();
                let inside =
                    |tip: &&[f64; 4]| tip[0] >= edge("x") && tip[0] <= edge("x") + edge("width") && tip[1] >= edge("y") && tip[1] <= edge("y") + edge("height");
                let shown = tips.iter().find(inside).unwrap_or_else(|| panic!("the cursor never was at {target}: {tips:?}"));
                assert!((shown[2] - 60.0 * shown[3]).abs() <= 1.0, "the size of the cursor fits the scale of the display: {shown:?}");
                scales.push(shown[3]);
            }
            println!("Dost's cursor was right at these scales: {scales:?}");
            assert!(scales[0] == scales[2] && scales[0] != scales[1], "{scales:?}");
            dost.close().await;
        })
        .await;
}
