//! Everything together on Windows: the real app, the real driver and Microsoft Edge. Only Sarvam is an imitation.
#![cfg(windows)]
use std::time::Instant;

use dost_testkit::{
    Page,
    app::App,
    browser::Edge,
    pages::Site,
    sarvam::{Mock, Say, step, words},
    sleep,
};
use serde_json::json;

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
    mock.hear("Asha ko mail karo ki kal 5 baje milte hain");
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
