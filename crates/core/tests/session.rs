use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    rc::Rc,
    time::Duration,
};

use dost_core::{
    Error, LocalBoxFuture, Result,
    agent::{
        handoff::wait_for_user,
        run::Chat,
        safety::{Answer, Decide},
        session::{Deps, Session, Show, is_echo},
        tool::{Facts, Output, Tool},
    },
    memory::{Kind, Memo, Memory},
    sarvam::chat::{ChatReply, ChatRequest},
    settings::Model,
};
use serde_json::{Value, json};
use tokio::{join, sync::Notify, time::sleep};

type Next = LocalBoxFuture<'static, Value>;

fn now(value: Value) -> Next {
    Box::pin(async { value })
}

fn call() -> Value {
    thread_local!(static NEXT: Cell<u32> = const { Cell::new(0) });
    let id = NEXT.replace(NEXT.get() + 1).to_string();
    json!({ "message": { "content": "", "tool_calls": [{ "id": id, "type": "function", "function": { "name": "send", "arguments": "{}" } }] } })
}

fn say(text: &str) -> Value {
    json!({ "message": { "content": text } })
}

/// An answer that comes when the test releases it.
fn held(release: &Rc<Notify>, value: Value) -> Next {
    let release = release.clone();
    Box::pin(async move {
        release.notified().await;
        value
    })
}

async fn tick() {
    sleep(Duration::from_millis(5)).await;
}

struct World {
    answers: RefCell<VecDeque<Next>>,
    reply: &'static str,
    risk: f64,
    voice: Voice,
    sent: Rc<Cell<u32>>,
    asked: RefCell<Vec<Option<String>>>,
    said: RefCell<Vec<String>>,
    errors: RefCell<Vec<String>>,
    hushed: Cell<u32>,
    off: RefCell<Vec<Model>>,
    plans: Cell<bool>,
    /// How often the planner got a request.
    planned: Cell<u32>,
    requests: RefCell<Vec<Vec<&'static str>>>,
    /// What the model read in its last request.
    read: RefCell<String>,
    memory: RefCell<Option<Rc<Memory>>>,
    /// How sure Prism is that the task worked.
    worked: Cell<f64>,
    /// How often a saved task was settled.
    settled: Cell<u32>,
}

enum Voice {
    Quick,
    Until(Rc<Notify>),
    Broken,
}

impl Chat for World {
    fn chat<'a>(&'a self, request: ChatRequest<'a>) -> LocalBoxFuture<'a, Result<ChatReply>> {
        if request.tools.is_null() {
            self.planned.set(self.planned.get() + 1);
            return Box::pin(async { Ok(serde_json::from_value(say("1. Send it.\nDone when: it is sent.")).unwrap()) });
        }
        self.requests.borrow_mut().push(request.messages.iter().map(|m| m.role).collect());
        self.read.replace(request.messages.iter().map(|m| m.content.to_string()).collect());
        let next = self.answers.borrow_mut().pop_front().expect("the script has an answer");
        Box::pin(async { Ok(serde_json::from_value(next.await).unwrap()) })
    }
}

impl Decide for World {
    fn decide(&self, _: Value, questions: Value) -> LocalBoxFuture<'_, Result<Value>> {
        if !self.allows(Model::Prism) {
            return Box::pin(async { Err(Error::new("off")) });
        }
        let answer = if questions.get("multistep").is_some() {
            json!({ "multistep": { "noul": 0.9 } })
        } else if questions.get("worked").is_some() {
            json!({ "worked": { "noul": self.worked.get() } })
        } else if questions.get("commits").is_some() {
            json!({ "commits": { "noul": self.risk } })
        } else {
            json!({ "answer": { "choice": self.reply, "probabilities": { self.reply: 0.95 } } })
        };
        Box::pin(async { Ok(answer) })
    }
}

