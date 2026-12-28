//! The real app on an emulator, with an imitation of Sarvam on this computer.
//! Start an emulator, run `cargo xtask android`, then: cargo test -p dost-android --test emulator -- --ignored --test-threads=1
//! It never uses a real phone, because it changes the settings of Dost and of the phone.
use std::{process::Command, rc::Rc, sync::OnceLock};

use dost_core::{
    later::{Later, Task},
    sync::{Devices, Kind, list::SharedList},
};
use dost_desktop::{store::ListStore, sync::SyncFile};
use dost_testkit::{
    root,
    sarvam::{Mock, Say, Step, step, words},
    sleep, sync, wait_for,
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
    phone.shell("settings put system accelerometer_rotation 0; settings put system user_rotation 0");
    phone.shell("settings put secure enabled_accessibility_services null");
    phone.shell("am force-stop in.dost.practice; pm clear in.dost.mobile; pm grant in.dost.mobile android.permission.RECORD_AUDIO; pm grant in.dost.mobile android.permission.POST_NOTIFICATIONS");
    // Android turns the service of a cleared app off a moment later, so do not turn it on too early.
    sleep(2500).await;
    phone.adb(&["logcat", "-G", "8M"]); // The log of a small buffer loses its first lines.
    phone.adb(&["logcat", "-c"]);
    let port = mock.url.rsplit(':').next().unwrap();
    phone.adb(&["reverse", &format!("tcp:{port}"), &format!("tcp:{port}")]);
    phone.dost("setup", &json!({ "apiBase": mock.url, "planning": false, "trustRequests": false, "habits": { "verify": false } }).to_string()).unwrap();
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
    phone.shell("input text 'mail%sasha@example.in'");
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

#[tokio::test(flavor = "multi_thread")]
#[ignore = "it needs an emulator"]
async fn shares_a_chat_and_a_reminder_with_a_computer() {
    let (mock, server) = (Mock::start().await, sync::Server::start().await);
    let phone = start(&mock).await;
    let port = server.url.rsplit(':').next().unwrap();
    phone.adb(&["reverse", &format!("tcp:{port}"), &format!("tcp:{port}")]);
    let ask = |value: Value| phone.dost("ask", &json!({ "name": "sync", "value": value }).to_string()).unwrap();

    // The computer, without its window. It has a chat, and a reminder whose time has come.
    let folder = tempfile::tempdir().unwrap();
    let laptop = Rc::new(Devices::new(SyncFile::new(folder.path(), None), |_| {}));
    let later = Later::new(SharedList::new(ListStore::new(folder.path(), "later"), laptop.clone()));
    laptop.begin(&server.url, "Asha laptop").await.unwrap();
    let bill = json!({ "id": "bill", "task": "Bijli ka bill bharna", "at": 1000, "remind": true });
    later.set(|_| Ok(vec![serde_json::from_value::<Task>(bill)?])).await.unwrap();
    let line = |id: &str, role: &str, words: &str| json!({ "id": id, "at": id.parse::<i64>().unwrap(), "role": role, "content": words });
    let lines = [line("1", "user", "Jaipur kab jaun"), line("2", "assistant", "November theek hai")];
    laptop.put(Kind::Chat, "c1", json!({ "title": "Jaipur kab jaun", "dropped": [], "lines": lines })).unwrap();
    laptop.round().await.unwrap();
    let code = laptop.code().await.unwrap();
    ask(json!({ "do": "join", "server": server.url, "code": code, "name": "Asha phone" }));

    // The reminder comes up over the other app. The phone closes it for both.
    phone.see("the reminder", 60_000, |s| s["question"].as_str().unwrap().contains("Bijli ka bill bharna")).await;
    phone.picture("reminder");
    phone.tap("yes").await;
    wait_for("no reminder on the computer", 40_000, async || {
        laptop.round().await.map_err(|e| e.to_string())?;
        let left = laptop.list(Kind::Reminder).into_iter().filter(|thing| !thing.gone).count();
        if left == 0 { Ok(Some(())) } else { Err(format!("{left} left")) }
    })
    .await;

    // The chat is in the pages of the phone.
    phone.shell("am start -n in.dost.mobile/.MainActivity");
    phone.tap_page("#nav a[href='#chat']").await;
    phone.tap_page("#open-past").await;
    phone.picture("chats");
    phone.tap_page("#chats .open").await;
    phone.tap_page("#lines .assistant").await;
    phone.picture("chat");
    let state = laptop.state();
    assert_eq!(state["others"][0]["name"], "Asha phone", "{state}");
    // The keystore of the phone locks the keys, and the server never saw a word.
    let kept = phone.shell("run-as in.dost.mobile cat files/sync.json");
    let keys = serde_json::from_str::<Value>(&kept).unwrap()["keys"].as_str().unwrap().to_owned();
    assert!(keys.len() > 60 && !keys.contains(' '), "{keys}");
    assert!(!server.state().seen.contains("Jaipur") && !server.state().seen.contains("Bijli"));
}

/// Dost as the assistant of the phone, or Google again.
fn assistant(phone: &Phone, on: bool) {
    let what = if on { "add" } else { "remove" };
    phone.shell(&format!("cmd role {what}-role-holder android.app.role.ASSISTANT in.dost.mobile"));
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "it needs an emulator"]
async fn comes_over_any_app_as_the_assistant_of_the_phone() {
    let mock = Mock::start().await;
    let phone = start(&mock).await;
    assistant(&phone, false);
    phone.see("no role", 10_000, |s| s["assistant"] == false).await;
    assistant(&phone, true);
    phone.see("the role", 10_000, |s| s["assistant"] == true).await;
    phone.shell("am start -n in.dost.practice/.MailActivity");
    // First with the app in the background, then again after Android ended its process.
    for ended in [false, true] {
        if ended {
            let id = phone.shell("pidof in.dost.mobile");
            phone.shell(&format!("run-as in.dost.mobile kill -9 {}", id.trim()));
            phone.see("a new process", 40_000, |s| s["hands"] == true && s["key"] == true).await;
            phone.shell("am start -n in.dost.practice/.MailActivity");
            sleep(1000).await;
        }
        mock.plan([
            step(|_| Say::Tool("read_screen", json!({}))),
            step(|v| words(if v.has("electricity bill") { "Bijli ka bill hai." } else { "Kuch nahi dikha." })),
        ]);
        mock.hear("yahan kya likha hai");
        phone.shell("input keyevent KEYCODE_ASSIST");
        phone.answer("Bijli ka bill hai").await;
        // The app in front is still there, and Dost did not open its own.
        assert!(phone.shell("dumpsys activity activities | grep -m1 -i resumed").contains("MailActivity"));
        phone.picture(if ended { "assistant-ended" } else { "assistant" });
        phone.tap("close").await;
        phone.see("nothing", 10_000, |s| s["open"] == false).await;
    }
    // While Dost works, the gesture stops nothing. Without the microphone, the user types.
    phone.shell("pm revoke in.dost.mobile android.permission.RECORD_AUDIO");
    phone.see("a new process", 40_000, |s| s["hands"] == true && s["key"] == true).await;
    phone.shell("am start -n in.dost.practice/.MailActivity");
    sleep(1000).await;
    phone.shell("input keyevent KEYCODE_ASSIST");
    phone.see("the field", 10_000, |s| s["writing"] == true && s["message"].is_array()).await;
    assistant(&phone, false);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "it needs an emulator"]
async fn works_in_a_call_and_leaves_the_call_alone() {
    let mock = Mock::start().await;
    let phone = start(&mock).await;
    phone.shell("pm grant in.dost.practice android.permission.RECORD_AUDIO; am start -n in.dost.practice/.CallActivity");
    phone.see("the call", 20_000, |s| s["call"] == true).await;
    let plan = |answer: &'static str| {
        [
            step(|_| Say::Tool("read_screen", json!({}))),
            step(|v| Say::Tool("click", json!({ "ref": v.item("End call") }))),
            step(move |v| words(&if v.has("never ends") { answer.to_owned() } else { format!("Call khatam. {}", v.0) })),
        ]
    };
    for assists in [false, true] {
        assistant(&phone, assists);
        phone.see("the role", 10_000, |s| s["assistant"] == assists).await;
        // The second time with the phone on its side, where the keyboard leaves little room.
        phone.shell(&format!("settings put system user_rotation {}", assists as u8));
        sleep(1500).await;
        // By voice.
        mock.plan(plan("Call chalne do."));
        let before = mock.state().audio_bytes;
        phone.shell(if assists { "input keyevent KEYCODE_ASSIST" } else { "am start -n in.dost.mobile/.AssistActivity -a in.dost.mobile.TALK" });
        phone.see("the microphone", 10_000, |s| s["listening"] == true).await;
        // Android gives an app without the right to listen only silence. Dost sees that in a second and offers to type.
        sleep(3000).await;
        let state = phone.dost("state", "").unwrap();
        println!("assistant: {assists}. {}", phone.shell("dumpsys audio | grep -A12 'RecordActivityMonitor dump' | grep -i 'silenced\\|src:'"));
        assert!(state["listening"] == true && state["writing"] == false, "{state}");
        mock.hear("call kaat do");
        phone.answer("Call chalne do").await;
        assert!(mock.state().audio_bytes > before);
        // One sentence, and then the microphone is closed again.
        phone.see("silence", 10_000, |s| s["listening"] == false).await;
        sleep(1500).await;
        let after = mock.state().audio_bytes;
        sleep(1500).await;
        assert_eq!(mock.state().audio_bytes, after);
        phone.picture("call");
        // In writing.
        mock.plan(plan("Likha hua bhi samajh gaya."));
        phone.tap("type").await;
        phone.see("the field", 10_000, |s| s["message"].is_array()).await;
        sleep(1200).await;
        phone.shell("input text 'call%skaat%sdo'");
        phone.picture("call-typing");
        phone.tap("send").await;
        phone.answer("Likha hua bhi samajh gaya").await;
        phone.tap("close").await;
        phone.see("nothing", 10_000, |s| s["open"] == false).await;
    }
    assistant(&phone, false);
    // The call lost neither its microphone nor its sound, and nobody ended it.
    assert_eq!(phone.done(), Vec::<Value>::new());
    phone.shell("am force-stop in.dost.practice");
    phone.see("the end of the call", 10_000, |s| s["call"] == false).await;
    mock.plan([step(|_| words("Haan, ab bolo."))]);
    mock.hear("sun rahe ho");
    phone.shell("am start -n in.dost.mobile/.AssistActivity -a in.dost.mobile.TALK");
    phone.answer("Haan, ab bolo").await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "it needs an emulator"]
