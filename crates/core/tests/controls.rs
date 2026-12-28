//! What the user can say while a task runs: a correction, a question in between, a task for later, an urgent one, and stop.
//! Every test counts the exact actions, because a second mail or an old permission is worse than no answer.
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    rc::Rc,
    time::Duration,
};

use dost_core::{
    Error, LocalBoxFuture, Result,
    agent::{
        follow::{Follow, When, asks_about, asks_to_queue, cancels, clear_follow, ends_all, opening, read_follow},
        run::Chat,
        safety::{Answer, Decide},
        session::{Change, Deps, Session, Show},
        tool::{Args, Facts, Output, Tool, text},
    },
    sarvam::chat::{ChatReply, ChatRequest},
};
use serde_json::{Value, json};
use tokio::{join, sync::Notify, time::sleep};

const MAIL: &str = "Send the bill amount to Ravi";
const BILL: &str = "Program: chrome\nWindow: BSES bill - Chrome\n\nAmount to pay: Rs 1,240\nDue date: 5 January 2027";

const DRAFT: &str = "Program: mail\nWindow: Mail\n\n[2] textbox \"To\" value=\"asha@example.in\"\n[3] textbox \"Message body\" value=\"FIELD yes\"";

type Next = LocalBoxFuture<'static, Value>;

fn tool(name: &str, args: Value) -> Next {
    thread_local!(static NEXT: Cell<u32> = const { Cell::new(0) });
    let id = NEXT.replace(NEXT.get() + 1).to_string();
    let call = json!({ "id": id, "type": "function", "function": { "name": name, "arguments": args.to_string() } });
    Box::pin(async move { json!({ "message": { "content": "", "tool_calls": [call] } }) })
}

fn say(words: &str) -> Next {
    let words = words.to_owned();
    Box::pin(async move { json!({ "message": { "content": words } }) })
}

/// The model still thinks until the test lets it answer.
fn held(release: &Rc<Notify>, next: Next) -> Next {
    let release = release.clone();
    Box::pin(async move {
        release.notified().await;
        next.await
    })
}

async fn tick() {
    sleep(Duration::from_millis(20)).await;
}

struct World {
    answers: RefCell<VecDeque<Next>>,
    /// What Dost answers beside the task.
    beside: RefCell<VecDeque<&'static str>>,
    /// The question and the facts that such an answer got.
    asked_beside: RefCell<Vec<String>>,
    /// What Prism thinks of new words.
    follow: Cell<&'static str>,
    /// What Prism thinks of a reply to a question of Dost.
    reply: Cell<&'static str>,
    /// Every action that began, in order.
    acts: Rc<RefCell<Vec<String>>>,
    questions: RefCell<Vec<Option<String>>>,
    said: RefCell<Vec<String>>,
    errors: RefCell<Vec<String>>,
    list: RefCell<Vec<(String, bool, bool)>>,
    states: RefCell<Vec<&'static str>>,
    halts: Cell<u32>,
    /// How many times Dost had to be quiet.
    hushed: Cell<u32>,
    /// All that the model read in its last request.
    read: RefCell<String>,
    /// The window that is in front.
    front: Rc<RefCell<String>>,
    /// The user lets the request count as a permission.
    trusts: Cell<bool>,
    /// How sure Prism is that the request itself allows an action.
    allowed: Cell<f64>,
    /// The mail window, as a new look shows it.
    page: Rc<RefCell<String>>,
    /// Dost talks until this comes, or until it must be quiet.
    talks: RefCell<Option<Rc<Notify>>>,
    /// The translation of the question before a send takes until this comes.
    translates: RefCell<Option<Rc<Notify>>>,
}

impl World {
    fn did(&self) -> Vec<String> {
        self.acts.borrow().clone()
    }

    fn open_questions(&self) -> usize {
        self.questions.borrow().iter().flatten().count()
    }

    fn waits(&self) -> Vec<String> {
        self.list.borrow().iter().map(|(task, ..)| task.clone()).collect()
    }
}

impl Chat for World {
    fn chat<'a>(&'a self, request: ChatRequest<'a>) -> LocalBoxFuture<'a, Result<ChatReply>> {
        let all: String = request.messages.iter().map(|m| m.content.to_string() + "\n").collect();
        if request.tools.is_null() {
            self.asked_beside.borrow_mut().push(all);
            let answer = self.beside.borrow_mut().pop_front().expect("an answer beside the task");
            return Box::pin(async move { Ok(serde_json::from_value(say(answer).await).unwrap()) });
        }
        self.read.replace(all);
        let next = self.answers.borrow_mut().pop_front().expect("the script has an answer");
        Box::pin(async { Ok(serde_json::from_value(next.await).unwrap()) })
    }
}

impl Decide for World {
    fn decide(&self, state: Value, questions: Value) -> LocalBoxFuture<'_, Result<Value>> {
        if let Some(asked) = state["question"].as_str().or(state["assistant_question"].as_str()) {
            assert!(!asked.contains("textbox") && !asked.contains("FIELD"), "a page can write in a field, so its words never say what a reply means: {asked}");
        }
        let choice = |word: &str| json!({ "choice": word, "probabilities": { word: 0.95 } });
        let answer = if questions.get("follow").is_some() {
            json!({ "follow": choice(self.follow.get()) })
        } else if questions.get("commits").is_some() {
            json!({ "commits": { "noul": 0.95 } })
        } else if questions.get("authorized").is_some() {
            json!({ "authorized": { "noul": self.allowed.get() } })
        } else if questions.get("worked").is_some() {
            json!({ "worked": { "noul": 0.95 } })
        } else {
            json!({ "answer": choice(self.reply.get()) })
        };
        Box::pin(async { Ok(answer) })
    }
}