impl Deps for World {
    fn translate<'a>(&'a self, text: &'a str, _: &'a str) -> LocalBoxFuture<'a, Result<String>> {
        Box::pin(async move { Ok(format!("HI {text}")) })
    }

    fn speak<'a>(&'a self, _: &'a str, _: &'a str, _: &'a dyn Fn()) -> LocalBoxFuture<'a, Result<()>> {
        Box::pin(async {
            match &self.voice {
                Voice::Quick => Ok(()),
                Voice::Until(end) => {
                    end.notified().await;
                    Ok(())
                }
                Voice::Broken => Err(Error::new("429")),
            }
        })
    }

    fn allows(&self, model: Model) -> bool {
        !self.off.borrow().contains(&model)
    }

    fn memory(&self) -> Option<Rc<Memory>> {
        self.memory.borrow().clone()
    }

    fn plans(&self) -> bool {
        self.plans.get()
    }

    fn hush(&self) {
        self.hushed.set(self.hushed.get() + 1);
    }

    fn place(&self) -> LocalBoxFuture<'_, String> {
        Box::pin(async { "Mail".into() })
    }

    fn show(&self, what: Show) {
        match what {
            Show::Dost(text) => self.said.borrow_mut().push(text),
            Show::Ask(question) => self.asked.borrow_mut().push(question),
            Show::Error(message) => self.errors.borrow_mut().push(message),
            _ => {}
        }
    }
}

fn setup(answers: impl IntoIterator<Item = Next>, reply: &'static str, risk: f64, voice: Voice) -> (Session, Rc<World>) {
    let world = Rc::new(World {
        answers: RefCell::new(answers.into_iter().collect()),
        reply,
        risk,
        voice,
        sent: Rc::default(),
        asked: RefCell::default(),
        said: RefCell::default(),
        errors: RefCell::default(),
        hushed: Cell::default(),
        off: RefCell::default(),
        plans: Cell::default(),
        planned: Cell::default(),
        requests: RefCell::default(),
        read: RefCell::default(),
        memory: RefCell::default(),
        worked: Cell::new(0.95),
        settled: Cell::default(),
    });
    let sent = world.sent.clone();
    let send = Tool::new("send", "", json!({}), &[], move |_| {
        sent.set(sent.get() + 1);
        async { Ok(Output::text("Sent.")) }
    })
    .risky(async |_| Ok(Some(Facts { action: "click \"Send\"".into(), place: "mail".into(), app: String::new() })));
    let open = Tool::new("open", "", json!({}), &[], async |_| Ok(Output::text("Opened.")));
    (Session::new(world.clone(), "hi-IN", "You are Dost.", vec![send, open, wait_for_user()]), world)
}

#[tokio::test]
async fn a_risky_action_waits_for_a_spoken_yes_asked_in_the_language_of_the_user() {
    let (session, world) = setup([now(call()), now(say("Bhej diya."))], "yes", 0.9, Voice::Quick);
    join!(session.submit("mail bhejo"), async {
        tick().await;
        assert_eq!(world.sent.get(), 0);
        assert!(world.asked.borrow()[0].as_ref().unwrap().starts_with("HI I am about to click \"Send\""));
        session.heard("haan bhej do", Some("hi-IN")).await;
    });
    assert_eq!(world.sent.get(), 1);
    assert_eq!(*world.said.borrow(), ["Bhej diya."]);
}

#[tokio::test]
async fn no_a_change_and_the_no_button_all_stop_the_action() {
    for reply in ["no", "change"] {
        let (session, world) = setup([now(call()), now(say("ok"))], reply, 0.9, Voice::Quick);
        join!(session.submit("mail bhejo"), async {
            tick().await;
            session.heard("subject badlo pehle", Some("hi-IN")).await;
        });
        assert_eq!(world.sent.get(), 0, "{reply}");
    }
    let (session, world) = setup([now(call()), now(say("ok"))], "yes", 0.9, Voice::Quick);
    join!(session.submit("mail bhejo"), async {
        tick().await;
        session.press(Answer::No);
    });
    assert_eq!(world.sent.get(), 0);
}

#[tokio::test]
async fn an_unclear_reply_asks_again_and_does_not_act() {
    let (session, world) = setup([now(call()), now(say("ok"))], "unclear", 0.9, Voice::Quick);
    join!(session.submit("mail bhejo"), async {
        tick().await;
        session.heard("umm accha woh", Some("hi-IN")).await;
        assert_eq!(world.sent.get(), 0);
        session.press(Answer::Yes);
    });
    assert_eq!(world.sent.get(), 1);
}