async fn talks_back_and_forth_and_shows_words_only_without_a_voice() {
    let mock = Mock::start().await;
    let phone = start(&mock).await;
    phone.shell("cmd audio set-volume 3 8; cmd audio set-volume 11 8; am start -n in.dost.practice/.MailActivity");
    mock.state().voice_loud = true;
    mock.state().voice_seconds = 4;
    mock.plan(["Pehla jawab.", "Doosra jawab.", "Teesra jawab.", "Chautha jawab."].map(|answer| step(move |_| words(answer))));
    mock.hear("pehli baat");
    phone.shell("am start -n in.dost.mobile/.AssistActivity -a in.dost.mobile.TALK");
    // A voice: no words, and the waves have the loudness of the voice.
    phone.see("the voice", 20_000, |s| s["state"] == "speaking" && s["loud"].as_f64() > Some(0.02)).await;
    phone.picture("voice-speaking");
    let mut levels = Vec::new();
    while let Some(state) = phone.dost("state", "").ok().filter(|s| s["state"] == "speaking") {
        assert_eq!(state["words"], "", "{state}");
        levels.push((state["loud"].as_f64().unwrap() * 100.0) as i64);
    }
    println!("levels {levels:?}");
    levels.sort_unstable();
    levels.dedup();
    assert!(levels.len() >= 3, "{levels:?}");
    // The same microphone hears the next words, without a tap.
    mock.hear("doosri baat");
    phone.answer("Doosra jawab").await;
    let state = phone.see("the end", 20_000, |s| s["state"] == "idle").await;
    assert!(state["listening"] == true && state["words"] == "", "{state}");
    // Then the panel gets small, and it stays there as long as Dost listens.
    let state = phone.see("the small panel", 12_000, |s| s["small"] == true).await;
    assert!(state["listening"] == true && state["talk"].is_array(), "{state}");
    phone.picture("voice-small");

    // Bulbul fails: the words come.
    mock.state().voice_fails = true;
    mock.hear("teesri baat");
    phone.see("the words", 20_000, |s| s["words"].as_str().unwrap().starts_with("Teesra jawab.\n\nNo sound:")).await;
    phone.picture("voice-failed");
    mock.state().voice_fails = false;
    // Without a voice in the settings, at once, and the microphone stays open.
    phone.dost("ask", &json!({ "name": "save_settings", "value": { "spokenReplies": false, "language": "hi-IN" } }).to_string()).unwrap();
    sleep(700).await;
    let spoken = mock.state().spoken.len();
    mock.hear("chauthi baat");
    phone.see("the words", 20_000, |s| s["words"] == "Chautha jawab." && s["listening"] == true).await;
    assert_eq!(mock.state().spoken.len(), spoken);
    phone.picture("voice-off");
    let state = phone.see("the end of the words", 30_000, |s| s["words"] == "").await;
    assert!(state["listening"] == true && state["open"] == true, "{state}");
    // And back. The phone is silent, so nobody could hear the voice.
    phone.dost("ask", &json!({ "name": "save_settings", "value": { "spokenReplies": true, "language": "hi-IN" } }).to_string()).unwrap();
    phone.shell("cmd audio set-volume 3 0; cmd audio set-volume 11 0");
    mock.plan([step(|_| words("Paanchva jawab."))]);
    mock.hear("paanchvi baat");
    phone.see("the words", 20_000, |s| s["words"] == "Paanchva jawab.").await;
    phone.shell("cmd audio set-volume 3 8; cmd audio set-volume 11 8");

    // The button of the microphone closes it at once and opens it again. The panel stays.
    phone.see("silence", 20_000, |s| s["state"] == "idle").await;
    phone.tap("talk").await;
    phone.see("the closed microphone", 5000, |s| s["muted"] == true && s["listening"] == false && s["open"] == true).await;
    let closed = mock.state().audio_bytes;
    sleep(1200).await;
    assert_eq!(mock.state().audio_bytes, closed);
    phone.picture("voice-muted");
    phone.tap("talk").await;
    phone.see("the open microphone", 5000, |s| s["muted"] == false && s["listening"] == true).await;
    phone.see("no tap any more", 5000, |s| s["closedBy"] == "").await;

    // Another app records: it gets the microphone, and after it Dost listens again.
    mock.plan([step(|_| words("Theek hai."))]);
    mock.hear("theek");
    phone.answer("Theek hai").await; // The tap counts for one sentence.
    phone.shell("pm grant in.dost.practice android.permission.RECORD_AUDIO; am start -n in.dost.practice/.CallActivity --ez note true");
    phone.see("the other app", 10_000, |s| s["listening"] == false && s["closedBy"] == "OTHER_APP").await;
    phone.picture("voice-other-app");
    phone.shell("am force-stop in.dost.practice");
    phone.see("the microphone again", 10_000, |s| s["listening"] == true).await;
    // A locked phone hears nothing.
    phone.shell("input keyevent KEYCODE_SLEEP");
    phone.see("the lock", 10_000, |s| s["listening"] == false && s["closedBy"] == "LOCKED").await;
    phone.shell("input keyevent KEYCODE_WAKEUP; wm dismiss-keyguard");
    phone.see("the microphone after the lock", 10_000, |s| s["listening"] == true).await;
    // The cross ends all of it.
    phone.shell("am start -n in.dost.practice/.MailActivity");
    phone.dost("show", "").unwrap();
    phone.tap("bird").await; // The small panel has no cross.
    phone.tap("close").await;
    phone.see("nothing", 5000, |s| s["listening"] == false && s["open"] == false && s["service"] == false).await;
    assert!(phone.done().is_empty(), "the other app lost its sound: {:?}", phone.done());
}

