use std::{cell::RefCell, rc::Rc};

use dost_core::{
    Error,
    agent::prompt,
    languages::speech_language,
    sarvam::{
        chat, decide,
        http::{Reply, post_with},
        look,
        stt::{self, Conversation, Heard, protocol, stt_url},
        translate,
        tts::{self, PcmBlocks, speakable},
    },
    settings::{GLM, Habits, SARVAM_105B, Settings},
};
use futures_util::{StreamExt, stream};
use serde_json::json;

fn settings() -> Settings {
    Settings { api_key: "k".into(), ..Settings::default() }
}

#[tokio::test]
async fn http_retries_when_sarvam_is_busy_and_respects_retry_after() {
    let mut answers = vec![Reply::new(200, r#"{"ok":1}"#), Reply::new(503, "{}"), Reply::new(429, "{}").after(2.0)];
    let mut waits = vec![];
    let reply = post_with(&settings(), async || Ok(answers.pop().unwrap()), async |time| waits.push(time.as_millis())).await.unwrap();
    assert_eq!(reply.json::<serde_json::Value>().await.unwrap()["ok"], 1);
    assert_eq!(waits, [2000, 800]);
}

#[tokio::test]
async fn http_does_not_retry_when_credits_are_finished_and_says_so_plainly() {
    let mut calls = 0;
    let send = async || {
        calls += 1;
        Ok(Reply::new(402, r#"{"error":{"message":"raw","request_id":"r1"}}"#))
    };
    let Err(Error::Sarvam { status, message, request_id }) = post_with(&settings(), send, async |_| {}).await else { panic!("it must fail") };
    assert_eq!((status, request_id.as_deref()), (402, Some("r1")));
    assert!(message.contains("no credits"));
    assert_eq!(calls, 1);
}

#[tokio::test]
async fn http_tries_a_dead_connection_two_more_times() {
    let mut answers = vec![Ok(Reply::new(200, "{}")), Err(Error::new("dead"))];
    assert!(post_with(&settings(), async || answers.pop().unwrap(), async |_| {}).await.is_ok());
    let mut calls = 0;
    let send = async || {
        calls += 1;
        Err(Error::new("no network"))
    };
    assert!(post_with(&settings(), send, async |_| {}).await.is_err());
    assert_eq!(calls, 3);
}

#[tokio::test]
async fn a_server_that_never_answers_does_not_hold_the_user() {
    let error = dost_core::within(10, std::future::pending::<dost_core::Result<()>>()).await.unwrap_err();
    assert!(error.to_string().contains("in time"));
}

#[tokio::test]
async fn http_asks_for_a_key_before_it_sends_anything() {
    let error = post_with(&Settings::default(), async || panic!("it must not send"), async |_| {}).await.err().unwrap();
    assert!(error.to_string().contains("API key"));
}

type End = tokio::sync::oneshot::Receiver<dost_core::Result<()>>;

fn listen() -> (Conversation, End, Rc<RefCell<Vec<Heard>>>) {
    let heard = Rc::new(RefCell::new(vec![]));
    let log = heard.clone();
    let (conversation, opened) = Conversation::new(Rc::new(move |h| log.borrow_mut().push(h)));
    (conversation, opened, heard)
}

#[tokio::test]
async fn stt_the_key_is_in_the_subprotocol_and_not_in_the_address() {
    assert_eq!(stt_url(&settings()).unwrap().scheme(), "wss");
    let secret = Settings { api_key: "secret".into(), ..settings() };
    assert!(!stt_url(&secret).unwrap().as_str().contains("secret"));
    assert_eq!(protocol(&settings()), "api-subscription-key.k");

    // Elder mode waits longer for the end of a sentence.
    let elder = Settings { elder: true, ..settings() };
    let silence = |settings: &Settings| stt_url(settings).unwrap().query_pairs().find(|(name, _)| name == "silence_duration_ms").unwrap().1.into_owned();
    assert_eq!((silence(&settings()), silence(&elder)), ("700".to_owned(), "1400".to_owned()));

    let (mut conversation, opened, heard) = listen();
    conversation.message(r#"{"event":"session.begin","request_id":"r"}"#);
    opened.await.unwrap().unwrap();
    conversation.message(r#"{"event":"transcript.final","text":" गाना चलाओ ","language":"hi-IN"}"#);
    conversation.message(r#"{"event":"transcript.final","text":"  "}"#);
    assert_eq!(*heard.borrow(), [Heard::Final { text: "गाना चलाओ".into(), language: Some("hi-IN".into()) }]);
}

#[tokio::test]
async fn stt_a_refused_key_is_reported_as_an_error() {
    let (mut conversation, opened, heard) = listen();
    conversation.message(r#"{"event":"error","is_fatal":true,"message":"bad key"}"#);
    conversation.closed(1003, "");
    assert_eq!(opened.await.unwrap(), Err(Error::new("bad key")));
    assert!(heard.borrow().is_empty());
}

#[tokio::test]
async fn tts_samples_survive_chunks_that_split_them() {
    let chunks = [vec![1, 0, 2], vec![0], vec![3, 0, 4, 0]].map(Ok);
    let mut blocks = PcmBlocks::new(stream::iter(chunks).boxed_local());
    let mut out = vec![];
    while let Some(block) = blocks.next().await.unwrap() {
        out.extend(block.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b)));
    }
    assert_eq!(out, [1, 2, 3, 4]);
}

#[tokio::test(start_paused = true)]
async fn tts_a_voice_that_stops_in_the_middle_is_given_up() {
    let chunks = stream::iter([Ok(vec![1, 0])]).chain(stream::pending());
    let mut blocks = PcmBlocks::new(chunks.boxed_local());
    assert_eq!(blocks.next().await.unwrap(), Some(vec![1, 0]));
    assert!(blocks.next().await.unwrap_err().to_string().contains("in time"));
}

#[test]
fn tts_text_is_cleaned_before_it_is_read_out() {
    assert_eq!(speakable("**Done.** See [the page](https://a.in/b)\n- one https://x.in"), "Done. See the page one");
}

#[test]
fn languages_the_script_picks_the_voice_language() {
    assert_eq!(speech_language("வணக்கம் bro", "hi-IN"), Some("ta-IN"));
    assert_eq!(speech_language("नमस्कार", "mr-IN"), Some("mr-IN"));
    assert_eq!(speech_language("Ho gaya", "hi-IN"), Some("en-IN"));
    assert_eq!(speech_language("شکریہ", "hi-IN"), None);
}

#[test]
fn a_step_after_a_problem_thinks_one_level_longer() {
    for (model, chosen, normal, harder) in [
        (SARVAM_105B, "none", None, "low"),
        (SARVAM_105B, "low", Some("low"), "medium"),
        (SARVAM_105B, "medium", Some("medium"), "high"),
        (SARVAM_105B, "high", Some("high"), "high"),
        (SARVAM_105B, "", Some("low"), "medium"),
        // GLM knows only low, high and max.
        (GLM, "none", Some("low"), "low"),
        (GLM, "low", Some("low"), "high"),
        (GLM, "medium", Some("high"), "high"),
        (GLM, "high", Some("high"), "high"),
    ] {
        let settings = Settings { chat_model: model.into(), reasoning: chosen.into(), ..settings() };
        assert_eq!((settings.effort(false), settings.effort(true)), (normal, Some(harder)), "{model} {chosen}");
    }
    assert_eq!(Settings::default().chat_model, SARVAM_105B);
}

#[test]
fn settings_without_the_new_switches_get_the_defaults_and_a_choice_stays() {
    let read = |text: &str| Settings::from_saved(serde_json::from_str(text).unwrap());
    let old = read("{}");
    assert!(!old.planning && old.memory && old.reasoning == "low");
    assert!(!read(r#"{ "memory": false }"#).memory);
    let chosen = read(r#"{ "planning": true, "reasoning": "medium" }"#);
    assert!(chosen.planning && chosen.reasoning == "medium");
    // The two are independent.
    assert!(!read(r#"{ "reasoning": "high" }"#).planning);
}

#[test]
fn each_habit_brings_its_own_rule_and_none_leaves_the_prompt_alone() {
    let off = Habits { notepad: false, think_harder: false, checklist: false, step_budget: false, verify: false };
    assert_eq!(prompt::habits(off), "");
    assert!(prompt::habits(Habits { notepad: true, ..off }).contains("use note"));
    assert!(prompt::habits(Habits { checklist: true, ..off }).contains("checklist first"));
    assert!(prompt::habits(Habits { step_budget: true, ..off }).contains("another safe one"));
}

#[tokio::test]
async fn a_model_that_is_off_gets_no_request() {
    // Nothing answers at this address, so a request would give another error.
    let on = Settings { api_base: "http://127.0.0.1:9".into(), ..settings() };
    let off = Settings { speech_input: false, spoken_replies: false, pictures: false, translation: false, risk_check: false, tasks: false, ..on };
    let signal = Default::default();
    let request = chat::ChatRequest { messages: vec![], tools: &json!([]), signal: &signal, think: chat::Think::Usual, picture: None, several: false };
    let errors = [
        chat::chat(&off, request, "").await.err(),
        decide::decide(&off, json!({}), json!({})).await.err(),
        look::look(&off, "", "").await.err(),
        translate::translate(&off, "Yes?", "hi-IN").await.err(),
        tts::open_speech(&off, "ok", "hi-IN").await.err(),
        stt::open_stt(&off, Rc::new(|_| {})).await.err(),
    ];
    for error in errors {
        let error = error.unwrap().to_string();
        assert!(error.contains("off in Dost settings"), "{error}");
    }
}

#[test]
fn a_list_of_things_keeps_only_the_ones_with_a_name_and_a_place() {
    let answer = r#"```json
{"shows": " A menu. ", "things": [{"name": "green\n PLAY button", "box_2d": [400, 354, 500, 416]}, {"name": "", "box_2d": [1, 2, 3, 4]}, {"name": "pig", "box_2d": null}]}
```"#;
    let (shows, things) = look::read_list(answer).unwrap();
    assert_eq!((shows.as_str(), things.len(), things[0].words.as_str(), things[0].left), ("A menu.", 1, "green PLAY button", 0.354));
    let (_, things) =
        look::read_list(r#"{"shows":"A level","things":[["red flag",400,354,500,416],["blue wheel",[1,2,3,4]],["half",1,2],["",1,2,3,4]]}"#).unwrap();
    assert_eq!(things.iter().map(|t| (t.words.as_str(), t.left)).collect::<Vec<_>>(), [("red flag", 0.354), ("blue wheel", 0.002)]);
    assert!(look::read_list("{\"shows\": \"A menu").is_none() && look::read_list("I see a pig.").is_none());
}

#[test]
fn a_place_in_a_picture_is_read_and_nonsense_is_not_a_place() {
    let spot = look::read_spot("```json\n{\"box_2d\": [400, 354, 500, 416], \"words\": \" PLAY \"}\n```").unwrap();
    assert_eq!((spot.left, spot.top, spot.right, spot.bottom, spot.words.as_str()), (0.354, 0.4, 0.416, 0.5, "PLAY"));
    for bad in ["{\"box_2d\": null}", "It is not there.", "}{", "{\"box_2d\": [1, 2, 3]}", "{\"box_2d\": [500, 0, 400, 10]}", "{\"box_2d\": [0, 0, 10, 4000]}"]
    {
        assert_eq!(look::read_spot(bad), None, "{bad}");
    }
}

#[test]
fn a_stream_can_break_anywhere() {
    use dost_core::sarvam::chat::Pieces;
    let all = "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"hm\"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"नमस्ते \"}}]}\n\n\
               data: {\"choices\":[{\"delta\":{\"content\":\"dost\"}}]}\n\ndata: {\"choices\":[],\"usage\":{\"prompt_tokens\":18}}\n\ndata: [DONE]\n\n";
    for size in [1, 2, 7, 1000] {
        let mut pieces = Pieces::default();
        let words: String = all.as_bytes().chunks(size).map(|chunk| pieces.read(chunk).unwrap()).collect();
        assert_eq!((words.as_str(), &pieces.usage["prompt_tokens"]), ("नमस्ते dost", &serde_json::json!(18)), "{size}");
    }
    assert!(Pieces::default().read(b"data: {\"error\":{\"message\":\"busy\"}}\n").is_err());
}

#[test]
fn a_long_chat_loses_its_oldest_part_and_starts_with_the_user() {
    use dost_core::sarvam::chat::{Line, newest};
    let line = |role: &str, letters: usize| Line { role: role.into(), content: "a".repeat(letters), ..Line::default() };
    let short = [line("user", 5), line("assistant", 5), line("user", 5)];
    assert_eq!(newest(&short).len(), 3);
    let long = [line("user", 50_000), line("assistant", 20_000), line("user", 5), line("assistant", 5), line("user", 5)];
    assert_eq!(newest(&long).len(), 3);
    assert_eq!(newest(&[line("user", 5), line("assistant", 5), line("user", 90_000)]).len(), 1);
    assert!(newest(&[]).is_empty());
}
