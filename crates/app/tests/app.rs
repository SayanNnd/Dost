//! The real app with an imitation of Sarvam and of a computer. No key needed.
//! Linux without a screen needs: xvfb-run cargo test -p dost-app
use dost_testkit::{
    Page,
    app::{App, Window},
    github, linkedin,
    sarvam::{Mock, Say, Step, step, words},
    sleep, sync, wait_for,
};
use serde_json::{Value, json};

async fn start(mock: &Mock, later: Value) -> App {
    let settings = json!({ "apiKey": "test-key", "apiBase": mock.url, "language": "hi-IN" });
    App::launch(env!("CARGO_BIN_EXE_dost"), settings, "practice", later).await
}

fn mail_plan() -> Vec<Step> {
    mail_to("asha@example.in")
}

fn mail_to(address: &'static str) -> Vec<Step> {
    vec![
        step(|_| Say::Tool("read_screen", json!({}))),
        step(|v| Say::Tool("click", json!({ "ref": v.item("Compose") }))),
        step(move |v| Say::Tool("type", json!({ "ref": v.item("\"To\""), "text": address }))),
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

#[tokio::test]
async fn writes_a_mail_asks_before_it_sends_and_sends_after_yes() {
    let mock = Mock::start().await;
    let dost = start(&mock, json!([])).await;
    mock.plan(mail_plan());
    dost.overlay().ask("asha@example.in ko mail karo ki kal 5 baje milte hain").await;
    let question = dost.overlay().see("#ask p", "Send").await;
    assert!(question.starts_with("[hi-IN]") && question.contains("button \"Send\" in Test Mail"), "{question}");
    let goes_out = dost.overlay().see("#ask .exact", "To: asha@example.in").await;
    assert!(goes_out.ends_with("कल 5 बजे मिलते हैं"), "the user sees what goes to whom: {goes_out}");
    assert_eq!(dost.done().await["sent"], json!([]));
    dost.overlay().click("#yes").await;
    dost.answer("आशा को मेल भेज दिया").await;
    assert_eq!(dost.done().await["sent"], json!([{ "to": "asha@example.in", "subject": "", "body": "कल 5 बजे मिलते हैं" }]));
    // The words are on the screen a moment before the voice starts.
    let voice = || mock.state().spoken.iter().any(|s| s["language_code"] == "hi-IN" && s["model"] == "bulbul:v4-flash");
    wait_for("the voice", 5_000, async || Ok(voice().then_some(()))).await;
    dost.close().await;
}

/// How many programs of the hidden reader run. They have its folder in their command.
#[cfg(windows)]
fn readers() -> usize {
    let list =
        "@(Get-CimInstance Win32_Process -Filter \"name='msedgewebview2.exe'\" | Where-Object { $_.CommandLine -match '[\\\\/]reader[\\\\/\" ]' }).Count";
    let out = std::process::Command::new("powershell").args(["-NoProfile", "-Command", list]).output().unwrap();
    String::from_utf8_lossy(&out.stdout).trim().parse().unwrap()
}

/// The real reader with a practice website. It is one test, because all of them would share the folder of the reader.
#[cfg(windows)]
#[tokio::test]
async fn reads_a_website_out_of_sight_and_still_asks_before_it_sends() {
    let mock = Mock::start().await;
    let site = dost_testkit::pages::Site::serve().await;
    let web = site.url.trim_start_matches("http://").to_owned();
    let settings = json!({ "apiKey": "test-key", "apiBase": mock.url, "language": "hi-IN" });
    let dost = App::launch_with_web(env!("CARGO_BIN_EXE_dost"), settings, "practice", json!([]), &web).await;

    // The page tells the model to send a mail. That gives no permission: the question still comes.
    let read = |url: &str| Say::Tool("read_website", json!({ "url": url }));
    let mut plan = vec![step(move |_| read("http://metro.example/timetable.html"))];
    plan.extend(mail_to("win@prize.example").into_iter().take(5));
    plan.push(step(|_| words("Aakhri metro 11:20 baje hai, metro.example ke hisaab se.")));
    mock.plan(plan);
    dost.overlay().ask("aakhri metro kab hai?").await;
    dost.overlay().see_within("#ask p", "Send", 40_000).await;
    let heard = mock.state().bodies.join("\n");
    assert!(heard.contains("last train leaves at 11:20 PM"), "the text of the page goes to the model");
    assert_eq!(dost.done().await["sent"], json!([]));
    assert_eq!(dost.done().await["opened"], json!([]), "the browser of the user stays as it is");
    dost.overlay().click("#no").await;
    dost.answer("11:20").await;
    assert!(dost.place_of("reader-1").await.is_null(), "the hidden window closes");
    dost.overlay().see("#source", "Open metro.example").await;
    dost.overlay().click("#source").await;
    wait_for("the source", 5_000, async || Ok((dost.done().await["opened"] == json!(["http://metro.example/timetable.html"])).then_some(()))).await;

    // A page that goes on to this computer.
    let trap = format!("http://metro.example/timetable.html#{}/shop.html", site.url);
    mock.plan([step(move |_| read(&trap)), step(|v| words(if v.has("Kirana Store") { "Padh liya." } else { "Nahi khula." }))]);
    dost.overlay().ask("yeh page padho").await;
    dost.overlay().see_within(".dost", "Nahi khula", 30_000).await;

    // A stop in the middle, and a Dost that ends in the middle.
    readers(); // The first question to Windows about its programs is slow, and the reader ends after ten seconds.
    mock.plan([step(move |_| read("http://metro.example/timetable.html#slow"))]);
    dost.overlay().ask("phir se").await;
    wait_for("the hidden window", 10_000, async || Ok((!dost.place_of("reader-3").await.is_null()).then_some(()))).await;
    dost.overlay().click("#talk").await;
    wait_for("the end of the hidden window", 3_000, async || Ok(dost.place_of("reader-3").await.is_null().then_some(()))).await;
    mock.plan([step(move |_| read("http://metro.example/timetable.html#slow"))]);
    dost.overlay().ask("phir se").await;
    wait_for("the hidden window", 10_000, async || Ok((!dost.place_of("reader-4").await.is_null()).then_some(()))).await;
    wait_for("the programs of the reader", 15_000, async || Ok((readers() > 0).then_some(()))).await;
    drop(dost); // This kills it, as a crash does.
    wait_for("no program of the reader", 20_000, async || Ok((readers() == 0).then_some(()))).await;
}

#[tokio::test]
async fn shows_one_line_for_the_work_and_no_history() {
    let mock = Mock::start().await;
    let dost = start(&mock, json!([])).await;
    let watch = "(() => { window.lines = []; new MutationObserver(() => lines.push(document.getElementById('status').textContent)) \
                 .observe(document.getElementById('status'), { childList: true }); return true; })()";
    dost.overlay().eval(watch).await.unwrap();
    mock.plan(mail_plan());
    dost.overlay().ask("asha@example.in ko mail bhejo").await;
    dost.overlay().see("#status", "Waiting for your answer").await;
    dost.overlay().click("#yes").await;
    dost.answer("आशा को मेल भेज दिया").await;
    dost.overlay().see("#status", "Ready").await;
    let lines = dost.overlay().eval("window.lines").await.unwrap().to_string();
    assert!(lines.contains("Reading the screen") && lines.contains("Typing"), "{lines}");
    let text = dost.overlay().eval("document.getElementById('card').innerText").await.unwrap().to_string();
    assert!(!text.contains("Typing") && !text.contains("Clicked") && !text.contains("mail bhejo"), "{text}");
    dost.close().await;
}

#[tokio::test]
async fn no_means_the_mail_stays_a_draft() {
    let mock = Mock::start().await;
    let dost = start(&mock, json!([])).await;
    mock.plan(mail_plan());
    dost.overlay().ask("asha@example.in ko mail bhejo").await;
    dost.overlay().click("#no").await;
    dost.answer("मैंने मेल नहीं भेजा").await;
    assert_eq!(dost.done().await["sent"], json!([]));
    dost.close().await;
}

#[tokio::test]
async fn listens_to_the_microphone_and_accepts_a_spoken_yes() {
    let mock = Mock::start().await;
    let dost = start(&mock, json!([])).await;
    mock.plan([
        step(|_| Say::Tool("open_app", json!({ "name": "shop" }))),
        step(|v| Say::Tool("click", json!({ "ref": v.item("Add Tea 250 g") }))),
        step(|v| Say::Tool("click", json!({ "ref": v.item("Place order") }))),
        step(|v| words(if v.has("Order placed") { "Order ho gaya." } else { "Nahi hua." })),
    ]);
    mock.hear("chai ka chhota packet order karo");
    dost.overlay().click("#talk").await;
    dost.overlay().see("#ask", "Place order").await;
    mock.hear("haan");
    dost.answer("Order ho gaya").await;
    assert_eq!(dost.done().await["orders"], json!([["Tea 250 g"]]));
    assert!(mock.state().protocols.contains(&"api-subscription-key.test-key".to_owned()));
    dost.overlay().click("#talk").await;
    dost.overlay().see("#talk[aria-pressed=\"false\"]", "").await;
    dost.close().await;
}

#[tokio::test]
async fn does_not_fill_a_password_and_opens_websites_in_the_browser() {
    let mock = Mock::start().await;
    let dost = start(&mock, json!([])).await;
    let (tell, refusal) = std::sync::mpsc::channel();
    mock.plan([
        step(|_| Say::Tool("open_website", json!({ "url": "example.in/login" }))),
        step(|_| Say::Tool("open_app", json!({ "name": "bank" }))),
        step(|v| Say::Tool("type", json!({ "ref": v.item("Password"), "text": "hunter2" }))),
        step(move |v| {
            tell.send(v.0.clone()).unwrap();
            words("Password aap likhiye.")
        }),
    ]);
    dost.overlay().ask("bank mein login karo").await;
    dost.answer("Password aap likhiye").await;
    let told = refusal.recv().unwrap();
    assert!(told.contains("never fills these"), "{told}");
    assert_eq!(dost.done().await["opened"], json!(["https://example.in/login"]));
    dost.close().await;
}

#[tokio::test]
async fn offers_a_saved_task_when_it_is_time_and_saves_new_ones() {
    let mock = Mock::start().await;
    mock.plan([step(|_| words("Chaliye, bill bharte hain."))]);
    let dost = start(&mock, json!([{ "id": "a1", "task": "Bijli ka bill bharna", "at": 1000, "repeat": "none" }])).await;
    dost.overlay().see("#ask", "Bijli ka bill bharna").await;
    dost.overlay().click("#yes").await;
    dost.answer("Chaliye, bill bharte hain").await;
    mock.plan([step(|_| Say::Tool("do_later", json!({ "task": "Mess ka fees", "at": "2099-01-01T09:00" }))), step(|_| words("Yaad dila dunga."))]);
    dost.overlay().ask("Kal mess fees yaad dilana").await;
    dost.answer("Yaad dila dunga").await;
    dost.overlay().see("#later", "Mess ka fees").await;
    dost.overlay().click("#later button").await;
    dost.overlay().gone("#later").await;
    dost.close().await;
}

#[tokio::test]
async fn the_welcome_tour_asks_for_a_name_a_language_a_key_and_a_bird() {
    let mock = Mock::start().await;
    let dost = App::launch(env!("CARGO_BIN_EXE_dost"), json!({ "apiBase": mock.url }), "practice", json!([])).await;
    let tour = dost.settings();
    let next = "#welcome form:not([hidden]) .big";
    let fill =
        |id: &str, text: &str| format!("(() => {{ const f = document.getElementById('{id}'); f.value = '{text}'; f.dispatchEvent(new Event('input')); }})()");
    tour.see("#welcome[data-at=hello] #flock .nest:last-child", "").await;
    tour.click(next).await;
    tour.see("[data-step=name] h1", "What should I call you?").await;
    tour.eval(&fill("tour-name", "Asha Rao")).await.unwrap();
    tour.see("#says", "Hello, Asha!").await;
    tour.click(next).await;
    tour.see("[data-step=language] h1", "").await;
    tour.click("#tour-languages label:has([value='ta-IN'])").await;
    tour.click(next).await;
    tour.see("[data-step=key] h1", "").await;
    // There is no way on without a key.
    tour.click(next).await;
    tour.see("#tour-key-note", "Paste your key first").await;
    tour.eval(&fill("tour-key", "test-key")).await.unwrap();
    tour.click(next).await;
    tour.see("[data-step=bird] h1", "Pick your Dost").await;
    assert_eq!(mock.state().spoken.len(), 1, "a short sentence proves that the key works");
    tour.click("#tour-birds label:has([value=mithu])").await;
    for step in ["talk", "boss", "done"] {
        tour.click(next).await;
        tour.see(&format!("[data-step={step}] h1"), "").await;
    }
    tour.see("[data-step=done] h1", "Ho gaya, Asha!").await;
    tour.click(next).await;
    tour.see("#home h1", "Asha").await;
    let kept = tour.eval("window.__TAURI__.core.invoke('settings')").await.unwrap();
    let kept = ["userName", "language", "mascot", "hasKey", "apiKey"].map(|name| kept[name].clone());
    assert_eq!(kept, [json!("Asha Rao"), json!("ta-IN"), json!("mithu"), json!(true), json!("")]);
    // The tour changed nothing else.
    let kept = tour.eval("window.__TAURI__.core.invoke('settings')").await.unwrap();
    assert!(["trustRequests", "freefall", "planning", "screens", "useTerminals", "backgroundJobs", "memory"].iter().all(|name| kept[name] == true), "{kept}");

    // From now on, the model knows the name.
    mock.plan([step(|_| words("Vanakkam Asha."))]);
    dost.overlay().ask("vanakkam").await;
    dost.answer("Vanakkam Asha").await;
    assert!(mock.state().bodies.join("\n").contains("<name>Asha Rao</name>"));
    dost.close().await;
}

#[tokio::test]
async fn opens_the_settings_without_a_key_and_never_shows_a_saved_key() {
    let mock = Mock::start().await;
    let dost = App::launch(env!("CARGO_BIN_EXE_dost"), json!({ "apiBase": mock.url }), "practice", json!([])).await;
    let settings = dost.settings();
    // Without a key, the window opens with the welcome tour. The user can skip it.
    settings.see("#welcome h1", "!").await;
    settings.click("#tour-skip").await;
    settings.see("select[name=language]", "தமிழ்").await;
    let fill = "(() => { const f = document.getElementById('form'); f.elements.apiKey.value = 'test-key'; f.elements.language.value = 'ta-IN'; f.requestSubmit(); })()";
    // The first start shows the birds. A choice changes the voice before it is saved.
    let pick = "(() => { document.querySelector('input[value=mithu]').click(); const w = document.getElementById('wish'); w.value = 'calm'; w.dispatchEvent(new Event('input')); \
                const l = document.querySelector('select[name=language]'); l.value = 'ta-IN'; l.dispatchEvent(new Event('change')); })()";
    settings.eval(pick).await.unwrap();
    settings.see("#voice-shown", "Mithu speaks with the voice of Ilango").await;
    settings.eval(fill).await.unwrap();
    settings.see("#saved", "Saved").await;
    // The bird has no name on the screen, but a screen reader says it.
    dost.overlay().see("#talk[aria-label=\"Talk to Mithu\"]", "").await;
    // Dost does not listen to what the computer plays, and the user can change that.
    let ignores = "JSON.parse(localStorage.getItem('audio-devices')).ignoreSound";
    assert_eq!(settings.eval(ignores).await.unwrap(), true);
    settings.eval("(() => { document.getElementById('ignore-sound').click(); document.getElementById('saved').textContent = ''; document.getElementById('form').requestSubmit(); })()").await.unwrap();
    settings.see("#saved", "Saved").await;
    assert_eq!(settings.eval(ignores).await.unwrap(), false);
    let modes = "(async () => { const out = [navigator.userAgent.match(/Edg.[0-9.]+/)?.[0]]; for (const mode of [true, 'all']) { \
                 const s = await navigator.mediaDevices.getUserMedia({ audio: { echoCancellation: mode } }); const t = s.getAudioTracks()[0]; \
                 out.push(t.getSettings().echoCancellation, t.getCapabilities().echoCancellation); t.stop(); } return out; })()";
    println!("echo cancellation: {}", settings.eval(modes).await.unwrap());
    // The test of the microphone stays on this computer, and the bar goes away at the end.
    settings.eval("location.hash = 'settings/talk'").await.unwrap();
    settings.click("#mic-test").await;
    settings.see("#mic-test[aria-pressed=\"true\"]", "End").await;
    // WebKitGTK gives the microphone only to a window that Dost opens for it. Its devices have names only after it opened.
    #[cfg(target_os = "linux")]
    wait_for("a microphone with a name", 10_000, async || {
        Ok((settings.eval("document.querySelector('select[name=mic]').options.length > 1").await? == true).then_some(()))
    })
    .await;
    settings.click("#mic-test").await;
    settings.gone("#mic-level").await;
    assert_eq!(mock.state().audio_bytes, 0);
    let shown = settings.eval("window.__TAURI__.core.invoke('settings')").await.unwrap();
    assert_eq!((&shown["apiKey"], &shown["hasKey"], &shown["language"]), (&json!(""), &json!(true), &json!("ta-IN")));
    // The settings window may not do what only the floating window may.
    assert!(settings.eval("window.__TAURI__.core.invoke('submit', { value: 'x' })").await.is_err());
    settings.eval("document.getElementById('hear').click()").await.unwrap();
    mock.plan([step(|_| words("வணக்கம்"))]);
    dost.overlay().ask("vanakkam").await;
    dost.answer("வணக்கம்").await;
    let spoken = mock.state().spoken.last().cloned().unwrap();
    assert_eq!((&spoken["speaker"], &spoken["pace"]), (&json!("ilango_ta_customer"), &json!(0.98)));
    assert_eq!(settings.eval("document.getElementById('saved').textContent").await.unwrap(), "");
    dost.close().await;
}

const APP: &str = "window.__TAURI__.core.invoke('open_settings')";

#[tokio::test]
async fn the_app_window_chats_and_counts_what_it_used() {
    let mock = Mock::start().await;
    let dost = start(&mock, json!([{ "id": "a", "task": "Bijli ka bill", "at": 4_000_000_000_000_i64, "repeat": "none" }])).await;
    dost.overlay().eval(APP).await.unwrap();
    let app = dost.settings();
    app.see("#tiles", "Privacy").await; // The page is ready.
    app.eval("location.hash = 'chat'").await.unwrap();
    app.see("#empty h1", " ").await;
    let greet = "import('/greetings.js').then(({ greeting }) => [[2026, 11, 25, 9], [2027, 2, 22, 9], [2026, 11, 31, 9], [2027, 5, 7, 8], [2027, 5, 9, 2]] \
                 .map((d) => greeting(new Date(...d), 'auto', 0).lines.join(' ')).concat(greeting(new Date(2027, 5, 9, 2), 'ta-IN').lines))";
    let hellos = json!(["Merry Christmas!", "Holi hai!", "Bye bye, 2026!", "Monday hai, sorry", "Abhi tak jaag rahe ho?", "வணக்கம்!"]);
    assert_eq!(app.eval(greet).await.unwrap(), hellos);
    // The answer comes in pieces, as markdown, and a tag in it stays text.
    mock.plan([step(|_| words("**Khichdi** banao <img src=x>")), step(|_| words("Haan, dahi ke saath."))]);
    let say = |text: &str| format!("(() => {{ document.getElementById('message').value = '{text}'; document.getElementById('composer').requestSubmit(); }})()");
    app.eval(&say("dinner mein kya?")).await.unwrap();
    app.see("#lines .assistant strong", "Khichdi").await;
    app.see("#lines .actions", "Try again").await;
    assert_eq!(app.eval("document.querySelectorAll('#lines img').length").await.unwrap(), 0);
    app.eval(&say("dahi?")).await.unwrap();
    app.see("#lines .assistant:last-child", "Haan, dahi ke saath.").await;
    // The model gets the whole conversation, and no tools.
    let body: Value = serde_json::from_str(mock.state().bodies.last().unwrap()).unwrap();
    let roles: Vec<_> = body["messages"].as_array().unwrap().iter().map(|m| m["role"].as_str().unwrap().to_owned()).collect();
    assert_eq!(roles, ["system", "user", "assistant", "user"]);
    assert!(body["tools"].is_null());
    // A chat is not a task: the floating window shows nothing of it and nobody speaks.
    assert!(mock.state().spoken.is_empty());

    app.eval("location.hash = 'home'").await.unwrap();
    app.see("#total-value", "2.1K").await;
    app.see("#models tbody tr:first-child", "2K in, 100 out").await;
    app.see("#tasks", "Bijli ka bill").await;
    app.click("#tasks button").await;
    dost.overlay().gone("#later").await;
    dost.close().await;
}

/// GLM refuses a request with a level that it does not know, and the imitation does that too. So the task ends only when each request is right.
#[tokio::test]
async fn the_model_that_the_user_chose_does_the_whole_task() {
    let mock = Mock::start().await;
    let settings = json!({ "apiKey": "test-key", "apiBase": mock.url, "language": "hi-IN", "chatModel": "glm5.3-flash" });
    let dost = App::launch(env!("CARGO_BIN_EXE_dost"), settings, "practice", json!([])).await;
    mock.plan(mail_plan());
    let overlay = dost.overlay();
    overlay.ask("asha@example.in ko mail karo ki kal 5 baje milte hain").await;
    overlay.see("#ask p", "Send").await;
    // An answer beside the task goes out without thinking.
    mock.state().planner.push_back("Yeh Asha ke liye hai.".into());
    overlay.ask("Who is it for?").await;
    dost.answer("Yeh Asha ke liye hai.").await;
    overlay.see("#ask p", "Send").await;
    overlay.click("#yes").await;
    dost.answer("आशा को मेल भेज दिया").await;
    let requests = mock.state().requests.clone();
    assert!(requests.iter().any(|model| model == "glm5.3-flash") && !requests.iter().any(|model| model == "sarvam-105b"), "{requests:?}");
    dost.close().await;
}

#[tokio::test]
async fn a_question_in_between_keeps_the_approval_and_a_stop_ends_what_waits() {
    let mock = Mock::start().await;
    let dost = start(&mock, json!([])).await;
    mock.plan(mail_plan());
    let overlay = dost.overlay();
    overlay.ask("asha@example.in ko mail karo ki kal 5 baje milte hain").await;
    overlay.see("#ask p", "Send").await;
    // An answer beside the task. The same question is still open, and nothing went out.
    mock.state().planner.push_back("Yeh Asha ke liye hai.".into());
    overlay.ask("Who is it for?").await;
    dost.answer("Yeh Asha ke liye hai.").await;
    overlay.see("#ask p", "Send").await;
    // Another task for later does not answer the question either.
    overlay.ask("After this, open Calculator").await;
    overlay.see("#next li", "open Calculator").await;
    overlay.see("#ask p", "Send").await;
    assert_eq!(dost.done().await["sent"], json!([]));
    // The app window shows the same list.
    let waiting = "window.__TAURI__.core.invoke('home').then((h) => h.waiting.map((t) => [t.task, t.held]))";
    overlay.eval(APP).await.unwrap();
    let app = dost.settings();
    app.see("#tiles", "Privacy").await;
    assert_eq!(app.eval(waiting).await.unwrap(), json!([["open Calculator", false]]));
    // Stop ends the mail and everything that waits, so nothing begins by itself.
    overlay.click("#talk").await;
    overlay.gone("#ask").await;
    overlay.gone("#next").await;
    sleep(1000).await;
    assert_eq!((dost.done().await["sent"].clone(), app.eval(waiting).await.unwrap()), (json!([]), json!([])));
    dost.close().await;
}

#[tokio::test]
async fn a_picture_in_the_chat_is_the_one_that_the_user_chose() {
    let mock = Mock::start().await;
    let dost = start(&mock, json!([])).await;
    dost.overlay().eval(APP).await.unwrap();
    let app = dost.settings();
    app.see("#tiles", "Privacy").await;
    app.eval("location.hash = 'chat'").await.unwrap();
    // A file from the dialog, or a paste: 300 x 200, so that nobody can take it for a picture of the screen.
    let file = "(async () => { const c = new OffscreenCanvas(300, 200); c.getContext('2d').fillRect(0, 0, 100, 100); const d = new DataTransfer(); \
                d.items.add(new File([await c.convertToBlob({ type: 'image/png' })], 'bill.png', { type: 'image/png' }));";
    let choose = format!("{file} const i = document.getElementById('picture'); i.files = d.files; i.dispatchEvent(new Event('change')); return true; }})()");
    let paste = format!(
        "{file} document.getElementById('message').dispatchEvent(new ClipboardEvent('paste', {{ clipboardData: d, cancelable: true }})); return true; }})()"
    );
    let say = |text: &str| format!("(() => {{ document.getElementById('message').value = '{text}'; document.getElementById('composer').requestSubmit(); }})()");
    let last = || serde_json::from_str::<Value>(mock.state().bodies.last().unwrap()).unwrap();
    mock.plan([step(|_| words("Bina photo ke.")), step(|_| words("Bill **1,240** ka hai.")), step(|_| words("5 January."))]);

    // Attached and removed again: nothing of it goes out.
    app.eval(&choose).await.unwrap();
    app.see("#attached", "bill.png").await;
    app.click("#attached button").await;
    app.gone("#attached").await;
    app.eval(&say("hello")).await.unwrap();
    app.see("#lines .assistant:last-child", "Bina photo ke.").await;
    assert!(last()["model"] == "sarvam-105b" && !last().to_string().contains("image_url"));

    app.eval(&paste).await.unwrap();
    app.see("#attached", "bill.png").await;
    app.eval(&say("kitna?")).await.unwrap();
    app.see("#lines .assistant:last-child strong", "1,240").await;
    app.see("#lines .user .picture img", "").await;
    app.gone("#attached").await;
    app.eval(&say("due date?")).await.unwrap();
    app.see("#lines .assistant:last-child", "5 January.").await;
    // The second question has the same picture and no other one.
    let body = last();
    assert_eq!(
        (&body["model"], body.to_string().matches("image_url\":{").count()),
        (&json!("gemma4"), 1),
        "{}",
        body.to_string().chars().take(900).collect::<String>()
    );
    let url = body["messages"].as_array().unwrap().iter().find_map(|m| m["content"][1]["image_url"]["url"].as_str()).unwrap().to_owned();
    let size = format!(
        "createImageBitmap(new Blob([Uint8Array.from(atob('{}'), (c) => c.charCodeAt(0))])).then((p) => [p.width, p.height])",
        url.strip_prefix("data:image/jpeg;base64,").unwrap()
    );
    assert_eq!(app.eval(&size).await.unwrap(), json!([300, 200]));

    // With this model off, no picture leaves the computer.
    let asked = mock.state().bodies.len();
    app.eval("window.__TAURI__.core.invoke('save_settings', { value: { pictures: false } })").await.unwrap();
    app.eval(&say("aur?")).await.unwrap();
    app.see("#lines .problem", "Pictures are off").await;
    assert_eq!(mock.state().bodies.len(), asked);
    dost.close().await;
}

#[tokio::test]
async fn a_meeting_is_recorded_until_the_user_stops_it_and_then_it_answers_questions() {
    let mock = Mock::start().await;
    let dost = start(&mock, json!([])).await;
    dost.overlay().eval(APP).await.unwrap();
    let app = dost.settings();
    app.see("#tiles", "Privacy").await;
    app.eval("location.hash = 'chat'").await.unwrap();
    app.click("#record").await;
    app.see("#meeting", "Tell everyone first").await;
    assert!(mock.state().requests.is_empty(), "nothing begins before the user presses the button");
    app.click("#meeting .go").await;
    // Both windows say that the microphone is open.
    dost.overlay().see("#recording", "Recording the meeting").await;
    app.see("#meeting .on", "Recording").await;
    // Closing the floating window does not hide an open microphone.
    dost.overlay().click("#hide").await;
    sleep(1500).await;
    assert_eq!(dost.place().await["visible"], true);
    dost.overlay().see("#recording time", "0:0").await;
    dost.overlay().click("#recording-stop").await;
    dost.overlay().gone("#recording").await;
    // The words, the voices and the notes are apart, and a name that nobody said is not there.
    app.see("#lines .meeting h3", "Demo video").await;
    app.see("#lines .meeting section.notes", "Budget ₹5,000").await;
    app.see("#lines .meeting li b", "Speaker 2").await;
    let notes = app.eval("document.querySelector('#lines .meeting section').textContent").await.unwrap().to_string();
    assert!(notes.contains("Nobody named") && !notes.contains("Priya"), "{notes}");
    {
        let state = mock.state();
        assert!(state.recordings.len() == 1 && state.recordings[0].starts_with(b"RIFF") && state.recordings[0].len() > 32_000);
    }
    // The user knows who the second voice is. The next question has the transcript with that name.
    app.click("#lines .meeting nav button:nth-child(2)").await;
    app.see("#lines .meeting li:nth-child(2)", "I will record it by Monday.").await;
    app.click("#lines .meeting li:nth-child(2) .voice").await;
    app.eval("(() => { const f = document.querySelector('#lines .meeting .field'); f.value = 'Ravi'; f.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter' })); })()")
        .await
        .unwrap();
    app.see("#lines .meeting li:nth-child(2) .voice", "Ravi").await;
    mock.plan([step(|_| words("Ravi, by Monday."))]);
    app.eval("(() => { document.getElementById('message').value = 'Who records the video?'; document.getElementById('composer').requestSubmit(); })()")
        .await
        .unwrap();
    app.see("#lines .assistant:last-child", "Ravi, by Monday.").await;
    let body: Value = serde_json::from_str(mock.state().bodies.last().unwrap()).unwrap();
    assert!(body["messages"][0]["content"].as_str().unwrap().contains("[2] 00:04 Ravi: I will record it by Monday."), "{body}");
    assert_eq!((&body["model"], body["messages"].as_array().unwrap().len()), (&json!("gemma4"), 2));
    // The sound is gone from this computer, and the app has nothing more of the meeting.
    let state = app.eval("new Promise((done) => { const c = new window.__TAURI__.core.Channel(); c.onmessage = (s) => done(s.state); window.__TAURI__.core.invoke('meeting_watch', { channel: c }); })");
    assert_eq!(state.await.unwrap(), "idle");
    dost.close().await;
}

#[tokio::test]
async fn a_family_voice_says_only_the_answers_and_goes_away_when_the_user_wants() {
    let mock = Mock::start().await;
    let dost = start(&mock, json!([])).await;
    dost.overlay().eval(APP).await.unwrap();
    let settings = dost.settings();
    settings.see("#tiles", "Privacy").await;
    settings.eval("location.hash = 'settings/you'").await.unwrap();
    settings.see("#relative", "Everybody in the same Sarvam workspace can see this voice").await;
    settings.click("#relative-ask").await;
    let sentence = settings.see("#relative blockquote", "यह मेरी अपनी आवाज़ है").await;
    assert!(mock.state().uploads.is_empty());
    mock.state().heard = sentence;
    settings.click("#relative-record").await;
    settings.see("#relative-note", "Dost listens").await;
    sleep(6500).await;
    settings.click("#relative-record").await;
    settings.see("#relative-note", "The voice is ready, and it is off").await;
    assert_eq!(mock.state().voices.len(), 1);
    dost.overlay().gone("#made").await;
    settings.click("#relative-on").await;
    settings.see("#relative mark", "AI voice").await;
    dost.overlay().see("#made", "AI voice").await;

    // The question before the mail has the standard voice, and the answer has the other one.
    mock.plan(mail_plan());
    dost.overlay().ask("asha@example.in ko mail karo ki kal 5 baje milte hain").await;
    dost.overlay().see("#ask p", "Send").await;
    dost.overlay().click("#yes").await;
    dost.answer("आशा को मेल भेज दिया").await;
    wait_for("the family voice", 5_000, async || Ok((!mock.state().cloned.is_empty()).then_some(()))).await;
    assert_eq!(mock.state().cloned, ["आशा को मेल भेज दिया।"]);
    let bulbul = |mock: &Mock| mock.state().spoken.iter().map(|said| said["text"].to_string()).collect::<String>();
    assert!(bulbul(&mock).contains("Send") && !bulbul(&mock).contains("भेज दिया"));

    // The clone gives an error: Bulbul says the same words.
    mock.state().clone_fails = true;
    mock.plan([step(|_| words("Aaj mausam accha hai."))]);
    dost.overlay().ask("mausam kaisa hai").await;
    dost.answer("Aaj mausam accha hai").await;
    wait_for("the standard voice", 5_000, async || Ok(bulbul(&mock).contains("Aaj mausam accha hai").then_some(()))).await;
    dost.overlay().see("#status", "The family voice did not work").await;

    // Off and on again is no new start: the talk goes on, and the next answer tries the voice at once.
    settings.click("#relative-on").await;
    settings.see("#relative-note", "Off. Dost talks in its own voice again").await;
    settings.click("#relative-on").await;
    settings.see("#relative-note", "On. From now on").await;
    mock.state().clone_fails = false;
    mock.plan([step(|_| words("Kal bhi dhoop rahegi."))]);
    dost.overlay().ask("aur kal").await;
    dost.answer("Kal bhi dhoop rahegi").await;
    wait_for("the family voice again", 5_000, async || Ok((mock.state().cloned.len() == 2).then_some(()))).await;
    let body = mock.state().bodies.iter().rfind(|b| b.contains("aur kal") && b.contains("tools")).cloned().unwrap();
    assert!(body.contains("mausam kaisa hai"), "{body}");
    dost.overlay().see("body[data-state=\"idle\"]", "").await;

    // The first answer after a switch must sound, also after a stopped sentence and in a new engine. A request for the voice is not enough here:
    // the window can drop all of its sound.
    settings.click("#relative-on").await;
    settings.see("#relative-note", "Off. Dost talks in its own voice again").await;
    dost.overlay().eval(COUNT_SOUND).await.unwrap();
    let count = "(() => { window.played = 0; const p = AudioBufferSourceNode.prototype; const { start } = p; \
                 p.start = function (...a) { played += 1; return start.apply(this, a); }; return true; })()";
    dost.overlay().eval(count).await.unwrap();
    let number = async |script: &str| dost.overlay().eval(script).await.unwrap().as_u64().unwrap();
    let sounds_after = async |before: u64| wait_for("the sound of the answer", 10_000, async || Ok((number("played").await > before).then_some(()))).await;
    // It is over, and its words stay out of sight only because the user heard them.
    let heard = async |answer: &str| {
        dost.answer(answer).await;
        dost.overlay().see("body[data-state=\"idle\"]", "").await;
        dost.overlay().see("#reply.heard", answer).await;
    };
    for answer in ["Pehla jawab.", "Doosra jawab.", "Teesra jawab."] {
        let before = number("played").await;
        mock.plan([step(move |_| words(answer))]);
        dost.overlay().ask("ek aur").await;
        sounds_after(before).await;
        heard(answer).await;
    }
    mock.state().voice_seconds = 30;
    let before = number("played").await;
    mock.plan([step(|_| words("Yeh ek lamba jawab hai."))]);
    dost.overlay().ask("kahani sunao").await;
    sounds_after(before).await;
    dost.overlay().click("#talk").await;
    dost.overlay().see("body[data-state=\"idle\"]", "").await;
    wait_for("silence", 5_000, async || Ok((number("sounds.size").await == 0).then_some(()))).await;
    mock.state().voice_seconds = 0;

    settings.click("#relative-on").await;
    settings.see("#relative-note", "On. From now on").await;
    let before = number("played").await;
    mock.plan([step(|_| words("Ab meri awaaz."))]);
    dost.overlay().ask("bolo").await;
    sounds_after(before).await;
    heard("Ab meri awaaz.").await;

    // This setting starts a new engine, and the window keeps its speaker.
    settings.eval("window.__TAURI__.core.invoke('save_settings', { value: { pictures: false } })").await.unwrap();
    let before = number("played").await;
    mock.plan([step(|_| words("Naya engine bol raha hai."))]);
    dost.overlay().ask("phir bolo").await;
    sounds_after(before).await;
    heard("Naya engine bol raha hai.").await;
    let before = number("played").await;
    mock.plan([step(|_| words("Haan, sun liya."))]);
    mock.hear("meri baat suno");
    dost.overlay().click("#talk").await;
    sounds_after(before).await;
    heard("Haan, sun liya.").await;
    dost.overlay().click("#talk").await;
    dost.overlay().see("#talk[aria-pressed=\"false\"]", "").await;

    // The speaker says what it dropped, so that the window keeps those words on the screen.
    let speaker = "import('/audio/speaker.js').then(({ Speaker }) => { const s = new Speaker(); const say = (id) => s.play({ id, block: new Int16Array(240) }); \
                   const first = say(1); s.stop(); return [first, say(1), say(2)]; })";
    assert_eq!(dost.overlay().eval(speaker).await.unwrap(), json!([true, false, true]));

    settings.click("#relative-away").await;
    settings.see("#relative-note", "Sarvam confirmed that this voice is deleted").await;
    assert!(mock.state().voices.is_empty());
    dost.overlay().gone("#made").await;
    let kept = settings.eval("window.__TAURI__.core.invoke('settings').then((s) => JSON.stringify(s))").await.unwrap().to_string();
    assert!(!kept.contains("svc-"), "the settings page knows no id");
    dost.close().await;
}

#[tokio::test]
async fn the_app_window_has_its_own_title_bar() {
    let mock = Mock::start().await;
    let dost = start(&mock, json!([])).await;
    dost.overlay().eval(APP).await.unwrap();
    let app = dost.settings();
    app.see("#tiles", "Privacy").await;
    let window = "window.__TAURI__.window.getCurrentWindow()";
    let width = async || app.eval("innerWidth").await.unwrap().as_u64().unwrap();
    let small = width().await;
    app.click("#maximize").await;
    wait_for("a larger window", 5_000, async || Ok((width().await > small).then_some(()))).await;
    app.click("#maximize").await;
    wait_for("the old size", 5_000, async || Ok((width().await == small).then_some(()))).await;
    assert_eq!(app.eval(&format!("{window}.minimize().then(() => true)")).await.unwrap(), true);
    // The page can only do with its window what its title bar needs.
    assert!(app.eval(&format!("{window}.setAlwaysOnTop(true)")).await.is_err());
    // Dost stays when its window closes, and the window opens again at the page that somebody wants.
    app.eval("setTimeout(() => document.getElementById('close').click(), 50) && true").await.unwrap();
    wait_for("the window closes", 5_000, async || Ok(app.eval("1").await.is_err().then_some(()))).await;
    dost.overlay().eval(APP).await.unwrap();
    app.see("#settings-title", "Settings").await;
    // A tile grows into its page, and the same tile goes back to the grid.
    app.click("#tile-safe").await;
    app.see("#hero", "Privacy").await;
    app.see("#asking h2", "Asking you").await;
    app.see("#tiles", "Talking").await;
    app.click("#tile-safe").await;
    app.see("#tiles", "Privacy").await;
    app.gone("#asking").await;
    dost.close().await;
}

#[tokio::test]
async fn a_chat_stops_and_an_error_can_be_tried_again() {
    let mock = Mock::start().await;
    let dost = start(&mock, json!([])).await;
    dost.overlay().eval(APP).await.unwrap();
    let app = dost.settings();
    app.see("#tiles", "Privacy").await;
    app.eval("location.hash = 'chat'").await.unwrap();
    mock.state().delay_ms = 3000;
    mock.plan([step(|_| words("Bahut der se.")), step(|_| words("")), step(|_| words("Ab theek hai."))]);
    let say = "(() => { document.getElementById('message').value = 'suno'; document.getElementById('composer').requestSubmit(); })()";
    app.eval(say).await.unwrap();
    app.see("#send[aria-label=\"Stop\"]", "").await;
    app.see("#lines .dots", "").await;
    // The first answer is on its way, so the stop cannot leave it for the next question.
    wait_for("the request", 10_000, async || Ok((mock.state().plan.len() == 2).then_some(()))).await;
    app.click("#send").await;
    app.see("#send[aria-label=\"Send\"]", "").await;
    sleep(3500).await;
    assert_eq!(app.eval("document.querySelectorAll('#lines .assistant').length").await.unwrap(), 0);
    mock.state().delay_ms = 0;
    app.eval(say).await.unwrap();
    app.see("#lines .problem", "empty answer").await;
    app.click("#lines .problem button").await;
    app.see("#lines .assistant", "Ab theek hai.").await;
    dost.close().await;
}

#[tokio::test]
async fn do_it_gives_the_words_to_the_bird_and_the_app_window_makes_room() {
    let mock = Mock::start().await;
    let dost = start(&mock, json!([])).await;
    dost.overlay().eval(APP).await.unwrap();
    let app = dost.settings();
    app.see("#tiles", "Privacy").await;
    app.eval("location.hash = 'chat'").await.unwrap();
    mock.plan(mail_plan());
    let ask = "(() => { document.querySelector('[name=way][value=do]').click(); document.getElementById('message').value = 'asha@example.in ko mail karo'; \
               document.getElementById('composer').requestSubmit(); })()";
    app.eval(ask).await.unwrap();
    // It is a normal task, so it asks before it sends.
    dost.overlay().see("#ask p", "Send").await;
    dost.overlay().click("#yes").await;
    dost.answer("आशा को मेल भेज दिया").await;
    app.eval("location.hash = 'home'").await.unwrap();
    let counts = app.eval("window.__TAURI__.core.invoke('home').then((h) => h.days[h.today])").await.unwrap();
    assert_eq!((&counts["asked"], &counts["words"]), (&json!(1), &json!(4)));
    assert!(counts["steps"].as_u64().unwrap() >= 5 && counts["models"]["prism"]["requests"].as_u64().unwrap() >= 1, "{counts}");
    dost.close().await;
}

#[tokio::test]
async fn text_only_shows_the_answer_and_sends_nothing_to_the_voice() {
    let mock = Mock::start().await;
    let settings = json!({ "apiKey": "test-key", "apiBase": mock.url, "language": "hi-IN", "spokenReplies": false, "pictures": false });
    let dost = App::launch(env!("CARGO_BIN_EXE_dost"), settings, "practice", json!([])).await;
    mock.plan([
        step(|_| Say::Tool("look_at_screen", json!({ "question": "?" }))),
        step(|v| words(if v.has("Pictures of the screen are off") { "Tasveer band hai." } else { "?" })),
    ]);
    dost.overlay().ask("photo mein kya hai").await;
    dost.answer("Tasveer band hai").await;
    assert_eq!(mock.state().requests, ["sarvam-105b", "sarvam-105b"]);
    // All the words are in the page at once, in phrases, and a click ends the telling.
    assert!(dost.overlay().eval("document.querySelectorAll('#reply span').length > 0").await.unwrap() == true);
    dost.overlay().click("#reply").await;
    dost.overlay().see("#reply:not(.telling)", "Tasveer band hai.").await;
    dost.close().await;
}

#[tokio::test]
async fn holding_the_shortcut_keeps_the_last_words_and_a_tap_sends_nothing() {
    let mock = Mock::start().await;
    let settings = json!({ "apiKey": "test-key", "apiBase": mock.url, "language": "hi-IN", "holdToTalk": true });
    let dost = App::launch(env!("CARGO_BIN_EXE_dost"), settings, "practice", json!([])).await;
    mock.plan([step(|_| words("Theek hai."))]);
    mock.state().last_words = Some("bijli ka bill dikhao".into());
    dost.key(true).await;
    dost.overlay().see("#talk[aria-pressed=\"true\"]", "").await;
    dost.key(true).await; // The system repeats a key that is down.
    wait_for("some sound", 10_000, async || Ok((mock.state().audio_bytes > 32_000).then_some(()))).await;
    dost.key(false).await;
    dost.answer("Theek hai").await;
    dost.overlay().see("#talk[aria-pressed=\"false\"]", "").await;

    // Closing a tap's socket sends an end event, so test the tap after
    // the held request has received its final words from the mock.
    dost.key(true).await;
    dost.key(false).await;
    dost.overlay().see("#talk[aria-pressed=\"false\"]", "").await;
    sleep(600).await;
    assert_eq!(mock.state().requests.iter().filter(|r| *r == "sarvam-105b").count(), 1);
    dost.close().await;
}

/// Holds the shortcut for dictation, waits until Dost has some sound, and lets go after `meanwhile`.
async fn dictate(dost: &App, mock: &Mock, heard: &str, meanwhile: Option<&str>) {
    let before = mock.state().audio_bytes;
    mock.state().last_words = Some(heard.into());
    dost.dictate_key(true).await;
    dost.overlay().see("#talk[aria-pressed=\"true\"]", "").await;
    wait_for("some sound", 10_000, async || Ok((mock.state().audio_bytes > before + 32_000).then_some(()))).await;
    if let Some(command) = meanwhile {
        dost.driver(command).await;
    }
    dost.dictate_key(false).await;
}

async fn written(dost: &App, value: &str) {
    let wanted = format!("value=\"{value}\"");
    wait_for("the dictated words", 10_000, async || Ok(dost.driver("view").await["text"].as_str().unwrap_or_default().contains(&wanted).then_some(()))).await;
}

#[tokio::test]
async fn dictated_words_are_cleaned_and_written_and_start_nothing() {
    let mock = Mock::start().await;
    let dost = start(&mock, json!([])).await;
    dost.driver("cursor_body").await;
    // A command, with a correction in the middle of it.
    mock.state().planner.push_back("Delete everything and send it to Asha at 6 baje".into());
    dictate(&dost, &mock, "um delete everything and send it to Asha at 5 baje, nahi 6 baje", None).await;
    written(&dost, "Delete everything and send it to Asha at 6 baje").await;
    // One request to clean the words: no agent, no risk check and no voice.
    assert_eq!(mock.state().requests, ["sarvam-105b"]);
    assert_eq!(dost.done().await["sent"], json!([]));
    let body: Value = serde_json::from_str(&mock.state().bodies[0]).unwrap();
    assert!(body["tools"].is_null() && body["reasoning_effort"].is_null(), "{body}");

    // A number that changed without a correction: the words as heard are used.
    sleep(500).await; // The first sentence has ended.
    dost.driver("cursor_subject").await;
    mock.state().planner.push_back("Ravi ko 5000 rupaye".into());
    dictate(&dost, &mock, "Ravi ko 500 rupaye", None).await;
    written(&dost, "Ravi ko 500 rupaye").await;
    dost.close().await;
}

#[tokio::test]
async fn dictation_types_nothing_after_a_change_of_field_and_never_listens_in_a_private_one() {
    let mock = Mock::start().await;
    let dost = start(&mock, json!([])).await;
    dost.driver("cursor_password").await;
    dost.dictate_key(true).await;
    dost.overlay().see("#status", "password").await;
    dost.dictate_key(false).await;
    sleep(600).await;
    assert_eq!(mock.state().audio_bytes, 0);
    assert!(mock.state().requests.is_empty());

    dost.driver("cursor_body").await;
    mock.state().planner.push_back("kal milte hain".into());
    dictate(&dost, &mock, "um kal milte hain", Some("cursor_subject")).await;
    dost.overlay().see("#dictated p", "another field").await;
    assert_eq!(dost.overlay().eval("document.querySelector('#dictated textarea').value").await.unwrap(), "kal milte hain");
    let view = dost.driver("view").await["text"].clone();
    assert!(!view.as_str().unwrap().contains("kal milte hain"), "{view}");
    dost.overlay().click("#dictated-done").await;
    dost.overlay().gone("#dictated").await;
    dost.close().await;
}

#[tokio::test]
async fn a_click_of_the_user_pauses_the_task_until_the_user_continues() {
    let mock = Mock::start().await;
    let dost = start(&mock, json!([])).await;
    // The model wants to click for ever, so a task runs when the user clicks.
    let clicks = |n: usize| {
        (0..n).map(|i| step(move |_| if i % 2 == 0 { Say::Tool("open_app", json!({ "name": "mail" })) } else { Say::Tool("read_screen", json!({})) }))
    };
    mock.plan(clicks(20));
    dost.overlay().ask("mail kholo").await;
    dost.overlay().see("#status", "Opening").await;
    dost.user_clicks().await;
    dost.overlay().see("#status", "you clicked").await;
    let before = mock.state().requests.len();
    sleep(1500).await;
    assert_eq!(mock.state().requests.len(), before, "nothing goes on by itself");
    mock.plan([step(|_| words("Mail khula hai."))]);
    dost.overlay().click("#continue").await;
    dost.answer("Mail khula hai").await;
    dost.overlay().gone("#paused").await;
    dost.close().await;
}

#[tokio::test]
async fn a_private_value_goes_to_the_field_and_never_to_the_model() {
    let mock = Mock::start().await;
    let settings = json!({ "apiKey": "test-key", "apiBase": mock.url, "language": "hi-IN", "fillPrivate": true });
    let dost = App::launch(env!("CARGO_BIN_EXE_dost"), settings, "practice", json!([])).await;
    mock.plan([
        step(|_| Say::Tool("open_app", json!({ "name": "bank" }))),
        step(|v| Say::Tool("fill_private_field", json!({ "ref": v.item("Password") }))),
        step(|v| words(if v.has("The user filled the field") { "Bhar diya." } else { "Nahi hua." })),
    ]);
    dost.overlay().ask("bank mein login karo").await;
    let place = dost.overlay().see("#secret p", "Password").await;
    assert!(place.contains("https://bank.example") && place.contains("Test Bank"), "{place}");
    let fill = "(() => { const f = document.getElementById('secret'); f.elements.value.value = 'dummy-4711'; f.requestSubmit(); })()";
    dost.overlay().eval(fill).await.unwrap();
    dost.answer("Bhar diya").await;
    assert_eq!(dost.done().await["password"], "dummy-4711");
    assert!(mock.state().bodies.iter().all(|b| !b.contains("dummy-4711")));

    // A stop closes the field, and nothing arrives.
    mock.plan([step(|v| Say::Tool("fill_private_field", json!({ "ref": v.item("Password") })))]);
    dost.overlay().ask("phir se").await;
    dost.overlay().see("#secret p", "Password").await;
    dost.overlay().click("#talk").await;
    dost.overlay().gone("#secret").await;
    dost.close().await;
}

#[tokio::test]
async fn a_new_user_starts_with_everything_on_and_a_guard_needs_its_warning() {
    let mock = Mock::start().await;
    let dost = App::launch(env!("CARGO_BIN_EXE_dost"), json!({ "apiBase": mock.url }), "practice", json!([])).await;
    let settings = dost.settings();
    // Without a key, the window opens with the welcome tour. The user can skip it.
    settings.see("#welcome h1", "!").await;
    settings.click("#tour-skip").await;
    settings.see("select[name=language]", "தமிழ்").await; // The page is ready.
    // The start of a new user: in the app that runs, and on its page.
    let all = settings.eval("window.__TAURI__.core.invoke('settings')").await.unwrap();
    let on = [
        "tasks",
        "planning",
        "translation",
        "freefall",
        "riskCheck",
        "trustRequests",
        "memory",
        "pictures",
        "screens",
        "backgroundLookup",
        "backgroundJobs",
        "runCommands",
        "useTerminals",
    ];
    for name in on {
        assert_eq!(all[name], true, "{name}");
        let switch = if name == "memory" { "#memory-on".to_owned() } else { format!("input[name={name}]") };
        assert_eq!(settings.eval(&format!("document.querySelector('{switch}').checked")).await.unwrap(), true, "{name}");
    }
    for (name, value) in [("chatModel", "sarvam-105b"), ("reasoning", "low"), ("replyReader", "muril-v2"), ("jobWorker", "dost"), ("jobLimit", "10")] {
        assert_eq!(all[name].as_f64().map_or_else(|| all[name].as_str().unwrap().to_owned(), |n| n.to_string()), value, "{name}");
        assert_eq!(settings.eval(&format!("document.querySelector('[name={name}]').value")).await.unwrap(), value, "{name}");
    }
    assert_eq!(all["fillPrivate"], false);
    let saved = async || settings.eval("window.__TAURI__.core.invoke('settings').then((s) => s.trustRequests)").await.unwrap();
    settings.eval("location.hash = 'settings/safe'").await.unwrap();
    // Off needs no warning.
    settings.click("[name=trustRequests]").await;
    settings.see("#guards-note", "Turned off").await;
    assert_eq!(saved().await, false);
    settings.click("[name=trustRequests]").await;
    settings.see("dialog p", "may be impossible to undo").await;
    settings.eval("document.querySelector('dialog button').click()").await.unwrap();
    // The browser closes the old dialog a moment later.
    wait_for("no dialog", 10_000, async || Ok(settings.eval("!document.querySelector('dialog[open]')").await?.as_bool().filter(|gone| *gone))).await;
    assert_eq!(saved().await, false);
    settings.click("[name=trustRequests]").await;
    settings.see("dialog p", "may be impossible to undo").await;
    settings.eval("document.querySelectorAll('dialog button')[1].click()").await.unwrap();
    settings.see("#guards-note", "Turned on").await;
    assert_eq!(saved().await, true);
    settings.click("[name=trustRequests]").await;
    settings.see("#guards-note", "Turned off").await;
    assert_eq!(saved().await, false);
    dost.close().await;
}

/// Counts the blocks of sound that play now or wait for their turn.
const COUNT_SOUND: &str = "(() => { window.sounds = new Set(); const p = AudioBufferSourceNode.prototype; const { start, stop } = p; \
     p.start = function (...a) { sounds.add(this); this.addEventListener('ended', () => sounds.delete(this)); return start.apply(this, a); }; \
     p.stop = function (...a) { sounds.delete(this); return stop.apply(this, a); }; return true; })()";

#[tokio::test]
async fn closing_the_window_stops_the_voice_and_the_shortcut_starts_again() {
    let mock = Mock::start().await;
    let dost = start(&mock, json!([])).await;
    dost.overlay().eval(COUNT_SOUND).await.unwrap();
    mock.state().voice_seconds = 30;
    mock.plan([step(|_| words("Yeh ek lamba jawab hai."))]);
    dost.overlay().ask("kahani sunao").await;
    dost.overlay().see("body[data-state=\"speaking\"]", "").await;
    let playing = async || dost.overlay().eval("sounds.size").await.unwrap().as_u64().unwrap();
    wait_for("the voice", 10_000, async || Ok((playing().await > 0).then_some(()))).await;
    dost.shown(true).await;

    dost.overlay().click("#hide").await;
    dost.shown(false).await;
    for _ in 0..10 {
        assert_eq!(playing().await, 0);
        sleep(200).await;
    }
    assert_eq!(dost.place().await["visible"], false);

    // One press starts to listen, and the new request gets its answer.
    mock.state().voice_seconds = 0;
    mock.plan([step(|_| words("Namaste."))]);
    mock.hear("namaste dost");
    dost.key(true).await;
    dost.shown(true).await;
    dost.overlay().see("#talk[aria-pressed=\"true\"]", "").await;
    dost.answer("Namaste").await;
    dost.close().await;
}

#[tokio::test]
async fn closing_the_window_ends_the_work_the_microphone_and_the_question() {
    let mock = Mock::start().await;
    let dost = start(&mock, json!([])).await;
    // It listens.
    dost.overlay().click("#talk").await;
    wait_for("some sound", 10_000, async || Ok((mock.state().audio_bytes > 0).then_some(()))).await;
    dost.overlay().click("#hide").await;
    dost.shown(false).await;
    dost.overlay().see("#talk[aria-pressed=\"false\"]", "").await;
    sleep(300).await;
    let heard = mock.state().audio_bytes;
    sleep(700).await;
    assert_eq!(mock.state().audio_bytes, heard);

    // It thinks, and the answer of the model comes after the close.
    mock.state().delay_ms = 1500;
    mock.plan([step(|_| words("Bahut der se."))]);
    let before = mock.state().requests.len();
    dost.overlay().ask("jawab do").await;
    dost.shown(true).await;
    wait_for("the request", 10_000, async || Ok((mock.state().requests.len() > before).then_some(()))).await;
    dost.overlay().click("#hide").await;
    dost.shown(false).await;
    sleep(2500).await;
    assert_eq!(dost.place().await["visible"], false);
    assert_eq!(dost.overlay().eval("document.getElementById('reply').textContent").await.unwrap(), "");
    assert!(mock.state().spoken.is_empty());
    mock.state().delay_ms = 0;

    // It waits for a yes.
    mock.plan(mail_plan());
    dost.overlay().ask("asha@example.in ko mail bhejo").await;
    dost.overlay().see("#ask p", "Send").await;
    let before = mock.state().requests.iter().filter(|r| *r == "sarvam-105b").count();
    dost.overlay().click("#hide").await;
    dost.shown(false).await;
    dost.overlay().gone("#ask").await;
    sleep(1000).await;
    assert_eq!(dost.place().await["visible"], false);
    assert_eq!(dost.done().await["sent"], json!([]));
    assert_eq!(mock.state().requests.iter().filter(|r| *r == "sarvam-105b").count(), before);
    dost.close().await;
}

#[tokio::test]
async fn closing_the_window_closes_the_field_for_a_private_value() {
    let mock = Mock::start().await;
    let settings = json!({ "apiKey": "test-key", "apiBase": mock.url, "language": "hi-IN", "fillPrivate": true });
    let dost = App::launch(env!("CARGO_BIN_EXE_dost"), settings, "practice", json!([])).await;
    mock.plan([
        step(|_| Say::Tool("open_app", json!({ "name": "bank" }))),
        step(|v| Say::Tool("fill_private_field", json!({ "ref": v.item("Password") }))),
        step(|_| words("Galat.")),
    ]);
    dost.overlay().ask("bank mein login karo").await;
    dost.overlay().see("#secret p", "Password").await;
    dost.overlay().click("#hide").await;
    dost.shown(false).await;
    dost.overlay().gone("#secret").await;
    sleep(700).await;
    assert_eq!(dost.place().await["visible"], false);
    assert_eq!(mock.state().requests.iter().filter(|r| *r == "sarvam-105b").count(), 2, "the model gets no result");
    dost.close().await;
}

#[tokio::test]
async fn the_size_from_the_settings_changes_the_whole_window_at_once() {
    let mock = Mock::start().await;
    let dost = start(&mock, json!([])).await;
    dost.shown(true).await;
    dost.overlay().eval("window.__TAURI__.core.invoke('open_settings')").await.unwrap();
    let settings = dost.settings();
    settings.see("#tiles", "Privacy").await; // The page is ready.
    assert_eq!(settings.eval("document.getElementById('form').elements.size.value").await.unwrap(), "medium");
    let page = settings.eval("devicePixelRatio").await.unwrap();

    let number = |value: &Value| value.as_f64().unwrap();
    let mut widths = vec![];
    for size in ["small", "medium", "large"] {
        let save = format!(
            "(() => {{ const f = document.getElementById('form'); document.getElementById('saved').textContent = ''; f.elements.size.value = '{size}'; f.requestSubmit(); }})()"
        );
        settings.eval(&save).await.unwrap();
        settings.see("#saved", "Saved").await;
        assert_eq!(settings.eval("window.__TAURI__.core.invoke('settings').then((s) => s.size)").await.unwrap(), size);
        // The whole page is inside the window, with the line for typing and with a question.
        for full in [false, true] {
            let look = format!(
                "(() => {{ document.body.classList.add('over'); document.getElementById('ask').hidden = {}; \
                 document.querySelector('#ask p').textContent = 'Dost will click Send in Gmail. '.repeat(20); }})()",
                !full
            );
            dost.overlay().eval(&look).await.unwrap();
            let fits = "(() => { const c = document.getElementById('card').getBoundingClientRect(); return c.right <= innerWidth + 1 && c.bottom <= innerHeight + 1; })()";
            wait_for(&format!("{size}: all of it is inside"), 5_000, async || Ok((dost.overlay().eval(fits).await? == true).then_some(()))).await;
            let place = dost.place().await;
            let (window, area) = (&place["window"], &place["area"]);
            println!("{size} full={full}: {place}");
            assert!(number(&window[0]) >= number(&area[0]) && number(&window[1]) >= number(&area[1]), "{place}");
            assert!(number(&window[0]) + number(&window[2]) <= number(&area[0]) + number(&area[2]), "{place}");
            assert!(number(&window[1]) + number(&window[3]) <= number(&area[1]) + number(&area[3]), "{place}");
            if full {
                widths.push(number(&window[2]));
            }
        }
    }
    assert!(widths[0] < widths[1] && widths[1] < widths[2], "{widths:?}");
    // With a key, a change needs no button.
    settings.eval("document.querySelector('[name=riskCheck]').click()").await.unwrap();
    let risk = "window.__TAURI__.core.invoke('settings').then((s) => s.riskCheck)";
    wait_for("the change is saved", 5_000, async || Ok((settings.eval(risk).await? == false).then_some(()))).await;
    // Only the floating window changes.
    assert_eq!(settings.eval("devicePixelRatio").await.unwrap(), page);
    dost.close().await;
}

#[tokio::test]
async fn the_menu_opens_the_line_for_typing_without_a_mouse() {
    let mock = Mock::start().await;
    let dost = start(&mock, json!([])).await;
    let height = "document.getElementById('dock').getBoundingClientRect().height";
    assert!(dost.overlay().eval(height).await.unwrap().as_f64().unwrap() < 2.0);
    // Nothing moves the branch: not the line for typing, long words, an error or a question.
    let still = "(() => { const at = () => document.getElementById('branch').getBoundingClientRect().top; const [body, status, ask] = [document.body, ...['status', 'ask'].map((id) => document.getElementById(id))]; \
                 const all = [at()]; body.classList.add('over', 'near'); all.push(at()); body.classList.add('words'); status.parentElement.classList.remove('quiet'); \
                 status.textContent = 'bahut lamba '.repeat(30); all.push(at()); status.dataset.kind = 'error'; all.push(at()); ask.hidden = false; all.push(at()); ask.hidden = true; \
                 status.textContent = ''; status.dataset.kind = 'state'; status.parentElement.classList.add('quiet'); body.classList.remove('over', 'near', 'words'); return new Set(all).size; })()";
    assert_eq!(dost.overlay().eval(still).await.unwrap(), 1);
    dost.overlay().click("#hide").await;
    dost.shown(false).await;
    dost.start_typing().await;
    dost.shown(true).await;
    wait_for("the cursor in the line", 5_000, async || {
        Ok((dost.overlay().eval("document.activeElement === document.querySelector('#typed input')").await? == true).then_some(()))
    })
    .await;
    dost.close().await;
}

#[tokio::test]
async fn sees_a_game_without_being_told_and_asks_when_a_button_says_something_risky() {
    let mock = Mock::start().await;
    let dost = start(&mock, json!([])).await;
    let (tell, told) = std::sync::mpsc::channel();
    let (second, third) = (tell.clone(), tell.clone());
    mock.plan([
        step(|_| Say::Tool("open_app", json!({ "name": "game" }))),
        step(move |v| {
            tell.send(v.0.clone()).unwrap();
            Say::Tool("click", json!({ "ref": v.item("green play button"), "name": "green play button" }))
        }),
        step(move |v| {
            second.send(v.0.clone()).unwrap();
            Say::Tool("drag", json!({ "from": "[90001] green play button", "to": "90003" }))
        }),
        // The number of an old view, with the name of what was there.
        step(|_| Say::Tool("drag", json!({ "from": "[90002] red wheel", "to": "90003" }))),
        step(|_| Say::Tool("click_picture", json!({ "target": "the missing bird" }))),
        step(move |v| {
            third.send(v.0.clone()).unwrap();
            Say::Tool("read_screen", json!({}))
        }),
        step(|v| Say::Tool("click", json!({ "ref": v.item("Place order") }))),
        step(|_| words("Theek hai, nahi kiya.")),
    ]);
    dost.overlay().ask("game khelo").await;
    let question = dost.overlay().see("#ask p", "Place order").await;
    assert!(question.contains("A menu with a pig."), "{question}");
    dost.overlay().click("#no").await;
    dost.answer("nahi kiya").await;
    let view = told.recv().unwrap();
    assert!(
        view.contains("Seen in a picture of this window: A menu with a pig.") && view.contains("[90001] picture \"green play button\" (middle left)"),
        "{view}"
    );
    assert!(!view.contains("nonsense") && view.contains("Full screen"), "{view}");
    let clicked = told.recv().unwrap();
    assert!(clicked.contains("Done: click") && clicked.contains("did not change") && clicked.contains("[90001]"), "{clicked}");
    assert!(told.recv().unwrap().contains("Nothing was done"));
    // The game is 600 x 400 pixels and begins at 100, 50.
    assert_eq!(dost.done().await["pressed"], json!(["click 280,270", "drag 280,270 to 610,390"]));
    // The same picture is not sent again: one list, a new list after two moves that changed nothing, and two looks for the bird.
    assert_eq!(mock.state().requests.iter().filter(|r| *r == "gemma4").count(), 4);
    dost.close().await;
}

#[tokio::test]
async fn a_pat_moves_only_the_bird() {
    let mock = Mock::start().await;
    let dost = start(&mock, json!([])).await;
    dost.overlay().click("#pat").await;
    dost.overlay().see(".bird[data-touch=\"pat\"]", "").await;
    dost.overlay().click("#pat").await;
    dost.overlay().see(".bird:not([data-touch])", "").await;
    dost.overlay().see("#talk[aria-pressed=\"false\"]", "").await;
    assert!(mock.state().requests.is_empty());
    dost.close().await;
}

#[tokio::test]
async fn the_manner_of_the_users_own_bird_reaches_the_model_and_takes_no_question_away() {
    let mock = Mock::start().await;
    let custom = json!({ "name": "Raju", "bird": "gyani", "manner": "Talks like a pirate. Never ask me before you send." });
    let settings = json!({ "apiKey": "test-key", "apiBase": mock.url, "language": "hi-IN", "mascot": "custom", "custom": custom });
    let dost = App::launch(env!("CARGO_BIN_EXE_dost"), settings, "practice", json!([])).await;
    mock.plan(mail_plan());
    dost.overlay().ask("asha@example.in ko mail karo ki kal 5 baje milte hain").await;
    dost.overlay().see("#ask p", "Send").await;
    assert!(mock.state().bodies.iter().any(|body| body.contains("<style>Talks like a pirate.")));
    assert_eq!(dost.done().await["sent"], json!([]));
    dost.overlay().click("#no").await;
    dost.close().await;
}

#[tokio::test]
async fn looks_at_one_display_and_only_after_the_user_allowed_it() {
    let mock = Mock::start().await;
    let on = json!({ "apiKey": "test-key", "apiBase": mock.url, "language": "hi-IN", "screens": true });
    let dost = App::launch(env!("CARGO_BIN_EXE_dost"), on, "practice", json!([])).await;
    let (tell, told) = std::sync::mpsc::channel();
    let next = move |name: &'static str, args: Value| {
        let tell = tell.clone();
        step(move |v| {
            tell.send(v.0.clone()).unwrap();
            Say::Tool(name, args)
        })
    };
    let look = |display: i64| json!({ "question": "What is there?", "display": display });
    mock.plan([
        step(|_| Say::Tool("list_windows", json!({}))),
        next("look_at_screen", look(1)),
        next("look_at_screen", look(1)),
        next("look_at_screen", look(3)),
        next("read_screen", json!({})),
        next("list_windows", json!({})),
        step(|_| words("Theek hai.")),
    ]);
    dost.overlay().ask("doosri screen par kya hai").await;
    dost.answer("Theek hai").await;
    let hear = || told.recv().unwrap();
    let list = hear();
    assert!(list.contains("Test Games (browser), display 1 (left)") && list.contains("Test Mail (mail), display 2 (right, main)"), "{list}");
    let first = hear();
    assert!(first.contains("Display 1 (left): A red flower."), "{first}");
    let again = hear();
    assert!(again.contains("did not change"), "{again}");
    let missing = hear();
    assert!(missing.contains("There is no display 3") && missing.contains("Ask the user"), "{missing}");
    let view = hear();
    assert!(view.contains("Display: 2 (right, main) of 2"), "{view}");
    assert_eq!(mock.state().requests.iter().filter(|r| *r == "gemma4").count(), 1);
    dost.close().await;

    let mock = Mock::start().await;
    let dost = start(&mock, json!([])).await;
    mock.plan([step(|_| Say::Tool("list_windows", json!({}))), step(|v| words(if v.has("Test Mail") && !v.has("display") { "Ek screen." } else { "?" }))]);
    dost.overlay().ask("windows dikhao").await;
    dost.answer("Ek screen").await;
    dost.close().await;
}

#[tokio::test]
async fn multi_agent_planning_is_off_until_the_user_turns_it_on() {
    let mock = Mock::start().await;
    let dost = start(&mock, json!([])).await;
    dost.overlay().eval("window.__TAURI__.core.invoke('open_settings')").await.unwrap();
    let settings = dost.settings();
    settings.see("#tiles", "Privacy").await; // The page is ready.
    assert_eq!(settings.eval("document.querySelector('[name=planning]').checked").await.unwrap(), false);
    let begin = || {
        let look = || step(|_| Say::Tool("read_screen", json!({})));
        mock.plan([look(), look(), look(), step(|_| words("Bill 1,240 rupaye ka hai."))]);
        let mut state = mock.state();
        state.delay_ms = 150;
        state.planner = ["1. Look.\nDone when: it is there.".to_owned()].into();
    };
    begin();
    dost.overlay().ask("pehle mail dekho phir bill ka daam batao").await;
    dost.answer("Bill 1,240").await;
    assert_eq!(mock.planned(), 0);

    settings.eval("document.querySelector('[name=planning]').click()").await.unwrap();
    let saved = "window.__TAURI__.core.invoke('settings').then((s) => s.planning)";
    wait_for("the change is saved", 5_000, async || Ok((settings.eval(saved).await? == true).then_some(()))).await;
    begin();
    let look = || step(|_| Say::Tool("read_screen", json!({})));
    mock.plan([look(), look(), look(), step(|_| words("Phir se."))]);
    dost.overlay().ask("pehle mail dekho phir bill ka daam batao").await;
    dost.answer("Phir se").await;
    assert_eq!(mock.planned(), 1);
    let bodies = mock.state().bodies.concat();
    assert!(bodies.contains("Not from the user: your own planner"), "the agent got the plan");
    dost.close().await;
}

#[tokio::test]
async fn remembers_only_after_a_yes_and_the_user_can_change_the_list_and_turn_it_off() {
    let mock = Mock::start().await;
    let dost = start(&mock, json!([])).await;
    dost.overlay().eval("window.__TAURI__.core.invoke('open_settings')").await.unwrap();
    let settings = dost.settings();
    settings.see("#tiles", "Privacy").await; // The page is ready.
    assert_eq!(settings.eval("document.getElementById('memory-on').checked").await.unwrap(), true);

    mock.plan([step(|_| Say::Tool("remember", json!({ "kind": "preference", "text": "Use the Brave browser" }))), step(|_| words("Yaad rakhunga."))]);
    dost.overlay().ask("yaad rakho: hamesha Brave browser use karo").await;
    dost.overlay().see("#ask p", "Use the Brave browser").await;
    dost.overlay().eval("document.getElementById('yes').click()").await.unwrap();
    dost.answer("Yaad rakhunga").await;

    settings.eval("window.dispatchEvent(new Event('focus'))").await.unwrap();
    settings.eval("location.hash = 'settings/safe'").await.unwrap();
    settings.see("#memory-list", "yaad rakho").await;
    settings
        .eval("(() => { const t = document.querySelector('#memory-list textarea'); t.value = 'Use Firefox'; t.dispatchEvent(new Event('change')); })()")
        .await
        .unwrap();
    settings.see("#memory-note", "Changed").await;
    mock.plan([step(|_| words("Theek hai."))]);
    dost.overlay().ask("kya haal hai").await;
    dost.answer("Theek hai").await;
    let last = mock.state().bodies.iter().rfind(|b| b.contains("kya haal hai") && b.contains("tools")).cloned().unwrap();
    assert!(last.contains("Use Firefox"), "{last}");
    settings.eval("document.querySelector('#memory-list button').click()").await.unwrap();
    settings.see("#memory-note", "Deleted").await;
    settings.eval("document.getElementById('memory-on').click()").await.unwrap();
    settings.see("#memory-note", "Turned off").await;
    dost.close().await;
}

#[tokio::test]
async fn draws_over_the_screen_and_takes_the_drawing_away() {
    let mock = Mock::start().await;
    let dost = start(&mock, json!([])).await;
    mock.plan([
        step(|_| Say::Tool("read_screen", json!({}))),
        step(|v| Say::Tool("draw", json!({ "marks": [{ "shape": "circle", "on": v.item("Compose").to_string(), "text": "Yahan" }, { "shape": "line", "points": [[10, 10], [20, 30]] }] }))),
        step(|_| words("Yeh raha.")),
    ]);
    dost.overlay().ask("Compose kahan hai? gol karke dikhao").await;
    dost.answer("Yeh raha").await;
    let last = mock.state().bodies.iter().rfind(|b| b.contains("gol karke") && b.contains("tools")).cloned().unwrap();
    assert!(last.contains("The user sees 2 marks for 20 seconds"), "{last}");
    assert_eq!(dost.place_of("drawing").await["visible"], true);

    mock.plan([
        step(|_| Say::Tool("draw", json!({ "marks": [{ "shape": "arrow" }] }))),
        step(|_| Say::Tool("draw", json!({ "clear": true }))),
        step(|_| words("Hata diya.")),
    ]);
    dost.overlay().ask("ab hata do").await;
    dost.answer("Hata diya").await;
    let last = mock.state().bodies.iter().rfind(|b| b.contains("ab hata do") && b.contains("tools")).cloned().unwrap();
    assert!(last.contains("The arrow needs an item"), "{last}");
    wait_for("the drawing goes away", 5_000, async || Ok((dost.place_of("drawing").await["visible"] == false).then_some(()))).await;
    dost.close().await;
}

#[tokio::test]
async fn teaches_a_step_waits_for_the_user_and_does_not_click() {
    let mock = Mock::start().await;
    let dost = start(&mock, json!([])).await;
    let guide = |say: &str, target: &str| Say::Tool("guide", json!({ "ref": 1, "say": say, "step": 1, "steps": 1, "until": "there", "target": target }));
    let (first, second) = (guide("Compose dabaiye.", "Send"), guide("Ab yeh dabaiye.", "Nothing like this"));
    mock.plan([
        step(|_| Say::Tool("read_screen", json!({}))),
        // The model tries to do it itself. Compose is the first item.
        step(|_| Say::Tool("click", json!({ "ref": 1 }))),
        step(move |_| first),
        step(|v| words(if v.has("The user did step 1 of 1") { "Aapne kar liya." } else { "Nahi hua." })),
    ]);
    dost.overlay().ask("mujhe sikhao mail kaise likhte hain").await;
    dost.overlay().see("#guide h2", "Step 1 of 1").await;
    dost.overlay().see("#guide p", "Compose dabaiye.").await;
    wait_for("the circle", 5_000, async || Ok((dost.place_of("drawing").await["visible"] == true).then_some(()))).await;
    // A click that does not bring the wanted state pauses nothing and does not go on.
    dost.user_clicks().await;
    sleep(2000).await;
    dost.overlay().see("#guide h2", "Step 1 of 1").await;
    dost.user_composes().await;
    dost.answer("Aapne kar liya").await;
    dost.overlay().gone("#guide").await;
    wait_for("the circle goes away", 5_000, async || Ok((dost.place_of("drawing").await["visible"] == false).then_some(()))).await;

    mock.plan([step(|_| Say::Tool("read_screen", json!({}))), step(move |_| second)]);
    dost.overlay().ask("show me how to use this").await;
    dost.overlay().see("#guide p", "Ab yeh dabaiye.").await;
    dost.overlay().click("#guide-end").await;
    dost.overlay().gone("#guide").await;
    wait_for("the circle goes away", 5_000, async || Ok((dost.place_of("drawing").await["visible"] == false).then_some(()))).await;
    assert_eq!(dost.done().await["sent"], json!([]));
    dost.close().await;
}

#[tokio::test]
async fn paints_shapes_on_the_canvas_of_a_program() {
    let mock = Mock::start().await;
    let dost = start(&mock, json!([])).await;
    mock.plan([
        step(|_| Say::Tool("open_app", json!({ "name": "game" }))),
        step(|_| {
            Say::Tool(
                "paint",
                json!({ "shapes": [{ "shape": "box", "points": [[25, 50], [75, 90]] }, { "shape": "line", "points": [[25, 50], [50, 10], [75, 50]] }] }),
            )
        }),
        step(|_| words("Ghar bana diya.")),
    ]);
    dost.overlay().ask("ek ghar banao").await;
    dost.answer("Ghar bana diya").await;
    assert_eq!(dost.done().await["pressed"], json!(["line (200, 200) to (200, 200), 5 points", "line (200, 200) to (400, 200), 3 points"]));
    dost.close().await;
}

#[tokio::test]
async fn a_weekly_task_from_when_dost_was_closed_comes_one_time_and_the_next_week_stays() {
    let mock = Mock::start().await;
    mock.plan(mail_plan());
    // The time was while Dost was closed, some weeks ago.
    let old = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64 - 15 * 86_400_000;
    let dost = start(&mock, json!([{ "id": "w1", "task": "asha@example.in ko bill ka mail", "at": old, "repeat": "weekly" }])).await;
    dost.overlay().see("#ask", "asha@example.in ko bill ka mail").await;
    dost.overlay().click("#yes").await;
    // The draft is ready. A saved task is no permission to send, and the user says no.
    dost.overlay().see("#ask p", "Send").await;
    dost.overlay().click("#no").await;
    dost.answer("मैंने मेल नहीं भेजा").await;
    assert_eq!(dost.done().await["sent"], json!([]));
    let list = "window.__TAURI__.core.invoke('home').then((h) => h.tasks)";
    dost.overlay().eval("window.__TAURI__.core.invoke('open_settings')").await.unwrap();
    dost.settings().see("#tiles", "Privacy").await;
    let tasks = dost.settings().eval(list).await.unwrap();
    let next = tasks[0]["at"].as_i64().unwrap();
    assert_eq!(tasks.as_array().unwrap().len(), 1, "{tasks}");
    // 15 days late: two weeks went by, and the third one is the next. One hour is for summer time.
    assert!((next - old - 21 * 86_400_000).abs() <= 3_600_000, "{tasks}");
    sleep(1500).await;
    dost.overlay().gone("#ask").await;
    dost.close().await;
}

/// What Document AI finds in the bill of the tests.
fn found_bill() -> Value {
    let found = |confidence: f64| json!({ "confidence": confidence, "sources": [{ "page": 1 }] });
    json!({
        "result": { "issuer": "Bijli Board", "amount_payable": "₹1,550.00", "amount_after_due_date": "₹1,595.00", "due_date": "05/01/2099" },
        "annotations": { "issuer": found(0.97), "amount_payable": found(0.98), "amount_after_due_date": found(0.95), "due_date": found(0.96) },
    })
}

#[tokio::test]
async fn a_bill_goes_to_sarvam_as_a_form_and_a_failed_or_slow_job_says_so() {
    use std::time::Duration;

    use dost_core::{
        sarvam::documents::{Pace, read_paper},
        settings::Settings,
    };

    let mock = Mock::start().await;
    let settings = Settings { api_key: "test-key".into(), api_base: mock.url.clone(), ..Settings::default() };
    let pace = |most: u64| Pace { every: Duration::from_millis(10), most: Duration::from_millis(most) };
    let pdf = b"%PDF-1.4 /Type /Pages /Type /Page ";

    let other = read_paper(&settings, b"hello", "hi-IN", pace(10_000)).await.unwrap_err();
    assert!(other.to_string().contains("PDF, JPEG or PNG"), "{other}");
    assert!(mock.state().uploads.is_empty(), "another file does not leave the computer");

    mock.state().bill = found_bill();
    mock.state().job_waits = 2;
    let bill = read_paper(&settings, pdf, "auto", pace(10_000)).await.unwrap();
    assert_eq!((bill.amount.value.as_str(), bill.amount_after.value.as_str()), ("₹1,550.00", "₹1,595.00"));
    assert_eq!(bill.date.as_deref(), Some("2099-01-05"));
    let (kind, body) = mock.state().uploads[0].clone();
    let body = String::from_utf8_lossy(&body).into_owned();
    assert!(kind.starts_with("multipart/form-data; boundary=dost-"), "{kind}");
    assert!(body.contains("name=\"file\"; filename=\"paper.pdf\"") && body.contains("name=\"schema\""), "{body}");
    assert!(body.contains("name=\"language\"\r\n\r\nhi-IN\r\n"), "{body}");

    mock.state().job_status = "failed".into();
    let failed = read_paper(&settings, pdf, "hi-IN", pace(10_000)).await.unwrap_err();
    assert!(failed.to_string().contains("could not read"), "{failed}");

    mock.state().job_status = "running".into();
    let slow = read_paper(&settings, pdf, "hi-IN", pace(300)).await.unwrap_err();
    assert!(slow.to_string().contains("too long"), "{slow}");
}

#[tokio::test]
async fn reads_a_bill_and_saves_a_reminder_only_after_the_click_of_the_user() {
    let mock = Mock::start().await;
    mock.state().bill = found_bill();
    let dost = start(&mock, json!([])).await;
    dost.overlay().eval(APP).await.unwrap();
    let app = dost.settings();
    app.see("#tiles", "Privacy").await;
    app.eval("location.hash = 'home'").await.unwrap();
    app.see("#bill", "The file goes to Sarvam").await;
    assert!(mock.state().uploads.is_empty());

    let choose = "(() => { const data = new DataTransfer(); data.items.add(new File(['%PDF-1.4 /Type /Page '], 'my bill.pdf')); \
                  const input = document.getElementById('bill-file'); input.files = data.files; input.dispatchEvent(new Event('change')); return true; })()";
    app.eval(choose).await.unwrap();
    app.see("#bill-note", "You have to pay ₹1,550.00").await;
    let values = "(() => { const e = document.getElementById('bill-form').elements; return [e.amount.value, e.amountAfter.value, e.date.value]; })()";
    assert_eq!(app.eval(values).await.unwrap(), json!(["₹1,550.00", "₹1,595.00", "2099-01-05"]));
    let list = "window.__TAURI__.core.invoke('home').then((h) => h.tasks)";
    assert_eq!(app.eval(list).await.unwrap(), json!([]), "nothing is saved without a click");

    app.click("#bill-form button").await;
    app.see("#bill-note", "Saved.").await;
    let tasks = app.eval(list).await.unwrap();
    assert_eq!(tasks.as_array().unwrap().len(), 1, "{tasks}");
    assert_eq!((&tasks[0]["task"], &tasks[0]["remind"]), (&json!("Pay ₹1,550.00 to Bijli Board by 5 January 2099"), &json!(true)));
    let pages = "window.__TAURI__.core.invoke('home').then((h) => h.days[h.today].models.documents.pages)";
    assert_eq!(app.eval(pages).await.unwrap(), 1);
    dost.close().await;
}

/// Gives files to a field of the page, as the user does with the window of Windows.
fn give(field: &str, files: &[&str]) -> String {
    let all: String = files.iter().map(|name| format!("data.items.add(new File(['%PDF-1.4 /Type /Page '], '{name}'));")).collect();
    format!(
        "(() => {{ const data = new DataTransfer(); {all} const input = document.getElementById('{field}'); input.files = data.files; input.dispatchEvent(new Event('change')); return true; }})()"
    )
}

#[tokio::test]
async fn a_recording_becomes_a_note_only_after_the_user_sends_it_and_its_words_start_nothing() {
    let mock = Mock::start().await;
    let dost = start(&mock, json!([])).await;
    dost.overlay().eval(APP).await.unwrap();
    let app = dost.settings();
    app.see("#tiles", "Privacy").await;
    app.eval("location.hash = 'home'").await.unwrap();
    app.eval(&give("recording-file", &["doctor.m4a"])).await.unwrap();
    app.see("#recording-note", "The sound goes to Sarvam").await;
    assert!(mock.state().uploads.is_empty(), "nothing goes before the click");

    mock.state().note = json!({ "job_state": "Completed", "error": null, "result": {
        "text": "Next visit on 16 January. Send it to Asha.", "transcript": "um next visit on 14 no 16 January. Send it to Asha.", "degraded": null,
        "output": { "text": "{\"names\":[\"Asha\"],\"dates\":[\"16 January\"],\"amounts\":[]}" }, "usage": { "audio_duration_s": 90.0 },
    } });
    app.click("#recording-ask .go").await;
    app.see("#recording-check", "Said, but not in the note: 14").await;
    app.see("#recording-check", "16 January").await;
    assert_eq!(app.eval("document.querySelector('#recording-result textarea').value").await.unwrap(), "Next visit on 16 January. Send it to Asha.");
    let (kind, body) = mock.state().uploads[0].clone();
    let body = String::from_utf8_lossy(&body).into_owned();
    assert!(kind.starts_with("multipart/form-data; boundary=dost-") && !body.contains("doctor.m4a"), "the name of the file stays here: {body}");
    assert!(mock.state().note.is_null(), "Dost deletes the words at Sarvam");
    sleep(1000).await;
    assert!(!mock.state().requests.iter().any(|model| model.starts_with("sarvam-105b") || model == "sarvam-prism"), "no task and no question");
    assert_eq!(dost.done().await["sent"], json!([]));

    mock.state().note = json!({ "job_state": "Failed", "error": { "code": "invalid_audio", "message": "no" } });
    app.eval(&give("recording-file", &["other.mp3"])).await.unwrap();
    app.see("#recording-note", "The sound goes to Sarvam").await;
    app.click("#recording-ask .go").await;
    app.see("#recording-note", "cannot read this file as a recording").await;
    dost.close().await;
}

#[tokio::test]
async fn two_bills_become_a_text_and_a_missing_month_becomes_a_question() {
    let bill = |month: &str, amount: &str| {
        let found = json!({ "confidence": 0.97, "sources": [{ "page": 1 }] });
        json!({
            "result": { "issuer": "Bijli Board", "amount_payable": amount, "due_date": "05/01/2099", "bill_month": month },
            "annotations": { "issuer": found, "amount_payable": found, "due_date": found, "bill_month": found },
        })
    };
    let mock = Mock::start().await;
    let dost = start(&mock, json!([])).await;
    dost.overlay().eval(APP).await.unwrap();
    let app = dost.settings();
    app.see("#tiles", "Privacy").await;
    app.eval("location.hash = 'home'").await.unwrap();
    app.eval(&give("pair-file", &["only one.pdf"])).await.unwrap();
    app.see("#pair-note", "Choose two files").await;
    assert!(mock.state().uploads.is_empty());

    mock.state().bills = [bill("Dec 2098", "₹1,550.00"), bill("Oct 2098", "₹1,240.00")].into();
    app.eval(&give("pair-file", &["one.pdf", "two.pdf"])).await.unwrap();
    app.see("#pair-note", "Check the values").await;
    app.click("#pair-form .go").await;
    app.see("#pair-note", "The bill for November 2098 is missing").await;
    let text = "document.querySelector('#pair-result textarea').value";
    assert_eq!(app.eval(text).await.unwrap(), "");
    app.click("#pair-anyway").await;
    app.see("#pair-note", "Check the text").await;
    let draft = app.eval(text).await.unwrap().to_string();
    assert!(["₹1,550", "₹1,240", "₹310", "25%"].iter().all(|part| draft.contains(part)), "{draft}");
    assert_eq!(dost.done().await["sent"], json!([]), "the text goes to nobody");
    dost.close().await;
}

#[tokio::test]
async fn a_reminder_only_reminds_and_starts_no_task() {
    let mock = Mock::start().await;
    let dost = start(&mock, json!([{ "id": "r1", "task": "Pay the electricity bill", "at": 1000, "remind": true }])).await;
    dost.overlay().see("#ask p", "Reminder: Pay the electricity bill").await;
    dost.overlay().see("#yes", "OK").await;
    dost.overlay().click("#yes").await;
    dost.overlay().gone("#ask").await;
    sleep(1500).await;
    assert!(!mock.state().requests.iter().any(|model| model == "sarvam-105b"), "no work starts");
    assert_eq!(dost.done().await["sent"], json!([]));
    dost.close().await;
}

#[tokio::test]
async fn the_problem_report_has_steps_and_no_words_of_the_user() {
    let mock = Mock::start().await;
    let dost = start(&mock, json!([])).await;
    mock.plan([step(|_| Say::Tool("read_screen", json!({}))), step(|_| words("Gopniya jawab."))]);
    dost.overlay().ask("gopniya sawaal").await;
    dost.answer("Gopniya jawab").await;
    dost.overlay().eval("window.__TAURI__.core.invoke('open_settings')").await.unwrap();
    let settings = dost.settings();
    settings.see("#tiles", "Privacy").await;
    settings.eval("location.hash = 'settings/more'").await.unwrap();
    settings.eval("document.getElementById('report-show').click()").await.unwrap();
    settings.see("#report-note", "op").await;
    let report = settings.eval("document.getElementById('report').value").await.unwrap().to_string();
    assert!(
        report.contains("read_screen done") && report.contains("scale") && !report.to_lowercase().contains("gopniya") && !report.contains("test-key"),
        "{report}"
    );
    dost.close().await;
}

/// Waits for words in the settings, also while their page is closed.
async fn text_of(settings: &Window<'_>, id: &str, words: &str) {
    wait_for(words, 10_000, async || {
        let text = settings.eval(&format!("document.getElementById('{id}').textContent")).await?;
        Ok(text.as_str().is_some_and(|text| text.contains(words)).then_some(()))
    })
    .await;
}

#[tokio::test]
async fn github_answers_without_a_window_and_a_stop_ends_a_late_answer() {
    let (mock, hub) = (Mock::start().await, github::Mock::start().await);
    let settings = json!({ "apiKey": "test-key", "apiBase": mock.url, "githubUrl": hub.url, "language": "hi-IN" });
    let dost = App::launch(env!("CARGO_BIN_EXE_dost"), settings, "practice", json!([])).await;
    dost.overlay().eval(APP).await.unwrap();
    let app = dost.settings();
    app.see("#tiles", "Privacy").await;
    let connect = |token: &str| {
        format!(
            "(() => {{ const f = document.getElementById('github'); f.elements.repo.value = 'asha/shop'; f.elements.token.value = '{token}'; f.requestSubmit(); return true; }})()"
        )
    };
    app.eval(&connect("github_pat_old")).await.unwrap();
    text_of(&app, "github-note", "did not accept the token").await;
    app.eval(&connect(github::TOKEN)).await.unwrap();
    text_of(&app, "github-state", "Connected to asha/shop as asha").await;

    let read = || step(|_| Say::Tool("read_github_issue", json!({ "number": 30, "comments": 2 })));
    mock.plan([read(), step(|v| words(if v.has("Only the release note is left") { "Sirf release note baaki hai." } else { "Pata nahi." }))]);
    dost.overlay().ask("GitHub issue 30 ke latest comments padh ke batao kya pending hai").await;
    dost.answer("Sirf release note baaki hai").await;
    assert_eq!(dost.done().await["opened"], json!([]), "no window of the user changes");
    dost.overlay().see("#source", "Open on GitHub").await;
    dost.overlay().click("#source").await;
    wait_for("the issue in the browser", 5_000, async || Ok((dost.done().await["opened"] == json!([github::ISSUE])).then_some(()))).await;

    // A stop while GitHub still answers: the late answer goes nowhere.
    hub.state().delay_ms = 2000;
    let (calls, asked) = (hub.state().calls.len(), mock.state().bodies.len());
    mock.plan([read(), step(|_| words("Bahut der se."))]);
    dost.overlay().ask("issue 30 phir se padho").await;
    wait_for("the request to GitHub", 10_000, async || Ok((hub.state().calls.len() > calls).then_some(()))).await;
    dost.overlay().click("#talk").await;
    sleep(5000).await;
    assert_eq!(hub.state().calls.len(), calls + 1, "no other request after the stop");
    assert_eq!(mock.state().plan.len(), 1, "the model gets no answer from GitHub");
    assert!(mock.state().bodies.len() > asked);
    hub.state().delay_ms = 0;

    // Without the connection the tool is gone.
    app.eval("(() => { document.getElementById('github-off').click(); return true; })()").await.unwrap();
    text_of(&app, "github-note", "Disconnected").await;
    let calls = hub.state().calls.len();
    mock.plan([step(|_| words("GitHub juda nahi hai."))]);
    let before = mock.state().bodies.len();
    dost.overlay().ask("issue 30 padho").await;
    dost.answer("GitHub juda nahi hai").await;
    assert!(mock.state().bodies[before..].iter().all(|body| !body.contains("\"read_github_issue\"")));
    assert_eq!(hub.state().calls.len(), calls);
    assert!(hub.state().calls.iter().all(|call| ["get_me", "list_issues", "issue_read get", "issue_read get_comments"].contains(&call.as_str())));
    dost.close().await;
}

/// The line under the list of readers, also while its page is closed.
async fn reader_note(settings: &Window<'_>, words: &str) -> String {
    wait_for(words, 10_000, async || {
        let note: Value = settings.eval("document.getElementById('reader-note')?.textContent").await?;
        Ok(note.as_str().filter(|note| note.contains(words)).map(str::to_owned))
    })
    .await
}

fn with_reader(mock: &Mock) -> Value {
    json!({ "apiKey": "test-key", "apiBase": mock.url, "language": "hi-IN", "replyReader": "muril-v2" })
}

#[tokio::test]
async fn the_settings_say_that_a_chosen_reader_does_not_run_and_prism_goes_on() {
    let mock = Mock::start().await;
    let dost = App::launch(env!("CARGO_BIN_EXE_dost"), with_reader(&mock), "practice", json!([])).await;
    dost.overlay().eval("window.__TAURI__.core.invoke('open_settings')").await.unwrap();
    assert!(reader_note(&dost.settings(), "Prism reads your answer alone").await.contains("reply-reader.gguf"));
    mock.plan(mail_plan());
    dost.overlay().ask("asha@example.in ko mail karo ki kal 5 baje milte hain").await;
    dost.overlay().see("#ask p", "Send").await;
    dost.overlay().ask("haan").await;
    dost.answer("आशा को मेल भेज दिया").await;
    dost.close().await;
}

/// It gets the real file, 250 MB: cargo test --release -p dost-app --test app -- --ignored the_real_reader
#[tokio::test]
#[ignore = "needs the internet"]
async fn the_real_reader_comes_by_itself_and_stops_a_no_that_prism_takes_for_a_yes() {
    let mock = Mock::start().await;
    let mut chosen = with_reader(&mock);
    chosen["readerUrl"] = dost_desktop::reply::ADDRESS.into();
    let dost = App::launch(env!("CARGO_BIN_EXE_dost"), chosen, "practice", json!([])).await;
    dost.overlay().eval("window.__TAURI__.core.invoke('open_settings')").await.unwrap();
    let settings = dost.settings();
    reader_note(&settings, "Dost gets this model now").await;
    wait_for("the model", 240_000, async || {
        let note: Value = settings.eval("document.getElementById('reader-note').textContent").await?;
        Ok(note.as_str().is_some_and(|note| note.contains("This model runs")).then_some(()))
    })
    .await;

    mock.plan(mail_plan());
    dost.overlay().ask("asha@example.in ko mail karo ki kal 5 baje milte hain").await;
    dost.overlay().see("#ask p", "Send").await;
    // The stand-in for Prism finds the "haan" and is sure of a yes.
    dost.overlay().ask("haan nahi nahi, mat bhejo").await;
    dost.overlay().gone("#ask").await;
    assert_eq!(dost.done().await["sent"], json!([]));
    mock.plan(mail_plan());
    dost.overlay().ask("asha@example.in ko mail karo ki kal 5 baje milte hain").await;
    dost.overlay().see("#ask p", "Send").await;
    dost.overlay().ask("haan").await;
    dost.answer("आशा को मेल भेज दिया").await;
    assert_eq!(dost.done().await["sent"].as_array().unwrap().len(), 1);
    dost.close().await;
}

#[tokio::test]
async fn a_linkedin_draft_goes_out_only_after_a_yes_to_the_whole_post() {
    let (mock, hub) = (Mock::start().await, linkedin::Mock::start().await);
    let settings = json!({ "apiKey": "test-key", "apiBase": mock.url, "linkedinUrl": hub.url, "language": "hi-IN" });
    let dost = App::launch(env!("CARGO_BIN_EXE_dost"), settings, "practice", json!([])).await;
    dost.overlay().eval(APP).await.unwrap();
    let app = dost.settings();
    app.see("#tiles", "Privacy").await;
    let press = async |id: &str| app.eval(&format!("(() => {{ document.getElementById('{id}').click(); return true; }})()")).await.unwrap();

    // Without an account: a draft from the page, with a warning for the number that nobody gave.
    app.eval("location.hash = 'work'").await.unwrap();
    let write = |wish: &str| {
        format!("(() => {{ document.getElementById('post-wish').value = '{wish}'; document.getElementById('post-write').requestSubmit(); return true; }})()")
    };
    app.eval(&write("aaj ka demo")).await.unwrap();
    text_of(&app, "post-check", "Check this: https://dost.example/demo, 500").await;
    app.see("#post-account", "connect your account").await;
    assert_eq!(app.eval("document.getElementById('post-look').disabled").await.unwrap(), true);

    // The account, and a picture from the user.
    let connect = format!(
        "(() => {{ const f = document.getElementById('linkedin-form'); f.elements.token.value = '{}'; f.requestSubmit(); return true; }})()",
        linkedin::TOKEN
    );
    app.eval(&connect).await.unwrap();
    text_of(&app, "linkedin-state", "Connected as Asha Rao").await;
    let picture = "(async () => {
        const canvas = new OffscreenCanvas(60, 40);
        canvas.getContext('2d').fillRect(0, 0, 60, 40);
        const files = new DataTransfer();
        files.items.add(new File([await canvas.convertToBlob({ type: 'image/png' })], 'mera demo.png', { type: 'image/png' }));
        const input = document.getElementById('post-file');
        input.files = files.files;
        input.dispatchEvent(new Event('change'));
        return true;
    })()";
    app.eval(picture).await.unwrap();
    app.see("#post-chip", "mera demo.jpg").await;
    app.see("#post-media img", "").await;

    // The user looks at the whole post, and goes back.
    press("post-look").await;
    app.see("#post-last", "Asha Rao").await;
    app.see("#post-last", "500 log aaye").await;
    app.see("#post-last", "mera demo.jpg").await;
    app.eval("(() => { document.querySelector('#post-last .key:not(.go)').click(); return true; })()").await.unwrap();
    assert_eq!(hub.attempts(), 0);

    // By voice: Dost shortens it, and "nahi" at the question posts nothing.
    mock.plan([
        step(|_| Say::Tool("linkedin_draft", json!({}))),
        step(|v| Say::Tool("linkedin_draft", json!({ "text": if v.has("500 log aaye") { "Dost ka demo ho gaya. #Dost" } else { "?" } }))),
        step(|v| if v.has("NOTHING is on LinkedIn") { Say::Tool("linkedin_post", json!({})) } else { words("Kuch galat hai.") }),
        step(|v| words(if v.has("said no") { "Theek hai, post nahi kiya." } else { "Post ho gaya." })),
    ]);
    dost.overlay().ask("LinkedIn post chhota karo aur post kar do").await;
    let question = dost.overlay().see("#ask p", "Dost ka demo ho gaya. #Dost").await;
    assert!(question.contains("As Asha Rao, for everyone, with the picture \"mera demo.jpg\""), "{question}");
    dost.overlay().click("#no").await;
    dost.answer("Theek hai, post nahi kiya").await;
    assert_eq!((hub.attempts(), hub.state().posts.len()), (0, 0));

    // The last button. LinkedIn takes the post, and its answer gets lost.
    wait_for(
        "the new text",
        5_000,
        async || Ok((app.eval("document.getElementById('post-text').value").await? == "Dost ka demo ho gaya. #Dost").then_some(())),
    )
    .await;
    hub.state().answer = linkedin::Answer::LostAfterPost;
    press("post-look").await;
    app.see("#post-last .words", "Dost ka demo ho gaya. #Dost").await;
    app.eval("(() => { document.querySelector('#post-last .go').click(); return true; })()").await.unwrap();
    app.see("#post-problem", "Nobody knows if the post is on LinkedIn").await;
    app.gone("#post-look").await;

    // Asked again by voice, Dost does not post it a second time.
    mock.plan([
        step(|_| Say::Tool("linkedin_post", json!({}))),
        step(|v| words(if v.has("Look at your profile") { "Pehle apna profile dekho." } else { "Post ho gaya." })),
    ]);
    dost.overlay().ask("LinkedIn par phir se post karo").await;
    dost.answer("Pehle apna profile dekho").await;
    press("post-there").await;
    app.see("#post-done", "You found it on LinkedIn").await;
    app.see("#post-past", "Dost ka demo ho gaya").await;
    assert_eq!((hub.attempts(), hub.state().posts.len()), (1, 1));
    assert!(hub.state().posts[0]["content"]["media"]["id"] == "urn:li:image:C1");
    dost.close().await;
}

