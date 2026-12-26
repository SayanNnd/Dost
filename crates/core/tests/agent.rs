use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
};

use dost_core::{
    Error, LocalBoxFuture, Result, Signal,
    agent::{
        run::{Agent, Chat, Gate, Message, Verdict, close_open_calls, for_model, trim},
        tool::{Args, Output, Tool},
    },
    sarvam::chat::{ChatReply, ChatRequest},
};
use serde_json::{Value, json};

struct Script(RefCell<VecDeque<Value>>, Option<Signal>);

impl Chat for Script {
    fn chat<'a>(&'a self, _: ChatRequest<'a>) -> LocalBoxFuture<'a, Result<ChatReply>> {
        if let Some(signal) = &self.1 {
            signal.cancel();
        }
        let next = self.0.borrow_mut().pop_front().expect("the script has an answer");
        Box::pin(async { Ok(serde_json::from_value(next).unwrap()) })
    }
}

fn script(answers: impl IntoIterator<Item = Value>) -> Script {
    Script(RefCell::new(answers.into_iter().collect()), None)
}

fn raw(name: &str, arguments: &str) -> Value {
    json!({ "message": { "content": "", "tool_calls": [{ "id": "c1", "type": "function", "function": { "name": name, "arguments": arguments } }] } })
}

fn call(name: &str) -> Value {
    raw(name, "{}")
}

fn say(text: &str) -> Value {
    json!({ "message": { "content": text }, "finish_reason": "stop" })
}

fn tool(name: &'static str, required: &'static [&'static str], run: impl Fn() -> Result<Output> + 'static) -> Tool {
    Tool::new(name, "", json!({}), required, move |_| std::future::ready(run()))
}

fn never(name: &'static str, required: &'static [&'static str]) -> Tool {
    tool(name, required, || panic!("this tool must not run"))
}

async fn run(messages: &mut Vec<Message>, tools: &[Tool], chat: &Script, gate: Option<&dyn Gate>) -> Result<String> {
    let signal = chat.1.clone().unwrap_or_default();
    Agent { tools, chat, gate, on_step: &|_| {}, signal: &signal, planner: None }.run(messages).await
}

fn roles(messages: &[Message]) -> Vec<&str> {
    messages.iter().map(Message::role).collect()
}

fn results(messages: &[Message]) -> Vec<&str> {
    messages.iter().filter_map(|m| if let Message::Tool { content, .. } = m { Some(content.as_str()) } else { None }).collect()
}

#[tokio::test]
async fn runs_a_tool_shows_the_result_to_the_model_and_returns_the_answer() {
    let mut messages = vec![Message::User("hi".into())];
    let text = run(&mut messages, &[tool("look", &[], || Ok(Output::view("a page")))], &script([call("look"), say(" Done. ")]), None).await;
    assert_eq!(text.unwrap(), "Done.");
    assert_eq!(roles(&messages), ["user", "assistant", "tool", "assistant"]);
    assert_eq!(results(&messages), ["a page"]);
}

#[tokio::test]
async fn tool_problems_go_back_to_the_model_as_text() {
    let mut messages = vec![];
    let tools = [tool("boom", &[], || Err(Error::new("no page"))), never("need", &["url"])];
    run(&mut messages, &tools, &script([call("nothing"), raw("boom", "{oops"), call("boom"), call("need"), say("ok")]), None).await.unwrap();
    let results = results(&messages);
    assert!(results[0].contains("no tool named nothing"));
    assert!(results[1].contains("not valid JSON"));
    assert_eq!(results[2], "Failed: no page");
    assert_eq!(results[3], "Missing: url.");
}

#[tokio::test]
async fn a_refused_action_does_not_run() {
    struct No;
    impl Gate for No {
        fn check<'a>(&'a self, _: &'a Tool, _: &'a Args) -> LocalBoxFuture<'a, Result<Verdict>> {
            Box::pin(async { Ok(Verdict::Refused("User said no.".into())) })
        }
    }
    let mut messages = vec![];
    run(&mut messages, &[never("send", &[])], &script([call("send"), say("ok")]), Some(&No)).await.unwrap();
    assert_eq!(results(&messages), ["Not done. User said no."]);
}