impl Deps for World {
    fn translate<'a>(&'a self, text: &'a str, _: &'a str) -> LocalBoxFuture<'a, Result<String>> {
        let slow = self.translates.borrow().clone().filter(|_| text.starts_with("I am about to"));
        Box::pin(async move {
            if let Some(slow) = slow {
                slow.notified().await;
            }
            Ok(text.to_owned())
        })
    }

    fn speak<'a>(&'a self, _: &'a str, _: &'a str, _: &'a dyn Fn()) -> LocalBoxFuture<'a, Result<()>> {
        let talks = self.talks.borrow().clone();
        Box::pin(async move {
            if let Some(talks) = talks {
                talks.notified().await;
            }
            Ok(())
        })
    }

    fn hush(&self) {
        self.hushed.set(self.hushed.get() + 1);
        if let Some(talks) = &*self.talks.borrow() {
            talks.notify_waiters();
        }
    }

    fn trusts_requests(&self) -> bool {
        self.trusts.get()
    }

    fn place(&self) -> LocalBoxFuture<'_, String> {
        Box::pin(async { "Mail".into() })
    }

    fn show(&self, what: Show) {
        match what {
            Show::Dost(text) => self.said.borrow_mut().push(text),
            Show::Ask(question) => self.questions.borrow_mut().push(question),
            Show::Error(message) => self.errors.borrow_mut().push(message),
            Show::List(list) => drop(self.list.replace(list.into_iter().map(|t| (t.task, t.held, t.begun)).collect())),
            Show::State(state) => self.states.borrow_mut().push(state.name()),
            Show::Halt => self.halts.set(self.halts.get() + 1),
            _ => {}
        }
    }
}

/// `slow`: the action "type" runs until this is released.
fn setup(answers: impl IntoIterator<Item = Next>, slow: Option<Rc<Notify>>) -> (Session, Rc<World>) {
    let world = Rc::new(World {
        answers: RefCell::new(answers.into_iter().collect()),
        beside: RefCell::default(),
        asked_beside: RefCell::default(),
        follow: Cell::new("change"),
        reply: Cell::new("yes"),
        acts: Rc::default(),
        questions: RefCell::default(),
        said: RefCell::default(),
        errors: RefCell::default(),
        list: RefCell::default(),
        states: RefCell::default(),
        halts: Cell::default(),
        hushed: Cell::default(),
        read: RefCell::default(),
        front: Rc::new(RefCell::new("Mail".into())),
        trusts: Cell::default(),
        allowed: Cell::new(0.99),
        page: Rc::new(RefCell::new(DRAFT.into())),
        talks: RefCell::default(),
        translates: RefCell::default(),
    });
    let act = |name: &'static str| {
        let (acts, slow) = (world.acts.clone(), slow.clone());
        move |args: Args| {
            let words = format!("{name} {}", text(&args, "to"));
            acts.borrow_mut().push(words.trim().to_owned());
            let slow = slow.clone().filter(|_| name == "type");
            let ended = acts.clone();
            async move {
                if let Some(slow) = slow {
                    slow.notified().await;
                    ended.borrow_mut().push("typed".into());
                }
                Ok::<_, Error>(if name == "read_bill" {
                    Output::view(BILL)
                } else if name == "fill" {
                    Output::view(DRAFT)
                } else {
                    Output::view(format!("Done.\n\nProgram: mail\nWindow: Mail\n\nAfter {words}"))
                })
            }
        }
    };
    let front = world.front.clone();
    let send = Tool::new("send", "", json!({}), &[], act("send")).risky(move |args| {
        let place = front.borrow().clone();
        async move { Ok(Some(Facts { action: format!("click \"Send\" to {}", text(&args, "to")), place, app: "mail".into() })) }
    });
    let page = world.page.clone();
    let read = Tool::new("read_screen", "", json!({}), &[], move |_| std::future::ready(Ok(Output::view(page.borrow().clone()))));
    let tools = vec![
        send,
        Tool::new("type", "", json!({}), &[], act("type")),
        Tool::new("open", "", json!({}), &[], act("open")),
        Tool::new("fill", "", json!({}), &[], act("fill")),
        Tool::new("read_bill", "", json!({}), &[], act("read_bill")),
        read,
    ];
    (Session::new(world.clone(), "en-IN", "You are Dost.", tools), world)
}

fn to(name: &str) -> Value {
    json!({ "to": name })
}

// ---------------------------------------------------------------- a correction

#[tokio::test]
async fn a_correction_during_the_approval_changes_the_same_draft_and_needs_a_new_yes() {
    let (session, world) =
        setup([tool("type", to("Ravi")), tool("send", to("Ravi")), tool("type", to("Asha")), tool("send", to("Asha")), say("Sent it to Asha.")], None);
    world.reply.set("change");
    join!(session.submit(MAIL), async {
        tick().await;
        assert!(world.questions.borrow()[0].as_ref().unwrap().contains("to Ravi"));
        join!(session.submit("Actually, send it to Asha instead of Ravi"), async {
            tick().await;
            // The old question is gone, and the new one is about Asha.
            assert_eq!(world.did(), ["type Ravi", "type Asha"]);
            assert!(world.questions.borrow().last().unwrap().as_ref().unwrap().contains("to Asha"));
            session.press(Answer::Yes);
        });
    });
    assert_eq!(world.did(), ["type Ravi", "type Asha", "send Asha"]);
    let read = world.read.borrow();
    assert!(read.contains("After type Ravi") || read.contains("old screen view removed"), "what is done stays in the history");
    assert!(read.contains("Not done: the user spoke before this began.") && read.contains("Nothing that the user allowed before counts now"), "{read}");
}

/// The example of issue 42. The user talks into the question, while Dost still says it.
#[tokio::test]
async fn ruko_kal_nahi_parson_makes_dost_quiet_and_the_new_day_needs_its_own_yes() {
    let (old, new) = ("Ravi: kal 5 baje milte hain", "Ravi: parson 5 baje milte hain");
    let (session, world) = setup([tool("type", to(old)), tool("send", to(old)), tool("type", to(new)), tool("send", to(new)), say("Mail chala gaya.")], None);
    world.reply.set("change");
    world.talks.replace(Some(Rc::new(Notify::new())));
    let asked = || world.questions.borrow().last().cloned().flatten().unwrap_or_default();
    join!(session.submit(MAIL), async {
        tick().await;
        assert!(asked().contains("kal 5 baje"), "{}", asked());
        let before = world.hushed.get();
        session.heard_partial("am about to click"); // The microphone hears Dost.
        assert_eq!(world.hushed.get(), before);
        session.heard_partial("ruko kal");
        assert_eq!(world.hushed.get(), before + 1, "two words are enough, long before the sentence ends");
        tick().await;
        assert_eq!(world.did(), [format!("type {old}")], "quiet is no yes");
        join!(session.heard("Ruko, kal nahi, parson", Some("hi-IN")), async {
            tick().await;
            assert_eq!(world.did(), [format!("type {old}"), format!("type {new}")]);
            assert!(asked().contains("parson 5 baje") && !asked().contains("kal 5 baje"), "Dost reads the new day back: {}", asked());
            let voice = world.talks.take().unwrap(); // Nobody talks into the last sentence, so it ends by itself.
            session.press(Answer::Yes);
            voice.notify_waiters();
        });
    });
    assert_eq!(world.did(), [format!("type {old}"), format!("type {new}"), format!("send {new}")]);
}