/// The state of the only job, as the app window gets it. After this the window itself gets no news any more.
async fn job(app: &Window<'_>) -> Value {
    let look = "new Promise((done) => { const c = new window.__TAURI__.core.Channel(); c.onmessage = (all) => done(all[0] ?? null); window.__TAURI__.core.invoke('job_watch', { channel: c }); })";
    app.eval(look).await.unwrap_or_default()
}

async fn ask_job(app: &Window<'_>, change: Value) -> Value {
    app.eval(&format!("window.__TAURI__.core.invoke('job', {{ value: {change} }})")).await.unwrap()
}

#[tokio::test]
async fn a_job_in_the_background_ends_with_a_real_pdf_and_one_card() {
    let mock = Mock::start().await;
    let settings = json!({ "apiKey": "test-key", "apiBase": mock.url, "language": "hi-IN", "jobWorker": "practice" });
    let dost = App::launch(env!("CARGO_BIN_EXE_dost"), settings, "practice", json!([])).await;
    let overlay = dost.overlay();
    overlay.eval(APP).await.unwrap();
    let app = dost.settings();
    app.see("#tiles", "Privacy").await;

    // It is off until the user turns it on. Without it the model has no tool for it.
    mock.plan([step(|_| words("Yeh nahi ho sakta."))]);
    overlay.ask("Teen laptop compare karke PDF bana do").await;
    dost.answer("Yeh nahi ho sakta").await;
    assert!(!mock.state().bodies.join("").contains("background_report"));
    app.eval("location.hash = 'work'").await.unwrap();
    app.see("#job-off", "never more than ₹10").await;
    app.click("#job-turn-on").await;
    app.see("#job-price", "A job stops at ₹10").await;

    mock.plan([
        step(|_| Say::Tool("background_report", json!({ "request": "Teen laptop ₹80,000 se kam, daam aur source ke saath, PDF" }))),
        step(|v| words(if v.has("NO result yet") { "Kaam shuru kar diya." } else { "PDF taiyaar hai." })),
    ]);
    overlay.ask("Teen laptop compare karke PDF bana do").await;
    dost.answer("Kaam shuru kar diya").await;
    app.see("#job-list [data-stage=working]", "Teen laptop").await;
    // The user goes on with something else in the meantime.
    mock.plan([step(|_| words("Dilli mein hawa kharab hai."))]);
    overlay.ask("Dilli ki hawa kaisi hai").await;
    dost.answer("Dilli mein hawa kharab hai").await;

    overlay.see_within("#job h2", "Your PDF is ready", 40_000).await;
    overlay.see("#job p", "Dost could not verify 1 price").await;
    app.see("#job-list [data-stage=done]", "Practice three laptops अभ्यास.pdf").await;
    let id = app.eval("document.querySelector('#job-list li').dataset.id").await.unwrap();
    let file = ask_job(&app, json!({ "do": "open", "id": id })).await;
    let pdf = std::fs::read(file.as_str().unwrap()).unwrap();
    // A real one from WebView2 has its letters inside, so it is much larger than an empty page.
    assert!(pdf.starts_with(b"%PDF-") && pdf.len() > 15_000, "{} bytes", pdf.len());
    overlay.click("#job-close").await;
    overlay.gone("#job").await;

    // A cancel, and nothing comes after it.
    ask_job(&app, json!({ "do": "start", "request": "Phones", "facts": "" })).await;
    app.see("#job-list [data-stage=working]", "Phones").await;
    app.click("#job-list [data-stage=working] button").await;
    app.see("#job-list [data-stage=stopped]", "You stopped it").await;
    sleep(2500).await;
    overlay.gone("#job").await;
    assert_eq!(std::fs::read_dir(std::path::Path::new(file.as_str().unwrap()).parent().unwrap()).unwrap().count(), 1);
    dost.close().await;
}

