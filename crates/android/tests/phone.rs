//! The engine, the tools and the bridge with an imitation of a phone and of Sarvam. No phone needed.
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread,
};

use base64::{Engine, prelude::BASE64_STANDARD};
use dost_android::bridge::Bridge;
use dost_desktop::store::Vault;
use dost_testkit::{
    sarvam::{Mock, Say, Step, step, tone, words},
    sync, wait_for,
};
use serde_json::{Value, json};
use tempfile::TempDir;

/// A phone with a mail app, a bank, a shop and a terminal.
#[derive(Default)]
struct Practice {
    app: &'static str,
    writing: bool,
    fields: [String; 2],
    sent: Vec<Value>,
    /// What the buttons of the shop did.
    done: Vec<&'static str>,
    typed: Vec<String>,
    opened: Vec<String>,
    shown: Vec<Value>,
    voice_bytes: usize,
    circled: Vec<Value>,
    websites: Vec<String>,
    /// The messages of the app "chat".
    chat: Vec<&'static str>,
    keys: Vec<Value>,
    media: Vec<Value>,
    dialled: Vec<Value>,
    swipes: Vec<Value>,
    strokes: Vec<Value>,
    /// What the functions of Android itself got: calls, alarms and switches.
    daily: Vec<(String, Value)>,
    /// What each swipe says. An empty one opens another app.
    feed: Vec<&'static str>,
}

/// In place of the keystore of a phone.
struct Backwards;

impl Vault for Backwards {
    fn lock(&self, text: &str) -> Option<Vec<u8>> {
        Some(text.bytes().rev().collect())
    }

    fn open(&self, bytes: &[u8]) -> Option<String> {
        String::from_utf8(bytes.iter().rev().copied().collect()).ok()
    }
}

impl Practice {
    fn items(&self) -> Vec<Value> {
        let field = |number, hint, text: &str| json!({ "ref": number, "class": "android.widget.EditText", "editable": true, "clickable": true, "hint": hint, "text": text });
        let button = |number, name| json!({ "ref": number, "class": "android.widget.Button", "clickable": true, "text": name });
        match self.app {
            "mail" => {
                let mut items = vec![button(1, "Compose")];
                if self.writing {
                    items.extend([field(2, "To", &self.fields[0]), field(3, "Message body", &self.fields[1]), button(4, "Send")]);
                }
                if let Some(mail) = self.sent.last() {
                    items.push(json!({ "ref": 5, "class": "android.widget.TextView", "text": format!("Message sent to {}", mail["to"].as_str().unwrap()) }));
                }
                items
            }
            "bank" => vec![
                field(6, "Customer ID", ""),
                json!({ "ref": 7, "class": "android.widget.EditText", "editable": true, "password": true, "hint": "Password" }),
                field(9, "Enter OTP", ""),
                field(10, "Card number", ""),
            ],
            "shop" => vec![button(11, "Pay ₹500"), button(12, "Delete account")],
            "com.termux" => vec![field(8, "", "$ ")],
            "chat" => (20..).zip(&self.chat).map(|(number, text)| json!({ "ref": number, "class": "android.widget.TextView", "text": text })).collect(),
            _ => vec![],
        }
    }

    fn run(&mut self, name: &str, args: &Value) -> Result<Value, String> {
        let number = args["ref"].as_i64();
        let screen = |items| Ok(json!({ "app": self.app, "package": self.app, "title": "Test", "items": items }));
        match name {
            "screen" => screen(self.items()),
            "node" => screen(self.items().into_iter().filter(|i| i["ref"].as_i64() == number).collect()),
            "click" => {
                match number {
                    Some(1) => self.writing = true,
                    Some(4) => {
                        self.writing = false;
                        self.sent.push(json!({ "to": self.fields[0], "body": self.fields[1] }));
                    }
                    Some(11) => self.done.push("paid"),
                    Some(12) => self.done.push("deleted"),
                    _ => {}
                }
                Ok("Done.".into())
            }
            "type" => {
                let text = args["text"].as_str().unwrap();
                self.typed.push(text.into());
                match number {
                    Some(2) => self.fields[0].push_str(text),
                    Some(3) => self.fields[1].push_str(text),
                    _ => {}
                }
                Ok("Done.".into())
            }
            "apps" => Ok(json!([
                { "name": "Test Mail", "package": "mail" },
                { "name": "Test Bank", "package": "bank" },
                { "name": "Test Shop", "package": "shop" },
                { "name": "Termux", "package": "com.termux" },
            ])),
            "launch" => {
                self.app = ["mail", "bank", "shop", "com.termux"].into_iter().find(|a| args["package"] == *a).unwrap();
                Ok("Done.".into())
            }
            "url" => {
                self.opened.push(args["url"].as_str().unwrap().into());
                Ok("Done.".into())
            }
            "key" => {
                self.keys.push(args["key"].clone());
                self.app = "home";
                Ok("Done.".into())
            }
            "media" => {
                self.media.push(args["action"].clone());
                Ok("Done.".into())
            }
            "dialler" => {
                self.dialled.push(args["number"].clone());
                Ok("Opened.".into())
            }
            "circle" => {
                self.circled.push(args.clone());
                Ok("Done.".into())
            }
            "scroll" => {
                self.swipes.push(args.clone());
                let said = self.feed.get(self.swipes.len() - 1).copied().unwrap_or("Scrolled down.");
                if said.is_empty() {
                    self.app = "bank";
                }
                Ok(said.into())
            }
            "shot" => {
                // Grey stripes, so it is no empty page.
                let picture = image::RgbImage::from_fn(1000, 2000, |x, _| image::Rgb([(x % 250) as u8; 3]));
                let mut jpeg = std::io::Cursor::new(Vec::new());
                picture.write_to(&mut jpeg, image::ImageFormat::Jpeg).unwrap();
                Ok(json!({ "image": BASE64_STANDARD.encode(jpeg.into_inner()), "left": 0, "top": 0 }))
            }
            "stroke" => {
                self.strokes.push(args.clone());
                Ok("Done.".into())
            }
            "wipe" => Ok("Done.".into()),
            "contacts" => Ok(json!([
                { "name": "Mummy ❤️", "number": "+91 98765 43210", "kind": "Mobile" },
                { "name": "Mummy Office", "number": "011 2345 6789", "kind": "Work" },
            ])),
            "dial" | "alarm" | "setting" => {
                self.daily.push((name.into(), args.clone()));
                Ok("Done.".into())
            }
            "web" => {
                let url = args["url"].as_str().unwrap();
                self.websites.push(url.into());
                Ok(json!({ "url": url, "title": "Test News", "text": "Gold costs 7000 rupees. ".repeat(80), "links": [] }))
            }
            "glance" => Ok("data:image/jpeg;base64,GLANCE".into()),
            "picture" => Ok("data:image/jpeg;base64,AAAA".into()),
            _ => Err(format!("The practice phone has no {name}.")),
        }
    }
}

struct Test {
    loud: Arc<AtomicBool>,
    bridge: Arc<Bridge>,
    phone: Arc<Mutex<Practice>>,
    mock: Mock,
    folder: TempDir,
}