/// The microphone or the network goes away in the middle of the correction: nobody said yes, so nothing goes out.
#[tokio::test]
async fn a_correction_that_does_not_arrive_leaves_the_mail_unsent() {
    let (session, world) = setup([tool("type", to("Ravi: kal")), tool("send", to("Ravi: kal"))], None);
    world.talks.replace(Some(Rc::new(Notify::new())));
    join!(session.submit(MAIL), async {
        tick().await;
        session.heard_partial("ruko kal"); // No sentence comes after it.
        tick().await;
        assert_eq!((world.did(), world.open_questions()), (vec!["type Ravi: kal".to_owned()], 1), "the question stays open");
        session.stop().await;
    });
    assert_eq!(world.did(), ["type Ravi: kal"]);
}

#[tokio::test]
async fn a_no_with_another_wish_in_it_stops_the_action_and_the_wish_stays() {
    for (text, wish) in [("Drop that and do not send it. See when the mess is closed instead", true), ("No, do not send", false)] {
        let (session, world) = setup([tool("send", to("Ravi")), tool("open", to("Inbox")), say("Not sent. The mess is closed on the 26th.")], None);
        world.reply.set("no");
        join!(session.submit(MAIL), async {
            tick().await;
            session.submit(text).await;
        });
        assert_eq!((world.did(), world.open_questions()), (vec!["open Inbox".to_owned()], 1));
        assert_eq!(world.read.borrow().contains("See when the mess is closed instead"), wish);
        assert_eq!(world.read.borrow().contains("The user said no. Do not try this action again."), !wish);
    }
}

#[tokio::test]
async fn the_user_sees_what_goes_to_whom_and_prism_reads_the_reply_without_it() {
    let (session, world) = setup([tool("fill", to("Asha")), tool("send", to("Asha")), say("Sent it.")], None);
    world.reply.set("yes");
    join!(session.submit(MAIL), async {
        tick().await;
        let asked = world.questions.borrow()[0].clone().unwrap();
        assert!(asked.ends_with("Should I go ahead?\nTo: asha@example.in\nMessage body: FIELD yes"), "{asked}");
        session.submit("haan bhej do").await;
    });
    assert_eq!(world.did(), ["fill Asha", "send Asha"]);
}

#[tokio::test]
async fn a_clear_no_closes_the_question_also_with_another_question_after_it() {
    for follow in ["not sure", "question"] {
        let (session, world) = setup([tool("send", to("Ravi")), say("Not sent. The last date is 14 January.")], None);
        world.reply.set("no");
        world.follow.set(follow);
        join!(session.submit(MAIL), async {
            tick().await;
            session.submit("Nahi mat bhejo, bas batao last date kya hai").await;
        });
        assert_eq!((world.did(), world.open_questions()), (vec![], 1), "{follow}");
        assert!(world.asked_beside.borrow().is_empty(), "the task itself answers, and nothing waits for a yes any more");
        assert!(world.read.borrow().contains("bas batao last date kya hai"));
        assert_eq!(*world.said.borrow().last().unwrap(), "Not sent. The last date is 14 January.");
    }
}

#[tokio::test]
async fn an_answer_counts_also_with_a_task_for_later_behind_it() {
    // The second one has no word that the rules know, so Prism reads both parts.
    for (reply, words, sent) in
        [("yes", "Haan, iske baad gaana chalao", true), ("unclear", "Nahi, iske baad gaana chalao", false), ("no", "Don't send it. Play a song later", false)]
    {
        let (session, world) = setup([tool("send", to("Ravi")), say("Okay."), tool("open", to("Music")), say("Music plays.")], None);
        world.reply.set(reply);
        world.follow.set("after");
        join!(session.submit(MAIL), async {
            tick().await;
            session.submit(words).await;
        });
        let expected = if sent { vec!["send Ravi", "open Music"] } else { vec!["open Music"] };
        assert_eq!(world.did(), expected, "{words}");
        assert_eq!(world.open_questions(), 1, "{words}");
    }
}

#[tokio::test]
async fn a_yes_with_then_go_on_is_a_yes_and_no_other_task() {
    for words in ["Yes, send it now, then continue", "Haan abhi bhej do, phir wapas kaam karo", "Send it now, then continue"] {
        let (session, world) = setup([tool("send", to("Ravi")), say("Sent.")], None);
        world.reply.set("yes");
        join!(session.submit(MAIL), async {
            tick().await;
            session.submit(words).await;
        });
        assert_eq!((world.did(), world.open_questions()), (vec!["send Ravi".to_owned()], 1), "{words}");
    }
}

#[tokio::test]
async fn a_no_to_the_question_takes_nothing_off_the_list() {
    for words in ["mat bhejo", "photo mat bhejo", "Nahi, Meera ko mat bhejo"] {
        let (session, world) = setup([tool("send", to("Ravi")), say("Not sent."), tool("open", to("Photo")), say("Open.")], None);
        world.reply.set("no");
        join!(session.submit("Ravi ko mail karo"), async {
            tick().await;
            session.submit("Iske baad Meera ko photo bhejo").await;
            session.submit(words).await;
        });
        assert_eq!(world.did(), ["open Photo"], "{words}: the mail stays, and the task of Meera comes");
    }
    // Clear words about the list still work while the question is open.
    let (session, world) = setup([tool("send", to("Ravi")), say("Sent.")], None);
    join!(session.submit("Ravi ko mail karo"), async {
        tick().await;
        session.submit("Iske baad Meera ko photo bhejo").await;
        session.submit("photo wala mat karo").await;
        assert!(world.waits().is_empty() && world.questions.borrow().last().unwrap().is_some());
        assert!(world.said.borrow().iter().any(|said| said == "Okay, I took this off the list: Meera ko photo bhejo."));
        session.press(Answer::Yes);
    });
    assert_eq!(world.did(), ["send Ravi"]);
}