#[tokio::test]
async fn stops_repeating_the_same_action() {
    let runs = std::rc::Rc::new(Cell::new(0));
    let count = runs.clone();
    let click = tool("click", &[], move || {
        count.set(count.get() + 1);
        Ok(Output::default())
    });
    let same = || raw("click", r#"{"ref":1}"#);
    run(&mut vec![], &[click], &script([same(), same(), same(), same(), say("stuck")]), None).await.unwrap();
    assert_eq!(runs.get(), 3);
}

#[tokio::test]
async fn an_abort_stops_the_run_before_the_next_action() {
    let chat = Script(RefCell::new([call("click")].into()), Some(Signal::new()));
    assert_eq!(run(&mut vec![], &[never("click", &[])], &chat, None).await, Err(Error::Aborted));
}

#[test]
fn only_the_newest_screen_view_is_sent() {
    let view = |content: &str| Message::Tool { id: "x".into(), content: content.into(), view: true };
    let messages = [view("Clicked.\nold page"), view("new page")];
    let sent = serde_json::to_value(for_model(&messages)).unwrap();
    assert_eq!(sent[0]["content"], "Clicked. (old screen view removed)");
    assert_eq!(sent[1]["content"], "new page");
    assert!(sent.as_array().unwrap().iter().all(|m| m.get("view").is_none()));
}

#[test]
fn history_is_cut_only_before_a_user_message_and_has_no_open_calls() {
    let calls = |id: &str| serde_json::from_value(json!([{ "id": id }])).unwrap();
    let mut long = vec![Message::System(String::new())];
    for i in 0..40 {
        long.push(Message::User(i.to_string()));
        long.push(Message::Assistant { content: String::new(), calls: calls(&i.to_string()) });
        long.push(Message::Tool { id: i.to_string(), content: String::new(), view: false });
    }
    trim(&mut long);
    assert!(long.len() <= 60 && long.len() > 50);
    assert_eq!(roles(&long)[..2], ["system", "user"]);
    assert_eq!(long.last().unwrap().role(), "tool");

    let mut open = vec![Message::Assistant { content: String::new(), calls: calls("x") }, Message::User("stop".into())];
    close_open_calls(&mut open);
    assert_eq!(roles(&open), ["assistant", "tool", "user"]);
}

/// A page of some screens. The tool scrolls through them, and the output says how often it ran.
fn page(screens: i32) -> (Tool, std::rc::Rc<Cell<usize>>) {
    let runs = std::rc::Rc::new(Cell::new(0));
    let (count, at) = (runs.clone(), Cell::new(0));
    let scroll = Tool::new("scroll", "", json!({}), &[], move |args| {
        count.set(count.get() + 1);
        at.set((at.get() + if args["direction"] == "up" { -1 } else { 1 }).clamp(0, screens - 1));
        std::future::ready(Ok(Output::view(format!("Scrolled.\n\nscreen {}", at.get()))))
    });
    (scroll, runs)
}

fn scroll(direction: &str) -> Value {
    raw("scroll", &json!({ "direction": direction }).to_string())
}

#[tokio::test]
async fn scrolling_up_and_down_without_progress_gets_a_hint_and_then_ends() {
    // One page that does not move, and one with three screens.
    for screens in [1, 3] {
        let (tool, runs) = page(screens);
        let mut messages = vec![];
        let answers = (0..25).map(|i| scroll(if i % 2 == 0 { "down" } else { "up" }));
        let text = run(&mut messages, &[tool], &script(answers), None).await.unwrap();
        assert!(text.contains("not done"), "{text}");
        assert!(runs.get() < 10, "{}", runs.get());
        assert!(results(&messages).iter().any(|r| r.contains("nothing new")));
        assert_eq!(roles(&messages).last(), Some(&"assistant"));
    }
}

#[tokio::test]
async fn a_long_page_and_a_step_back_are_no_problem() {
    let (tool, runs) = page(15);
    let down = (0..12).map(|_| scroll("down"));
    let mut messages = vec![];
    let answers = down.chain([scroll("up"), scroll("down"), say("found")]);
    assert_eq!(run(&mut messages, &[tool], &script(answers), None).await.unwrap(), "found");
    assert_eq!(runs.get(), 14);
    assert!(results(&messages).iter().all(|r| !r.contains("nothing new")));
}
