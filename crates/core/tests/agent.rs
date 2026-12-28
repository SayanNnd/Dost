use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
};

use dost_core::{
    Error, LocalBoxFuture, Result, Signal,
    agent::{
        checklist::Checklist,
        run::{Agent, Chat, Gate, Message, Verdict, close_open_calls, for_model, trim},
        safety::Decide,
        sums::calculate,
        tool::{Args, Output, Tool, note},
    },
    sarvam::chat::{ChatReply, ChatRequest, Think},
    settings::Habits,
};
use serde_json::{Value, json};

/// The answers of the model, a signal that it cancels, and for each request: did it have to think longer?
struct Script(RefCell<VecDeque<Value>>, Option<Signal>, RefCell<Vec<bool>>);

impl Chat for Script {
    fn chat<'a>(&'a self, request: ChatRequest<'a>) -> LocalBoxFuture<'a, Result<ChatReply>> {
        self.2.borrow_mut().push(request.think == Think::Longer);
        if let Some(signal) = &self.1 {
            signal.cancel();
        }
        let next = self.0.borrow_mut().pop_front().expect("the script has an answer");
        Box::pin(async { Ok(serde_json::from_value(next).unwrap()) })
    }
}

fn script(answers: impl IntoIterator<Item = Value>) -> Script {
    Script(RefCell::new(answers.into_iter().collect()), None, RefCell::default())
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
    run_with(Habits::default(), messages, tools, chat, gate).await
}