#[tokio::test]
async fn a_yes_counts_only_for_the_words_that_the_question_showed() {
    let (session, world) = setup([tool("fill", to("Asha")), tool("send", to("Asha")), tool("send", to("Asha")), say("Sent it.")], None);
    join!(session.submit(MAIL), async {
        tick().await;
        // The user writes in the mail before the yes.
        let changed = DRAFT.replace("FIELD yes", "I resign");
        world.page.replace(changed);
        session.press(Answer::Yes);
        tick().await;
        assert_eq!(world.did(), ["fill Asha"], "nobody said yes to these words");
        assert!(world.read.borrow().contains("Now it is:\nTo: asha@example.in\nMessage body: I resign"));
        assert!(world.questions.borrow().last().unwrap().as_ref().unwrap().ends_with("Message body: I resign"), "the next question shows the new words");
        session.press(Answer::Yes);
    });
    assert_eq!(world.did(), ["fill Asha", "send Asha"]);
}

#[tokio::test]
async fn one_yes_is_for_one_time_also_when_the_request_is_a_permission() {
    let steps = [tool("send", to("Ravi")), tool("send", to("Ravi")), tool("send", to("Ravi")), say("Sent one time.")];
    let (session, world) = setup(steps, None);
    world.trusts.set(true);
    world.allowed.set(0.5);
    join!(session.submit(MAIL), async {
        tick().await;
        world.allowed.set(0.99);
        session.press(Answer::Yes);
        tick().await;
        assert_eq!((world.did(), world.open_questions()), (vec!["send Ravi".to_owned()], 2), "the same mail again needs its own yes");
        session.press(Answer::No);
    });
    assert_eq!(world.did(), ["send Ravi"]);
}

#[tokio::test]
async fn two_questions_come_one_after_the_other() {
    let slow = Rc::new(Notify::new());
    let (session, world) = setup([tool("send", to("Ravi")), tool("open", to("Bank")), say("The bank page is open.")], None);
    world.translates.replace(Some(slow.clone()));
    world.follow.set("not sure");
    join!(session.submit(MAIL), async {
        tick().await;
        assert_eq!(world.open_questions(), 0, "Sarvam still translates the question of the task");
        join!(session.submit("Open the bank page"), async {
            tick().await;
            slow.notify_one();
            sleep(Duration::from_millis(120)).await;
            let asked = world.questions.borrow().iter().flatten().cloned().collect::<Vec<_>>();
            assert_eq!(asked, ["Should I leave the task before and do only this?\nOpen the bank page"]);
            session.press(Answer::Yes);
        });
    });
    assert_eq!(world.did(), ["open Bank"]);
}

#[tokio::test]
async fn a_correction_lets_the_present_action_end_and_nothing_old_begins() {
    let slow = Rc::new(Notify::new());
    let (session, world) = setup([tool("type", to("Ravi")), tool("type", to("Asha")), say("The draft is for Asha.")], Some(slow.clone()));
    join!(session.submit("Write a draft to Ravi"), async {
        tick().await;
        join!(session.submit("Make it for Asha"), async {
            tick().await;
            assert_eq!(world.did(), ["type Ravi"], "the correction waits for the keys that Dost types now");
            slow.notify_one();
            tick().await;
            slow.notify_one();
        });
    });
    assert_eq!(world.did(), ["type Ravi", "typed", "type Asha", "typed"]);
    let read = world.read.borrow();
    assert!(!read.contains("Nobody knows if it worked"), "its result is known");
    assert_eq!(*world.said.borrow(), ["The draft is for Asha."]);
}

#[tokio::test(start_paused = true)]
async fn an_action_that_does_not_end_is_stopped_and_the_model_hears_that_nobody_knows() {
    let slow = Rc::new(Notify::new()); // Nobody releases the first one.
    let (session, world) = setup([tool("type", to("Ravi")), say("I will look first.")], Some(slow));
    join!(session.submit("Write a draft to Ravi"), async {
        tick().await;
        session.submit("Make it for Asha").await;
    });
    assert_eq!(world.did(), ["type Ravi"]);
    assert!(world.read.borrow().contains("Nobody knows if it worked"));
    assert_eq!(world.halts.get(), 1, "the hands of Dost stop too");
}

#[tokio::test]
async fn after_a_correction_the_request_is_no_permission_any_more() {
    let release = Rc::new(Notify::new());
    let (session, world) = setup([held(&release, tool("send", to("Ravi"))), tool("send", to("Asha")), say("ok")], None);
    world.trusts.set(true);
    join!(session.submit(MAIL), async {
        tick().await;
        join!(session.submit("Actually, send it to Asha instead of Ravi"), async {
            release.notify_one();
            tick().await;
            assert_eq!((world.did().len(), world.open_questions()), (0, 1), "a changed target needs a yes, also when requests count as one");
            session.press(Answer::Yes);
        });
    });
    assert_eq!(world.did(), ["send Asha"]);
}

#[tokio::test]
async fn a_mail_that_went_out_before_the_correction_does_not_go_out_again() {
    let release = Rc::new(Notify::new());
    let steps = [tool("send", to("Ravi")), held(&release, say("Sent.")), tool("send", to("Ravi")), say("It was sent to Ravi already.")];
    let (session, world) = setup(steps, None);
    join!(session.submit(MAIL), async {
        tick().await;
        session.press(Answer::Yes);
        tick().await;
        assert_eq!(world.did(), ["send Ravi"]);
        session.submit("Add that it is urgent").await;
    });
    assert_eq!(world.did(), ["send Ravi"], "the second send goes back to the model without a question");
    assert!(world.read.borrow().contains("you did this already in this task"));
    assert_eq!(world.open_questions(), 1);
}