impl Test {
    async fn start(later: Value) -> Self {
        let mock = Mock::start().await;
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("later.json"), later.to_string()).unwrap();
        let fixed = json!({ "apiKey": "test-key", "language": "hi-IN", "apiBase": mock.url, "habits": { "verify": false }, "planning": false });
        Self::open(mock, folder, &fixed)
    }

    fn open(mock: Mock, folder: TempDir, fixed: &Value) -> Self {
        // Somebody used Dost before, so the switches that only a new user gets are off.
        if !folder.path().join("settings.json").exists() {
            std::fs::write(folder.path().join("settings.json"), "{}").unwrap();
        }
        let config = json!({ "folder": folder.path(), "fixed": fixed, "display": "1080x2400", "device": "Pixel 9" });
        let bridge = Arc::new(Bridge::open(config.to_string().as_bytes(), Some(Arc::new(Backwards))).unwrap());
        let phone = Arc::new(Mutex::new(Practice { app: "mail", ..Practice::default() }));
        let (engine, hands) = (bridge.clone(), phone.clone());
        thread::spawn(move || {
            while let Some(frame) = engine.next() {
                if frame[0] == 1 {
                    hands.lock().unwrap().voice_bytes += frame.len() - 5;
                    continue;
                }
                let event: Value = serde_json::from_slice(&frame[1..]).unwrap();
                if event["type"] == "call" {
                    let call = &event["payload"];
                    let answer = match hands.lock().unwrap().run(call["name"].as_str().unwrap(), &call["args"]) {
                        Ok(value) => json!({ "do": "answer", "id": call["id"], "value": value }),
                        Err(error) => json!({ "do": "answer", "id": call["id"], "error": error }),
                    };
                    engine.send(answer.to_string().as_bytes());
                } else {
                    hands.lock().unwrap().shown.push(event);
                }
            }
        });
        Self { bridge, phone, mock, folder, loud: Arc::default() }
    }

    fn tell(&self, what: &str, text: &str) {
        self.bridge.send(json!({ "do": what, "text": text }).to_string().as_bytes());
    }

    /// What a page asks the app, and the answer.
    async fn ask(&self, name: &str, value: Value) -> Result<Value, String> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        self.bridge.send(json!({ "do": "ask", "id": id, "text": name, "value": value }).to_string().as_bytes());
        let found = async || {
            let phone = self.phone.lock().unwrap();
            Ok(phone.shown.iter().find(|e| e["type"] == "reply" && e["payload"]["id"] == id).map(|e| e["payload"].clone()))
        };
        let reply = wait_for(&format!("an answer to {name}"), 10_000, found).await;
        reply["error"].as_str().map_or_else(|| Ok(reply["value"].clone()), |error| Err(error.to_owned()))
    }

    /// Waits until Dost shows this, and returns the text.
    async fn see(&self, kind: &str, text: &str) -> String {
        let found = async || {
            let phone = self.phone.lock().unwrap();
            Ok(phone.shown.iter().filter(|e| e["type"] == kind).map(|e| e["payload"].to_string()).find(|p| p.contains(text)))
        };
        wait_for(&format!("{kind} {text}"), 20_000, found).await // The other devices look for news every five seconds.
    }

    /// What Dost shows now of this kind.
    fn last(&self, kind: &str) -> Value {
        self.phone.lock().unwrap().shown.iter().rev().find(|e| e["type"] == kind).map(|e| e["payload"].clone()).unwrap_or_default()
    }

    /// Sends a tenth of a second at a time: silence, or somebody who speaks while `loud` is on.
    fn microphone(&self) {
        let (bridge, loud) = (Arc::downgrade(&self.bridge), self.loud.clone());
        tokio::spawn(async move {
            while let Some(bridge) = bridge.upgrade() {
                bridge.audio(if loud.load(Ordering::Relaxed) { tone(3200) } else { vec![0; 3200] });
                drop(bridge);
                dost_testkit::sleep(20).await;
            }
        });
    }

    fn speak(&self, on: bool) {
        self.loud.store(on, Ordering::Relaxed);
    }

    fn sent(&self) -> Vec<Value> {
        self.phone.lock().unwrap().sent.clone()
    }
}

impl Drop for Test {
    fn drop(&mut self) {
        self.bridge.close();
    }
}

fn mail_plan() -> Vec<Step> {
    vec![
        step(|_| Say::Tool("open_app", json!({ "name": "mail" }))),
        step(|v| Say::Tool("click", json!({ "ref": v.item("Compose"), "name": "Compose" }))),
        step(|v| Say::Tool("type", json!({ "ref": v.item("\"To\""), "text": "asha@example.in" }))),
        step(|v| Say::Tool("type", json!({ "ref": v.item("Message body"), "text": "कल 5 बजे मिलते हैं" }))),
        step(|v| Say::Tool("click", json!({ "ref": v.item("\"Send\"") }))),
        step(|v| {
            words(if v.has("Message sent to") {
                "आशा को मेल भेज दिया।"
            } else {
                "मैंने मेल नहीं भेजा।"
            })
        }),
    ]
}