async fn run_with(habits: Habits, messages: &mut Vec<Message>, tools: &[Tool], chat: &Script, gate: Option<&dyn Gate>) -> Result<String> {
    let signal = chat.1.clone().unwrap_or_default();
    Agent { tools, chat, gate, on_step: &|_| {}, signal: &signal, planner: None, habits, freefall: false, trail: &RefCell::default(), check: None }
        .run(messages)
        .await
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
async fn each_click_that_adds_one_more_has_a_number_and_ten_are_enough() {
    let added = std::rc::Rc::new(Cell::new(0));
    let count = added.clone();
    let click = tool("click", &[], move || {
        count.set(count.get() + 1);
        Ok(Output::view(format!("Clicked.\n\nPage: Shop\n\nIn cart: {}\n[1] button \"Add tea\"", count.get())))
    });
    // The order of the arguments changes nothing.
    let add = |i: usize| raw("click", [r#"{"ref":1,"name":"Add tea"}"#, r#"{"name":"Add tea","ref":1}"#][i % 2]);
    let mut messages = vec![];
    run(&mut messages, &[click], &script((0..11).map(add).chain([say("Ten are in the cart. More?")])), None).await.unwrap();
    let said = results(&messages);
    assert!(said[0].starts_with("Clicked.") && said[1].starts_with("This was click number 2 on \"Add tea\""), "{said:?}");
    assert_eq!(added.get(), 10);
    assert!(said[10].starts_with("You did the same action 10 times in a row."), "{}", said[10]);
}

#[tokio::test]
async fn an_abort_stops_the_run_before_the_next_action() {
    let chat = Script(RefCell::new([call("click")].into()), Some(Signal::new()), RefCell::default());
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
fn the_last_view_of_each_other_place_stays_without_its_numbers() {
    let view = |content: &str| Message::Tool { id: "x".into(), content: content.into(), view: true };
    let page = |name: &str, words: &str| view(&format!("Switched.\n\nPage: {name}\nScrolled: 100% of the page seen\n\n{words}"));
    let bill = "Amount due: Rs 2,365\n[1] button \"Pay now\"";
    let mail = |body: &str| page("Mail", &format!("Your bill is Rs 1,240\n[3] textbox \"Message body\" {body}"));
    let messages =
        [page("Old", "Snow"), page("News", "Rain"), page("Shop", "Tea Rs 150"), page("Bill", bill), page("Bill", bill), mail("(empty)"), mail("value=\"Hi\"")];
    let sent: Vec<_> = for_model(&messages).into_iter().map(|m| m.content.into_owned()).collect();
    let gone = "Switched. (old screen view removed)";
    assert_eq!([&sent[0], &sent[3], &sent[5]], [gone; 3]);
    assert!(sent[1].contains("Rain") && sent[2].contains("Tea Rs 150"));
    assert!(sent[4].starts_with("Switched.\n") && sent[4].contains("Amount due: Rs 2,365\nbutton \"Pay now\""), "{}", sent[4]);
    assert!(sent[4].contains("not in front now") && !sent[4].contains("[1]"), "{}", sent[4]);
    assert!(sent[6].contains("[3] textbox \"Message body\" value=\"Hi\"") && !sent[6].contains("not in front"));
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
    close_open_calls(&mut open, false);
    assert_eq!(roles(&open), ["assistant", "tool", "user"]);
    // Only the first open call can have begun.
    let two = serde_json::from_value(json!([{ "id": "a" }, { "id": "b" }])).unwrap();
    let mut open = vec![Message::Assistant { content: String::new(), calls: two }];
    close_open_calls(&mut open, true);
    let said: Vec<_> = open.iter().filter_map(|m| if let Message::Tool { content, .. } = m { Some(content.contains("Nobody knows")) } else { None }).collect();
    assert_eq!(said, [true, false]);
}

#[tokio::test]
async fn a_note_stays_word_for_word_when_the_pages_are_gone() {
    let at = Cell::new(0);
    let open = Tool::new("open", "", json!({}), &[], move |_| {
        at.set(at.get() + 1);
        std::future::ready(Ok(Output::view(format!("Opened.\n\npage {} Rs 1,240", at.get()))))
    });
    let fact = "Bill: Rs 1,240, last date 28 December";
    let pages = (0..40).map(|i| raw("open", &json!({ "page": i }).to_string()));
    let answers = [raw("open", "{}"), raw("note", &json!({ "text": fact }).to_string())].into_iter().chain(pages).chain([say("ok")]);
    let mut messages = vec![Message::User("go".into())];
    run(&mut messages, &[open, note()], &script(answers), None).await.unwrap();
    let sent: Vec<_> = for_model(&messages).into_iter().filter(|m| m.role == "tool").map(|m| m.content.to_string()).collect();
    assert_eq!(sent[1], format!("Noted: {fact}"));
    assert!(!sent[0].contains("1,240"), "the old page is gone");
}

#[tokio::test]
async fn the_same_round_again_and_again_ends_with_what_is_not_there() {
    let search = || {
        Tool::new("type", "", json!({}), &[], |args| {
            std::future::ready(Ok(Output::view(format!("Typed.\n\nPage: Shop\n\n[1] textbox \"Search\" value={}\nNothing found", args["text"]))))
        })
    };
    let words = |text: &str| raw("type", &json!({ "text": text }).to_string());
    let turns = |n: usize| (0..n).map(move |i| words(["gud", "jaggery"][i % 2]));
    let mut messages = vec![Message::User("Find gud".into())];
    run(&mut messages, &[search()], &script(turns(9).chain([say("It is not here.")])), None).await.unwrap();
    let said = results(&messages);
    assert!(said[..3].iter().all(|text| text.starts_with("Typed.")), "{said:?}");
    assert!(said[3..8].iter().all(|text| text.starts_with("You did exactly this before")), "{said:?}");
    assert!(said[8].starts_with("No more actions are possible."), "{said:?}");
    // The same words on a page that goes on are no round.
    let count = Cell::new(0);
    let chat = tool("type", &[], move || {
        count.set(count.get() + 1);
        Ok(Output::view(format!("Typed.\n\nPage: Chat\n\n{} messages", count.get())))
    });
    let mut messages = vec![Message::User("Say hi ten times".into())];
    run(&mut messages, &[chat], &script(turns(10).chain([say("Done.")])), None).await.unwrap();
    assert!(results(&messages).iter().all(|text| text.starts_with("Typed.")));
}

#[tokio::test]
async fn a_note_on_the_scratchpad_is_not_a_saved_note() {
    let save = || tool("click", &[], || Ok(Output::view("Clicked.\n\nSaved.")));
    let wrote = || raw("note", r#"{"text":"Milk"}"#);
    let mut messages = vec![Message::User("Save this note".into())];
    let chat = script([wrote(), say("Done, note saved!"), call("click"), say("Saved.")]);
    assert_eq!(run(&mut messages, &[save(), note()], &chat, None).await.unwrap(), "Saved.");
    assert_eq!(results(&messages), ["Noted: Milk", "Clicked.\n\nSaved."]);
    // One time is enough, and after another tool there is nothing to say.
    let mut messages = vec![Message::User("Three plus four?".into())];
    assert_eq!(run(&mut messages, &[note()], &script([wrote(), say("Seven."), wrote(), say("Seven.")]), None).await.unwrap(), "Seven.");
    assert_eq!(run(&mut vec![], &[save(), note()], &script([call("click"), wrote(), say("Done.")]), None).await.unwrap(), "Done.");
}

#[tokio::test]
async fn only_the_step_after_a_failure_thinks_harder() {
    let tools = || [tool("boom", &[], || Err(Error::new("no page"))), tool("same", &[], || Ok(Output::view("Clicked.\n\none page"))), note()];
    let answers = || script([call("same"), call("same"), call("boom"), raw("note", r#"{"text":"x"}"#), say("ok")]);
    // The first "same" shows a new page. The second one changes nothing.
    let chat = answers();
    run(&mut vec![], &tools(), &chat, None).await.unwrap();
    assert_eq!(*chat.2.borrow(), [false, false, true, true, false]);
    let chat = answers();
    run_with(Habits { think_harder: false, ..Habits::default() }, &mut vec![], &tools(), &chat, None).await.unwrap();
    assert!(chat.2.borrow().iter().all(|harder| !harder));
}

#[tokio::test]
async fn freefall_looks_at_the_screen_before_the_first_request() {
    let run = async |freefall, tools: &[Tool], answers: Vec<Value>| {
        let (chat, mut messages) = (script(answers), vec![Message::User("go".into())]);
        let agent = Agent {
            tools,
            chat: &chat,
            gate: None,
            on_step: &|_| {},
            signal: &Signal::default(),
            planner: None,
            habits: Habits::default(),
            freefall,
            trail: &RefCell::default(),
            check: None,
        };
        agent.run(&mut messages).await.unwrap();
        (messages, chat.2.borrow().len())
    };
    let screen = || tool("read_screen", &[], || Ok(Output::view("[1] button \"Send\"")));
    let (messages, requests) = run(true, &[screen()], vec![say("ok")]).await;
    assert_eq!((roles(&messages), requests), (vec!["user", "assistant", "tool", "assistant"], 1));
    // Sarvam gets the look like a call of its own: with a name, a type and the same id at the result.
    let sent = serde_json::to_value(for_model(&messages)).unwrap();
    let call = &sent[1]["tool_calls"][0];
    assert_eq!((&call["type"], &call["function"]["name"], &call["id"]), (&json!("function"), &json!("read_screen"), &sent[2]["tool_call_id"]));
    assert!(sent[2]["content"].as_str().unwrap().contains("Send"));

    let (messages, _) = run(false, &[screen()], vec![say("ok")]).await;
    assert_eq!(roles(&messages), ["user", "assistant"]);
    let (messages, _) = run(true, &[never("click", &[])], vec![say("ok")]).await;
    assert_eq!(roles(&messages), ["user", "assistant"], "nothing to look with");
}

fn list(items: Value) -> Value {
    raw("checklist", &json!({ "items": items }).to_string())
}

fn cart() -> Tool {
    let at = Cell::new(0);
    Tool::new("add", "", json!({}), &[], move |args| {
        at.set(at.get() + 1);
        std::future::ready(Ok(Output::view(format!("Clicked.\n\n[1] button \"Order\"\nIn cart: {}, {} things", args["name"], at.get()))))
    })
}

fn add(name: &str) -> Value {
    raw("add", &json!({ "name": name }).to_string())
}

#[tokio::test]
async fn an_answer_with_an_open_part_goes_back_one_time() {
    let answers = [
        list(json!([{ "what": "sugar", "state": "open" }, { "what": "tea", "state": "open" }])),
        add("Sugar"),
        // It says "done" for both, but only one was there.
        list(json!([{ "what": "sugar", "state": "done", "proof": "In cart: \"Sugar\"" }, { "what": "tea", "state": "done", "proof": "In cart: Tea" }])),
        say("Both are in the cart."),
        add("Tea"),
        list(json!([{ "what": "sugar", "state": "done" }, { "what": "tea", "state": "done", "proof": "in cart tea" }])),
        say("Now both are in the cart."),
    ];
    let mut messages = vec![];
    let tools = [cart(), Checklist::tool()];
    let text = run(&mut messages, &tools, &script(answers), None).await.unwrap();
    assert_eq!(text, "Now both are in the cart.");
    let results = results(&messages);
    assert_eq!(results[0], "Checklist:\n1. open: sugar\n2. open: tea");
    assert!(results[2].contains("1. done: sugar\n2. open: tea (these words were not on the screen"), "{}", results[2]);
    assert_eq!(results[4], "Checklist:\n1. done: sugar\n2. done: tea");
    let asides: Vec<_> = messages.iter().filter_map(|m| if let Message::Aside(text) = m { Some(text) } else { None }).collect();
    assert!(asides.len() == 1 && asides[0].contains("open parts: tea."), "{asides:?}");
}

#[tokio::test]
async fn an_open_part_never_loops_and_a_no_from_the_user_or_a_question_ends_the_task() {
    let open = || list(json!([{ "what": "tea", "state": "open" }]));
    // The second answer counts, whatever the list says.
    let tools = || [never("send", &[]), Checklist::tool()];
    let text = run(&mut vec![], &tools(), &script([open(), say("no tea"), say("There is no tea.")]), None).await.unwrap();
    assert_eq!(text, "There is no tea.");
    let text = run(&mut vec![], &tools(), &script([open(), say("Which tea?")]), None).await.unwrap();
    assert_eq!(text, "Which tea?");
    struct No;
    impl Gate for No {
        fn check<'a>(&'a self, tool: &'a Tool, _: &'a Args) -> LocalBoxFuture<'a, Result<Verdict>> {
            let verdict = if tool.name == "send" { Verdict::Refused("User said no.".into()) } else { Verdict::Go };
            Box::pin(async { Ok(verdict) })
        }
    }
    let text = run(&mut vec![], &tools(), &script([open(), call("send"), say("I did not send it.")]), Some(&No)).await.unwrap();
    assert_eq!(text, "I did not send it.");
}

#[test]
fn a_checklist_keeps_its_parts_and_wants_new_proof() {
    let args = |items: Value| json!({ "items": items }).as_object().unwrap().clone();
    let mut list = Checklist::default();
    list.saw("[4] button \"Send\" Message sent to nobody");
    list.update(&args(json!(["mail", { "what": "bill", "state": "open" }])));
    // This was on the screen only before the list.
    let text = list.update(&args(json!([{ "what": "mail", "state": "done", "proof": "Message sent" }])));
    assert!(text.contains("open: mail (") && text.contains("open: bill"), "{text}");
    list.saw("आशा को मेल: Message sent!");
    list.update(&args(json!([{ "what": "mail", "state": "done", "proof": "message sent" }, { "what": "bill", "state": "blocked" }])));
    assert!(list.open().is_empty());
}

/// Buttons that do nothing, each time another one, so the limit for equal actions does not see it.
fn dead(n: usize) -> impl Iterator<Item = Value> {
    (0..n).map(|i| raw("dead", &json!({ "ref": i }).to_string()))
}

#[tokio::test]
async fn after_a_stall_it_takes_another_way_and_at_the_end_it_says_what_blocks_it() {
    let tools = || [tool("dead", &[], || Err(Error::new("nothing happens"))), tool("other", &[], || Ok(Output::view("Clicked.\n\nnew page")))];
    // Another way works: the count starts again.
    let mut messages = vec![];
    let text = run(&mut messages, &tools(), &script(dead(3).chain([call("other")]).chain(dead(3)).chain([say("ok")])), None).await.unwrap();
    assert_eq!(text, "ok");
    let hints: Vec<_> = results(&messages).iter().map(|r| r.starts_with("This is the wrong way")).collect();
    assert_eq!(hints, [false, true, true, false, false, true, true]);
    // No way works: it ends long before the limit, with the words of the model.
    let mut messages = vec![];
    let text = run(&mut messages, &tools(), &script(dead(8).chain([say("The button is broken.")])), None).await.unwrap();
    assert_eq!(text, "The button is broken.");
    assert!(results(&messages)[7].starts_with("No more actions are possible") && !results(&messages)[6].contains("No more"));
    // A model that does not listen ends too, and nothing more happens.
    let chat = script(dead(20));
    assert!(run(&mut vec![], &tools(), &chat, None).await.unwrap().contains("not done"));
    assert_eq!(chat.2.borrow().len(), 9);
}

/// Prism gives this number to every question, and counts them.
struct Prism(f64, Cell<usize>);

impl Decide for Prism {
    fn decide(&self, _: Value, _: Value) -> LocalBoxFuture<'_, Result<Value>> {
        self.1.set(self.1.get() + 1);
        Box::pin(async { Ok(json!({ "worked": { "noul": self.0 } })) })
    }
}

#[tokio::test]
async fn an_answer_that_the_screen_does_not_show_goes_back_one_time() {
    for (sure, verify, acts, questions, answer) in [
        (0.05, true, true, 1, "second"),
        (0.5, true, true, 1, "first"),
        (0.95, true, true, 1, "first"),
        (0.05, false, true, 0, "first"),
        (0.05, true, false, 0, "first"),
    ] {
        let open = tool(if acts { "open_app" } else { "read_screen" }, &[], || Ok(Output::view("Opened.\n\na window")));
        let chat = script([call(open.name), say("first"), say("second")]);
        let (prism, trail, signal) = (Prism(sure, Cell::new(0)), RefCell::default(), Signal::new());
        let habits = Habits { verify, ..Habits::default() };
        let agent = Agent {
            tools: &[open],
            chat: &chat,
            gate: None,
            on_step: &|_| {},
            signal: &signal,
            planner: None,
            habits,
            freefall: false,
            trail: &trail,
            check: Some((&prism, "open it")),
        };
        assert_eq!(agent.run(&mut vec![]).await.unwrap(), answer, "{sure} {verify} {acts}");
        assert_eq!(prism.1.get(), questions, "{sure} {verify} {acts}");
    }
}

#[tokio::test(start_paused = true)]
async fn it_circles_what_the_user_looks_for_and_waits_for_a_program_that_still_starts() {
    for (request, view, answers) in [
        ("Compose button kidhar hai?", "a mail page", 2),
        ("मेल कहाँ है?", "a mail page", 2),
        ("mera bag kaha hai", "a mail page", 2),
        ("Ravi ne kaha hai ki mail kholo", "a mail page", 1),
        ("start it", "text \"Preparing to launch Hades...\"", 2),
        ("start it", "text \"Loading bay for rent\"", 1),
    ] {
        let open = tool("open_app", &[], move || Ok(Output::view(format!("Opened.\n\n{view}"))));
        let chat = script([call("open_app"), say("first"), say("second"), say("third")]);
        let (prism, trail, signal) = (Prism(0.5, Cell::new(0)), RefCell::default(), Signal::new());
        let agent = Agent {
            tools: &[open, never("draw", &[])],
            chat: &chat,
            gate: None,
            on_step: &|_| {},
            signal: &signal,
            planner: None,
            habits: Habits::default(),
            freefall: false,
            trail: &trail,
            check: Some((&prism, request)),
        };
        let mut messages = vec![];
        agent.run(&mut messages).await.unwrap();
        assert_eq!(chat.2.borrow().len(), answers + 1, "{request} {view}");
        assert_eq!(results(&messages)[0].contains("Do not click it again"), view.contains("Preparing"), "{view}");
    }
}

#[tokio::test]
async fn the_model_hears_at_once_that_an_action_changed_nothing() {
    let click = tool("click", &[], || Ok(Output::view("Clicked.\n\nthe same page")));
    let mut messages = vec![];
    run(&mut messages, &[click], &script([raw("click", r#"{"ref":1}"#), raw("click", r#"{"ref":2}"#), say("ok")]), None).await.unwrap();
    let results = results(&messages);
    assert!(results[0].starts_with("Clicked.") && results[1].starts_with("Nothing changed on the screen"), "{results:?}");
}

#[tokio::test]
async fn keys_in_a_game_are_no_stall() {
    let key = tool("press_key", &[], || Ok(Output::view("Pressed.\n\na game")));
    let keys = (0..20).map(|i| raw("press_key", &json!({ "keys": i }).to_string()));
    let mut messages = vec![];
    assert_eq!(run(&mut messages, &[key], &script(keys.chain([say("won")])), None).await.unwrap(), "won");
    assert!(results(&messages).iter().all(|r| r.starts_with("Pressed.")));
}

#[tokio::test]
async fn the_budget_is_bounded_with_and_without_the_habit() {
    for (step_budget, limit) in [(true, 60), (false, 25)] {
        let at = Cell::new(0);
        let new = tool("new", &[], move || {
            at.set(at.get() + 1);
            Ok(Output::view(format!("Clicked.\n\npage {}", at.get())))
        });
        let chat = script((0..100).map(|i| raw("new", &json!({ "ref": i }).to_string())));
        let mut messages = vec![];
        let text = run_with(Habits { step_budget, ..Habits::default() }, &mut messages, &[new], &chat, None).await.unwrap();
        assert!(text.contains("not done"));
        assert_eq!((chat.2.borrow().len(), results(&messages).len()), (limit, limit - 1));
    }
}

#[tokio::test]
async fn asking_to_continue_goes_back_one_time_and_other_questions_do_not() {
    let answers = |first: &str| script([say(first), say("ok"), say("never")]);
    for question in ["It is slow. Should I continue?", "Kya main aage badhun?", "क्या मैं जारी रखूँ?"] {
        assert_eq!(run(&mut vec![], &[], &answers(question), None).await.unwrap(), "ok", "{question}");
        let off = Habits { step_budget: false, ..Habits::default() };
        assert_eq!(run_with(off, &mut vec![], &[], &answers(question), None).await.unwrap(), question);
    }
    for other in ["Which Asha?", "Press Continue in the window. Which card?", "I will continue."] {
        assert_eq!(run(&mut vec![], &[], &answers(other), None).await.unwrap(), other);
    }
    // It asks again: then the user hears it.
    assert_eq!(run(&mut vec![], &[], &script([say("Continue?"), say("Continue?")]), None).await.unwrap(), "Continue?");
}

#[tokio::test]
async fn asking_for_a_yes_in_words_goes_back_one_time_after_some_work() {
    let tools = || [tool("click", &[], || Ok(Output::view("Clicked.\n\nnew page")))];
    let work = || raw("click", r#"{"ref":1,"name":"Compose"}"#);
    for question in ["Mail taiyaar hai. Ab send kar doon?", "All is filled in. Should I go ahead and click Send?", "मेल तैयार है। भेज दूँ?"]
    {
        let said = run(&mut vec![], &tools(), &script([work(), say(question), say("ok")]), None).await.unwrap();
        assert_eq!(said, "ok", "{question}");
        // Nothing is done yet, so this can be a real question.
        assert_eq!(run(&mut vec![], &tools(), &script([say(question)]), None).await.unwrap(), question);
    }
    for other in ["Kaunsi Asha ko bhejna hai?", "Which order do you mean?", "Mail bhej diya. Aur kuch?"] {
        assert_eq!(run(&mut vec![], &tools(), &script([work(), say(other)]), None).await.unwrap(), other);
    }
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
        // The model gets one last word. This one does not take it.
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

/// A field, and what Dost typed into it.
fn field() -> (Tool, std::rc::Rc<RefCell<Vec<String>>>) {
    let typed = std::rc::Rc::new(RefCell::new(Vec::new()));
    let into = typed.clone();
    let tool = Tool::new("type", "", json!({}), &["text"], move |args| {
        into.borrow_mut().push(args["text"].as_str().unwrap().to_owned());
        std::future::ready(Ok(Output::view(format!("Typed.\n\n[1] textbox \"Message\" value={}", args["text"]))))
    });
    (tool, typed)
}

fn write(words: &str) -> Value {
    raw("type", &json!({ "text": words }).to_string())
}

const BILLS: &str = "Mail the total to asha@example.in. The bill is Rs 2,365 and the rice is Rs 620.";

#[tokio::test]
async fn a_wrong_sum_and_a_wrong_address_go_back_to_the_model_before_dost_types_them() {
    let (tool, typed) = field();
    let mut messages = vec![Message::User(BILLS.into())];
    let sum = raw("calculate", r#"{"sum":"2365 + 620"}"#);
    let answers = [write("aasha@example.in"), write("asha@example.in"), write("Total: Rs 3,985"), sum, write("Total: Rs 2,985"), say("The total is Rs 2,985.")];
    assert_eq!(run(&mut messages, &[tool, calculate()], &script(answers), None).await.unwrap(), "The total is Rs 2,985.");
    assert_eq!(*typed.borrow(), ["asha@example.in", "Total: Rs 2,985"]);
    let results = results(&messages);
    assert!(
        results[0].starts_with("Not typed yet: aasha@example.in is on no page") && results[2].starts_with("Not typed yet: 3985 is on no page"),
        "{results:?}"
    );
    assert_eq!(results[3], "2365 + 620 = 2,985");
}

#[tokio::test]
async fn a_number_that_the_model_is_sure_of_goes_through_the_second_time() {
    let (tool, typed) = field();
    let mut messages = vec![Message::User("Write that I pay two thousand rupees more".into())];
    let answers = [write("I pay Rs 4,500 more"), write("I pay Rs 4,500 more"), say("It is written.")];
    assert_eq!(run(&mut messages, &[tool, calculate()], &script(answers), None).await.unwrap(), "It is written.");
    assert_eq!(*typed.borrow(), ["I pay Rs 4,500 more"]);
}

#[tokio::test]
async fn an_amount_that_stands_nowhere_is_not_said_at_once() {
    let mut messages = vec![Message::User(BILLS.into())];
    let answers = [say("The total is Rs 3,985."), raw("calculate", r#"{"sum":"2365 + 620"}"#), say("The total is Rs 2,985.")];
    assert_eq!(run(&mut messages, &[calculate()], &script(answers), None).await.unwrap(), "The total is Rs 2,985.");
    // Common knowledge has no currency.
    let mut messages = vec![Message::User("How high is Everest?".into())];
    assert_eq!(run(&mut messages, &[calculate()], &script([say("It is 8,849 metres high.")]), None).await.unwrap(), "It is 8,849 metres high.");
}