#[tokio::test]
async fn a_yes_counts_only_for_the_window_that_the_question_named() {
    let (session, world) = setup([tool("send", to("Ravi")), tool("send", to("Ravi")), say("Sent.")], None);
    join!(session.submit(MAIL), async {
        tick().await;
        // The user looked at something else before the yes.
        world.front.replace("Chat with Meera".into());
        session.press(Answer::Yes);
        tick().await;
        assert!(world.did().is_empty(), "a yes for the mail sends nothing in the chat");
        assert!(world.read.borrow().contains("Not done yet. ") && world.read.borrow().contains("the screen changed while they answered"));
        assert_eq!(world.open_questions(), 2, "the user is asked again");
        session.press(Answer::Yes);
    });
    assert_eq!(world.did(), ["send Ravi"]);
}

// ---------------------------------------------------------------- a question in between

#[tokio::test]
async fn a_question_in_between_gets_its_answer_from_what_dost_saw_and_disturbs_nothing() {
    let slow = Rc::new(Notify::new());
    let (session, world) = setup([tool("read_bill", json!({})), tool("type", to("Ravi")), say("The draft is ready.")], Some(slow.clone()));
    world.follow.set("question");
    world.beside.borrow_mut().push_back("It is 1,240 rupees.");
    join!(session.submit("Draft a mail to Ravi with the bill amount"), async {
        tick().await;
        session.submit("What was the bill amount?").await;
        assert_eq!(*world.said.borrow(), ["It is 1,240 rupees."]);
        assert_eq!((world.did(), world.halts.get()), (vec!["read_bill".to_owned(), "type Ravi".to_owned()], 0), "the typing goes on");
        assert_eq!(world.states.borrow().last(), Some(&"thinking"));
        slow.notify_one();
    });
    assert_eq!(world.did(), ["read_bill", "type Ravi", "typed"]);
    assert_eq!(*world.said.borrow(), ["It is 1,240 rupees.", "The draft is ready."]);
    let asked = world.asked_beside.borrow();
    assert!(asked[0].contains("Rs 1,240") && asked[0].contains("Never guess") && asked[0].contains("Runs now: type"), "{}", asked[0]);
    assert!(!world.read.borrow().contains("What was the bill amount?"), "the task has the words of the user for it, and no others");
}

#[tokio::test]
async fn a_question_during_the_approval_leaves_the_same_approval_open_and_allows_nothing() {
    for reply in ["unclear", "change", "yes"] {
        let (session, world) = setup([tool("read_bill", json!({})), tool("send", to("Ravi")), say("Not sent. The draft is there.")], None);
        world.follow.set("question");
        world.reply.set(reply);
        world.beside.borrow_mut().extend(["It is 1,240 rupees.", "It is due on 5 January."]);
        join!(session.submit(MAIL), async {
            tick().await;
            session.submit("Haan, amount kitna tha?").await;
            session.submit("And when is it due?").await;
            assert_eq!(world.did(), ["read_bill"], "{reply}");
            let questions = world.questions.borrow().clone();
            assert_eq!(questions.iter().flatten().collect::<std::collections::HashSet<_>>().len(), 1, "one and the same question: {questions:?}");
            assert!(questions.last().unwrap().is_some() && session.busy());
            assert_eq!(world.states.borrow().last(), Some(&"asking"));
            // "And when is it due?" gets its sense from the answer before it.
            assert!(world.asked_beside.borrow()[1].contains("You answered: It is 1,240 rupees."));
            session.submit("nahi").await;
        });
        assert_eq!(world.did(), ["read_bill"], "zero mails");
        assert_eq!(world.said.borrow().last().unwrap(), "Not sent. The draft is there.");
    }
}

#[tokio::test]
async fn a_paused_task_answers_and_stays_paused() {
    let release = Rc::new(Notify::new());
    let (session, world) = setup([tool("read_bill", json!({})), held(&release, say("Too late.")), say("Okay, that is all.")], None);
    world.follow.set("question");
    world.beside.borrow_mut().push_back("1,240 rupees.");
    join!(session.submit(MAIL), async {
        tick().await;
        session.pause("Paused").await;
    });
    session.submit("What was the amount?").await;
    assert!(session.paused() && !session.busy());
    assert_eq!((world.said.borrow().join(" "), world.states.borrow().last()), ("1,240 rupees.".to_owned(), Some(&"paused")));
    session.submit("continue").await;
    assert_eq!(world.said.borrow().last().unwrap(), "Okay, that is all.");
}

// ---------------------------------------------------------------- the list

#[tokio::test]
async fn tasks_for_later_wait_in_their_order_and_can_be_taken_off() {
    let release = Rc::new(Notify::new());
    let steps =
        [held(&release, say("The mail is ready.")), tool("open", to("Calendar")), say("Calendar is open."), tool("open", to("Music")), say("Music plays.")];
    let (session, world) = setup(steps, None);
    join!(session.submit(MAIL), async {
        tick().await;
        session.submit("After this, open Calendar.").await;
        session.submit("Iske baad Notepad kholo").await;
        session.submit("After this play music").await;
        assert_eq!(world.waits(), ["open Calendar", "Notepad kholo", "play music"]);
        assert!(world.did().is_empty() && session.busy());
        session.submit("Cancel the notepad").await;
        assert_eq!(world.waits(), ["open Calendar", "play music"]);
        release.notify_one();
    });
    assert_eq!(world.did(), ["open Calendar", "open Music"]);
    let said: Vec<_> = world.said.borrow().iter().filter(|s| !s.starts_with("Okay")).cloned().collect();
    assert_eq!(said, ["The mail is ready.", "Calendar is open.", "Music plays."]);
    assert!(world.waits().is_empty() && !session.busy());
}

#[tokio::test]
async fn a_task_in_the_list_does_not_close_an_open_approval() {
    let (session, world) = setup([tool("send", to("Ravi")), say("Sent."), tool("open", to("Calendar")), say("Open.")], None);
    join!(session.submit(MAIL), async {
        tick().await;
        session.submit("After this, open Calendar").await;
        assert!(world.did().is_empty() && world.questions.borrow().last().unwrap().is_some());
        session.submit("yes").await;
    });
    assert_eq!(world.did(), ["send Ravi", "open Calendar"]);
}

