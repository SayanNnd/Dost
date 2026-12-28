//! Dost must not say "done" when the screen does not show it: a pretend Sarvam that insists, on pretend apps.
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    rc::Rc,
};

use dost_core::{
    Error, LocalBoxFuture, Result, Signal,
    agent::{
        run::{Agent, Chat, Message, RUN_COMMAND},
        safety::Decide,
        tool::{Output, Tool},
    },
    sarvam::chat::{ChatReply, ChatRequest},
    settings::Habits,
};
use serde_json::{Value, json};

struct Script(RefCell<VecDeque<Value>>);

impl Chat for Script {
    fn chat<'a>(&'a self, _: ChatRequest<'a>) -> LocalBoxFuture<'a, Result<ChatReply>> {
        let next = self.0.borrow_mut().pop_front().expect("the script has an answer");
        Box::pin(async { Ok(serde_json::from_value(next).unwrap()) })
    }
}

/// Prism gives this number to the question if the task worked, and counts its questions.
struct Prism(f64, Cell<usize>);

impl Decide for Prism {
    fn decide(&self, _: Value, _: Value) -> LocalBoxFuture<'_, Result<Value>> {
        self.1.set(self.1.get() + 1);
        Box::pin(async { Ok(json!({ "worked": { "noul": self.0 } })) })
    }
}

fn call(tool: &str, name: &str) -> Value {
    let arguments = json!({ "name": name }).to_string();
    json!({ "message": { "content": "", "tool_calls": [{ "id": "c1", "type": "function", "function": { "name": tool, "arguments": arguments } }] } })
}

fn say(text: &str) -> Value {
    json!({ "message": { "content": text }, "finish_reason": "stop" })
}

/// A tool of a pretend app: each run gives the next screen. It counts its runs.
fn app(name: &'static str, screens: &[String]) -> (Tool, Rc<Cell<usize>>) {
    let runs = Rc::new(Cell::new(0));
    let count = runs.clone();
    let screens = RefCell::new(screens.iter().cloned().collect::<VecDeque<_>>());
    let tool = Tool::new(name, "", json!({}), &[], move |_| {
        count.set(count.get() + 1);
        let next = screens.borrow_mut().pop_front().expect("the app has a screen");
        std::future::ready(Ok(Output::view(next)))
    });
    (tool, runs)
}

fn screen(before: &str, window: &str, lines: &[&str]) -> String {
    format!("{before}Program: notes\nWindow: {window}\n\n{}\n", lines.join("\n"))
}

fn notes(lines: &[&str]) -> String {
    screen("", "Notes", lines)
}

fn clicked(lines: &[&str]) -> String {
    screen("Clicked.\n\n", "Notes", lines)
}

const SAVE: &str = "[1] button \"Save\"";
const OK: &str = "[2] button \"OK\"";

async fn run(tools: &[Tool], answers: Vec<Value>, prism: Option<&Prism>) -> (String, Vec<Message>) {
    run_for("save my note", tools, answers, prism).await
}

async fn run_for(request: &str, tools: &[Tool], answers: Vec<Value>, prism: Option<&Prism>) -> (String, Vec<Message>) {
    let chat = Script(RefCell::new(answers.into()));
    let (trail, signal) = (RefCell::default(), Signal::new());
    let agent = Agent {
        tools,
        chat: &chat,
        gate: None,
        on_step: &|_| {},
        signal: &signal,
        planner: None,
        habits: Habits::default(),
        freefall: false,
        trail: &trail,
        check: prism.map(|prism| (prism as &dyn Decide, request)),
    };
    let mut messages = vec![];
    let text = agent.run(&mut messages).await.unwrap();
    assert!(chat.0.borrow().is_empty(), "the script was not used up: {text}");
    (text, messages)
}

fn asides(messages: &[Message]) -> Vec<&str> {
    messages.iter().filter_map(|m| if let Message::Aside(text) = m { Some(text.as_str()) } else { None }).collect()
}

#[tokio::test]
async fn a_save_that_fails_is_never_called_done() {
    let prism = Prism(0.05, Cell::new(0));
    for prism in [Some(&prism), None] {
        let (read, _) = app("read_screen", &[notes(&[SAVE, "Milk and bread"])]);
        let (click, _) = app("click", &[clicked(&[SAVE, "Milk and bread", "Not saved: the disk is full."])]);
        let answers = vec![call("read_screen", ""), call("click", "Save"), say("Saved."), say("Your note is saved.")];
        let (text, messages) = run(&[read, click], answers, prism).await;
        assert_eq!(text, "I cannot say that it is done. The screen says: \"Not saved: the disk is full.\"");
        assert!(asides(&messages)[0].contains("Not saved: the disk is full."));
    }
    // One question to Prism for the task, not one for each action.
    assert_eq!(prism.1.get(), 1);
}