#[tokio::test(flavor = "multi_thread")]
async fn writes_a_mail_asks_before_it_sends_and_sends_after_yes() {
    let t = Test::start(json!([])).await;
    t.mock.plan(mail_plan());
    t.tell("submit", "asha@example.in ko mail karo ki kal 5 baje milte hain");
    let question = t.see("ask", "Send").await;
    assert!(question.contains("[hi-IN]") && question.contains("button \\\"Send\\\""), "{question}");
    assert!(t.sent().is_empty());
    t.tell("press", "yes");
    t.see("dost", "आशा को मेल भेज दिया").await;
    assert_eq!(t.sent(), [json!({ "to": "asha@example.in", "body": "कल 5 बजे मिलते हैं" })]);
    assert!(t.phone.lock().unwrap().voice_bytes > 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_task_right_after_a_new_setting_is_not_lost() {
    let t = Test::start(json!([])).await;
    t.mock.plan([step(|_| words("Theek hai."))]);
    // New settings need a new engine. The page does not wait for it, and neither does the user.
    t.bridge.send(json!({ "do": "ask", "id": 0, "text": "save_settings", "value": { "userName": "Asha" } }).to_string().as_bytes());
    t.tell("submit", "asha@example.in ko mail bhejo");
    t.see("dost", "Theek hai").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_setting_changes_with_words_and_the_next_engine_has_it() {
    let t = Test::start(json!([])).await;
    let change = |setting: &'static str, value: &'static str| step(move |_| Say::Tool("change_setting", json!({ "setting": setting, "value": value })));
    t.mock.plan([change("memory", "off"), step(|_| words("Yaad rakhna band hai.")), step(|_| words("Naya engine."))]);
    t.tell("submit", "Dost, memory band karo");
    t.see("dost", "Yaad rakhna band hai").await;
    assert_eq!(t.ask("settings", Value::Null).await.unwrap()["memory"], false);
    assert_eq!((times_with(&t, "settings", ""), times_with(&t, "ask", "Should I")), (1, 0));
    dost_testkit::sleep(2500).await; // The answer is over, and the new engine comes.
    t.tell("submit", "kuch batao");
    t.see("dost", "Naya engine").await;
    // Only the new engine has no tool for the memory.
    let bodies = t.mock.state().bodies.clone();
    let has = |body: &String| body.contains("\"forget\"");
    let asked: Vec<_> = bodies.iter().filter(|body| body.contains("\"tools\"")).collect();
    assert!(has(asked[0]) && !has(asked.last().unwrap()));
    // It stays after a restart.
    let file: Value = serde_json::from_str(&std::fs::read_to_string(t.folder.path().join("settings.json")).unwrap()).unwrap();
    assert_eq!(file["memory"], false);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_setting_that_takes_care_away_needs_a_yes_and_a_text_changes_nothing() {
    let t = Test::start(json!([])).await;
    let trust = || step(|_| Say::Tool("change_setting", json!({ "setting": "trustRequests", "value": "on" })));
    t.mock.plan([
        trust(),
        step(|_| words("Theek hai, nahi badla.")),
        step(|_| Say::Tool("change_setting", json!({ "setting": "memory", "value": "off" }))),
        step(|_| words("Kuch nahi badla.")),
    ]);
    t.tell("submit", "bina pooche kaam karne ki setting on karo");
    t.see("ask", "Skip per-action prompts for authorized actions: on").await;
    t.tell("press", "no");
    t.see("dost", "nahi badla").await;
    t.see("state", "idle").await;
    // The same words in a mail are no order.
    t.tell("submit", "Asha ko mail likho: memory band karo");
    t.see("ask", "Remember what I tell Dost: off").await;
    t.tell("press", "no");
    t.see("dost", "Kuch nahi badla").await;
    let now = t.ask("settings", Value::Null).await.unwrap();
    assert_eq!((&now["trustRequests"], &now["memory"], times_with(&t, "settings", "")), (&json!(false), &json!(true), 0));
}

#[tokio::test(flavor = "multi_thread")]
async fn no_means_the_mail_stays_a_draft() {
    let t = Test::start(json!([])).await;
    t.mock.plan(mail_plan());
    t.tell("submit", "asha@example.in ko mail bhejo");
    t.see("ask", "Send").await;
    t.tell("press", "no");
    t.see("dost", "मैंने मेल नहीं भेजा").await;
    assert!(t.sent().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn hears_a_request_and_a_spoken_yes() {
    let t = Test::start(json!([])).await;
    t.mock.plan(mail_plan());
    t.mock.hear("asha@example.in ko mail karo");
    t.tell("talk", "");
    t.see("listening", "true").await;
    t.microphone();
    t.see("user", "asha@example.in ko mail karo").await;
    t.see("ask", "Send").await;
    t.mock.hear("haan");
    t.see("dost", "आशा को मेल भेज दिया").await;
    assert_eq!(t.sent().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn goes_through_a_feed_in_one_step_and_stops_at_its_end_or_in_another_app() {
    let run = async |feed: Vec<&'static str>, times: u64, result: &'static str| {
        let t = Test::start(json!([])).await;
        {
            let mut phone = t.phone.lock().unwrap();
            phone.app = "mail";
            phone.feed = feed;
        }
        t.mock.plan([
            step(move |_| Say::Tool("scroll", json!({ "direction": "down", "times": times, "seconds": 1 }))),
            step(move |v| words(if v.has(result) { "Ho gaya." } else { "Galat." })),
        ]);
        t.tell("submit", "reels scroll karo");
        t.see("dost", "Ho gaya").await;
        let swipes = t.phone.lock().unwrap().swipes.clone();
        assert!(swipes.iter().all(|s| s["quick"] == (times > 1)), "{swipes:?}");
        swipes.len()
    };
    let end = "Nothing moved on the screen.";
    let runs = tokio::join!(
        run(vec![], 3, "Swiped 3 times."),
        run(vec![], 1, "Scrolled down."),
        run(vec!["Scrolled down.", end, end], 9, "Then it stopped"),
        run(vec!["Scrolled down.", ""], 9, "another app came to the front"),
    );
    assert_eq!(runs, (3, 1, 3, 2));
}

#[tokio::test(flavor = "multi_thread")]
async fn plays_in_a_picture_and_asks_before_it_buys_there() {
    let t = Test::start(json!([])).await;
    t.phone.lock().unwrap().app = "game"; // It has no items, so only a picture shows it.
    t.mock.state().picture =
        json!({ "shows": "A shop of a game.", "things": [["round play button", 400, 400, 600, 600], ["button Buy ₹80", 800, 400, 900, 600]] });
    t.mock.plan([
        step(|_| Say::Tool("see", json!({}))),
        step(|v| Say::Tool("click", json!({ "ref": v.item("round play"), "name": "round play button" }))),
        step(|v| Say::Tool("click", json!({ "ref": v.item("Buy"), "name": "button Buy ₹80" }))),
        step(|v| words(if v.has("Not done") { "Nahi kharida." } else { "Galat." })),
    ]);
    t.tell("submit", "game khelo");
    t.see("ask", "Buy").await;
    let strokes = || t.phone.lock().unwrap().strokes.clone();
    assert_eq!(strokes(), [json!({ "x": 500.0, "y": 1000.0, "to_x": 500.0, "to_y": 1000.0, "ms": 60 })]);
    t.tell("press", "no");
    dost_testkit::sleep(1500).await;
    assert_eq!(strokes().len(), 1);
}

/// How often Dost showed this.
fn times(t: &Test, kind: &str, value: &Value) -> usize {
    t.phone.lock().unwrap().shown.iter().filter(|e| e["type"] == kind && e["payload"] == *value).count()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_microphone_stays_open_and_sends_nothing_until_somebody_speaks() {
    let t = Test::start(json!([])).await;
    t.mock.plan([step(|_| words("Pehla jawab.")), step(|_| words("Doosra jawab.")), step(|_| words("Teesra jawab."))]);
    t.tell("listen", "");
    t.see("listening", "true").await;
    t.microphone();
    // Back and forth, without another tap.
    t.mock.hear("pehli baat");
    t.see("dost", "Pehla jawab").await;
    t.mock.hear("doosri baat");
    t.see("dost", "Doosra jawab").await;
    dost_testkit::sleep(500).await;
    t.tell("rest", "");
    dost_testkit::sleep(200).await;
    let quiet = t.mock.state().audio_bytes;
    t.mock.hear("teesri baat");
    dost_testkit::sleep(600).await;
    assert_eq!(t.mock.state().audio_bytes, quiet);
    // Now with the voice of a person. Sarvam gets the sound from before it too.
    t.speak(true);
    t.see("dost", "Teesra jawab").await;
    assert!(t.mock.state().audio_bytes > quiet + 5 * 3200);
    assert_eq!(t.mock.state().protocols.len(), 2, "one connection for each part");
    assert_eq!((times(&t, "listening", &json!(true)), times(&t, "listening", &json!(false))), (1, 0));
    t.tell("stop", "");
    t.see("listening", "false").await;
    let closed = t.mock.state().audio_bytes;
    t.speak(true);
    dost_testkit::sleep(400).await;
    assert_eq!(t.mock.state().audio_bytes, closed);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_setting_for_the_voice_counts_at_once_and_the_microphone_stays_open() {
    let t = Test::start(json!([])).await;
    t.mock.plan([step(|_| words("Bola hua.")), step(|_| words("Likha hua."))]);
    t.tell("listen", "");
    t.microphone();
    t.mock.hear("bolo");
    t.see("dost", "Bola hua").await;
    t.see("state", "idle").await;
    assert_eq!(t.mock.state().spoken.len(), 1);
    // Two changes close together.
    t.ask("save_settings", json!({ "spokenReplies": false })).await.unwrap();
    t.ask("save_settings", json!({ "spokenReplies": false, "userName": "Asha" })).await.unwrap();
    t.see("choices", "\"voice\":false").await;
    t.mock.hear("ab likho");
    t.see("dost", "Likha hua").await;
    assert_eq!(t.mock.state().spoken.len(), 1);
    assert_eq!(times(&t, "listening", &json!(true)), 1 + times(&t, "listening", &json!(false)));
    // The user closes it, and then a new setting does not open it.
    t.tell("stop_listening", "");
    dost_testkit::sleep(200).await;
    let opened = times(&t, "listening", &json!(true));
    t.ask("save_settings", json!({ "spokenReplies": true })).await.unwrap();
    dost_testkit::sleep(400).await;
    assert_eq!(times(&t, "listening", &json!(true)), opened);
}

#[tokio::test(flavor = "multi_thread")]
async fn without_sarvam_the_microphone_tries_again_and_then_closes() {
    let t = Test::start(json!([])).await;
    t.tell("listen", "");
    t.see("listening", "true").await;
    t.microphone();
    dost_testkit::sleep(300).await;
    t.tell("rest", "");
    t.mock.end();
    dost_testkit::sleep(200).await;
    t.speak(true);
    t.see("listening", "false").await;
    let errors = t.phone.lock().unwrap().shown.iter().filter(|e| e["type"] == "error").count();
    assert_eq!(errors, 3);
}

#[tokio::test(flavor = "multi_thread")]
async fn does_not_fill_a_password_an_otp_or_a_card_or_type_in_a_terminal() {
    let t = Test::start(json!([])).await;
    let (tell, answers) = std::sync::mpsc::channel();
    // A step that reports what the model saw of the step before.
    let then = |say: Say| {
        let tell = tell.clone();
        step(move |v| {
            tell.send(v.0.clone()).unwrap();
            say
        })
    };
    t.mock.plan([
        step(|_| Say::Tool("open_website", json!({ "url": "example.in/login" }))),
        step(|_| Say::Tool("open_app", json!({ "name": "test bank" }))),
        step(|v| Say::Tool("type", json!({ "ref": v.item("Password"), "text": "hunter2" }))),
        then(Say::Tool("type", json!({ "ref": 9, "text": "123456" }))),
        then(Say::Tool("type", json!({ "ref": 10, "text": "4111 1111 1111 1111" }))),
        then(Say::Tool("open_app", json!({ "name": "termux" }))),
        step(|v| Say::Tool("type", json!({ "ref": v.item("textbox"), "text": "rm -rf ~" }))),
        then(words("Password aap likhiye.")),
    ]);
    // The user says the numbers, so that only the kind of the field can refuse them.
    t.tell("submit", "bank mein login karo. OTP 123456 hai aur card 4111 1111 1111 1111");
    t.see("dost", "Password aap likhiye").await;
    for field in ["password", "OTP", "card"] {
        let answer = answers.recv().unwrap();
        assert!(answer.contains("never fills these"), "{field}: {answer}");
    }
    assert!(answers.recv().unwrap().contains("never types there"));
    let phone = t.phone.lock().unwrap();
    assert_eq!((phone.typed.len(), &phone.opened), (0, &vec!["https://example.in/login".to_owned()]));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_payment_and_a_deletion_ask_first_also_when_prism_fails() {
    let t = Test::start(json!([])).await;
    t.mock.state().prism_down = true;
    t.mock.plan([
        step(|_| Say::Tool("open_app", json!({ "name": "test shop" }))),
        step(|v| Say::Tool("click", json!({ "ref": v.item("Pay"), "name": "Pay ₹500" }))),
        step(|_| Say::Tool("click", json!({ "ref": 12, "name": "Delete account" }))),
        step(|v| words(if v.has("said no") { "Account delete nahi kiya." } else { "Ho gaya." })),
    ]);
    t.tell("submit", "500 rupaye bhar do aur account delete karo");
    t.see("ask", "Pay ₹500").await;
    assert!(t.phone.lock().unwrap().done.is_empty());
    t.tell("press", "yes");
    t.see("ask", "Delete account").await;
    t.tell("press", "no");
    t.see("dost", "Account delete nahi kiya").await;
    assert_eq!(t.phone.lock().unwrap().done, ["paid"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_tap_with_the_name_of_another_item_does_nothing() {
    let t = Test::start(json!([])).await;
    let (tell, answers) = std::sync::mpsc::channel();
    t.mock.plan([
        step(|_| Say::Tool("read_screen", json!({}))),
        step(|v| Say::Tool("click", json!({ "ref": v.item("Compose"), "name": "Send" }))),
        step(move |v| {
            tell.send(v.0.clone()).unwrap();
            words("Galat button tha.")
        }),
    ]);
    t.tell("submit", "mail bhejo");
    t.see("dost", "Galat button tha").await;
    let answer = answers.recv().unwrap();
    assert!(answer.contains("Nothing was clicked") && answer.contains("\"Compose\""), "{answer}");
    assert!(!t.phone.lock().unwrap().writing);
}

#[tokio::test(flavor = "multi_thread")]
async fn one_stop_ends_the_work_and_the_microphone_and_starts_nothing() {
    let t = Test::start(json!([])).await;
    // With nothing to stop, a stop must not open the microphone, as the button to talk would.
    t.tell("stop", "");
    dost_testkit::sleep(300).await;
    assert_eq!(t.last("listening"), Value::Null);

    t.mock.plan(mail_plan());
    t.tell("talk", "");
    t.see("listening", "true").await;
    t.tell("submit", "asha@example.in ko mail karo ki kal 5 baje milte hain");
    t.see("ask", "Send").await;
    t.tell("stop", "");
    wait_for("the stop", 10_000, async || Ok((t.last("ask").is_null() && t.last("state") == "idle").then_some(()))).await;
    assert_eq!(t.last("listening"), false);
    // The question is gone, so a late yes sends nothing.
    t.tell("press", "yes");
    dost_testkit::sleep(300).await;
    assert!(t.sent().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn offers_a_saved_task_saves_new_ones_and_looks_at_pictures() {
    let t = Test::start(json!([{ "id": "a1", "task": "Bijli ka bill bharna", "at": 1000, "repeat": "none" }])).await;
    t.mock.plan([
        step(|_| Say::Tool("look_at_screen", json!({ "question": "What is this?" }))),
        step(|v| words(if v.has("red flower") { "Laal phool hai." } else { "Pata nahi." })),
    ]);
    t.see("ask", "Bijli ka bill bharna").await;
    t.tell("press", "yes");
    t.see("dost", "Laal phool hai").await;
    t.mock.plan([step(|_| Say::Tool("do_later", json!({ "task": "Mess ka fees", "at": "2099-01-01T09:00" }))), step(|_| words("Yaad dila dunga."))]);
    t.tell("submit", "Kal mess fees yaad dilana");
    t.see("later", "Mess ka fees").await;
    t.see("dost", "Yaad dila dunga").await;
    let saved = std::fs::read_to_string(t.folder.path().join("later.json")).unwrap();
    assert!(saved.contains("Mess ka fees") && !saved.contains("Bijli"), "{saved}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_page_saves_the_settings_and_never_gets_the_key_back() {
    let (mock, folder) = (Mock::start().await, tempfile::tempdir().unwrap());
    let fixed = json!({ "apiBase": mock.url });
    let t = Test::open(mock, folder, &fixed);
    let new = t.ask("settings", Value::Null).await.unwrap();
    assert!(
        new["hasKey"] == false
            && new["system"] == "android"
            && new["languages"].as_array().unwrap().len() > 10
            && !new["voices"].as_array().unwrap().is_empty()
    );
    t.ask("save_settings", json!({ "apiKey": "test-key", "userName": "Asha", "mascot": "gyani", "language": "ta-IN", "planning": false })).await.unwrap();
    let saved = t.ask("settings", Value::Null).await.unwrap();
    assert_eq!((&saved["hasKey"], &saved["userName"], &saved["mascot"], &saved["language"]), (&json!(true), &json!("Asha"), &json!("gyani"), &json!("ta-IN")));
    t.see("choices", "gyani").await;
    let file = std::fs::read_to_string(t.folder.path().join("settings.json")).unwrap();
    let shown = format!("{:?}", t.phone.lock().unwrap().shown);
    assert!(!file.contains("test-key") && !shown.contains("test-key"), "{file}");

    // The new key works at once, and after a restart.
    t.mock.plan([step(|_| words("Vanakkam!"))]);
    t.tell("submit", "hello");
    t.see("dost", "Vanakkam").await;
    let home = t.ask("home", Value::Null).await.unwrap();
    let today = &home["days"][home["today"].as_str().unwrap()];
    assert!(today["asked"] == 1 && today["words"] == 1 && today["models"]["chat"]["requests"].as_u64() >= Some(1), "{home}");
    assert!(t.ask("report", Value::Null).await.unwrap().as_str().unwrap().contains("1080x2400"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_page_chats_hears_a_voice_and_changes_what_dost_remembers() {
    let t = Test::start(json!([])).await;
    t.mock.plan([step(|_| words("UPI AutoPay pays a bill by itself."))]);
    t.ask("chat", json!([{ "role": "user", "content": "Explain UPI AutoPay" }])).await.unwrap();
    let said: String = {
        let phone = t.phone.lock().unwrap();
        phone.shown.iter().filter(|e| e["type"] == "words").map(|e| e["payload"]["text"].as_str().unwrap()).collect()
    };
    assert_eq!(said, "UPI AutoPay pays a bill by itself.");
    assert!(t.ask("sample", json!({ "mascot": "mithu", "language": "hi-IN", "spokenReplies": true })).await.unwrap().as_str().unwrap().len() > 100);
    assert_eq!(t.ask("voice", json!({ "mascot": "mithu", "language": "ur-IN" })).await.unwrap()["speaks"], false);
    assert_eq!(t.ask("memory", Value::Null).await.unwrap(), json!([]));
    let task = t.ask("save_reminder", json!({ "issuer": "Bijli Board", "amount": "₹1,550", "date": "2099-01-10" })).await.unwrap();
    t.see("later", "Bijli Board").await;
    t.ask("remove_later", task["id"].clone()).await.unwrap();
    assert_eq!(t.ask("home", Value::Null).await.unwrap()["tasks"], json!([]));
    assert!(t.ask("connections", json!({ "repo": "no repository", "token": "x" })).await.is_err());
    assert!(t.ask("open_the_door", Value::Null).await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn looks_a_fact_up_in_the_background_and_circles_an_item() {
    let t = Test::start(json!([])).await;
    t.mock.plan([
        step(|_| Say::Tool("read_website", json!({ "url": "http://192.168.1.1/admin" }))),
        step(|_| Say::Tool("read_website", json!({ "url": "https://news.example.in/gold" }))),
        step(|v| words(if v.has("Gold costs 7000") { "Sona 7000 rupaye ka hai." } else { "Pata nahi." })),
    ]);
    t.tell("submit", "Sone ka bhaav kya hai?");
    t.see("dost", "7000 rupaye").await;
    t.mock.plan([
        step(|_| Say::Tool("read_screen", json!({}))),
        step(|v| Say::Tool("draw", json!({ "on": v.item("Compose") }))),
        step(|_| words("Yahan hai.")),
    ]);
    t.tell("submit", "Compose kahan hai?");
    t.see("dost", "Yahan hai").await;
    let phone = t.phone.lock().unwrap();
    assert_eq!(phone.websites, ["https://news.example.in/gold"]);
    assert_eq!(phone.circled, [json!({ "ref": 1, "seconds": 20 })]);
    assert!(!phone.writing, "it only shows");
}

#[tokio::test(flavor = "multi_thread")]
async fn two_devices_share_a_chat_a_reminder_and_a_task_and_only_one_acts() {
    let server = sync::Server::start().await;
    let laptop = Test::start(json!([{ "id": "bill", "task": "Bijli ka bill bharna", "at": 1000, "remind": true }])).await;
    let phone = Test::start(json!([])).await;
    for side in [&laptop, &phone] {
        side.bridge.send(json!({ "do": "ask", "id": 9000, "text": "sync_watch" }).to_string().as_bytes());
        side.see("words", "Pixel 9").await; // The name that the settings suggest.
    }
    laptop.ask("sync", json!({ "do": "begin", "server": server.url, "name": "Asha laptop" })).await.unwrap();
    let code = laptop.ask("sync", json!({ "do": "code" })).await.unwrap();
    phone.ask("sync", json!({ "do": "join", "server": server.url, "code": code, "name": "Asha phone" })).await.unwrap();
    laptop.see("words", "Asha phone").await;
    phone.see("words", "Asha laptop").await;

    // The reminder is open on both, and one answer closes it on both.
    laptop.see("ask", "Bijli ka bill bharna").await;
    phone.see("ask", "Bijli ka bill bharna").await;
    phone.tell("press", "yes");
    for side in [&laptop, &phone] {
        wait_for("no task", 20_000, async || Ok((side.ask("home", Value::Null).await?["tasks"] == json!([])).then_some(()))).await;
    }

    // A chat of the laptop arrives with its words.
    let line = json!({ "id": "1", "at": 1, "role": "user", "content": "Jaipur kab jaun" });
    laptop.ask("sync", json!({ "do": "chats", "chats": [{ "id": "c1", "body": { "title": "Jaipur", "dropped": [], "lines": [line] } }] })).await.unwrap();
    phone.see("words", "Jaipur kab jaun").await;

    // The phone sees that the laptop asks. A yes on the phone is not an answer to it.
    laptop.mock.plan(mail_plan());
    laptop.tell("submit", "asha@example.in ko mail karo");
    laptop.see("ask", "Send").await;
    let state = phone.see("words", "\"state\":\"asks\"").await;
    assert!(state.contains("asha@example.in ko mail karo") && !state.contains("कल 5 बजे"), "{state}");
    phone.tell("press", "yes");
    dost_testkit::sleep(6000).await;
    assert!(laptop.sent().is_empty());
    laptop.tell("press", "yes");
    laptop.see("dost", "आशा को मेल भेज दिया").await;
    assert_eq!((laptop.sent().len(), phone.sent().len()), (1, 0));
    assert!(!server.state().seen.contains("Asha") && !server.state().seen.contains("Jaipur"));

    // Without the link, what came from the laptop goes away here, and stays there.
    phone.ask("sync", json!({ "do": "leave" })).await.unwrap();
    laptop.see("words", "\"others\":[]").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn freefall_looks_first_waits_less_and_still_asks() {
    let run = async |freefall: bool| {
        let test = Test::start(json!([])).await;
        test.ask("save_settings", json!({ "freefall": freefall })).await.unwrap();
        test.mock.plan(mail_plan());
        let start = std::time::Instant::now();
        test.tell("submit", "asha@example.in ko mail karo ki kal 5 baje milte hain");
        test.see("ask", "Send").await;
        assert_eq!(test.sent().len(), 0); // The question is the same with and without it.
        let time = start.elapsed();
        test.tell("press", "yes");
        test.see("dost", "भेज").await;
        assert_eq!(test.sent().len(), 1);
        let looked = test.phone.lock().unwrap().shown.iter().any(|e| e["type"] == "step" && e["payload"]["name"] == "read_screen");
        (time, looked, test.ask("settings", Value::Null).await.unwrap()["freefall"].clone())
    };
    let ((slow, no, off), (fast, yes, on)) = tokio::join!(run(false), run(true));
    assert_eq!((no, yes, off, on), (false, true, json!(false), json!(true)));
    assert!(fast < slow, "{fast:?} {slow:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn without_its_file_the_trained_reader_is_off_and_prism_goes_on() {
    let test = Test::start(json!([])).await;
    let tried = test.ask("reply_reader", json!("muril-v2")).await.unwrap();
    assert!(tried["runs"] == false && tried["problem"].as_str().unwrap().contains("not on this phone"), "{tried}");
    std::fs::write(test.folder.path().join("reply-reader.gguf"), "GGUF, but no model").unwrap();
    let tried = test.ask("reply_reader", json!("muril-v2")).await.unwrap();
    assert!(tried["runs"] == false && tried["problem"].as_str().unwrap().contains("damaged"), "{tried}");
    // The choice stays, and a task still gets its yes.
    test.ask("save_settings", json!({ "replyReader": "muril-v2" })).await.unwrap();
    assert_eq!(test.ask("settings", Value::Null).await.unwrap()["replyReader"], "muril-v2");
    test.mock.plan(mail_plan());
    test.mock.hear("asha@example.in ko mail karo");
    test.tell("talk", "");
    test.see("listening", "true").await;
    test.microphone();
    test.see("ask", "Send").await;
    test.mock.hear("haan");
    test.see("dost", "भेज").await;
    assert_eq!(test.sent().len(), 1);
    test.ask("remove_reader", Value::Null).await.unwrap();
    assert!(!test.folder.path().join("reply-reader.gguf").exists());
}

/// A phone with elder mode, and with more settings.
async fn elder(more: Value) -> Test {
    let (mock, folder) = (Mock::start().await, tempfile::tempdir().unwrap());
    let mut fixed = json!({ "apiKey": "test-key", "language": "hi-IN", "apiBase": mock.url, "habits": { "verify": false }, "planning": false, "elder": true });
    let fields = fixed.as_object_mut().unwrap();
    fields.extend(more.as_object().unwrap().clone());
    // The tasks that wait already.
    if let Some(later) = fields.remove("later") {
        std::fs::write(folder.path().join("later.json"), later.to_string()).unwrap();
    }
    Test::open(mock, folder, &fixed)
}

#[tokio::test(flavor = "multi_thread")]
async fn elder_mode_joins_the_parts_of_a_sentence() {
    let test = elder(json!({})).await;
    test.mock.plan(mail_plan());
    test.tell("listen", "");
    test.see("listening", "true").await;
    test.microphone();
    test.mock.hear("asha@example.in ko");
    test.see("live", "asha@example.in ko").await;
    dost_testkit::sleep(1500).await; // Without elder mode, Dost began with half of the sentence.
    assert_eq!(times(&test, "user", &json!("asha@example.in ko")), 0);
    test.mock.hear("mail karo");
    test.see("user", "asha@example.in ko mail karo").await;
    // A yes counts at once.
    test.see("ask", "Send").await;
    test.mock.hear("haan");
    test.see("dost", "भेज").await;
    assert_eq!(test.sent().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn elder_mode_says_the_last_words_again_without_a_model() {
    let test = elder(json!({})).await;
    test.see("choices", "\"elder\":true").await;
    test.see("choices", "hi-IN").await;
    test.mock.plan([step(|_| words("Bank das baje khulega."))]);
    test.tell("submit", "bank kab khulega");
    test.see("dost", "das baje").await;
    let spoken = async |count: usize| {
        let there = async || Ok((test.mock.state().spoken.len() >= count).then_some(()));
        wait_for(&format!("{count} sentences of the voice"), 10_000, there).await;
        dost_testkit::sleep(300).await;
        let all = test.mock.state().spoken.clone();
        (all.len(), all.last().unwrap().clone())
    };
    let (_, first) = spoken(1).await;
    let asked = test.mock.state().requests.iter().filter(|r| r.starts_with("sarvam-105b")).count();
    test.tell("submit", "phir se boliye");
    let (_, second) = spoken(2).await;
    assert_eq!(second, first, "the same words with the same voice");
    // By voice or with the button, and it stays slow.
    test.tell("again", "slow");
    let (_, third) = spoken(3).await;
    assert!(third["pace"].as_f64() < first["pace"].as_f64() && third["text"] == first["text"], "{third}");
    test.tell("submit", "thoda tez bolo");
    assert_eq!(spoken(4).await.1, first);
    // The phone gets louder, and Dost says it again.
    test.tell("submit", "Mujhe awaaz nahi aa rahi");
    assert_eq!(spoken(5).await.1, first);
    assert_eq!(test.phone.lock().unwrap().media, [json!("volume_up")]);
    assert_eq!(test.mock.state().requests.iter().filter(|r| r.starts_with("sarvam-105b")).count(), asked, "no model");
    // An open question comes again too, and stays open.
    test.mock.plan(mail_plan());
    test.tell("submit", "asha@example.in ko mail karo");
    test.see("ask", "Send").await;
    let before = test.mock.state().spoken.len();
    test.tell("again", "");
    let (_, question) = spoken(before + 1).await;
    assert!(question["text"].as_str().unwrap().contains("Send"), "{question}");
    test.tell("press", "yes");
    test.see("dost", "भेज").await;
    assert_eq!(test.sent().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn elder_mode_reads_a_paper_aloud_and_saves_a_reminder_only_after_a_yes() {
    let test = elder(json!({})).await;
    let found = json!({ "confidence": 0.97, "sources": [{ "page": 1 }] });
    test.mock.state().bill = json!({
        "result": { "issuer": "Shanti Eye Hospital", "visit_date": "14/01/2099", "visit_time": "10:30 AM" },
        "annotations": { "issuer": found, "visit_date": found, "visit_time": found },
    });
    for answer in ["no", "yes"] {
        let read = test.ask("read_bill", json!("JVBERi0xLjQgL1R5cGUgL1BhZ2Ug")).await.unwrap();
        assert!(read["paper"]["kind"] == "visit" && read["words"].as_str().unwrap().contains("14 January 2099"), "{read}");
        let question = "Should I remind you one day before? Visit to Shanti Eye Hospital on 14 January 2099 at 10:30 AM";
        let asked = if answer == "no" { 1 } else { 2 };
        let there = async || {
            let phone = test.phone.lock().unwrap();
            let count = phone.shown.iter().filter(|e| e["type"] == "ask" && e["payload"].to_string().contains(question)).count();
            Ok((count == asked).then_some(()))
        };
        wait_for("the question", 20_000, there).await;
        assert_eq!(test.ask("home", Value::Null).await.unwrap()["tasks"], json!([]), "nothing is saved before the answer");
        test.tell("press", answer);
        if answer == "yes" {
            test.see("dost", "I will remind you").await;
        } else {
            wait_for("the end of the question", 10_000, async || Ok((times(&test, "ask", &Value::Null) > 0).then_some(()))).await;
        }
    }
    let tasks = test.ask("home", Value::Null).await.unwrap()["tasks"].clone();
    assert_eq!(tasks.as_array().unwrap().len(), 1, "{tasks}");
    assert!(tasks[0]["remind"] == true && tasks[0]["task"].as_str().unwrap().starts_with("Visit to Shanti Eye Hospital"), "{tasks}");
}

#[tokio::test(flavor = "multi_thread")]
async fn is_this_a_fraud_has_two_answers_and_no_model_writes_them() {
    let test = elder(json!({ "trusted": { "name": "Beti Asha", "number": "9876543210" } })).await;
    test.see("choices", "9876543210").await; // For the button of the panel.
    let show = |message: &'static str| {
        let mut phone = test.phone.lock().unwrap();
        (phone.app, phone.chat) = ("chat", vec!["Bank", message]);
    };
    let helps = |count: usize| assert_eq!(times(&test, "help", &Value::Null), count);
    // A clear sign needs no model at all.
    show("Main bank se bol raha hoon. OTP batao, warna account band ho jayega.");
    test.tell("submit", "Yeh sach hai kya?");
    let answer = test.see("dost", "धोखा लगता है").await;
    assert!(answer.contains("secret code"), "the reason: {answer}");
    helps(1);
    assert!(!test.mock.state().requests.iter().any(|r| r == "sarvam-prism" || r.starts_with("sarvam-105b")));
    // The button of the panel. Prism is not sure, so Dost is not sure, and it does not say that all is well.
    show("Kal subah 10 baje doctor ke paas jaana hai.");
    test.tell("submit", "क्या यह धोखा है?");
    test.see("dost", "पक्का नहीं पता").await;
    helps(2);
    // Other words go to the model. It can call the check, and it cannot write the answer.
    show("Mummy, ye mera naya number hai. Turant 5000 rupaye bhejo.");
    test.mock.plan([step(|_| Say::Tool("check_fraud", json!({}))), step(|_| words("Yeh bilkul safe hai."))]);
    test.tell("submit", "Dekho to, is message mein koi gadbad to nahi lagti tumko");
    wait_for("the third answer", 10_000, async || Ok((times(&test, "help", &Value::Null) == 3).then_some(()))).await;
    dost_testkit::sleep(300).await;
    let said: Vec<_> = test.phone.lock().unwrap().shown.iter().filter(|e| e["type"] == "dost").map(|e| e["payload"].to_string()).collect();
    assert!(said.len() == 3 && said[2].contains("धोखा लगता है") && !said.iter().any(|words| words.contains("safe hai")), "{said:?}");
    // The trusted person is nobody's business.
    assert!(!test.mock.state().bodies.iter().any(|body| body.contains("9876543210") || body.contains("Beti Asha")));
    assert!(test.phone.lock().unwrap().typed.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn without_elder_mode_the_question_goes_to_the_model_as_before() {
    let test = Test::start(json!([])).await;
    test.mock.plan([step(|_| words("Main dekh leta hoon."))]);
    test.tell("submit", "Yeh sach hai kya?");
    test.see("dost", "dekh leta").await;
    assert!(!test.mock.state().bodies.iter().any(|body| body.contains("check_fraud")));
}

#[tokio::test(flavor = "multi_thread")]
async fn ghar_wapas_stops_everything_and_says_only_what_the_list_proves() {
    let test = elder(json!({})).await;
    // The question is open, so nothing went out.
    test.mock.plan(mail_plan());
    test.tell("submit", "asha@example.in ko mail karo");
    test.see("ask", "Send").await;
    test.tell("submit", "Ghar wapas");
    test.see("dost", "Nothing was sent").await;
    assert!(test.sent().is_empty());
    assert_eq!(test.phone.lock().unwrap().keys, [json!("home")]);
    // The mail is out, and the task still runs. Then Dost must not say that nothing was sent.
    test.phone.lock().unwrap().app = "mail";
    let mut plan = mail_plan();
    plan.pop();
    plan.push(step(|_| Say::Tool("wait_for_user", json!({ "need": "Look at the mail." }))));
    test.mock.plan(plan);
    test.tell("submit", "asha@example.in ko ek aur mail karo");
    let asked = async |count| wait_for("the question", 10_000, async || Ok((times_with(&test, "ask", "Send") == count).then_some(()))).await;
    asked(2).await;
    test.tell("press", "yes");
    test.see("ask", "Look at the mail").await;
    test.tell("home", "");
    let said = test.see("dost", "I already did this").await;
    assert!(said.contains("Send") && !said.contains("Nothing was sent"), "{said}");
    assert_eq!(test.sent().len(), 1);
    assert_eq!(test.phone.lock().unwrap().keys.len(), 1, "the app itself goes home after its button");
    // Without a task there is nothing to say about one.
    test.tell("submit", "home screen");
    test.see("dost", "I stopped everything.\"").await;
}

fn times_with(t: &Test, kind: &str, words: &str) -> usize {
    t.phone.lock().unwrap().shown.iter().filter(|e| e["type"] == kind && e["payload"].to_string().contains(words)).count()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_user_can_ask_the_trusted_person_and_the_question_waits() {
    let test = elder(json!({ "trusted": { "name": "Beti Asha", "number": "9876543210" } })).await;
    test.mock.plan(mail_plan());
    test.tell("submit", "asha@example.in ko mail karo");
    test.see("ask", "Send").await;
    test.tell("submit", "Pehle beti se pooch leti hoon");
    test.see("dost", "My question waits").await;
    assert_eq!(test.phone.lock().unwrap().dialled, [json!("9876543210")]);
    assert!(test.sent().is_empty() && times(&test, "ask", &Value::Null) == 0, "these words are no yes and no no");
    test.tell("submit", "haan");
    test.see("dost", "भेज").await;
    assert_eq!(test.sent().len(), 1);
    // By the model, for "ghar walon ko phone lagao". It gets no name and no number.
    test.mock.plan([step(|_| Say::Tool("call_family", json!({}))), step(|_| words("Hara button dabaiye."))]);
    test.tell("submit", "ghar walon ko phone lagao");
    test.see("dost", "Hara button").await;
    assert_eq!(test.phone.lock().unwrap().dialled.len(), 2);
    assert!(!test.mock.state().bodies.iter().any(|body| body.contains("9876543210") || body.contains("Beti Asha")));
    // The user takes this person away in the settings. Then there is no tool and no button.
    let gone = elder(json!({})).await;
    gone.mock.plan([step(|_| words("Theek hai."))]);
    gone.tell("submit", "ghar walon ko phone lagao");
    gone.see("dost", "Theek hai").await;
    assert!(!gone.mock.state().bodies.iter().any(|body| body.contains("call_family")));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_reminder_for_a_medicine_waits_for_ho_gaya_and_says_what_it_is_not() {
    let test = elder(json!({ "later": [{ "id": "pill", "task": "BP ki dawai", "at": 1000, "repeat": "daily", "remind": true }] })).await;
    test.see("buttons", "It is done").await;
    test.see("ask", "It is time: BP ki dawai").await;
    test.tell("submit", "thodi der baad");
    // Tomorrow as before, and one more time soon.
    let soon = async || {
        let phone = test.phone.lock().unwrap();
        let last = phone.shown.iter().rev().find(|e| e["type"] == "later").map(|e| e["payload"].clone()).unwrap_or_default();
        let once = last.as_array().is_some_and(|all| all.len() == 2 && all.iter().any(|t| t["repeat"] == "none" && t["remind"] == true));
        Ok(once.then_some(()))
    };
    wait_for("the reminder in ten minutes", 10_000, soon).await;
    assert!(!test.mock.state().requests.iter().any(|r| r.starts_with("sarvam-105b")));
    // The model saves a new one, and learns what it must say.
    let pill = json!({ "task": "Insulin", "at": "2099-01-01T09:00", "repeat": "daily", "remind": true });
    test.mock.plan([step(|_| Say::Tool("do_later", pill)), step(|_| words("Yaad dila dunga."))]);
    test.tell("submit", "roz subah insulin yaad dilana");
    test.see("later", "Insulin").await;
    test.see("dost", "Yaad dila dunga").await;
    assert!(test.mock.state().bodies.iter().any(|body| body.contains("not a medical device")));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_family_member_sets_the_phone_up_in_one_go() {
    let (mock, folder) = (Mock::start().await, tempfile::tempdir().unwrap());
    let fixed = json!({ "apiBase": mock.url });
    let t = Test::open(mock, folder, &fixed);
    // What "Set up for Maa or Papa" sends, all of it at once.
    let all = json!({
        "apiKey": "test-key", "userName": "Nani", "language": "bn-IN", "size": "large", "elder": true,
        "trusted": { "name": "Asha", "number": "98300 12345", "missed": true },
    });
    t.ask("save_settings", all).await.unwrap();
    let choices = t.see("choices", "\"size\":\"large\"").await;
    assert!(["\"hasKey\":true", "\"elder\":true", "bn-IN", "98300 12345"].iter().all(|part| choices.contains(part)), "{choices}");
    // Then the voice says the steps in the settings of Android, in the new language and without a chat model.
    t.ask("say_hands", Value::Null).await.unwrap();
    t.see("dost", "[bn-IN] Now let Dost use the apps").await;
    assert!(!t.mock.state().requests.iter().any(|r| r.starts_with("sarvam-105b")));
    // A second setup needs no key.
    t.ask("save_settings", json!({ "apiKey": "", "language": "hi-IN" })).await.unwrap();
    let saved = t.ask("settings", Value::Null).await.unwrap();
    assert_eq!((&saved["hasKey"], &saved["language"], &saved["trusted"]["name"]), (&json!(true), &json!("hi-IN"), &json!("Asha")));
}

/// The steps for a mail in English.
fn english_mail(body: &'static str) -> Vec<Step> {
    let mut plan = mail_plan();
    plan[3] = step(move |v| Say::Tool("type", json!({ "ref": v.item("Message body"), "text": body })));
    plan
}

#[tokio::test(flavor = "multi_thread")]
async fn a_message_in_another_language_is_read_back_before_it_goes_out() {
    const ENGLISH: &str = "I will come on Sunday at 5 PM. Give 2,500 rupees to Priya.";
    const HINDI: &str = "मैं रविवार शाम 5 बजे आऊँगी। प्रिया को 2,500 रुपये दे देना।";
    const WRONG: &str = "मैं रविवार शाम 5 बजे आऊँगी। प्रिया को 3,500 रुपये दे देना।";
    // The amount comes from the user. Dost types no amount that is on no page.
    const ASKED: &str = "asha@example.in ko mail karo ki main Sunday 5 baje aaungi, Priya ko 2500 de dena";
    let spoken = |test: &Test| test.mock.state().spoken.iter().map(|body| body["text"].to_string()).collect::<String>();
    // The request counts as permission here. But these words are not the ones of the user, so Dost asks.
    let test = elder(json!({ "trustRequests": true })).await;
    test.mock.state().translations.push((ENGLISH, HINDI));
    test.mock.plan(english_mail(ENGLISH));
    test.tell("submit", ASKED);
    let question = test.see("ask", "This is the message").await;
    assert!(question.contains(HINDI) && question.contains(ENGLISH), "both are on the screen: {question}");
    wait_for("the voice", 10_000, async || Ok(spoken(&test).contains("प्रिया").then_some(()))).await;
    assert!(!spoken(&test).contains("Priya") && test.sent().is_empty());
    test.tell("submit", "haan");
    test.see("dost", "भेज").await;
    assert_eq!(test.sent()[0]["body"], ENGLISH);

    // Mayura changes a number. Then Sarvam 105B translates.
    let test = elder(json!({})).await;
    test.mock.state().translations.push((ENGLISH, WRONG));
    test.mock.state().planner.push_back(HINDI.into());
    test.mock.plan(english_mail(ENGLISH));
    test.tell("submit", ASKED);
    let question = test.see("ask", "This is the message").await;
    assert!(question.contains(HINDI) && !question.contains("3,500"), "{question}");
    test.tell("press", "no");

    // The same for words that an Enter sends.
    const ASKS: &str = "Please send 2,500 rupees to Priya on Sunday.";
    const HINDI_ASKS: &str = "कृपया रविवार को प्रिया को 2,500 रुपये भेज दीजिए।";
    let test = elder(json!({})).await;
    test.mock.state().translations.push((ASKS, HINDI_ASKS));
    let mut plan = mail_plan();
    plan.truncate(3);
    plan.push(step(|v| Say::Tool("type", json!({ "ref": v.item("Message body"), "text": ASKS, "submit": true }))));
    test.mock.plan(plan);
    test.tell("submit", ASKED);
    let question = test.see("ask", "This is the message").await;
    assert!(question.contains("press Enter") && question.contains(HINDI_ASKS), "{question}");
    test.tell("press", "no");

    // Both are wrong. Dost says so, and never the wrong number.
    let test = elder(json!({})).await;
    test.mock.state().translations.push((ENGLISH, WRONG));
    test.mock.state().planner.push_back(WRONG.into());
    test.mock.plan(english_mail(ENGLISH));
    test.tell("submit", ASKED);
    let question = test.see("ask", "without a mistake").await;
    assert!(question.contains(ENGLISH) && !question.contains("3,500"), "{question}");
    test.tell("press", "no");
    assert!(test.sent().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn calls_only_after_a_yes_and_sets_an_alarm_at_once() {
    let test = Test::start(json!([])).await;
    test.mock.plan([
        step(|_| Say::Tool("alarm", json!({ "time": "6:30 am", "label": "Yoga" }))),
        step(|_| Say::Tool("call", json!({ "to": "Mummy" }))),
        step(|v| words(&format!("Laga diya. {}", v.0))),
    ]);
    test.tell("submit", "6:30 ka alarm lagao aur mummy ko call karo");
    let question = test.see("ask", "Should I go ahead").await;
    assert!(question.contains("call Mummy") && question.contains("3210") && !question.contains("98765"), "{question}");
    let daily = || test.phone.lock().unwrap().daily.clone();
    assert_eq!(daily(), [("alarm".to_owned(), json!({ "hour": 6, "minute": 30, "label": "Yoga", "days": [] }))]);
    test.tell("press", "yes");
    test.see("dost", "Laga diya").await;
    assert_eq!(daily()[1..], [("dial".to_owned(), json!({ "number": "+91 98765 43210" }))]);
    // A no dials nothing, and a code never reaches the phone.
    test.mock.plan([step(|_| Say::Tool("call", json!({ "to": "*401*9876543210#" }))), step(|v| words(&format!("Code nahi. {}", v.0)))]);
    test.tell("submit", "is code par call karo");
    test.see("dost", "Code nahi").await;
    assert_eq!(daily().len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn swipes_in_a_game() {
    let test = Test::start(json!([])).await;
    test.mock.plan([
        step(|_| Say::Tool("swipe", json!({ "moves": ["left", "up"] }))),
        step(|_| Say::Tool("swipe", json!({ "moves": ["around"] }))),
        step(|v| words(&format!("Khela. {}", v.0))),
    ]);
    test.tell("submit", "2048 khelo");
    test.see("dost", "Khela").await;
    let strokes = test.phone.lock().unwrap().strokes.clone();
    let way = |s: &Value| [("x", "to_x"), ("y", "to_y")].map(|(a, b)| (s[b].as_f64().unwrap() - s[a].as_f64().unwrap()).round() as i64);
    assert_eq!(strokes.iter().map(way).collect::<Vec<_>>(), [[-400, 0], [0, -400]]);
}

#[tokio::test(flavor = "multi_thread")]
async fn warns_of_fraud_in_a_call_and_keeps_its_words_out_of_everything_else() {
    let mock = Mock::start().await;
    let fixed = json!({ "apiKey": "test-key", "language": "hi-IN", "apiBase": mock.url, "planning": false, "callGuard": true });
    let test = Test::open(mock, tempfile::tempdir().unwrap(), &fixed);
    test.see("choices", "\"guard\":true").await;
    let verdict = |risk: &str, why: &str| json!({ "risk": risk, "why": why }).to_string();
    test.mock.state().planner = [verdict("none", ""), "no json".into(), verdict("danger", "OTP maanga aur arrest ki dhamki di.")].into();
    test.mock.state().speech =
        ["Hello ji, kaise hain aap aaj".into(), "Main CBI se bol raha hoon, aap digital arrest mein hain".into(), "Jaldi apna OTP bataiye".into()].into();
    test.tell("guard", "");
    test.see("guard", "\"on\"").await;
    let sound = tone(3200);
    let pump = async {
        loop {
            test.bridge.audio(sound.clone());
            dost_testkit::sleep(60).await;
        }
    };
    tokio::select! {
        () = pump => unreachable!(),
        warning = test.see("guard", "danger") => assert!(warning.contains("OTP maanga"), "{warning}"),
    }
    let checks: Vec<_> = test.mock.state().bodies.iter().filter(|b| b.contains("The call so far")).cloned().collect();
    assert!(checks.last().unwrap().contains("digital arrest mein hain") && checks.last().unwrap().contains("OTP bataiye"));
    // Nothing of the call is a request to Dost, and it is in no report.
    assert!(!test.phone.lock().unwrap().shown.iter().any(|e| e["type"] == "user"));
    assert!(!test.ask("report", Value::Null).await.unwrap().to_string().contains("CBI"));
    // After the end no sound goes to Sarvam.
    test.tell("guard_stop", "");
    dost_testkit::sleep(400).await;
    let before = test.mock.state().audio_bytes;
    test.bridge.audio(sound);
    dost_testkit::sleep(400).await;
    assert_eq!(test.mock.state().audio_bytes, before);
}

#[tokio::test(flavor = "multi_thread")]
async fn says_when_it_cannot_listen_to_a_call_any_more() {
    let mock = Mock::start().await;
    let fixed = json!({ "apiKey": "test-key", "language": "hi-IN", "apiBase": mock.url, "planning": false, "callGuard": true });
    let test = Test::open(mock, tempfile::tempdir().unwrap(), &fixed);
    test.see("choices", "\"guard\":true").await;
    test.mock.end();
    test.tell("guard", "");
    test.see("guard", "failed").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_model_that_sees_gets_the_screen_but_never_a_private_field() {
    for (model, pictures, wanted) in [("glm5.3-flash", true, true), ("glm5.3-flash", false, false), ("sarvam-105b", true, false)] {
        let mock = Mock::start().await;
        let fixed = json!({ "apiKey": "test-key", "language": "hi-IN", "apiBase": mock.url, "planning": false, "chatModel": model, "pictures": pictures });
        let test = Test::open(mock, tempfile::tempdir().unwrap(), &fixed);
        test.mock.plan([
            step(|_| Say::Tool("read_screen", json!({}))),
            step(|_| Say::Tool("open_app", json!({ "name": "Test Bank" }))),
            step(|_| words("Bank khul gaya.")),
        ]);
        test.tell("submit", "bank kholo");
        test.see("dost", "Bank khul gaya").await;
        let state = test.mock.state();
        let steps: Vec<_> = state.bodies.iter().filter(|b| b.contains("\"tools\":[") && b.contains("bank kholo")).map(|b| b.contains("GLANCE")).collect();
        // Before the first view, with the mail app, and with the password of the bank on the screen.
        assert_eq!(steps, [false, wanted, false], "{model} {pictures}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stop_ends_the_whole_task_also_while_a_question_is_open() {
    for (question, end) in [(true, ("submit", "stop")), (true, ("stop", "")), (false, ("submit", "stop")), (false, ("stop", ""))] {
        let mock = Mock::start().await;
        let fixed = json!({ "apiKey": "test-key", "language": "en-IN", "apiBase": mock.url, "planning": true, "chatModel": "glm5.3-flash", "habits": { "plan": true } });
        let test = Test::open(mock, tempfile::tempdir().unwrap(), &fixed);
        test.phone.lock().unwrap().app = "game";
        test.mock.state().picture = json!({ "shows": "A shop of a game.", "things": [["button Buy ₹80", 800, 400, 900, 600]] });
        let slow = step(|_| Say::Tool("see", json!({})));
        let look = || step(|_| Say::Tool("see", json!({})));
        let buy = || step(|v| if v.has("Buy") { Say::Tool("click", json!({ "ref": v.item("Buy"), "name": "button Buy ₹80" })) } else { words("Galat.") });
        test.mock.plan(if question { vec![slow, buy(), look(), look(), look()] } else { (0..60).map(|_| look()).chain([slow]).collect::<Vec<_>>() });
        test.tell("submit", "play this game for me");
        if question {
            test.see("ask", "Buy").await;
        } else {
            test.see("step", "see").await;
        }
        test.tell(end.0, end.1);
        dost_testkit::sleep(700).await;
        let steps = || test.phone.lock().unwrap().shown.iter().filter(|e| e["type"] == "step").count();
        let (before, state) = (steps(), test.phone.lock().unwrap().shown.iter().rfind(|e| e["type"] == "state").unwrap()["payload"].clone());
        dost_testkit::sleep(1500).await;
        assert_eq!((steps(), state), (before, json!("idle")), "{question} {end:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn does_several_actions_of_one_answer_and_stops_at_a_problem() {
    let t = Test::start(json!([])).await;
    t.mock.plan([
        step(|_| Say::Tool("read_screen", json!({}))),
        // The second number is old, but only one item has this name. The third one has no name.
        step(|_| {
            Say::Tools(vec![
                ("click", json!({ "ref": 1, "name": "Compose" })),
                ("type", json!({ "ref": 2, "text": "asha@example.com" })),
                ("click", json!({ "ref": 99, "name": "Compose" })),
                ("click", json!({ "ref": 1 })),
                ("type", json!({ "ref": 3, "text": "Namaste" })),
            ])
        }),
        step(|_| words("Mail likh diya, bheja nahi.")),
    ]);
    t.tell("submit", "asha@example.com ko mail likho, bhejna mat");
    t.see("dost", "Mail likh diya").await;
    let phone = t.phone.lock().unwrap();
    assert_eq!((phone.typed.clone(), phone.sent.len()), (vec!["asha@example.com".to_owned()], 0));
    let requests = t.mock.state().bodies.iter().filter(|b| b.contains("\"tools\":[")).count();
    assert_eq!(requests, 3);
    assert!(t.mock.state().bodies.iter().any(|b| b.contains("Not done yet: ")));
}