#[tokio::test]
async fn do_this_next_moves_a_task_to_the_front() {
    let release = Rc::new(Notify::new());
    let steps = [held(&release, say("Ready.")), tool("open", to("Music")), say("Music."), tool("open", to("Calendar")), say("Calendar.")];
    let (session, world) = setup(steps, None);
    join!(session.submit(MAIL), async {
        tick().await;
        session.submit("After this, open Calendar").await;
        session.submit("After this, play music").await;
        session.submit("Do this next").await;
        assert_eq!(world.waits(), ["play music", "open Calendar"]);
        session.submit("Do the calendar next").await;
        assert_eq!(world.waits(), ["open Calendar", "play music"]);
        session.submit("Do the music next").await;
        release.notify_one();
    });
    assert_eq!(world.did(), ["open Music", "open Calendar"]);
}

#[tokio::test(start_paused = true)]
async fn the_list_waits_while_the_user_talks_into_the_answer() {
    for sentence in [Some("Open Calculator"), Some("After this, play music"), None] {
        let release = Rc::new(Notify::new());
        let mut steps = vec![held(&release, say("The mail is ready.")), tool("open", to("Calendar")), say("Calendar is open.")];
        match sentence {
            Some("Open Calculator") => drop(steps.splice(1..1, [tool("open", to("Calculator")), say("Calculator is open.")])),
            Some(_) => steps.extend([tool("open", to("Music")), say("Music plays.")]),
            None => {}
        }
        let (session, world) = setup(steps, None);
        world.follow.set("new");
        join!(session.submit(MAIL), async {
            tick().await;
            session.submit("After this, open Calendar").await;
            let talks = Rc::new(Notify::new());
            world.talks.replace(Some(talks));
            release.notify_one();
            tick().await;
            session.heard_partial("wait open the");
            world.talks.take();
            sleep(Duration::from_secs(3)).await;
            assert!(world.did().is_empty() && !session.busy(), "the user has the word");
            if let Some(sentence) = sentence {
                session.submit(sentence).await;
            }
        });
        let expected = match sentence {
            Some("Open Calculator") => vec!["open Calculator", "open Calendar"],
            Some(_) => vec!["open Calendar", "open Music"],
            None => vec!["open Calendar"], // It was only a noise.
        };
        assert_eq!(world.did(), expected);
    }
}

#[tokio::test]
async fn a_task_from_the_list_that_did_nothing_yet_goes_back_there() {
    let release = Rc::new(Notify::new());
    let steps = [
        say("The mail is ready."),
        held(&release, tool("open", to("Calendar"))),
        tool("open", to("Calculator")),
        say("Calculator is open."),
        tool("open", to("Calendar")),
        say("Calendar is open."),
    ];
    let (session, world) = setup(steps, None);
    session.keep(["open Calendar".to_owned()]);
    session.submit(MAIL).await;
    world.follow.set("new");
    join!(session.submit("continue"), async {
        tick().await;
        assert!(session.busy() && world.waits().is_empty(), "the calendar began by itself");
        session.submit("Open Calculator").await;
    });
    assert_eq!(world.did(), ["open Calculator", "open Calendar"]);
}

#[tokio::test]
async fn an_unrelated_request_still_replaces_the_task_and_forget_it_ends_it() {
    let (first, second) = (Rc::new(Notify::new()), Rc::new(Notify::new()));
    let steps = [held(&first, tool("send", to("Ravi"))), held(&second, tool("open", to("Calculator"))), tool("open", to("Calendar")), say("Calendar is open.")];
    let (session, world) = setup(steps, None);
    world.follow.set("new");
    join!(session.submit(MAIL), async {
        tick().await;
        session.submit("After this, open Calendar").await;
        join!(session.submit("Open Calculator"), async {
            tick().await;
            first.notify_one(); // Too late: this mail belongs to nobody any more.
            // The calculator is over too. What waited comes now.
            join!(session.submit("Forget that"), async { second.notify_one() });
        });
    });
    assert_eq!(world.did(), ["open Calendar"]);
    assert_eq!(world.open_questions(), 0);
}

// ---------------------------------------------------------------- an urgent task

#[tokio::test]
async fn an_urgent_task_takes_the_place_and_the_first_one_comes_back_without_its_permission() {
    let slow = Rc::new(Notify::new());
    let steps = [tool("type", to("Ravi")), tool("open", to("Calculator")), say("Calculator is open."), tool("send", to("Ravi")), say("Sent to Ravi.")];
    let (session, world) = setup(steps, Some(slow.clone()));
    world.trusts.set(true);
    join!(session.submit(MAIL), async {
        tick().await;
        join!(session.submit("Open Calculator now, then resume this"), async {
            tick().await;
            assert_eq!(world.did(), ["type Ravi"], "it waits for a safe place");
            slow.notify_one();
            tick().await;
            assert_eq!(world.did(), ["type Ravi", "typed", "open Calculator"]);
            assert!(world.read.borrow().contains("go on with this task") && world.read.borrow().contains("You did already: type the text"));
            assert_eq!(world.open_questions(), 1, "a permission from before the break does not count");
            session.press(Answer::Yes);
        });
    });
    assert_eq!(world.did(), ["type Ravi", "typed", "open Calculator", "send Ravi"]);
    assert_eq!(world.said.borrow().last().unwrap(), "Sent to Ravi.");
}

#[tokio::test]
async fn an_urgent_task_during_the_approval_closes_it_and_it_comes_again() {
    // The yes in the second one can be for the calculator too, so it sends nothing.
    for words in ["Pehle calculator kholo, phir wapas isko karo", "Yes, open Calculator now, then resume"] {
        let steps = [tool("send", to("Ravi")), tool("open", to("Calculator")), say("Open."), tool("send", to("Ravi")), say("Sent.")];
        let (session, world) = setup(steps, None);
        join!(session.submit(MAIL), async {
            tick().await;
            join!(session.submit(words), async {
                tick().await;
                assert_eq!((world.did(), world.open_questions()), (vec!["open Calculator".to_owned()], 2), "{words}");
                session.press(Answer::Yes);
            });
        });
        assert_eq!(world.did(), ["open Calculator", "send Ravi"], "{words}: one mail, after its own yes");
    }
}