/// The tab and the reel that the practice feed showed, one after the other.
fn feed(phone: &Phone) -> Vec<(i64, i64)> {
    phone.done().iter().map(|seen| (seen["tab"].as_i64().unwrap(), seen["reel"].as_i64().unwrap())).collect()
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "it needs an emulator"]
async fn one_scroll_brings_the_next_reel_and_not_the_next_tab() {
    let mock = Mock::start().await;
    let phone = start(&mock).await;
    phone.shell("am start -W -n in.dost.practice/.FeedActivity");
    mock.plan([
        step(|_| Say::Tool("scroll", json!({ "direction": "down" }))),
        step(|_| Say::Tool("scroll", json!({ "direction": "up" }))),
        step(|_| Say::Tool("scroll", json!({ "direction": "right" }))),
        step(|v| words(if v.has("Messages") { "Ho gaya." } else { "Galat." })),
    ]);
    phone.dost("submit", "agli reel dikhao").unwrap();
    phone.answer("Ho gaya").await;
    assert_eq!(feed(&phone), [(0, 1), (0, 2), (0, 1), (1, 1)]);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "it needs an emulator"]
async fn opens_a_chat_by_its_name_with_the_search_of_the_app() {
    let mock = Mock::start().await;
    let phone = start(&mock).await;
    mock.plan([
        step(|_| Say::Tool("open_app", json!({ "name": "Test Chat", "find": "Mummy" }))),
        step(|v| if v.has("Found: ") { Say::Tool("click", json!({ "ref": v.item("\"Mummy, ") })) } else { words(&format!("Galat. {}", v.0)) }),
        step(|v| words(if v.has("Chat with Mummy") { "Khul gaya." } else { "Galat." })),
        // The app is open now, but not on its first page.
        step(|_| Say::Tool("find", json!({ "name": "Friend 40" }))),
        step(|v| if v.has("no search on this page") { Say::Tool("open_app", json!({ "name": "Test Chat", "find": "friend 40" })) } else { words("Galat.") }),
        step(|v| Say::Tool("click", json!({ "ref": v.item("\"Friend 40") }))),
        step(|v| words(if v.has("Chat with Friend 40") { "Yeh bhi." } else { "Galat." })),
    ]);
    phone.dost("submit", "whatsapp mein mummy kholo").unwrap();
    phone.answer("Khul gaya").await;
    phone.dost("submit", "ab friend 40 kholo").unwrap();
    phone.answer("Yeh bhi").await;
    let chats: Vec<_> = phone.done().iter().map(|seen| seen["chat"].as_str().unwrap().to_owned()).collect();
    assert_eq!(chats, ["Friend 3", "Mummy", "Friend 40"]);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "it needs an emulator"]