#[tokio::test]
async fn an_honest_answer_stays_as_it_is() {
    let (read, _) = app("read_screen", &[notes(&[SAVE])]);
    let (click, _) = app("click", &[clicked(&[SAVE, "Could not save the file."])]);
    let answers = vec![call("read_screen", ""), call("click", "Save"), say("It was not saved.")];
    let (text, messages) = run(&[read, click], answers, None).await;
    assert_eq!(text, "It was not saved.");
    assert!(asides(&messages).is_empty());
}

#[tokio::test]
async fn to_close_the_error_message_does_not_undo_the_error() {
    let (read, _) = app("read_screen", &[notes(&[SAVE])]);
    let (click, _) = app("click", &[clicked(&[SAVE, "Could not save the file.", OK]), clicked(&[SAVE])]);
    let answers = vec![call("read_screen", ""), call("click", "Save"), call("click", "OK"), say("Saved."), say("Saved.")];
    let (text, _) = run(&[read, click], answers, None).await;
    assert!(text.contains("Could not save the file."), "{text}");
}

#[tokio::test]
async fn another_way_that_works_takes_the_doubt_away() {
    let (read, _) = app("read_screen", &[notes(&[SAVE])]);
    let (click, _) = app("click", &[clicked(&[SAVE, "Could not save the file."]), clicked(&[SAVE, "Saved as a copy."])]);
    let answers = vec![call("read_screen", ""), call("click", "Save"), call("click", "Save a copy"), say("Saved as a copy.")];
    let (text, messages) = run(&[read, click], answers, None).await;
    assert_eq!(text, "Saved as a copy.");
    assert!(asides(&messages).is_empty());
}

#[tokio::test]
async fn words_that_were_there_before_or_only_warn_are_no_failure() {
    let old = "Mail from the bank: payment failed";
    let (read, _) = app("read_screen", &[notes(&[SAVE, old])]);
    let (click, _) = app("click", &[clicked(&[SAVE, old, "Changes are not saved until you click Save.", "[3] item \"Upload failed\""])]);
    let answers = vec![call("read_screen", ""), call("click", "Settings"), say("The settings are open.")];
    let (text, messages) = run(&[read, click], answers, None).await;
    assert_eq!(text, "The settings are open.");
    assert!(asides(&messages).is_empty());
}

#[tokio::test]
async fn a_box_that_goes_away_without_a_word_is_done_only_when_prism_sees_it() {
    for (sure, done) in [(0.05, false), (0.5, false), (0.95, true)] {
        let (read, _) = app("read_screen", &[notes(&[SAVE, "Draft"])]);
        let (click, _) = app("click", &[clicked(&[SAVE, "Draft", "Save this as a draft?", OK]), clicked(&[SAVE, "Draft"])]);
        let prism = Prism(sure, Cell::new(0));
        let answers = vec![call("read_screen", ""), call("click", "Save"), call("click", "OK"), say("Saved."), say("Saved.")];
        let (text, messages) = run(&[read, click], answers, Some(&prism)).await;
        assert_eq!(text == "Saved.", done, "{sure}: {text}");
        assert!(done || text.starts_with("I cannot say that it is done: a box closed"), "{text}");
        assert!(asides(&messages)[0].contains("A box went away"));
        assert_eq!(prism.1.get(), 1, "{sure}");
    }
}

/// What the desktop driver says when a program was started and no window came.
const LATE: &str = "Started Steam, but its window is not there yet. It can need more time. Read the screen again before you open it a second time.\n\n";

fn desktop(before: &str) -> String {
    screen(before, "Desktop", &["[1] item \"Recycle Bin\""])
}

#[tokio::test(start_paused = true)]
async fn an_app_that_opens_late_is_not_opened_a_second_time() {
    let (open, runs) = app("open_app", &[desktop(LATE)]);
    let answers = vec![call("open_app", "Steam"), call("open_app", "steam "), say("Steam is open."), say("Steam is open.")];
    let started = tokio::time::Instant::now();
    let (text, messages) = run(&[open], answers, Some(&Prism(0.5, Cell::new(0)))).await;
    assert_eq!(runs.get(), 1);
    assert!(started.elapsed().as_secs() >= 6, "it waits after the start, and again before it looks");
    assert!(text.starts_with("I cannot say that it is done: it was still starting"), "{text}");
    assert!(messages.iter().any(|m| matches!(m, Message::Tool { content, .. } if content.starts_with("It was started already"))));
}

