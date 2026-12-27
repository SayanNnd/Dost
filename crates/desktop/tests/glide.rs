use std::{cell::RefCell, time::Duration};

use dost_core::{Error, Result, Signal};
use dost_desktop::{
    computer::still,
    glide::{Glide, Point, approach, middle},
    pictures::settle,
};
use serde_json::{Value, json};
use tokio::time::sleep;

const PAIRS: [(Point, Point); 5] = [((0, 0), (900, 500)), ((-1900, -300), (2500, 1400)), ((640, 480), (641, 495)), ((300, 900), (300, -20)), ((7, 7), (7, 7))];

#[test]
fn a_move_begins_and_ends_exactly_and_never_takes_too_long() {
    for (from, to) in PAIRS {
        let glide = Glide::new(from, to);
        assert_eq!(glide.at(glide.time), to);
        assert_eq!(glide.at(glide.time * 3), to);
        assert!(glide.time <= Duration::from_millis(340));
        if from == to {
            assert_eq!(glide.time, Duration::ZERO);
        } else {
            assert_eq!(glide.at(Duration::ZERO), from);
            assert!(glide.time >= Duration::from_millis(150));
        }
    }
}

#[test]
fn a_move_is_soft_at_both_ends_and_never_goes_back() {
    let glide = Glide::new((-1000, 200), (1000, 200));
    let step = |part: u32| glide.time * part / 100;
    let far = |a: u32, b: u32| glide.at(step(b)).0 - glide.at(step(a)).0;
    assert!((0..100).all(|i| far(i, i + 1) >= 0));
    assert!(far(0, 10) * 5 < far(45, 55) && far(90, 100) * 5 < far(45, 55), "{} {} {}", far(0, 10), far(45, 55), far(90, 100));
}

fn item(name: &str, x: i32) -> Value {
    json!({ "role": "button", "name": name, "app": "mail", "box": { "x": x, "y": -40, "width": 21, "height": 10 } })
}

/// Where the cursor went, when the item looks like this at each look.
async fn go(looks: Vec<Result<Value>>) -> (Result<()>, Vec<Point>) {
    let (looks, shown) = (RefCell::new(looks.into_iter()), RefCell::new(Vec::new()));
    let done = approach(async || looks.borrow_mut().next().expect("a look"), async |_, tip| shown.borrow_mut().push(tip)).await;
    (done, shown.into_inner())
}

#[tokio::test]
async fn the_cursor_follows_an_item_that_moved_and_a_changed_one_gets_no_click() {
    assert_eq!(middle(&item("Send", -100)["box"]), (-90, -35));
    let (done, shown) = go(vec![Ok(item("Send", 0)), Ok(item("Send", 0))]).await;
    assert!(done.is_ok() && shown == [(10, -35)]);
    let (done, shown) = go(vec![Ok(item("Send", 0)), Ok(item("Send", 500)), Ok(item("Send", 500))]).await;
    assert!(done.is_ok() && shown == [(10, -35), (510, -35)]);
    let (done, _) = go(vec![Ok(item("Cancel", 0)), Ok(item("Delete all", 0))]).await;
    assert!(done.unwrap_err().to_string().contains("nothing was done"));
    let (done, _) = go(vec![Ok(item("Send", 0)), Err(Error::new("The item is gone."))]).await;
    assert!(done.is_err());
}

#[tokio::test]
async fn a_stop_during_the_move_ends_the_action_too() {
    let (signal, clicked) = (Signal::new(), RefCell::new(false));
    let act = async {
        approach(async || Ok(item("Send", 0)), async |_, _| sleep(Duration::from_secs(5)).await).await?;
        clicked.replace(true);
        Ok(())
    };
    let (done, ()) = tokio::join!(dost_core::until(&signal, act), async {
        sleep(Duration::from_millis(20)).await;
        signal.cancel();
    });
    assert!(matches!(done, Err(Error::Aborted)) && !*clicked.borrow());
}

#[tokio::test(start_paused = true)]
async fn a_still_picture_ends_the_wait_and_a_moving_one_cannot_make_it_long() {
    let waited = async |still_after: usize| {
        let (start, mut looks) = (tokio::time::Instant::now(), 0);
        // Everything differs from the picture before.
        let last = settle(&[100; 64], async || {
            looks += 1;
            Ok(vec![if looks > still_after { 0 } else { (looks % 2 * 200) as u8 }; 64])
        });
        last.await.unwrap();
        start.elapsed().as_millis()
    };
    assert!(waited(0).await <= 200, "a still picture");
    assert!((200..900).contains(&waited(3).await), "it moves for some time");
    assert!(waited(usize::MAX).await <= 1100, "it always moves");
    // A game that did not react yet gets more time, and its late answer counts.
    let start = tokio::time::Instant::now();
    let late = settle(&[100; 64], async || Ok(vec![if start.elapsed().as_millis() < 400 { 100 } else { 0 }; 64])).await.unwrap();
    assert!(late == [0; 64] && start.elapsed().as_millis() < 500);
    let start = tokio::time::Instant::now();
    settle(&[100; 64], async || Ok(vec![100; 64])).await.unwrap();
    assert!((550..650).contains(&start.elapsed().as_millis()), "nothing changed");
}

#[tokio::test(start_paused = true)]
async fn freefall_goes_on_when_the_window_is_new_and_still_and_never_waits_longer_than_before() {
    let window = |title: &str, text: String| json!({ "app": "mail", "title": title, "text": text, "box": {} });
    let before = window("Inbox", "old".into());
    // How long it waits, and what it sees, when the window looks like this after so many milliseconds. One look takes `slow`.
    let go = async |slow: u64, at: &dyn Fn(u128) -> Value| {
        let start = tokio::time::Instant::now();
        let seen = still(&before, async || {
            let now = at(start.elapsed().as_millis());
            sleep(Duration::from_millis(slow)).await;
            Ok(now)
        });
        let seen = seen.await.unwrap();
        (start.elapsed().as_millis(), seen["text"].as_str().unwrap().to_owned())
    };
    let (time, text) = go(0, &|_| window("Inbox", "new".into())).await;
    assert!(time < 250 && text == "new", "{time} {text}");
    let (time, text) = go(0, &|at| window("New mail", if at < 100 { "" } else { "fields" }.into())).await;
    assert!(time < 450 && text == "fields", "an empty window first: {time} {text}");
    let (time, text) = go(0, &|at| if at < 600 { before.clone() } else { window("Inbox", "late".into()) }).await;
    assert!((600..800).contains(&time) && text == "late", "{time} {text}");
    let (time, _) = go(0, &|at| window("Inbox", at.to_string())).await;
    assert!((400..500).contains(&time), "a clock in the window: {time}");
    let (time, _) = go(0, &|_| before.clone()).await;
    assert!((1300..1450).contains(&time), "nothing changed: {time}");
    let (time, _) = go(300, &|_| window("New mail", "fields".into())).await;
    assert!(time <= 400 + 2 * 300 + 90, "a slow program: {time}");
}