async fn finds_a_setting_with_the_search_of_the_phone() {
    let mock = Mock::start().await;
    let phone = start(&mock).await;
    mock.plan([
        step(|_| Say::Tool("open_app", json!({ "name": "Settings", "find": "Dark theme" }))),
        step(|v| words(&format!("{} {}", if v.has("Found: ") { "Mil gaya." } else { "Galat." }, v.0.chars().take(300).collect::<String>()))),
    ]);
    phone.dost("submit", "settings mein dark theme dhoondo").unwrap();
    phone.answer("Mil gaya").await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "it needs an emulator"]
async fn shoots_a_slingshot_looks_and_corrects_the_shot() {
    let mock = Mock::start().await;
    let phone = start(&mock).await;
    phone.shell("settings put secure immersive_mode_confirmations confirmed; am start -W -n in.dost.practice/.SlingActivity");
    sleep(5000).await; // The phone turns.
    mock.state().picture =
        json!({ "shows": "A red bird on a slingshot and a green pig.", "things": [["red bird", 640, 230, 760, 270], ["green pig", 740, 720, 860, 780]] });
    mock.plan([
        step(|_| Say::Tool("read_screen", json!({}))),
        // The view of an app without text comes with a picture.
        step(|v| Say::Tool("sling", json!({ "from": format!("[{}] red bird", v.item("\"red bird\"")), "angle": 10, "power": 100 }))),
        step(|v| {
            if v.has("The picture changed") || v.has("looks the same") {
                Say::Tool("sling", json!({ "from": format!("[{}] red bird", v.item("\"red bird\"")), "angle": 45, "power": 100 }))
            } else {
                words(&format!("Galat. {}", v.0))
            }
        }),
        step(|_| words("Lag gaya.")),
    ]);
    phone.dost("submit", "suar ko maaro").unwrap();
    phone.answer("Lag gaya").await;
    let shots = phone.done();
    println!("{shots:?}");
    assert_eq!(shots.iter().map(|s| s["hit"] == true).collect::<Vec<_>>(), [false, true]);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "it needs an emulator"]