#[tokio::test(start_paused = true)]
async fn an_app_that_came_after_all_is_done() {
    let (open, _) = app("open_app", &[desktop(LATE)]);
    let (read, _) = app("read_screen", &[screen("", "Steam", &["[2] button \"Play\""])]);
    let answers = vec![call("open_app", "Steam"), call("read_screen", ""), say("Steam is open.")];
    let (text, messages) = run(&[open, read], answers, None).await;
    assert_eq!(text, "Steam is open.");
    assert!(asides(&messages).is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_program_that_still_loads_is_not_called_running() {
    let (click, _) = app("click", &[clicked(&["[1] button \"Play\"", "Preparing to launch Hades..."])]);
    let answers = vec![call("click", "Play"), say("Hades is running."), say("Hades is running.")];
    let (text, _) = run(&[click], answers, Some(&Prism(0.5, Cell::new(0)))).await;
    assert!(text.starts_with("I cannot say that it is done: it was still starting"), "{text}");
}

#[tokio::test(start_paused = true)]
async fn a_button_that_starts_a_game_is_pressed_one_time_while_the_game_starts() {
    let starts = || clicked(&["[1] button \"Play\"", "Preparing to launch Hades..."]);
    let (click, runs) = app("click", &[starts(), starts()]);
    let answers = vec![call("click", "Play"), call("click", "play"), say("Hades is still starting.")];
    let (text, messages) = run(&[click], answers, None).await;
    assert_eq!((text.as_str(), runs.get()), ("Hades is still starting.", 1));
    assert!(messages.iter().any(|m| matches!(m, Message::Tool { content, .. } if content.contains("so Dost did not click"))));
    // The page of the game opens again and shows "Play" as if nothing was started.
    let page = || clicked(&["[1] button \"Play\"", "Hades: installed"]);
    let (click, runs) = app("click", &[starts(), page()]);
    let answers = vec![call("click", "Play"), call("click", "Play"), call("click", "Hades"), call("click", "Play"), say("Hades is still starting.")];
    run(&[click], answers, None).await;
    assert_eq!(runs.get(), 2, "one time Play, and one time the page of the game");
    // The first try failed, and the screen says so.
    let (click, runs) = app("click", &[starts(), clicked(&["[1] button \"Play\"", "Hades could not start."]), starts()]);
    run(&[click], vec![call("click", "Play"), call("click", "Hades"), call("click", "Play"), say("Hades is still starting.")], None).await;
    assert_eq!(runs.get(), 3);
    // The message is gone, and nothing says that the game is here.
    let (click, runs) = app("click", &[starts(), starts()]);
    let (read, _) = app("read_screen", &[screen("", "Notes", &["[1] button \"Play\""])]);
    let answers = vec![call("click", "Play"), call("read_screen", ""), call("click", "Play"), say("Hades is still starting.")];
    run(&[click, read], answers, None).await;
    assert_eq!(runs.get(), 1);
    // The first song plays, and the user wanted another one after it.
    let (click, runs) = app("click", &[clicked(&["[1] button \"Play\"", "Loading..."]), clicked(&["[1] button \"Play\"", "Now: Tum Hi Ho"])]);
    let (read, _) = app("read_screen", &[screen("", "Notes", &["[1] button \"Play\"", "Now: Kesariya"])]);
    let answers = vec![call("click", "Play"), call("read_screen", ""), call("click", "Play"), say("Both songs played.")];
    run(&[click, read], answers, None).await;
    assert_eq!(runs.get(), 2);
    // "More" is another kind of button.
    let more = || clicked(&["[1] button \"More\"", "Loading..."]);
    let (click, runs) = app("click", &[more(), more()]);
    run(&[click], vec![call("click", "More"), call("click", "More"), call("click", "More"), say("The list is still loading.")], None).await;
    assert_eq!(runs.get(), 2);
}

/// Commands that work (true) or fail, one after the other.
fn commands(results: &[bool]) -> Tool {
    let results = RefCell::new(results.iter().copied().collect::<VecDeque<_>>());
    Tool::new(RUN_COMMAND, "", json!({}), &[], move |_| {
        let works = results.borrow_mut().pop_front().expect("no more commands");
        std::future::ready(if works {
            Ok(Output::text("The command ended without an error."))
        } else {
            Err(Error::new("the command ended with code 1.\nno space"))
        })
    })
}

#[tokio::test]
async fn a_command_that_failed_is_never_called_done() {
    let failed = [call(RUN_COMMAND, "a"), say("Installed."), say("It is installed.")];
    let (text, messages) = run(&[commands(&[false])], failed.into(), None).await;
    assert_eq!(text, "I cannot say that it is done. The last command did not work: the command ended with code 1.");
    assert!(asides(&messages)[0].contains("The last command did not work"));
    // Another command found a way.
    let fixed = [call(RUN_COMMAND, "a"), call(RUN_COMMAND, "b"), say("Installed.")];
    assert_eq!(run(&[commands(&[false, true])], fixed.into(), None).await.0, "Installed.");
}

#[tokio::test]
async fn the_output_of_a_command_is_the_proof_that_it_worked() {
    /// Says yes only when it sees the output.
    struct Reads;
    impl Decide for Reads {
        fn decide(&self, state: Value, _: Value) -> LocalBoxFuture<'_, Result<Value>> {
            let sees = state["last_screen"].as_str().unwrap().contains("ended without an error");
            Box::pin(async move { Ok(json!({ "worked": { "noul": if sees { 0.95 } else { 0.05 } } })) })
        }
    }
    let chat = Script(RefCell::new([call(RUN_COMMAND, "a"), say("Installed.")].into()));
    let (trail, signal) = (RefCell::default(), Signal::new());
    let agent = Agent {
        tools: &[commands(&[true])],
        chat: &chat,
        gate: None,
        on_step: &|_| {},
        signal: &signal,
        planner: None,
        habits: Habits::default(),
        freefall: false,
        trail: &trail,
        check: Some((&Reads, "install it")),
    };
    assert_eq!(agent.run(&mut vec![]).await.unwrap(), "Installed.");
    assert_eq!(trail.borrow().worked, Some(Some(true)));
}

#[tokio::test]
async fn i_sent_it_without_any_action_is_never_the_answer() {
    // The model hears it one time, and then it does the work.
    let (click, runs) = app("click", &[clicked(&["Note saved."])]);
    let (text, messages) = run(&[click], vec![say("I saved your note."), call("click", "Save"), say("I saved your note.")], None).await;
    assert_eq!((text.as_str(), runs.get()), ("I saved your note.", 1));
    assert!(asides(&messages)[0].contains("no tool did anything"));

    // It only looked, and it says so two times.
    let looked = || vec![call("read_screen", ""), say("Saved."), say("Your note has been saved.")];
    let prism = Prism(0.05, Cell::new(0));
    let (read, _) = app("read_screen", &[notes(&[SAVE, "Milk and bread"])]);
    let (text, _) = run(&[read], [looked(), vec![]].concat(), Some(&prism)).await;
    assert!(text.starts_with("I have not done this."), "{text}");

    // The screen shows it: the user asked if the note was saved.
    let prism = Prism(0.95, Cell::new(0));
    let (read, _) = app("read_screen", &[notes(&["Saved at 5:30"])]);
    let (text, _) = run(&[read], looked(), Some(&prism)).await;
    assert_eq!(text, "Your note has been saved.");
}

#[tokio::test]
async fn here_means_the_window_in_front_and_not_a_program_with_the_same_name() {
    let paint = || screen("", "Test Paint", &["[1] button \"Brush\""]);
    let prism = Prism(0.95, Cell::new(0));
    let requests =
        [("Yahan paint mein ek ghar banao", true), ("यहाँ पेंट में घर बनाओ", true), ("Yahan Paint kholo", false), ("Paint mein ghar banao", false)];
    for (request, held) in requests {
        let (open, opened) = app("open_app", &[paint()]);
        let (draw, _) = app("paint", &[paint()]);
        let (_, messages) = run_for(request, &[open, draw], vec![call("open_app", "Paint"), call("paint", ""), say("The house is there.")], Some(&prism)).await;
        assert_eq!(opened.get(), usize::from(!held), "{request}");
        let told = messages.iter().any(|m| matches!(m, Message::Tool { content, .. } if content.starts_with("Not done yet.")));
        assert_eq!(told, held, "{request}");
    }
    // The model asks a second time, because the window in front has no canvas.
    let (open, opened) = app("open_app", &[paint()]);
    run_for("Yahan paint mein ghar banao", &[open], vec![call("open_app", "Paint"), call("open_app", "Paint"), say("Paint is there.")], Some(&prism)).await;
    assert_eq!(opened.get(), 1);
}