#[tokio::test]
async fn now_pressed_two_times_changes_places_one_time() {
    let steps = [held(&Rc::default(), say("")), tool("open", to("Calculator")), say("Open."), tool("send", to("Ravi")), say("Sent.")];
    let (session, world) = setup(steps, None);
    join!(session.submit(MAIL), async {
        tick().await;
        session.submit("After this, open Calculator").await;
        let id = session.list()[0].id;
        join!(session.change_list(Change::Now(id)), session.change_list(Change::Now(id)), async {
            tick().await;
            session.change_list(Change::Now(id)).await; // It runs or is over: the number is old now.
            session.press(Answer::Yes);
        });
    });
    assert_eq!(world.did(), ["open Calculator", "send Ravi"]);
}

#[tokio::test]
async fn a_mail_from_before_the_break_is_not_sent_again() {
    let release = Rc::new(Notify::new());
    let steps = [
        tool("send", to("Ravi")),
        held(&release, say("Sent.")),
        tool("open", to("Calculator")),
        say("Open."),
        tool("send", to("Ravi")),
        say("Ravi has it already."),
    ];
    let (session, world) = setup(steps, None);
    join!(session.submit(MAIL), async {
        tick().await;
        session.press(Answer::Yes);
        tick().await;
        session.submit("Open Calculator now, then go on").await;
    });
    assert_eq!(world.did(), ["send Ravi", "open Calculator"]);
    assert_eq!(world.open_questions(), 1);
}

// ---------------------------------------------------------------- stop

#[tokio::test]
async fn stop_holds_the_list_until_the_user_starts_it_again() {
    let release = Rc::new(Notify::new());
    let steps = [held(&release, tool("send", to("Ravi"))), say("Hello."), tool("open", to("Calendar")), say("Calendar is open.")];
    let (session, world) = setup(steps, None);
    join!(session.submit(MAIL), async {
        tick().await;
        session.submit("After this, open Calendar").await;
        session.stop().await;
        release.notify_one();
    });
    tick().await;
    assert!(world.did().is_empty() && !session.busy());
    assert_eq!(*world.list.borrow(), [("open Calendar".to_owned(), true, false)]);
    // Another task does not wake it.
    session.submit("hi").await;
    assert_eq!((world.did().len(), world.waits().len()), (0, 1));
    session.submit("continue").await;
    assert_eq!(world.did(), ["open Calendar"]);
    assert!(world.waits().is_empty());
}

#[tokio::test]
async fn a_spoken_stop_ends_the_task_and_holds_the_list() {
    for (words, asks) in
        [("ruko", false), ("Nahi, ruko", false), ("Stop, stop!", false), ("Band karo", true), ("stop", true), ("Rukiye", true), ("Ab ruko", true)]
    {
        let first = if asks { tool("send", to("Ravi")) } else { held(&Rc::default(), say("")) };
        let (session, world) = setup([first, say("Not sent.")], None);
        join!(session.submit(MAIL), async {
            tick().await;
            session.submit("After this, open Calendar").await;
            session.submit(words).await;
        });
        assert!(world.did().is_empty() && !session.busy(), "{words}");
        assert_eq!(*world.list.borrow(), [("open Calendar".to_owned(), true, false)], "{words}");
    }
}

#[tokio::test]
async fn a_spoken_stop_at_the_question_about_two_tasks_ends_both() {
    for words in ["ruko", "Rukiye", "Nahi, ruko"] {
        let (session, world) = setup([held(&Rc::default(), say(""))], None);
        world.follow.set("not sure");
        join!(session.submit(MAIL), async {
            tick().await;
            join!(session.submit("Open the bank page"), async {
                tick().await;
                assert_eq!(world.open_questions(), 1, "{words}");
                session.submit(words).await;
            });
        });
        assert!(world.did().is_empty() && !session.busy(), "{words}");
    }
}

#[tokio::test]
async fn stop_during_an_urgent_task_brings_nothing_back() {
    let steps = [tool("send", to("Ravi")), held(&Rc::default(), tool("open", to("Calculator"))), tool("send", to("Ravi")), say("Sent.")];
    let (session, world) = setup(steps, None);
    join!(session.submit(MAIL), async {
        tick().await;
        join!(session.submit("Open Calculator now, then resume"), async {
            tick().await;
            assert_eq!(*world.list.borrow(), [(MAIL.to_owned(), false, true)]);
            session.stop().await;
        });
    });
    assert!(world.did().is_empty() && !session.busy());
    assert_eq!(*world.list.borrow(), [(MAIL.to_owned(), true, true)]);
    // The user starts it again, and has to say yes again.
    join!(session.change_list(Change::Start), async {
        tick().await;
        assert!(world.did().is_empty());
        session.press(Answer::Yes);
    });
    assert_eq!(world.did(), ["send Ravi"]);
}

#[tokio::test]
async fn stop_ends_words_that_dost_still_sorts_and_an_answer_beside_the_task() {
    let release = Rc::new(Notify::new());
    let (session, world) = setup([held(&release, tool("send", to("Ravi")))], None);
    world.follow.set("question");
    world.beside.borrow_mut().push_back("1,240 rupees.");
    join!(session.submit(MAIL), async {
        tick().await;
        join!(session.submit("What was the amount?"), session.stop());
    });
    assert!(world.did().is_empty() && !session.busy() && world.errors.borrow().is_empty());
    assert_eq!(world.states.borrow().last(), Some(&"idle"));
}

#[tokio::test]
async fn a_question_at_the_end_of_a_task_comes_before_the_list() {
    let release = Rc::new(Notify::new());
    let steps = [held(&release, say("Which account should I use?")), say("The work account, then."), tool("open", to("Calendar")), say("Open.")];
    let (session, world) = setup(steps, None);
    join!(session.submit(MAIL), async {
        tick().await;
        session.submit("After this, open Calendar").await;
        release.notify_one();
    });
    assert!(world.did().is_empty() && !session.busy(), "Dost waits for the answer first");
    session.submit("The work account").await;
    assert_eq!(world.did(), ["open Calendar"]);
}