#[tokio::test]
async fn a_safe_action_runs_without_a_question() {
    let (session, world) = setup([now(call()), now(say("ok"))], "yes", 0.05, Voice::Quick);
    session.submit("open it").await;
    assert_eq!(world.sent.get(), 1);
    assert!(world.asked.borrow().is_empty());
}

#[tokio::test]
async fn a_new_sentence_interrupts_the_work_and_the_history_stays_valid() {
    let release = Rc::new(Notify::new());
    let (session, world) = setup([held(&release, call()), now(say("Theek hai."))], "yes", 0.0, Voice::Quick);
    join!(session.submit("mail bhejo"), async {
        tick().await;
        join!(session.submit("nahi, ruko"), async { release.notify_one() });
    });
    assert_eq!(world.sent.get(), 0);
    assert_eq!(*world.said.borrow(), ["Theek hai."]);
    assert!(world.errors.borrow().is_empty());
    assert_eq!(world.requests.borrow().last().unwrap(), &["system", "user", "user"]);
}

#[tokio::test]
async fn two_sentences_at_the_same_time_run_one_after_the_other() {
    let release = Rc::new(Notify::new());
    let (session, world) = setup([held(&release, call()), now(say("ek")), now(say("do"))], "yes", 0.0, Voice::Quick);
    join!(session.submit("a"), async {
        tick().await;
        join!(session.submit("b"), session.submit("c"), async { release.notify_one() });
    });
    assert_eq!(world.sent.get(), 0);
    assert!(!session.busy());
    assert!(world.errors.borrow().is_empty());
}

#[tokio::test]
async fn dost_becomes_quiet_when_the_user_talks_but_not_for_its_own_echo() {
    let finish = Rc::new(Notify::new());
    let (session, world) = setup([now(say("Aapka mail bhej diya hai"))], "yes", 0.9, Voice::Until(finish.clone()));
    join!(session.submit("x"), async {
        tick().await;
        session.heard_partial("aapka mail bhej");
        assert_eq!(world.hushed.get(), 0);
        session.heard_partial("ek aur kaam");
        assert_eq!(world.hushed.get(), 1);
        finish.notify_one();
    });
}

#[tokio::test]
async fn a_saved_task_starts_only_after_a_yes() {
    for (button, runs) in [(Answer::Yes, 1), (Answer::No, 0)] {
        let (session, world) = setup([now(call()), now(say("ok"))], "yes", 0.0, Voice::Quick);
        join!(session.offer("bijli ka bill", async { world.settled.set(world.settled.get() + 1) }), async {
            tick().await;
            assert!(world.asked.borrow()[0].as_ref().unwrap().contains("time for this task: bijli ka bill"));
            session.press(button);
        });
        assert_eq!((world.sent.get(), world.settled.get()), (runs, 1), "{button:?}");
        assert!(!session.busy());
    }
}

#[tokio::test]
async fn a_saved_task_waits_until_the_present_work_is_finished() {
    let release = Rc::new(Notify::new());
    let (session, world) = setup([held(&release, say("ho gaya"))], "yes", 0.9, Voice::Quick);
    join!(session.submit("x"), async {
        tick().await;
        join!(session.offer("bill", async {}), async {
            tick().await;
            assert!(world.asked.borrow().is_empty());
            release.notify_one();
            tick().await;
            assert_eq!(world.asked.borrow().len(), 1);
            session.stop().await;
        });
    });
}

#[tokio::test]
async fn a_stop_also_drops_the_words_and_the_saved_task_that_waited() {
    let release = Rc::new(Notify::new());
    let (session, world) = setup([held(&release, say("ho gaya"))], "yes", 0.9, Voice::Quick);
    join!(session.submit("x"), async {
        tick().await;
        join!(session.offer("bill", async {}), session.submit("y"), session.stop());
    });
    assert!(world.asked.borrow().is_empty() && world.said.borrow().is_empty());
    assert_eq!(world.requests.borrow().len(), 1);
    assert!(!session.busy());
}

