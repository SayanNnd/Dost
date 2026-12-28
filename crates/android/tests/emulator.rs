//! The real app on an emulator, with an imitation of Sarvam on this computer.
//! Start an emulator, run `cargo xtask android`, then: cargo test -p dost-android --test emulator -- --ignored --test-threads=1
//! It never uses a real phone, because it changes the settings of Dost and of the phone.
use std::{process::Command, sync::OnceLock};

use dost_testkit::{
    root,
    sarvam::{Mock, Say, Step, step, words},
    sleep, wait_for,
};
use serde_json::{Value, json};

fn base64(text: &str) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for part in text.as_bytes().chunks(3) {
        let n = part.iter().fold(0_u32, |n, b| n << 8 | u32::from(*b)) << (8 * (3 - part.len()));
        for i in 0..4 {
            out.push(if i <= part.len() { LETTERS[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

fn unbase64(text: &str) -> Vec<u8> {
    let value = |c: u8| match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        _ => 63,
    };
    let digits: Vec<_> = text.bytes().filter(|c| *c != b'=').map(value).collect();
    digits.chunks(4).flat_map(|part| part.iter().enumerate().skip(1).map(|(i, d)| part[i - 1] << (2 * i) | d >> (6 - 2 * i)).collect::<Vec<_>>()).collect()
}

struct Phone(String);

impl Phone {
    fn adb(&self, args: &[&str]) -> String {
        let out = Command::new("adb").args(["-s", &self.0]).args(args).output().expect("adb. Add the platform-tools of the Android SDK to PATH");
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr)
    }

    fn shell(&self, command: &str) -> String {
        self.adb(&["shell", command])
    }

    fn find() -> Self {
        let out = Command::new("adb").arg("devices").output().expect("adb");
        let list = String::from_utf8_lossy(&out.stdout).into_owned();
        let emulator = list.lines().find_map(|line| line.strip_suffix("\tdevice").filter(|name| name.starts_with("emulator-")));
        Self(emulator.expect("Start an emulator first. This test does not use a real phone.").to_owned())
    }

    /// Sends a command to the debug build and returns what Dost shows.
    fn dost(&self, what: &str, text: &str) -> Result<Value, String> {
        let command = format!("am broadcast -n in.dost.mobile/.TestReceiver --include-stopped-packages --es do {what} --es text '{}'", base64(text));
        let out = self.shell(&command);
        let data = out.split_once("data=\"").and_then(|(_, rest)| rest.split_once('"')).ok_or_else(|| out.clone())?.0;
        serde_json::from_slice(&unbase64(data)).map_err(|e| e.to_string())
    }

    async fn see(&self, what: &str, limit_ms: u64, check: impl Fn(&Value) -> bool) -> Value {
        wait_for(what, limit_ms, async || {
            let state = self.dost("state", "")?;
            if check(&state) { Ok(Some(state)) } else { Err(state.to_string()) }
        })
        .await
    }

    async fn answer(&self, text: &str) {
        self.see(text, 60_000, |s| s["lines"].as_array().unwrap().iter().any(|l| l.as_str().unwrap().contains(text))).await;
    }

    /// Taps a real button of the panel over the other app.
    async fn tap(&self, button: &str) {
        let state = self.see(button, 60_000, |s| s[button].is_array()).await;
        sleep(400).await; // The panel moves to its place.
        let state = self.dost("state", "").ok().filter(|s| s[button].is_array()).unwrap_or(state);
        self.shell(&format!("input tap {} {}", state[button][0], state[button][1]));
    }

    /// Taps something in the pages. The debug build tells where it is on the screen.
    async fn tap_page(&self, selector: &str) {
        // While the page still loads, everything moves, and the tap would go beside it.
        let place = wait_for(selector, 40_000, async || {
            let place = self.dost("find", selector)?;
            sleep(250).await;
            if place.is_array() && self.dost("find", selector)? == place { Ok(Some(place)) } else { Err(place.to_string()) }
        })
        .await;
        self.shell(&format!("input tap {} {}", place[0], place[1]));
        sleep(700).await;
    }

    /// DOST_PICTURES is a folder for pictures of the screen, for a person to look at.
    fn picture(&self, name: &str) {
        if let Some(folder) = std::env::var_os("DOST_PICTURES") {
            std::thread::sleep(std::time::Duration::from_millis(900)); // The panel comes to its place.
            let out = Command::new("adb").args(["-s", &self.0, "exec-out", "screencap", "-p"]).output().unwrap();
            std::fs::write(std::path::Path::new(&folder).join(format!("{name}.png")), out.stdout).unwrap();
        }
    }

    /// What really happened in the practice apps.
    fn done(&self) -> Vec<Value> {
        self.adb(&["logcat", "-d", "-v", "raw", "-s", "practice"]).lines().filter_map(|line| serde_json::from_str(line).ok()).collect()
    }
}

/// A test that fails keeps the log of the phone and a picture in DOST_PICTURES. The next test clears both.
impl Drop for Phone {
    fn drop(&mut self) {
        let Some(folder) = std::env::var_os("DOST_PICTURES").filter(|_| std::thread::panicking()) else {
            return;
        };
        let name = std::thread::current().name().unwrap_or("test").replace("::", "-");
        let file = |end: &str| std::path::Path::new(&folder).join(format!("failed-{name}{end}"));
        let adb = |args: &[&str]| Command::new("adb").args(["-s", &self.0]).args(args).output().map(|out| out.stdout).unwrap_or_default();
        // The questions of the test itself are most of the log.
        let log = String::from_utf8_lossy(&adb(&["logcat", "-d"])).lines().filter(|line| !line.contains("TestReceiver")).collect::<Vec<_>>().join("\n");
        let _ = std::fs::write(file(".log"), log);
        let _ = std::fs::write(file(".png"), adb(&["exec-out", "screencap", "-p"]));
    }
}

/// The app, new and with everything allowed, that talks to this imitation of Sarvam.
async fn start(mock: &Mock) -> Phone {
    static INSTALLED: OnceLock<()> = OnceLock::new();
    let phone = Phone::find();
    INSTALLED.get_or_init(|| {
        for apk in ["dist/Dost-android-debug.apk", "mobile/practice/build/outputs/apk/debug/practice-debug.apk"] {
            let path = root().join(apk);
            assert!(path.exists(), "Make the app first: cargo xtask android");
            let out = phone.adb(&["install", "-r", "-g", path.to_str().unwrap()]);
            assert!(out.contains("Success"), "{out}");
        }
    });
    phone.shell("settings put secure enabled_accessibility_services null");
    phone.shell("am force-stop in.dost.practice; pm clear in.dost.mobile; pm grant in.dost.mobile android.permission.RECORD_AUDIO; pm grant in.dost.mobile android.permission.POST_NOTIFICATIONS");
    // Android turns the service of a cleared app off a moment later, so do not turn it on too early.
    sleep(2500).await;
    phone.adb(&["logcat", "-c"]);
    let port = mock.url.rsplit(':').next().unwrap();
    phone.adb(&["reverse", &format!("tcp:{port}"), &format!("tcp:{port}")]);
    phone.dost("setup", &json!({ "apiBase": mock.url, "planning": false, "habits": { "verify": false } }).to_string()).unwrap();
    wait_for("the hands of Dost", 40_000, async || {
        let state = phone.dost("state", "")?;
        if state["hands"] == true && state["key"] == true {
            return Ok(Some(()));
        }
        // On a slow emulator that moment is later, so turn it on again. The same value twice would change nothing.
        phone.shell("settings put secure enabled_accessibility_services null");
        phone.shell(
            "settings put secure enabled_accessibility_services in.dost.mobile/in.dost.mobile.HandsService; settings put secure accessibility_enabled 1",
        );
        sleep(2000).await;
        Err(state.to_string())
    })
    .await;
    phone.shell("input keyevent KEYCODE_HOME");
    phone
}

fn mail_plan() -> Vec<Step> {
    vec![
        step(|_| Say::Tool("open_app", json!({ "name": "Test Mail" }))),
        step(|v| Say::Tool("click", json!({ "ref": v.item("Compose") }))),
        step(|v| Say::Tool("type", json!({ "ref": v.item("\"To\""), "text": "asha@example.in" }))),
        step(|v| Say::Tool("type", json!({ "ref": v.item("Message body"), "text": "कल 5 बजे मिलते हैं" }))),
        step(|v| Say::Tool("click", json!({ "ref": v.item("\"Send\"") }))),
        step(|v| {
            if v.has("Message sent to asha@example.in") {
                words("आशा को मेल भेज दिया।")
            } else {
                words(&format!("नहीं भेजा। {}", v.0))
            }
        }),
    ]
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "it needs an emulator"]
async fn writes_a_mail_in_another_app_and_sends_it_only_after_yes() {
    let mock = Mock::start().await;
    let phone = start(&mock).await;
    for (button, answer, sent) in [("no", "नहीं भेजा", 0), ("yes", "आशा को मेल भेज दिया", 1)] {
        phone.shell("am force-stop in.dost.practice");
        mock.plan(mail_plan());
        phone.dost("submit", "asha@example.in ko mail karo ki kal 5 baje milte hain").unwrap();
        let asked = phone.see("the question", 60_000, |s| s["question"].as_str().unwrap().contains("Send")).await;
        assert!(asked["question"].as_str().unwrap().contains("[hi-IN]"), "{asked}");
        assert_eq!(phone.done().len(), 0);
        phone.picture(&format!("ask-{button}"));
        phone.tap(button).await;
        phone.answer(answer).await;
        assert_eq!(phone.done().len(), sent);
    }
    assert_eq!(phone.done(), [json!({ "to": "asha@example.in", "body": "कल 5 बजे मिलते हैं" })]);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "it needs an emulator"]
async fn hears_the_user_while_another_app_is_in_front() {
    let mock = Mock::start().await;
    let phone = start(&mock).await;
    mock.plan(mail_plan());
    mock.hear("asha@example.in ko mail karo");
    phone.shell("am start -n in.dost.mobile/.MainActivity -a in.dost.mobile.TALK");
    phone.see("the question", 60_000, |s| s["question"].as_str().unwrap().contains("Send")).await;
    // Dost is behind the mail app now. Only a microphone that still works can hear this.
    let before = mock.state().audio_bytes;
    mock.hear("haan");
    phone.answer("आशा को मेल भेज दिया").await;
    assert!(mock.state().audio_bytes > before);
    assert_eq!(phone.done().len(), 1);
    phone.tap("talk").await;
    phone.see("silence", 10_000, |s| s["listening"] == false).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "it needs an emulator"]
async fn takes_a_task_that_the_user_types_in_the_pages() {
    let mock = Mock::start().await;
    let phone = start(&mock).await;
    mock.plan(mail_plan());
    phone.shell("am start -n in.dost.mobile/.MainActivity");
    phone.tap_page("#nav a[href='#chat']").await;
    phone.tap_page("#composer .tabs label:last-child").await;
    phone.tap_page("#message").await;
    phone.shell("input text 'mail%sAsha'");
    phone.picture("typed");
    phone.tap_page("#send").await;
    // Dost puts its own app behind, or it would only see itself.
    phone.see("the question", 60_000, |s| s["question"].as_str().unwrap().contains("Send")).await;
    phone.tap("yes").await;
    phone.answer("आशा को मेल भेज दिया").await;
    assert_eq!(phone.done().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "it needs an emulator"]
async fn does_not_read_or_fill_a_password_and_looks_at_pictures() {
    let mock = Mock::start().await;
    let phone = start(&mock).await;
    phone.shell("am start -n in.dost.practice/.BankActivity");
    // On a slow emulator the first start of an app takes some seconds.
    wait_for("the bank in front", 20_000, async || {
        let front = phone.shell("dumpsys activity activities | grep -m1 -i resumed");
        if front.contains("BankActivity") { Ok(Some(())) } else { Err(front) }
    })
    .await;
    sleep(1500).await;
    let (tell, views) = std::sync::mpsc::channel();
    let tell_too = tell.clone();
    mock.plan([
        step(|_| Say::Tool("read_screen", json!({}))),
        step(move |v| {
            tell.send(v.0.clone()).unwrap();
            Say::Tool("type", json!({ "ref": v.item("Password"), "text": "hunter2" }))
        }),
        step(move |v| {
            tell_too.send(v.0.clone()).unwrap();
            Say::Tool("look_at_screen", json!({ "question": "What is this?" }))
        }),
        step(|v| words(if v.has("red flower") { "Password aap likhiye." } else { "Tasveer nahi mili." })),
        step(|_| Say::Tool("do_later", json!({ "task": "Mess ka fees", "at": "2099-01-01T09:00" }))),
        step(|_| words("Yaad dila dunga.")),
    ]);
    phone.dost("submit", "bank mein login karo").unwrap();
    phone.answer("Password aap likhiye").await;
    let view = views.recv().unwrap();
    assert!(view.contains("private field") && !view.contains("s3cret"), "{view}");
    assert!(views.recv().unwrap().contains("never fills these"));
    // A saved task gets an alarm of the phone.
    phone.dost("submit", "Kal mess fees yaad dilana").unwrap();
    phone.answer("Yaad dila dunga").await;
    assert!(phone.shell("dumpsys alarm").contains("in.dost.mobile.RING"));
}