#[tokio::test]
async fn the_buttons_of_the_list_do_the_same_as_the_words() {
    let (session, world) = setup([held(&Rc::default(), say("")), tool("open", to("Music")), say("Music."), held(&Rc::default(), say(""))], None);
    join!(session.submit(MAIL), async {
        tick().await;
        session.submit("After this, open Calendar").await;
        session.submit("After this, play music").await;
        let ids: Vec<_> = session.list().iter().map(|t| t.id).collect();
        session.change_list(Change::Next(ids[1])).await;
        assert_eq!(world.waits(), ["play music", "open Calendar"]);
        session.change_list(Change::Remove(ids[0])).await;
        assert_eq!(world.waits(), ["play music"]);
        join!(session.change_list(Change::Now(ids[1])), async {
            tick().await;
            assert_eq!(world.did(), ["open Music"]);
            session.stop().await;
        });
    });
}

#[tokio::test]
async fn tasks_from_an_older_session_wait_for_the_user() {
    let (session, world) = setup([say("Hello."), tool("open", to("Calendar")), say("Open.")], None);
    session.keep(["open Calendar".to_owned()]);
    session.submit("hi").await;
    assert!(world.did().is_empty());
    session.submit("continue").await;
    assert_eq!(world.did(), ["open Calendar"]);
}

// ---------------------------------------------------------------- the words

#[test]
fn words_for_the_list_are_found_without_a_model() {
    for (text, when, task) in [
        ("After this, open Calendar.", When::After, "open Calendar"),
        ("Open Calendar after this", When::After, "Open Calendar"),
        ("when you're done, play some music", When::After, "play some music"),
        ("Iske baad Calendar kholo", When::After, "Calendar kholo"),
        ("इसके बाद कैलेंडर खोलो", When::After, "कैलेंडर खोलो"),
        ("এর পরে ক্যালেন্ডার খোলো", When::After, "ক্যালেন্ডার খোলো"),
        ("Do this next", When::Next, ""),
        ("Do the calendar next.", When::Next, "the calendar"),
        ("Next, open Calendar", When::Next, "open Calendar"),
        ("Do this now, then resume", When::Now, ""),
        ("Pause this and open Calculator, then resume", When::Now, "open Calculator"),
        ("Pehle calculator kholo, phir wapas isko karo", When::Now, "calculator kholo"),
        ("After this play music, please", When::After, "play music, please"),
        ("After this, call Ravi, then write to Asha", When::After, "call Ravi, then write to Asha"),
    ] {
        assert_eq!(asks_to_queue(text), Some((when, task.to_owned())), "{text}");
    }
    for text in [
        "What happens after this?",
        "Open the next one",
        "Click next",
        "next page",
        "Open Gmail and after that write to Ravi",
        "Click Save after that",
        "Open the link, then go on",
        "Send it to Asha instead of Ravi",
        "Stop this now and go back",
        "After this meeting, send Ravi the notes",
        "After this call, write to Ravi",
        "Yes, send it now, then continue",
        "do_laundry_next",
    ] {
        assert_eq!(asks_to_queue(text), None, "{text}");
    }
    for text in ["Forget it", "forget that please", "chhodo", "rehne do", "इसे छोड़ो"] {
        assert_eq!(clear_follow(text), Some(Follow::Drop), "{text}");
    }
    for text in ["What was the amount?", "kitna tha?", "Is it sent?", "बिल कितना था", "எவ்வளவு?"] {
        assert!(asks_about(text), "{text}");
    }
    for text in ["haan bhej do", "is ko bhej do", "are bhej do", "why not", "can you open it", "yes please"] {
        assert!(!asks_about(text), "{text}");
    }
    let list = ["open Calendar", "play music", "open Notepad"];
    assert_eq!(cancels("Cancel the calendar", list, false), Some(0));
    assert_eq!(cancels("music mat karo", list, false), Some(1));
    assert_eq!((cancels("music mat karo", list, true), cancels("music wala mat karo", list, true)), (None, Some(1)));
    for text in ["Cancel it", "Cancel my order", "open music", "cancel open"] {
        assert_eq!(cancels(text, list, false), None, "{text}");
    }
    for text in ["stop", "Ruko, ruko!", "band karo", "stop it now please", "रुको"] {
        assert!(ends_all(text), "{text}");
    }
    for text in ["stop the music", "no", "Stop this now and go back", "browser band karo", ""] {
        assert!(!ends_all(text), "{text}");
    }
    assert_eq!(opening("Nahi, iske baad gaana chalao"), (Some(false), "iske baad gaana chalao"));
    assert_eq!(opening("Haan ji. Bhej do"), (Some(true), "Bhej do"));
    assert_eq!((opening("haan nahi bhejo").0, opening("bhej do").0), (Some(false), None));
}

#[tokio::test]
async fn another_task_is_sure_when_its_three_kinds_are_sure_together() {
    struct Prism(Value);
    impl Decide for Prism {
        fn decide(&self, _: Value, _: Value) -> LocalBoxFuture<'_, Result<Value>> {
            Box::pin(async { Ok(json!({ "follow": self.0 })) })
        }
    }
    let read = async |choice: &str, probabilities: Value| {
        read_follow(&Prism(json!({ "choice": choice, "probabilities": probabilities })), MAIL, "", "Open Calculator").await.unwrap()
    };
    // Real numbers of "Open Calculator" and "iske baad calendar kholna".
    assert_eq!(read("new", json!({ "new": 0.59, "interrupt": 0.24, "after": 0.09, "change": 0.05 })).await, Some(Follow::New));
    assert_eq!(read("after", json!({ "after": 0.65, "interrupt": 0.11, "new": 0.12, "change": 0.08 })).await, Some(Follow::Queue(When::After)));
    // It can belong to the open task, or no kind is clear: then nobody guesses.
    assert_eq!(read("after", json!({ "after": 0.48, "change": 0.45 })).await, None);
    assert_eq!(read("new", json!({ "new": 0.41, "interrupt": 0.4, "after": 0.1 })).await, None);
    assert_eq!(read("change", json!({ "change": 0.6, "question": 0.4 })).await, None);
}