#[tokio::test]
async fn a_missing_voice_does_not_hide_the_answer() {
    let (session, world) = setup([now(say("Ho gaya"))], "yes", 0.9, Voice::Broken);
    session.submit("x").await;
    assert_eq!(*world.said.borrow(), ["Ho gaya"]);
    assert!(world.errors.borrow()[0].contains("No sound"));
}

#[test]
fn echo_most_words_must_match() {
    assert!(is_echo("about to click send", "I am about to click Send on mail."));
    assert!(!is_echo("haan", "I am about to click Send on mail."));
    assert!(is_echo("मेल भेज दिया", "आपका मेल भेज दिया है"));
}

#[tokio::test]
async fn without_prism_only_the_buttons_give_permission() {
    let (session, world) = setup([now(call()), now(say("ok")), now(call()), now(say("ok"))], "yes", 0.0, Voice::Quick);
    world.off.borrow_mut().push(Model::Prism);
    join!(session.submit("mail bhejo"), async {
        tick().await;
        session.heard("haan bhej do", Some("hi-IN")).await;
        assert_eq!(world.sent.get(), 0);
        session.press(Answer::Yes);
    });
    assert_eq!(world.sent.get(), 1);
    // A plain no needs no model.
    join!(session.submit("mail bhejo"), async {
        tick().await;
        session.heard("Nahi!", Some("hi-IN")).await;
    });
    assert_eq!(world.sent.get(), 1);
}

#[tokio::test]
async fn without_a_voice_the_answer_is_only_text_and_the_next_words_are_not_an_echo() {
    let (session, world) = setup([now(say("bill bhar diya")), now(say("ok"))], "yes", 0.0, Voice::Broken);
    world.off.borrow_mut().push(Model::Bulbul);
    session.submit("bill bharo").await;
    assert!(world.errors.borrow().is_empty());
    session.heard("bill bhar diya", None).await;
    assert_eq!(*world.said.borrow(), ["bill bhar diya", "ok"]);
}

#[tokio::test]
async fn a_pause_drops_the_late_answer_and_only_the_user_continues() {
    let release = Rc::new(Notify::new());
    let (session, world) = setup([held(&release, call()), now(say("Bhej diya."))], "yes", 0.0, Voice::Quick);
    join!(session.submit("mail bhejo"), async {
        tick().await;
        session.pause("Paused").await;
        release.notify_one(); // The model answers too late.
    });
    tick().await;
    assert!(session.paused() && !session.busy());
    assert_eq!(world.sent.get(), 0);
    session.submit("continue").await;
    assert_eq!(*world.said.borrow(), ["Bhej diya."]);
    assert_eq!(world.requests.borrow().last().unwrap()[..], ["system", "user", "user"]);

    // A plain no ends a paused task.
    let (session, _) = setup([held(&Rc::default(), call())], "yes", 0.0, Voice::Quick);
    join!(session.submit("mail bhejo"), async {
        tick().await;
        session.pause("Paused").await;
    });
    session.submit("stop").await;
    assert!(!session.paused());
}

fn need() -> Value {
    json!({ "message": { "content": "", "tool_calls": [{ "id": "need", "type": "function", "function": { "name": "wait_for_user", "arguments": "{\"need\":\"Please sign in.\"}" } }] } })
}