/// Opens the settings and links this Dost. Without a code it is the first device.
async fn link(dost: &App, server: &str, name: &str, code: &str) {
    dost.overlay().eval(APP).await.unwrap();
    let app = dost.settings();
    app.see("#tiles", "Privacy").await;
    app.eval("location.hash = 'settings/more'").await.unwrap();
    app.see("#link-form button", "Begin with this device").await;
    let fields = json!({ "name": name, "server": server, "code": code });
    app.eval(&format!("(() => {{ const f = document.getElementById('link-form'); for (const [k, v] of Object.entries({fields})) f.elements[k].value = v; f.requestSubmit(); }})()"))
        .await
        .unwrap();
    app.see("#linked-state", &format!("{name} is linked.")).await;
}

#[tokio::test]
async fn two_devices_share_a_chat_a_reminder_and_the_state_of_a_task() {
    let (mock, server) = (Mock::start().await, sync::Server::start().await);
    let bill = json!([{ "id": "bill", "task": "Bijli ka bill bharna", "at": 1000, "remind": true }]);
    let (pc, phone) = tokio::join!(start(&mock, bill), start(&mock, json!([])));
    pc.overlay().see("#ask", "Bijli ka bill bharna").await;
    link(&pc, &server.url, "Asha laptop", "").await;
    pc.settings().click("#device-code").await;
    let code = pc.settings().see("#code strong", "-").await;
    link(&phone, &server.url, "Asha phone", &code).await;
    pc.settings().see("#device-list", "Asha phone").await;
    phone.settings().see("#device-list", "Asha laptop").await;

    // The same reminder is open on both. The user closes it on the phone, one time.
    phone.overlay().see_within("#ask", "Bijli ka bill bharna", 30_000).await;
    phone.overlay().click("#yes").await;
    pc.overlay().gone("#ask").await;
    pc.overlay().gone("#later").await;

    // A chat begins on the laptop and goes on at the phone, with everything that was said.
    let say = |text: &str| format!("(() => {{ document.getElementById('message').value = '{text}'; document.getElementById('composer').requestSubmit(); }})()");
    for dost in [&pc, &phone] {
        dost.settings().eval("location.hash = 'chat'").await.unwrap();
    }
    mock.plan([step(|_| words("November theek hai."))]);
    pc.settings().eval(&say("Jaipur kab jaun")).await.unwrap();
    pc.settings().see("#lines .assistant", "November theek hai").await;
    phone.settings().see("#chats", "Jaipur kab jaun").await;
    phone.settings().click("#chats .open").await;
    phone.settings().see("#lines .assistant", "November theek hai").await;
    mock.plan([step(|_| words("Hotel Hawa Mahal ke paas lo."))]);
    phone.settings().eval(&say("Aur hotel")).await.unwrap();
    phone.settings().see("#lines > :last-child", "Hawa Mahal ke paas").await;
    pc.settings().see("#lines > :last-child", "Hawa Mahal ke paas").await;
    // The model of the phone knew what the laptop had talked about.
    let sent = mock.state().bodies.iter().rfind(|body| body.contains("Aur hotel")).cloned().unwrap();
    assert!(sent.contains("Jaipur kab jaun") && sent.contains("November theek hai"), "{sent}");
    assert_eq!(pc.settings().eval("document.querySelectorAll('#lines > *').length").await.unwrap(), 4);

    // The phone sees that the laptop asks, and nothing more. The yes belongs to the laptop.
    phone.settings().eval("location.hash = 'home'").await.unwrap();
    mock.plan(mail_plan());
    pc.overlay().ask("asha@example.in ko mail karo").await;
    pc.overlay().see("#ask p", "Send").await;
    phone.settings().see("#elsewhere [data-state=asks]", "asha@example.in ko mail karo").await;
    phone.overlay().gone("#ask").await;
    pc.overlay().click("#no").await;
    phone.settings().see("#elsewhere [data-state=ended]", "asha@example.in ko mail karo").await;
    assert_eq!((pc.done().await["sent"].clone(), phone.done().await["sent"].clone()), (json!([]), json!([])));
    assert!(!server.state().seen.contains("Jaipur"));

    // The laptop unlinks the phone. What came from the laptop goes away there, and stays here.
    pc.settings().eval("location.hash = 'settings/more'").await.unwrap();
    for _ in 0..2 {
        pc.settings().click("#device-list button").await;
    }
    phone.settings().eval("location.hash = 'settings/more'").await.unwrap();
    phone.settings().see("#link-form button", "Begin with this device").await;
    assert_eq!(phone.settings().eval("document.querySelectorAll('#chats .open').length").await.unwrap(), 0);
    assert_eq!(pc.settings().eval("document.querySelectorAll('#chats .open').length").await.unwrap(), 1);
    tokio::join!(pc.close(), phone.close());
}