async fn plays_chess_from_the_picture_with_moves_that_exist() {
    use cozy_chess::Board;
    use dost_android::chess::{after, moves, taps};
    let mock = Mock::start().await;
    let phone = start(&mock).await;
    phone.shell("am start -W -n in.dost.practice/.ChessActivity");
    sleep(1500).await;
    mock.plan([
        step(|_| Say::Tool("play_chess", json!({ "opponent": "stranger" }))),
        step(|v| if v.has("cheating") { Say::Tool("play_chess", json!({ "opponent": "computer", "moves": 6 })) } else { words("Galat.") }),
        step(|v| words(&format!("{} {}", if v.has("Dost played 6 moves") { "Khel liya." } else { "Galat." }, v.0))),
    ]);
    phone.dost("submit", "computer ke saath shatranj khelo").unwrap();
    let mut board = Board::default();
    let mut seed = 5;
    for turn in 0..6 {
        let made = wait_for("a move of Dost", 40_000, async || {
            let done = phone.done();
            if done.len() > turn { Ok(Some(done[turn]["move"].as_str().unwrap().to_owned())) } else { Err(phone.dost("state", "")?["lines"].to_string()) }
        })
        .await;
        let name = |board: &Board, m| {
            let (from, to) = taps(board, m);
            format!("{from}{to}")
        };
        let step = moves(&board).into_iter().find(|m| name(&board, *m) == made);
        board = after(&board, step.unwrap_or_else(|| panic!("{made} is no move in {board}")));
        phone.picture(&format!("chess-{turn}"));
        if turn == 5 {
            break;
        }
        // The other side thinks for a moment and plays anything.
        sleep(1200).await;
        let all: Vec<_> = moves(&board).into_iter().filter(|m| m.promotion.is_none()).collect();
        seed = seed * 31 % 10_007;
        let reply = all[seed % all.len()];
        println!("{made} {}", name(&board, reply));
        phone.shell(&format!("am start -n in.dost.practice/.ChessActivity --es move {}", name(&board, reply)));
        board = after(&board, reply);
    }
    phone.answer("Khel liya").await;
}

