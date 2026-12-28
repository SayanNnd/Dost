//! The real extension in Chromium, with an imitation of Sarvam. Make it first: cargo xtask extension
#![cfg(not(target_arch = "wasm32"))]
use dost_core::{
    Result,
    sync::{Devices, Disk, Kind, Saved},
};
use dost_testkit::{
    Page,
    browser::{Extension, Tab},
    sarvam::{Mock, Say, Step, step, words},
    sync::Server,
    wait_for,
};
use serde_json::{Value, json};

async fn start() -> (Mock, Extension) {
    let mock = Mock::start().await;
    let dost = Extension::launch(json!({ "apiKey": "test-key", "apiBase": mock.url, "language": "hi-IN" }), true).await;
    (mock, dost)
}

fn mail_plan() -> Vec<Step> {
    vec![
        step(|_| Say::Tool("read_page", json!({}))),
        step(|v| Say::Tool("click", json!({ "ref": v.item("Compose") }))),
        step(|v| Say::Tool("type", json!({ "ref": v.item("\"To\""), "text": "asha@example.in" }))),
        step(|v| Say::Tool("type", json!({ "ref": v.item("Subject"), "text": "Kal ki meeting" }))),
        step(|v| Say::Tool("type", json!({ "ref": v.item("Message body"), "text": "नमस्ते आशा, कल 5 बजे मिलते हैं।" }))),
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

#[tokio::test]
async fn writes_a_mail_asks_before_it_sends_and_sends_after_yes() {
    let (mock, dost) = start().await;
    dost.page("mail.html").await;
    let panel = dost.open_dost().await;
    mock.plan(mail_plan());
    panel.ask("asha@example.in ko mail karo ki kal 5 baje milte hain").await;
    let question = panel.see("#ask p", "Send").await;
    assert!(question.starts_with("[hi-IN]"), "{question}");
    let goes_out = panel.see("#ask .exact", "To: asha@example.in").await;
    assert!(goes_out.contains("Subject: Kal ki meeting") && goes_out.contains("कल 5 बजे मिलते हैं"), "{goes_out}");
    assert_eq!(dost.site.all("sent"), Vec::<Value>::new());
    panel.click("#yes").await;
    panel.see(".dost", "आशा को मेल भेज दिया").await;
    assert_eq!(dost.site.all("sent"), [json!({ "to": "asha@example.in", "subject": "Kal ki meeting", "body": "नमस्ते आशा, कल 5 बजे मिलते हैं।" })]);
    // The words are on the screen a moment before the voice starts.
    let voice = || mock.state().spoken.iter().any(|s| s["language_code"] == "hi-IN" && s["model"] == "bulbul:v4-flash");
    wait_for("the voice", 5_000, async || Ok(voice().then_some(()))).await;
    dost.close().await;
}

#[tokio::test]
async fn no_means_the_mail_stays_a_draft() {
    let (mock, dost) = start().await;
    dost.page("mail.html").await;
    let panel = dost.open_dost().await;
    mock.plan(mail_plan());
    panel.ask("asha@example.in ko mail bhejo").await;
    panel.click("#no").await;
    panel.see(".dost", "मैंने मेल नहीं भेजा").await;
    assert_eq!(dost.site.all("sent"), Vec::<Value>::new());
    dost.close().await;
}

/// Dost asks before "Place order". The page changes while the question is open, and then the user says yes.
async fn order_after(change: impl AsyncFnOnce(&Extension, &Tab<'_>)) -> (Vec<Value>, String) {
    let (mock, dost) = start().await;
    let page = dost.page("shop.html").await;
    let panel = dost.open_dost().await;
    let (tell, result) = std::sync::mpsc::channel();
    mock.plan([
        step(|_| Say::Tool("read_page", json!({}))),
        step(|v| Say::Tool("click", json!({ "ref": v.item("Add Tea 250 g") }))),
        step(|v| Say::Tool("click", json!({ "ref": v.item("Place order") }))),
        step(move |v| {
            tell.send(v.0.clone()).unwrap();
            words("Nahi hua.")
        }),
    ]);
    panel.ask("chai order karo").await;
    panel.see("#ask", "Place order").await;
    change(&dost, &page).await;
    panel.click("#yes").await;
    panel.see(".dost", "Nahi hua").await;
    let orders = dost.site.all("order");
    dost.close().await;
    (orders, result.recv().unwrap())
}

#[tokio::test]
async fn a_yes_does_not_count_for_a_button_that_changed() {
    let rename = "(() => { [...document.querySelectorAll('button')].find((b) => b.textContent.includes('Place order')).textContent = 'Buy membership'; })()";
    let (orders, result) = order_after(async |_, page| drop(page.eval(rename).await.unwrap())).await;
    assert_eq!(orders, Vec::<Value>::new());
    assert!(result.contains("nothing was clicked") && result.contains("now it would be click the button \"Buy membership\""), "{result}");
}

#[tokio::test]
async fn a_yes_does_not_count_in_another_tab() {
    let (orders, result) = order_after(async |dost, _| drop(dost.page("form.html").await)).await;
    assert_eq!(orders, Vec::<Value>::new());
    assert!(result.contains("nothing was clicked") && result.contains("that yes counts no more"), "{result}");
}

#[tokio::test]
async fn listens_to_the_microphone_and_accepts_a_spoken_yes() {
    let (mock, dost) = start().await;
    dost.page("shop.html").await;
    mock.plan([
        step(|_| Say::Tool("read_page", json!({}))),
        step(|v| Say::Tool("click", json!({ "ref": v.item("Add Tea 250 g") }))),
        step(|v| Say::Tool("click", json!({ "ref": v.item("Place order") }))),
        step(|v| words(if v.has("Order placed") { "Order ho gaya." } else { "Nahi hua." })),
    ]);
    mock.hear("chai ka chhota packet order karo");
    let panel = dost.open_dost().await;
    // With a key and the microphone allowed, Dost listens as soon as it opens.
    panel.see("#talk[aria-pressed=\"true\"]", "").await;
    panel.see(".user", "chhota packet").await;
    panel.see("#ask", "Place order").await;
    mock.hear("haan");
    panel.see(".dost", "Order ho gaya").await;
    assert_eq!(dost.site.all("order"), [json!(["Tea 250 g"])]);
    assert_eq!(mock.state().protocols, ["api-subscription-key.test-key"]);
    assert!(mock.state().audio_bytes > 3200);
    dost.close().await;
}

#[tokio::test]
async fn fills_a_form_but_never_the_password() {
    let (mock, dost) = start().await;
    let page = dost.page("form.html").await;
    let panel = dost.open_dost().await;
    let (tell, refusal) = std::sync::mpsc::channel();
    mock.plan([
        step(|_| Say::Tool("read_page", json!({}))),
        step(|v| Say::Tool("type", json!({ "ref": v.item("Full name"), "text": "Ravi Das" }))),
        step(|v| Say::Tool("choose", json!({ "ref": v.item("City"), "option": "guwahati" }))),
        step(|v| Say::Tool("click", json!({ "ref": v.item("I am a student") }))),
        step(|v| Say::Tool("type", json!({ "ref": v.item("Portal password"), "text": "hunter2" }))),
        step(move |v| {
            tell.send(v.0.clone()).unwrap();
            words("Password aap likhiye.")
        }),
    ]);
    panel.ask("form bhar do").await;
    panel.see(".dost", "Password aap likhiye").await;
    assert!(refusal.recv().unwrap().contains("never fills these"));
    let form =
        page.eval("(() => { const f = document.getElementById('f'); return [f.name.value, f.city.value, f.student.checked, f.pw.value]; })()").await.unwrap();
    assert_eq!(form, json!(["Ravi Das", "Guwahati", true, ""]));
    dost.close().await;
}

#[tokio::test]
async fn knows_private_fields_in_many_languages_and_says_what_it_cannot_read() {
    let (mock, dost) = start().await;
    dost.page("tricks.html").await;
    let panel = dost.open_dost().await;
    let (tell, view) = std::sync::mpsc::channel();
    mock.plan([
        step(|_| Say::Tool("read_page", json!({}))),
        step(move |v| {
            tell.send(v.0.clone()).unwrap();
            words("Yeh checkout ka page hai.")
        }),
    ]);
    panel.ask("yeh kaunsa page hai").await;
    panel.see(".dost", "checkout ka page").await;
    let view = view.recv().unwrap();
    let line = |name: &str| {
        let name = format!("\"{name}\"");
        view.lines().find(|line| line.starts_with('[') && line.contains(&name)).unwrap_or_else(|| panic!("no {name}: {view}"))
    };
    for name in ["Enter PIN", "MPIN", "ओटीपी", "पासवर्ड"] {
        assert!(line(name).contains("only the user can fill it"), "{view}");
    }
    for name in ["PIN code", "पिन कोड"] {
        assert!(line(name).ends_with("(empty)"), "{view}");
    }
    assert!(!view.contains("4711") && view.contains("\n(9) textbox \"To\""), "{view}");
    assert!(view.contains("(A part of the page with the name \"Card form\" cannot be read."), "{view}");
    dost.close().await;
}

#[tokio::test]
async fn saves_a_task_rings_when_it_is_due_and_offers_to_do_it() {
    let (mock, dost) = start().await;
    dost.page("shop.html").await;
    let worker = dost.worker().await;
    let alarms = async |worker: &Tab<'_>| worker.eval("chrome.alarms.getAll().then((all) => all.map((a) => a.scheduledTime))").await.unwrap();
    let notes = async |worker: &Tab<'_>| worker.eval("chrome.notifications.getAll().then((all) => Object.keys(all).length)").await;

    let panel = dost.open_dost().await;
    mock.plan([step(|_| Say::Tool("do_later", json!({ "task": "Bijli ka bill bharna", "at": "2099-01-01T09:00" }))), step(|_| words("Yaad dila dunga."))]);
    panel.ask("Kal bijli ka bill yaad dilana").await;
    panel.see(".dost", "Yaad dila dunga").await;
    panel.see("#later", "Bijli ka bill bharna").await;
    assert_eq!(json!([worker.eval("new Date('2099-01-01T09:00').getTime()").await.unwrap()]), alarms(&worker).await);
    panel.close().await;

    // The time comes while Dost is closed.
    let come = "chrome.storage.local.get('later').then(({ later: [task] }) => chrome.storage.local.set({ later: [{ ...task, at: Date.now() - 1000 }] })).then(() => true)";
    worker.eval(come).await.unwrap();
    wait_for("the notification", 5000, async || Ok((notes(&worker).await? == 1).then_some(()))).await;
    mock.plan([step(|_| words("Chaliye, bill bharte hain."))]);
    let panel = dost.open_dost().await;
    panel.see("#ask", "Bijli ka bill bharna").await;
    panel.click("#yes").await;
    panel.see(".dost", "Chaliye, bill bharte hain").await;
    assert_eq!(alarms(&worker).await, json!([]));
    assert_eq!(notes(&worker).await.unwrap(), 0);
    dost.close().await;
}

#[tokio::test]
async fn says_what_is_wrong_when_the_key_is_refused() {
    let (_mock, dost) = start().await;
    dost.worker().await.eval("chrome.storage.local.set({ apiKey: 'wrong' }).then(() => true)").await.unwrap();
    let panel = dost.open_dost().await;
    panel.ask("hello").await;
    panel.see(".error", "did not accept the API key").await;
    dost.close().await;
}

#[tokio::test]
async fn a_private_value_goes_to_the_page_and_never_to_the_model() {
    let mock = Mock::start().await;
    let dost =
        Extension::launch(json!({ "apiKey": "test-key", "apiBase": mock.url, "language": "hi-IN", "fillPrivate": true, "speechInput": false }), true).await;
    let page = dost.page("form.html").await;
    let panel = dost.open_dost().await;
    mock.plan([
        step(|_| Say::Tool("read_page", json!({}))),
        step(|v| Say::Tool("fill_private_field", json!({ "ref": v.item("Portal password") }))),
        step(|v| words(if v.has("The user filled the field") { "Bhar diya." } else { "Nahi hua." })),
    ]);
    panel.ask("login karo").await;
    panel.see("#secret p", "http://").await;
    panel.eval("(() => { const f = document.getElementById('secret'); f.elements.value.value = 'dummy-4711'; f.requestSubmit(); })()").await.unwrap();
    panel.see(".dost", "Bhar diya").await;
    assert_eq!(page.eval("document.getElementById('f').pw.value").await.unwrap(), "dummy-4711");
    assert!(mock.state().bodies.iter().all(|b| !b.contains("dummy-4711")));
    assert!(mock.state().protocols.is_empty(), "speech input is off");
    dost.close().await;
}

#[tokio::test]
async fn multi_agent_planning_is_off_until_the_user_turns_it_on() {
    for on in [false, true] {
        let mock = Mock::start().await;
        let mut settings = json!({ "apiKey": "test-key", "apiBase": mock.url, "language": "hi-IN" });
        if on {
            settings["planning"] = true.into();
        }
        let dost = Extension::launch(settings, false).await;
        dost.page("shop.html").await;
        let panel = dost.open_dost().await;
        {
            let mut state = mock.state();
            state.delay_ms = 150;
            state.planner = ["1. Look.\nDone when: it is there.".to_owned()].into();
        }
        let look = || step(|_| Say::Tool("read_page", json!({})));
        mock.plan([look(), look(), look(), step(|_| words("Dono mil gaye."))]);
        panel.ask("pehle chai dekho phir cheeni ka daam batao").await;
        panel.see(".dost", "Dono mil gaye").await;
        assert_eq!(mock.planned(), usize::from(on));
        if on {
            panel.see("#log", "Planning the steps").await;
        } else {
            let setup = dost.setup().await;
            assert_eq!(setup.eval("document.querySelector('[name=planning]').checked").await.unwrap(), false);
            setup.eval("(() => { document.querySelector('[name=planning]').click(); document.getElementById('form').requestSubmit(); })()").await.unwrap();
            let saved = "chrome.storage.local.get('planning').then((s) => s.planning)";
            wait_for("the change is saved", 5_000, async || Ok((setup.eval(saved).await? == true).then_some(()))).await;
        }
        dost.close().await;
    }
}

#[tokio::test]
async fn the_settings_show_and_delete_what_dost_remembers() {
    let mock = Mock::start().await;
    let memo = json!({ "id": "a", "kind": "correction", "text": "Use the work account", "scope": "mail", "at": 1 });
    let settings = json!({ "apiKey": "test-key", "apiBase": mock.url, "language": "hi-IN", "memory": true, "memories": [memo] });
    let dost = Extension::launch(settings, false).await;
    dost.page("shop.html").await;
    let panel = dost.open_dost().await;
    mock.plan([step(|_| words("Theek hai."))]);
    panel.ask("mail kholo").await;
    panel.see(".dost", "Theek hai").await;
    assert!(mock.state().bodies.concat().contains("Use the work account"));
    let setup = dost.setup().await;
    setup.see("#memory-list", "for: mail").await;
    setup.eval("document.querySelector('#memory-list button').click()").await.unwrap();
    setup.see("#memory-note", "Deleted").await;
    assert_eq!(setup.eval("chrome.storage.local.get('memories').then((s) => s.memories.length)").await.unwrap(), 0);
    dost.close().await;
}

#[tokio::test]
async fn a_setting_changes_with_words_and_the_panel_starts_again_with_it() {
    let mock = Mock::start().await;
    let settings = json!({ "apiKey": "test-key", "apiBase": mock.url, "language": "hi-IN", "memory": true });
    let dost = Extension::launch(settings, false).await;
    dost.page("shop.html").await;
    let panel = dost.open_dost().await;
    mock.plan([
        step(|_| Say::Tool("change_setting", json!({ "setting": "memory", "value": "off" }))),
        step(|_| words("Yaad rakhna band hai.")),
        step(|_| words("Naya engine.")),
    ]);
    panel.eval("globalThis.old = true").await.unwrap();
    panel.ask("Dost, memory band karo").await;
    panel.see(".dost", "Yaad rakhna band hai").await;
    let again = "!globalThis.old && Boolean(document.getElementById('talk')?.onclick)";
    wait_for("the new panel", 15_000, async || Ok((panel.eval(again).await? == true).then_some(()))).await;
    // The answer stays on the screen, and no question came for a change that takes no care away.
    panel.see(".dost", "Yaad rakhna band hai").await;
    assert_eq!(panel.eval("chrome.storage.local.get('memory').then((s) => s.memory)").await.unwrap(), false);
    panel.ask("kuch batao").await;
    panel.see(".dost", "Naya engine").await;
    // Only the new engine has no tool for the memory.
    let bodies = mock.state().bodies.clone();
    let has = |body: &String| body.contains("\"forget\"");
    let asked: Vec<_> = bodies.iter().filter(|body| body.contains("\"tools\"")).collect();
    assert!(has(asked[0]) && !has(asked.last().unwrap()));
    dost.close().await;
}

/// Another device of the user. It keeps nothing after the test.
struct Nowhere;

impl Disk for Nowhere {
    fn load(&self) -> Saved {
        Saved::default()
    }

    fn save(&self, _: &Saved) -> Result<()> {
        Ok(())
    }
}

/// Exchanges with the server until the other device has it.
async fn arrives<T: std::fmt::Debug>(pc: &Devices, what: &str, look: impl Fn(&Devices) -> Option<T>) -> T {
    wait_for(what, 20_000, async || {
        pc.round().await.map_err(|e| e.to_string())?;
        Ok(look(pc))
    })
    .await
}

#[tokio::test]
async fn a_linked_computer_shares_reminders_and_sees_how_a_task_goes() {
    let server = Server::start().await;
    let pc = Devices::new(Nowhere, |_| {});
    pc.begin(&server.url, "Asha laptop").await.unwrap();
    let bill = json!({ "task": "Bijli ka bill bharna", "at": 4_070_908_800_000_i64, "repeat": "none", "remind": true });
    pc.put(Kind::Reminder, "bill", bill).unwrap();
    pc.put(Kind::Chat, "chat-1", json!({ "title": "Jaipur trip", "lines": [], "dropped": [] })).unwrap();
    pc.round().await.unwrap();
    let code = pc.code().await.unwrap();

    let (mock, dost) = start().await;
    dost.page("shop.html").await;
    let setup = dost.setup().await;
    let link = json!({ "server": server.url, "code": code, "name": "Chrome" });
    let fill = format!(
        "(() => {{ const form = document.getElementById('link-form'); for (const [k, v] of Object.entries({link})) form.elements[k].value = v; form.requestSubmit(); return true; }})()"
    );
    setup.eval(&fill).await.unwrap();
    setup.see("#linked-state", "Chrome is linked").await;
    setup.see("#device-list", "Asha laptop").await;

    // The reminder of the computer is here, with an alarm. The chat is not.
    let panel = dost.open_dost().await;
    panel.see("#later", "Bijli ka bill bharna").await;
    let alarm = "chrome.alarms.get('bill').then((alarm) => alarm?.scheduledTime ?? null)";
    assert_eq!(dost.worker().await.eval(alarm).await.unwrap(), 4_070_908_800_000_i64);
    let kept = dost.worker().await.eval("chrome.storage.local.get('devices').then((all) => all.devices)").await.unwrap().to_string();
    assert!(kept.contains("Bijli ka bill") && !kept.contains("Jaipur"), "{kept}");

    // A task that somebody saves here goes to the computer, and so does the state of the work.
    mock.plan([step(|_| Say::Tool("do_later", json!({ "task": "Kiraya bharna", "at": "2099-01-02T09:00" }))), step(|_| words("Yaad rakhunga."))]);
    panel.ask("Kiraye ka yaad rakhna").await;
    panel.see(".dost", "Yaad rakhunga").await;
    let words_of = |all: &Devices, kind| all.list(kind).iter().map(|thing| thing.body.to_string()).collect::<Vec<_>>().concat();
    arrives(&pc, "the task from Chrome", |pc| words_of(pc, Kind::Reminder).contains("Kiraya bharna").then_some(())).await;
    arrives(&pc, "the end of the work", |pc| words_of(pc, Kind::Task).contains("ended").then_some(())).await;
    assert!(words_of(&pc, Kind::Task).contains("Kiraye ka yaad rakhna"));

    // The computer closes the reminder, and it goes away here too. The same the other way round.
    pc.remove(Kind::Reminder, "bill").unwrap();
    pc.round().await.unwrap();
    let list = "chrome.storage.local.get('later').then((all) => all.later.map((task) => task.task))";
    wait_for("the reminder goes away", 20_000, async || Ok((dost.worker().await.eval(list).await? == json!(["Kiraya bharna"])).then_some(()))).await;
    panel.eval("document.querySelector('#later li button').click()").await.unwrap();
    arrives(&pc, "the task goes away", |pc| pc.list(Kind::Reminder).is_empty().then_some(())).await;

    // After the end of the link Chrome keeps no key, and the server never saw a word.
    setup.eval("(() => { const leave = document.getElementById('device-leave'); leave.click(); leave.click(); return true; })()").await.unwrap();
    setup.see("#devices-note", "not linked any more").await;
    let left =
        dost.worker().await.eval("chrome.storage.local.get(['devices', 'linked']).then((all) => [JSON.parse(all.devices).keys, all.linked])").await.unwrap();
    assert_eq!(left, json!(["", false]));
    assert!(!["Bijli", "Kiraya", "Kiraye", "Chrome", "Asha"].iter().any(|word| server.state().seen.contains(word)));
    dost.close().await;
}

const TABS: &str = "chrome.tabs.query({}).then((all) => all.map((t) => [t.id, t.active, t.url]))";
/// Notes every new tab, and every change of the tab in front.
const WATCH: &str = "(() => { globalThis.seen = { made: [], switched: 0 }; chrome.tabs.onCreated.addListener((t) => seen.made.push(t.active)); \
    chrome.tabs.onActivated.addListener(() => { seen.switched += 1; }); return true; })()";

/// Waits until the background tab shows its page.
async fn ticking(worker: &Tab<'_>, open: bool) {
    let count = "chrome.tabs.query({}).then((all) => all.filter((t) => t.url.endsWith('/ticking.html') && t.status === 'complete').length)";
    // Less than the limit for a page, so only a stop can close the tab in this time.
    wait_for("the background tab", 5_000, async || Ok((worker.eval(count).await? == usize::from(open)).then_some(()))).await;
}

#[tokio::test]
async fn reads_a_website_in_a_tab_behind_the_page_in_front() {
    let (mock, dost) = start().await;
    let page = dost.page("shop.html").await;
    page.eval("window.mark = 'the same page'").await.unwrap();
    let panel = dost.open_dost().await;
    let worker = dost.worker().await;
    let before = worker.eval(TABS).await.unwrap();
    worker.eval(WATCH).await.unwrap();
    let (tell, answer) = std::sync::mpsc::channel();
    let address = dost.public("metro.html");
    mock.plan([
        step(move |_| Say::Tool("read_website", json!({ "url": address }))),
        step(move |v| {
            tell.send(v.0.clone()).unwrap();
            words("Raat 11 baje.")
        }),
    ]);
    panel.ask("aakhri metro kab hai").await;
    panel.see(".dost", "Raat 11 baje").await;
    panel.see(".step", "Reading metro.example.in").await;
    let answer = answer.recv().unwrap();
    assert!(answer.contains("The last metro leaves at 11 PM.") && answer.contains("- Times of all the lines: http://metro.example.in/all-lines"), "{answer}");
    assert!(!answer.contains("[1]"), "nothing to click: {answer}");
    wait_for("the same tabs as before", 5_000, async || Ok((worker.eval(TABS).await? == before).then_some(()))).await;
    assert_eq!(worker.eval("seen").await.unwrap(), json!({ "made": [false], "switched": 0 }));
    assert_eq!(page.eval("window.mark").await.unwrap(), "the same page");
    assert_eq!(dost.site.events(), Vec::<Value>::new());
    dost.close().await;
}

#[tokio::test]
async fn a_stop_or_a_closed_panel_closes_the_background_tab() {
    let mock = Mock::start().await;
    let dost = Extension::launch(json!({ "apiKey": "test-key", "apiBase": mock.url, "language": "hi-IN" }), false).await;
    dost.page("shop.html").await;
    let worker = dost.worker().await;
    for stop in [true, false] {
        let panel = dost.open_dost().await;
        let address = dost.public("ticking.html");
        mock.plan([step(move |_| Say::Tool("read_website", json!({ "url": address })))]);
        panel.ask("yeh page padho").await;
        ticking(&worker, true).await;
        if stop {
            panel.click("#talk").await;
            ticking(&worker, false).await;
        }
        panel.close().await;
        ticking(&worker, false).await;
    }
    dost.close().await;
}

#[tokio::test]
async fn reads_nothing_on_this_computer_in_the_background() {
    let (mock, dost) = start().await;
    dost.page("mail.html").await;
    let panel = dost.open_dost().await;
    let worker = dost.worker().await;
    let before = worker.eval(TABS).await.unwrap();
    worker.eval(WATCH).await.unwrap();
    // The second page is public and leads to this computer.
    for (address, tabs) in [(format!("{}/shop.html", dost.site.url), 0), (dost.public("away.html"), 1)] {
        let (tell, answer) = std::sync::mpsc::channel();
        mock.plan([
            step(move |_| Say::Tool("read_website", json!({ "url": address }))),
            step(move |v| {
                tell.send(v.0.clone()).unwrap();
                words(&format!("Nahi khula {tabs}."))
            }),
        ]);
        panel.ask("yeh page padho").await;
        panel.see(".dost", &format!("Nahi khula {tabs}")).await;
        let answer = answer.recv().unwrap();
        assert!(answer.contains("only public websites") && !answer.contains("Kirana"), "{answer}");
        assert_eq!(worker.eval("seen.made.length").await.unwrap(), tabs);
        wait_for("the same tabs as before", 5_000, async || Ok((worker.eval(TABS).await? == before).then_some(()))).await;
    }
    dost.close().await;
}