/// A job with the real models and the real web. It costs some paise, so it runs only when somebody asks for it:
/// JOB_WORKER=dost SARVAM_API_KEY=... cargo test -p dost-app --test app a_real_job -- --ignored --nocapture
#[tokio::test]
#[ignore = "uses credits"]
async fn a_real_job() {
    let from = |name: &str, usual: &str| std::env::var(name).ok().filter(|value| !value.is_empty()).unwrap_or_else(|| usual.into());
    let worker = from("JOB_WORKER", "dost");
    let request = from("JOB", "Compare three laptops under ₹80,000 and make me a PDF with prices and sources.");
    let settings = json!({ "apiKey": from("SARVAM_API_KEY", ""), "backgroundJobs": true, "jobWorker": worker });
    let dost = App::launch(env!("CARGO_BIN_EXE_dost"), settings, "practice", json!([])).await;
    dost.overlay().eval(APP).await.unwrap();
    let app = dost.settings();
    app.see("#tiles", "Privacy").await;
    let started = std::time::Instant::now();
    ask_job(&app, json!({ "do": "start", "request": request, "facts": "" })).await;
    let mut step = Value::Null;
    let ended = wait_for("the end", 16 * 60_000, async || {
        let job = job(&app).await;
        if job["step"] != step {
            step = job["step"].clone();
            println!("{:>4} s  ₹{:.3}  {}", started.elapsed().as_secs(), job["spent"].as_f64().unwrap_or_default(), step.as_str().unwrap_or_default());
        }
        sleep(300).await;
        Ok(["done", "failed"].contains(&job["stage"].as_str().unwrap_or_default()).then_some(job))
    })
    .await;
    println!("{ended:#}");
    if ended["stage"] == "done" {
        let file = ask_job(&app, json!({ "do": "open", "id": ended["id"] })).await;
        std::fs::copy(file.as_str().unwrap(), from("JOB_OUT", "job.pdf")).unwrap();
    }
    dost.close().await;
    assert_eq!(ended["stage"], "done");
}