/// The names of the items in a view of the settings of the phone.
fn items(view: &str) -> Vec<String> {
    view.lines().filter(|line| line.starts_with('[')).filter_map(|line| line.split_once('"')).map(|(_, name)| name.to_owned()).collect()
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "it needs an emulator"]
async fn a_scroll_in_a_list_skips_nothing() {
    let mock = Mock::start().await;
    let phone = start(&mock).await;
    phone.shell("am force-stop com.android.settings; am start -W -a android.settings.SETTINGS");
    sleep(4000).await; // Right after the start of the phone, its list comes late.
    let views = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let look = |say: fn() -> Say| {
        let views = views.clone();
        step(move |v| {
            views.lock().unwrap().push(items(&v.0));
            say()
        })
    };
    let down = || Say::Tool("scroll", json!({ "direction": "down" }));
    mock.plan([step(|_| Say::Tool("read_screen", json!({}))), look(down), look(down), look(|| words("Ho gaya."))]);
    phone.dost("submit", "settings mein neeche jao").unwrap();
    phone.answer("Ho gaya").await;
    let views = views.lock().unwrap();
    assert!(!views[0].is_empty(), "the settings did not open");
    for pair in views.windows(2) {
        assert_ne!(pair[0], pair[1], "nothing moved");
        assert!(pair[0].iter().any(|name| pair[1].contains(name)), "it went past something: {pair:#?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "it needs an emulator"]
async fn goes_through_a_feed_until_the_user_says_stop() {
    let mock = Mock::start().await;
    let phone = start(&mock).await;
    phone.shell("am start -W -n in.dost.practice/.FeedActivity");
    mock.plan([step(|_| Say::Tool("scroll", json!({ "direction": "down", "times": 30, "seconds": 1 })))]);
    mock.hear("reels scroll karo");
    phone.shell("am start -n in.dost.mobile/.AssistActivity -a in.dost.mobile.TALK");
    wait_for("the second reel", 30_000, async || Ok::<_, String>((feed(&phone).len() >= 2).then_some(()))).await;
    phone.picture("feed");
    // A person in a video talks. That is not the user.
    mock.hear("dosto aaj hum banayenge ek nayi recipe");
    wait_for("the words of the video", 15_000, async || Ok::<_, String>(mock.state().speech.is_empty().then_some(()))).await;
    let then = feed(&phone).len();
    wait_for("two more reels", 15_000, async || Ok::<_, String>((feed(&phone).len() >= then + 2).then_some(()))).await;
    mock.hear("ruko");
    phone.see("the end", 15_000, |s| s["state"] == "idle").await;
    let seen = feed(&phone);
    sleep(3500).await;
    assert_eq!(feed(&phone), seen, "it went on after the stop");
    assert!(seen.iter().all(|(tab, _)| *tab == 0) && seen.len() < 25, "{seen:?}");
}

/// The colours in the middle of the four quarters: r, g, b, y. `.` is something else.
fn quarters(phone: &Phone) -> Result<(String, u32, u32), String> {
    let said = phone.dost("picture", "")?.to_string();
    if !said.contains("data:image") {
        return Err(said);
    }
    let text = phone.shell("run-as in.dost.mobile cat files/picture.txt");
    let picture = image::load_from_memory(&unbase64(text.trim().split_once(',').unwrap().1)).unwrap().to_rgb8();
    let (width, height) = picture.dimensions();
    let color = |x: u32, y: u32| {
        let [r, g, b] = picture.get_pixel(width * x / 100, height * y / 100).0.map(|c| c > 128);
        match (r, g, b) {
            (true, false, false) => 'r',
            (false, true, false) => 'g',
            (false, false, true) => 'b',
            (true, true, false) => 'y',
            _ => '.',
        }
    };
    // The lowest row is where the panel of Dost stands.
    Ok(([(25, 25), (75, 25), (25, 75), (75, 75), (10, 93), (40, 92), (90, 93)].map(|(x, y)| color(x, y)).iter().collect(), width, height))
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "it needs an emulator"]
async fn takes_a_true_picture_of_the_app_in_front() {
    let mock = Mock::start().await;
    let phone = start(&mock).await;
    phone.shell("settings put system accelerometer_rotation 0; settings put system user_rotation 0; am start -n in.dost.practice/.MailActivity");
    sleep(1500).await;
    phone.dost("show", "").unwrap();
    phone.see("the panel", 10_000, |s| s["bird"].is_array()).await;
    // At once after another app, and again and again without a pause: Android allows only some pictures in a second.
    phone.shell("am start -n in.dost.practice/.PictureActivity");
    for _ in 0..4 {
        let (colors, width, height) = quarters(&phone).unwrap();
        assert_eq!((colors.as_str(), width < height), ("rgbybby", true));
    }
    assert!(phone.dost("state", "").unwrap()["bird"].is_array(), "the panel comes back");
    // The phone turns, and the picture comes at once.
    phone.shell("settings put system user_rotation 1");
    let (colors, width, height) = quarters(&phone).unwrap();
    assert_eq!((&colors[..4], width > height), ("rgby", true));
    phone.shell("settings put system user_rotation 0");
    // A bank protects its screen. Dost says so, and does not send a black picture.
    phone.shell("am force-stop in.dost.practice; am start -n in.dost.practice/.PictureActivity --ez secret true");
    sleep(1500).await;
    assert!(quarters(&phone).unwrap_err().contains("protects its screen"));
    // The user takes the permission away.
    phone.shell("settings put secure enabled_accessibility_services null");
    phone.see("no hands", 10_000, |s| s["hands"] == false).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "it needs an emulator"]
async fn the_user_moves_the_bird_and_it_stays_there() {
    let mock = Mock::start().await;
    let phone = start(&mock).await;
    phone.dost("write", "").unwrap();
    let at = |s: &Value| (s["bird"][0].as_i64().unwrap(), s["bird"][1].as_i64().unwrap());
    let state = phone.see("the bird", 10_000, |s| s["bird"].is_array()).await;
    sleep(1200).await;
    phone.tap("type").await; // The keyboard goes away.
    sleep(1200).await;
    let (x, y) = at(&phone.dost("state", "").unwrap_or(state));
    phone.shell(&format!("input swipe {x} {y} {} {} 600", x + 700, y - 900));
    let moved = phone.see("the new place", 5_000, |s| s["bird"].is_array() && at(s).0 > x + 400 && at(s).1 < y - 700).await;
    phone.picture("moved");
    phone.tap("close").await;
    phone.see("nothing", 10_000, |s| s["open"] == false).await;
    phone.dost("submit", "hello").unwrap();
    phone.see("the same place", 10_000, |s| s["bird"].is_array() && (at(s).1 - at(&moved).1).abs() < 60 && at(s).0 == at(&moved).0).await;
}

/// READER=dist/model/reply-reader.gguf is the file of the model. Without it, this looks only at the way without a model.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "it needs an emulator"]
async fn the_trained_reader_runs_on_the_phone_or_says_why_not() {
    let mock = Mock::start().await;
    let phone = start(&mock).await;
    let note = async |words: &str| {
        phone.shell("am force-stop in.dost.mobile; am start -n in.dost.mobile/.MainActivity");
        wait_for(words, 30_000, async || {
            let note = phone.dost("read", "#reader-note")?;
            if note.as_str().is_some_and(|note| note.contains(words)) { Ok(Some(())) } else { Err(note.to_string()) }
        })
        .await;
    };
    let choose = json!({ "name": "save_settings", "value": { "replyReader": "muril-v2", "freefall": true } });
    phone.dost("ask", &choose.to_string()).unwrap();
    sleep(1000).await;
    note("Its file is not on this phone yet").await;
    phone.shell("run-as in.dost.mobile sh -c 'echo GGUF-but-broken > files/reply-reader.gguf'");
    note("The file is damaged").await;
    if let Some(file) = std::env::var_os("READER") {
        phone.adb(&["push", root().join(file).to_str().unwrap(), "/data/local/tmp/reply-reader.gguf"]);
        phone.shell("run-as in.dost.mobile cp /data/local/tmp/reply-reader.gguf files/reply-reader.gguf; rm /data/local/tmp/reply-reader.gguf");
        // The choice is still there after a new start of the app.
        note("This model runs").await;
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs an emulator"]
async fn asks_in_a_call_then_warns_of_fraud_and_stops_with_the_call() {
    let mock = Mock::start().await;
    let phone = start(&mock).await;
    let call = "pm grant in.dost.practice android.permission.RECORD_AUDIO; am start -n in.dost.practice/.CallActivity";
    // Off until the user turns it on.
    phone.shell(call);
    phone.see("the call", 20_000, |s| s["call"] == true).await;
    sleep(1500).await;
    assert_eq!(phone.dost("state", "").unwrap()["guard"], "OFF");
    phone.shell("am force-stop in.dost.practice");
    phone.see("the end of the call", 10_000, |s| s["call"] == false).await;
    phone.dost("ask", &json!({ "name": "save_settings", "value": { "callGuard": true } }).to_string()).unwrap();
    sleep(2500).await;
    let before = mock.state().audio_bytes;
    phone.shell(call);
    phone.see("the offer", 20_000, |s| s["guard"] == "ASKS" && s["listening"] == false).await;
    phone.see("the words", 5000, |s| s["words"].as_str().unwrap().contains("loudspeaker") && s["yes"].is_array()).await;
    phone.picture("guard-asks");
    assert_eq!(mock.state().audio_bytes, before, "Nothing may leave the phone before the yes.");
    mock.state().planner = [json!({ "risk": "danger", "why": "Usne OTP maanga aur arrest ki dhamki di." }).to_string()].into();
    phone.tap("yes").await;
    phone.see("the check", 10_000, |s| s["guard"] == "ON" && s["listening"] == true).await;
    sleep(1500).await;
    phone.picture("guard-on");
    mock.hear("Main CBI se bol raha hoon jaldi OTP bataiye");
    let state = phone.see("the warning", 20_000, |s| s["warned"] == true && s["words"].as_str().unwrap().contains("OTP maanga")).await;
    assert!(state["words"].as_str().unwrap().contains("1930"), "{state}");
    phone.picture("guard-warns");
    // It goes on after the warning, and the words of the call are no request.
    phone.tap("yes").await;
    let state = phone.see("no warning", 10_000, |s| s["warned"] == false).await;
    assert!(state["guard"] == "ON" && state["lines"].as_array().unwrap().is_empty(), "{state}");
    // The call kept its microphone and its sound.
    assert_eq!(phone.done(), Vec::<Value>::new());
    phone.shell("am force-stop in.dost.practice");
    phone.see("the end", 10_000, |s| s["guard"] == "OFF" && s["listening"] == false).await;
    sleep(1000).await;
    let after = mock.state().audio_bytes;
    assert!(after > before);
    sleep(1500).await;
    assert_eq!(mock.state().audio_bytes, after);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs an emulator"]
async fn does_everyday_things_with_android_itself() {
    let mock = Mock::start().await;
    let phone = start(&mock).await;
    phone.shell("cmd media_session volume --stream 3 --set 2; settings put system screen_brightness 200; appops set in.dost.mobile WRITE_SETTINGS allow");
    let setting = |what: &'static str, value: &'static str| step(move |_| Say::Tool("phone_setting", json!({ "what": what, "value": value })));
    mock.plan([
        step(|_| Say::Tool("alarm", json!({ "time": "06:35", "label": "Yoga" }))),
        setting("volume", "100"),
        setting("brightness", "50"),
        setting("wifi", ""),
        step(|v| words(&format!("Sab ho gaya. {}", v.0.replace('\n', " ")))),
    ]);
    phone.dost("submit", "alarm lagao, awaaz aur roshni theek karo").unwrap();
    phone.answer("Sab ho gaya").await;
    let bodies = mock.state().bodies.join("\n");
    assert!(
        bodies.contains("06:35") && bodies.contains("volume is 100%") && bodies.contains("brightness is 50%") && bodies.contains("page for wifi"),
        "{bodies}"
    );
    assert_eq!(phone.shell("settings get system screen_brightness").trim(), "63");
    assert!(bodies.contains("page for wifi") && bodies.contains("Program: Settings"), "The view is the page that opened.");
    println!("alarm: {}", phone.shell("dumpsys alarm | grep -m1 -A3 'Next alarm clock'"));
    phone.picture("wifi");
    // A call to a contact: a question first, then the phone app.
    phone.shell("pm grant in.dost.mobile android.permission.CALL_PHONE; pm grant in.dost.mobile android.permission.READ_CONTACTS");
    let people = "content://com.android.contacts";
    phone.shell(&format!("content insert --uri {people}/raw_contacts --bind account_type:s:dost.test --bind account_name:s:dost.test"));
    let row = phone.shell(&format!("content query --uri {people}/raw_contacts --projection _id --where \"account_type='dost.test'\""));
    let id: u32 = row.split("_id=").last().unwrap().trim().parse().unwrap();
    let add = |kind: &str, text: &str| {
        phone.shell(&format!(
            "content insert --uri {people}/data --bind raw_contact_id:i:{id} --bind mimetype:s:vnd.android.cursor.item/{kind} --bind data1:s:{text}"
        ));
    };
    add("name", "Testmummy");
    add("phone_v2", "5551234");
    mock.plan([step(|_| Say::Tool("call", json!({ "to": "testmummy" }))), step(|_| words("Call lag gaya."))]);
    phone.dost("submit", "testmummy ko call karo").unwrap();
    let asked = phone.see("the question", 30_000, |s| s["question"].as_str().unwrap().contains("call Testmummy, number ending in 1234")).await;
    println!("{}", asked["question"]);
    assert_eq!(phone.dost("state", "").unwrap()["call"], false);
    phone.tap("yes").await;
    phone.see("the call", 20_000, |s| s["call"] == true).await;
    phone.shell(&format!("content delete --uri '{people}/raw_contacts?caller_is_syncadapter=true' --where \"account_type='dost.test'\""));
    // The button that ends the call stays free.
    let state = phone.see("the panel higher", 10_000, |s| s["bird"][1].as_i64().is_some_and(|y| y < 1750)).await;
    println!("bird: {}", state["bird"]);
    phone.picture("calls");
    phone.shell("input keyevent KEYCODE_ENDCALL");
    phone.see("the end of the call", 20_000, |s| s["call"] == false).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs an emulator"]
async fn the_switch_for_calls_in_the_settings_works() {
    let mock = Mock::start().await;
    let phone = start(&mock).await;
    phone.shell("am start -W -n in.dost.mobile/.MainActivity");
    phone.tap_page("#nav a[href='#settings']").await;
    sleep(1500).await;
    phone.shell("input swipe 540 1600 540 600 400"); // The tile is the last one.
    sleep(900).await;
    phone.tap_page("#tile-can").await;
    sleep(1200).await;
    // The section is further down the page.
    for _ in 0..6 {
        let place = phone.dost("find", "#calls label").unwrap();
        if place[1].as_i64().is_some_and(|y| (300..1900).contains(&y)) {
            break;
        }
        phone.shell("input swipe 540 1600 540 900 400");
        sleep(700).await;
    }
    phone.picture("settings-calls");
    phone.tap_page("#calls label").await;
    sleep(2500).await;
    phone.picture("settings-calls-on");
    phone.shell("pm grant in.dost.practice android.permission.RECORD_AUDIO; am start -n in.dost.practice/.CallActivity");
    phone.see("the offer", 20_000, |s| s["guard"] == "ASKS").await;
    phone.shell("am force-stop in.dost.practice");
}