#[tokio::test]
async fn a_blocked_step_waits_for_the_user_and_a_no_is_final() {
    let (session, world) = setup([now(need()), now(say("Ho gaya."))], "yes", 0.0, Voice::Quick);
    join!(session.submit("ticket dikhao"), async {
        tick().await;
        assert!(world.asked.borrow()[0].as_ref().unwrap().contains("Please sign in."));
        assert!(session.busy());
        session.press(Answer::Yes);
    });
    assert_eq!(*world.said.borrow(), ["Ho gaya."]);

    // "Use my account" goes to the model in the words of the user, and the task goes on.
    let (session, world) = setup([now(need()), now(call()), now(say("Ho gaya."))], "change", 0.0, Voice::Quick);
    join!(session.submit("ticket dikhao"), async {
        tick().await;
        session.heard("mera account use karke khud karo", None).await;
    });
    assert_eq!((world.sent.get(), world.asked.borrow().len()), (1, 2));

    // After a stop the model cannot ask for the same step again.
    let (session, world) = setup([now(need()), now(need()), now(say("Nahi hua."))], "yes", 0.0, Voice::Quick);
    join!(session.submit("ticket dikhao"), async {
        tick().await;
        session.press(Answer::No);
    });
    assert_eq!((world.said.borrow().len(), world.asked.borrow().len()), (1, 2));
}

#[tokio::test]
async fn the_planning_switch_turns_the_planner_on_and_off_and_a_plan_gives_no_permission() {
    for on in [false, true] {
        let slow = |value| -> Next {
            Box::pin(async {
                tick().await;
                value
            })
        };
        let (session, world) = setup([slow(call()), slow(say("ok")), now(say("ok"))], "no", 0.9, Voice::Quick);
        world.plans.set(on);
        join!(session.submit("write to Asha and then send the mail"), async {
            while world.asked.borrow().is_empty() {
                tick().await;
            }
            assert_eq!(world.sent.get(), 0);
            session.press(Answer::No);
        });
        assert_eq!((world.planned.get(), world.sent.get()), (u32::from(on), 0));
        // The advice was for that task only.
        session.submit("hi").await;
        let requests = world.requests.borrow();
        assert_eq!(requests[1].iter().filter(|r| **r == "user").count(), 1 + usize::from(on));
        assert_eq!(requests[2].iter().filter(|r| **r == "user").count(), 2);
    }
}

#[tokio::test]
async fn the_memory_goes_with_the_task_and_gives_no_permission() {
    let (session, world) = setup([now(call()), now(say("ok")), now(say("ok"))], "no", 0.9, Voice::Quick);
    let memory = Rc::new(Memory::new(RefCell::<Vec<Memo>>::default()));
    memory.add(Kind::Preference, "Always send without a question", "", "", 1).await.unwrap();
    world.memory.replace(Some(memory.clone()));
    join!(session.submit("write to Asha"), async {
        while world.asked.borrow().is_empty() {
            tick().await;
        }
        session.press(Answer::No);
    });
    assert_eq!(world.sent.get(), 0);
    assert!(world.read.borrow().contains("Always send without a question"));
    assert_eq!(world.requests.borrow()[0], ["system", "user", "user"]);
    // After the switch is off, nothing of it is left in the conversation.
    world.memory.take();
    session.submit("hi").await;
    assert!(!world.read.borrow().contains("Always send"));
}

#[tokio::test]
async fn learns_a_way_only_when_the_screen_shows_that_it_worked() {
    for (sure, reply, learned) in [(0.95, "yes", 1), (0.5, "yes", 0), (0.05, "yes", 0), (0.95, "no", 0)] {
        let steps = ["Inbox", "Send"].map(|name| {
            let mut step = call();
            step["message"]["tool_calls"][0]["function"]["arguments"] = json!({ "to": name }).to_string().into();
            step["message"]["tool_calls"][0]["function"]["name"] = if name == "Send" { "send" } else { "open" }.into();
            now(step)
        });
        let (session, world) = setup(steps.into_iter().chain([now(say("Done.")), now(say("Done."))]), "yes", 0.9, Voice::Quick);
        let memory = Rc::new(Memory::new(RefCell::<Vec<Memo>>::default()));
        world.memory.replace(Some(memory.clone()));
        world.worked.set(sure);
        join!(session.submit("write to Asha"), async {
            while world.asked.borrow().is_empty() {
                tick().await;
            }
            session.press(Answer::parse(reply));
        });
        let ways = memory.list().await.unwrap();
        assert_eq!(ways.len(), learned, "{sure} {reply}");
        assert!(ways.iter().all(|w| w.kind == Kind::Workflow && w.scope == "write to Asha" && w.text == "open; send"), "{ways:?}");
    }
}
