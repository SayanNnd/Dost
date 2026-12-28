use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    future::pending,
    rc::Rc,
    time::Duration,
};

use dost_core::{
    Error, LocalBoxFuture, Result,
    agent::{
        echo::sounds_like,
        elder::{Again, Nag, Reminded},
        follow::{Follow, asks_for_language, clear_follow},
        handoff::wait_for_user,
        run::Chat,
        safety::{Answer, Decide},
        session::{Deps, Session, Show, is_echo, is_for_dost},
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
    /// What Prism thinks of new words in an open task, and how sure it is.
    follow: Cell<(&'static str, f64)>,
    /// How often Prism had to decide that.
    followed: Cell<u32>,
    /// What the planner, the gate and the check got as the request.
    goals: RefCell<Vec<String>>,
    /// The text and the language of each sentence that Dost said.
    spoken: RefCell<Vec<(String, String)>>,
    /// The ones among them that can have the voice of a family member.
    family: RefCell<Vec<String>>,
    states: RefCell<Vec<&'static str>>,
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
    fn decide(&self, state: Value, questions: Value) -> LocalBoxFuture<'_, Result<Value>> {
        if !self.allows(Model::Prism) {
            return Box::pin(async { Err(Error::new("off")) });
        }
        if let Some(goal) = state["user_request"].as_str() {
            self.goals.borrow_mut().push(goal.to_owned());
        }
        let answer = if questions.get("follow").is_some() {
            self.followed.set(self.followed.get() + 1);
            let (choice, sure) = self.follow.get();
            json!({ "follow": { "choice": choice, "probabilities": { choice: sure } } })
        } else if questions.get("multistep").is_some() {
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
    /// "HI" for Hindi, "BN" for Bengali.
    fn translate<'a>(&'a self, text: &'a str, language: &'a str) -> LocalBoxFuture<'a, Result<String>> {
        Box::pin(async move { Ok(format!("{} {text}", language[..2].to_uppercase())) })
    }

    fn speak<'a>(&'a self, text: &'a str, language: &'a str, _: &'a dyn Fn()) -> LocalBoxFuture<'a, Result<()>> {
        self.spoken.borrow_mut().push((text.to_owned(), language.to_owned()));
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

    fn speak_family<'a>(&'a self, text: &'a str, language: &'a str, on_start: &'a dyn Fn()) -> LocalBoxFuture<'a, Result<()>> {
        self.family.borrow_mut().push(text.to_owned());
        self.speak(text, language, on_start)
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
            Show::State(state) => self.states.borrow_mut().push(state.name()),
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
        follow: Cell::new(("change", 0.95)),
        followed: Cell::default(),
        goals: RefCell::default(),
        spoken: RefCell::default(),
        family: RefCell::default(),
        states: RefCell::default(),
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
async fn only_answers_and_reminders_can_have_the_voice_of_the_family() {
    let (session, world) = setup([now(call()), now(say("Mail chala gaya."))], "yes", 0.9, Voice::Quick);
    join!(session.submit("mail bhejo"), async {
        tick().await;
        // The question is on the screen and said again. Both times it is Dost who asks.
        session.again(Again::Same).await;
        assert!(world.spoken.borrow().len() == 2 && world.family.borrow().is_empty());
        session.press(Answer::Yes);
    });
    session.again(Again::Same).await;
    assert_eq!(*world.family.borrow(), ["Mail chala gaya."; 2]);
    session.announce("Main ghar par hoon.").await;
    assert_eq!(world.family.borrow().len(), 2);

    for words in ["Bijli ka bill 1,240 rupaye ka hai.", "OTP kisi ko mat batana.", "Kaunsa Ravi?"] {
        let (session, world) = setup([now(say(words))], "yes", 0.0, Voice::Quick);
        session.submit("batao").await;
        assert!(world.spoken.borrow().len() == 1 && world.family.borrow().is_empty(), "{words}");
    }
    for (what, count) in [("dawai lena", 1), ("pay the electricity bill", 0)] {
        let (session, world) = setup([], "yes", 0.0, Voice::Quick);
        join!(session.remind(what, pending(), async {}), async {
            tick().await;
            session.press(Answer::Yes);
        });
        assert_eq!((world.spoken.borrow().len(), world.family.borrow().len()), (1, count), "{what}");
    }
    // A saved task asks for a permission to start.
    let (session, world) = setup([], "no", 0.0, Voice::Quick);
    join!(session.offer("Asha ko mail karo", pending(), async {}), async {
        tick().await;
        session.press(Answer::No);
    });
    assert!(world.spoken.borrow().len() == 1 && world.family.borrow().is_empty());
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

#[test]
fn a_person_in_a_video_does_not_stop_the_feed_and_the_user_does() {
    for text in ["ruko", "Bas karo.", "stop scrolling", "scroll band karo", "बस करो", "Dost, WhatsApp kholo", "hey dost agla dikhao"] {
        assert!(is_for_dost(text), "{text}");
    }
    for text in ["dosto aaj hum banayenge ek nayi recipe", "you should never stop believing in yourself", "follow for more", "यह देखिए"] {
        assert!(!is_for_dost(text), "{text}");
    }
}

#[tokio::test]
async fn a_new_sentence_interrupts_the_work_and_the_history_stays_valid() {
    let release = Rc::new(Notify::new());
    let (session, world) = setup([held(&release, call()), now(say("Theek hai."))], "yes", 0.0, Voice::Quick);
    join!(session.submit("mail bhejo"), async {
        tick().await;
        join!(session.submit("nahi nahi"), async { release.notify_one() });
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
    let (session, world) = setup([now(say("Aapka mail bhej raha hoon"))], "yes", 0.9, Voice::Until(finish.clone()));
    join!(session.submit("x"), async {
        tick().await;
        session.heard_partial("aapka mail bhej");
        assert_eq!(world.hushed.get(), 0);
        session.heard_partial("ek aur kaam");
        assert_eq!(world.hushed.get(), 1);
        finish.notify_one();
    });
}

/// The first words of Saaras come in Latin letters. These are from the real one, on 28 December 2026: Dost asked in Hindi, and a voice talked into it.
#[test]
fn the_echo_of_dost_is_found_also_in_other_letters() {
    let said = "मैं रवि को यह मेल भेजने वाला हूँ: कल पाँच बजे मिलते हैं। क्या मैं भेज दूँ? हाँ या नहीं बोलिए।";
    for own in ["Main Ravi", "Kya main", "Kal pa", "Ravi ko yeh mail", "Kya main bhej doon", "haan ya nahi", "Kalpach puj"] {
        assert!(sounds_like(own, said), "{own}");
    }
    for user in [
        "Ruko kal",
        "With not tomor",
        "Ek min",
        "Many mee",
        "Naliki illa",
        "Date galat",
        "Ruko. Kal nahi.",
        "Meaning meeting",
        "Kal nahi parso",
        "Nahi nahi",
        "mat bhejo",
        "Asha ko bhejo",
        "Ruko",
    ] {
        assert!(!sounds_like(user, said), "{user}");
    }
    // An answer has the words of the question too: क्या मैं यह भेज दूँ and "haan bhej do" have the same sounds from the middle of a word.
    for (user, question) in [("Haan bhej do", "क्या मैं यह भेज दूँ?"), ("Haan bhej do", "Kya main yeh bhej doon?"), ("Haan kar do", "क्या मैं यह कर दूँ?")]
    {
        assert!(!sounds_like(user, question), "{user}");
    }
    let tamil = "நான் ரவிக்கு இந்த மெயிலை அனுப்பப் போகிறேன்";
    assert!(sounds_like("Naan Ravikku", tamil) && !sounds_like("Vendaam niruthu", tamil));
}

/// The user answers with the words of the question. The microphone hears the same words when Dost says them.
#[tokio::test]
async fn an_answer_with_the_words_of_dost_is_no_echo() {
    let finish = Rc::new(Notify::new());
    let (session, _world) = setup([now(say("Kya main Ravi ko kal 5 baje call karoon?"))], "yes", 0.0, Voice::Until(finish.clone()));
    join!(session.submit("x"), async {
        tick().await;
        for (heard, own) in [
            ("Kya main Ravi ko", true),
            ("Ravi ko kal 5 baje call karoon", true),
            ("Haan, Ravi ko kal 5 baje call karo", false),
            ("Ravi ko kal 7 baje call karo", false),
        ] {
            assert_eq!(session.is_own_voice(heard, session.begins()), own, "{heard}");
        }
        // The first words made Dost quiet, so somebody talks. After that only a quote is still an echo.
        let began = session.begins();
        assert!(!session.heard_partial("Asha ko kal"));
        assert!(!session.is_own_voice("Asha ko kal 5 baje call karoon", began));
        assert!(session.is_own_voice("Ravi ko kal 5 baje", began));
        finish.notify_one();
    });

    // Dost asks for these words itself. Who begins after its voice is the user.
    let nag = Nag { every_ms: 5000, times: 3, offer_ms: 5000 };
    let (session, _world) = setup([], "unclear", 0.0, Voice::Quick);
    let how = Cell::new(None);
    join!(session.remind_until("BP ki dawai", nag, pending(), async |end| how.set(Some(end))), async {
        tick().await;
        session.heard("or say later", None).await;
        assert!(how.get().is_none(), "the end of the sentence, from the microphone");
        sleep(Duration::from_millis(800)).await;
        session.heard_since("say later", None, session.begins()).await;
    });
    assert_eq!(how.get(), Some(Reminded::Later));
}

#[tokio::test]
async fn a_wish_in_the_moment_of_a_reminder_is_not_lost() {
    let (session, world) = setup([now(say("Theek hai."))], "change", 0.0, Voice::Quick);
    join!(session.remind("bijli ka bill", pending(), async { world.settled.set(world.settled.get() + 1) }), async {
        tick().await;
        session.submit("Asha ko phone karo").await;
    });
    assert_eq!((world.settled.get(), world.requests.borrow().len()), (1, 1));
}

#[tokio::test]
async fn a_saved_task_starts_only_after_a_yes() {
    for (button, runs) in [(Answer::Yes, 1), (Answer::No, 0)] {
        let (session, world) = setup([now(call()), now(say("ok"))], "yes", 0.0, Voice::Quick);
        join!(session.offer("bijli ka bill", pending(), async { world.settled.set(world.settled.get() + 1) }), async {
            tick().await;
            assert!(world.asked.borrow()[0].as_ref().unwrap().contains("time for this task: bijli ka bill"));
            session.press(button);
        });
        assert_eq!((world.sent.get(), world.settled.get()), (runs, 1), "{button:?}");
        assert!(!session.busy());
    }
}

#[tokio::test]
async fn a_stop_while_the_question_is_open_keeps_the_task() {
    for kind in ["offer", "remind", "point"] {
        let (session, world) = setup([now(call()), now(say("ok"))], "yes", 0.0, Voice::Quick);
        let settled = async { world.settled.set(world.settled.get() + 1) };
        join!(
            async {
                match kind {
                    "offer" => session.offer("bijli ka bill", pending(), settled).await,
                    "remind" => session.remind("bijli ka bill", pending(), settled).await,
                    _ => assert!(!session.point_to("bijli ka bill", "Laptop", pending(), settled).await),
                }
            },
            async {
                tick().await;
                session.stop().await;
            }
        );
        assert_eq!((world.sent.get(), world.settled.get()), (0, 0), "{kind}");
        assert!(world.asked.borrow().last().unwrap().is_none() && !session.busy());
    }
}

#[tokio::test]
async fn an_answer_on_another_device_closes_the_question_and_starts_nothing() {
    let answered = Rc::new(Notify::new());
    for task in [true, false] {
        let (session, world) = setup([now(call()), now(say("ok"))], "yes", 0.0, Voice::Quick);
        let settled = async { world.settled.set(world.settled.get() + 1) };
        join!(
            async {
                if task {
                    session.offer("bijli ka bill", answered.notified(), settled).await
                } else {
                    session.remind("bijli ka bill", answered.notified(), settled).await
                }
            },
            async {
                tick().await;
                assert!(world.asked.borrow()[0].as_ref().unwrap().contains("bijli ka bill"));
                answered.notify_one();
            }
        );
        assert_eq!((world.sent.get(), world.requests.borrow().len(), world.settled.get()), (0, 0, 1));
        assert!(world.asked.borrow().last().unwrap().is_none() && !session.busy());
    }
}

#[tokio::test]
async fn a_reminder_of_elder_mode_speaks_again_and_only_a_clear_answer_is_done() {
    let nag = Nag { every_ms: 80, times: 3, offer_ms: 80 };
    // Prism says "change" to everything here. The user's last words begin a request, and the reminder comes later.
    for (words, ended, spoken, requests) in [
        ("haan ho gaya", Reminded::Done, 1, 0),
        ("thodi der baad", Reminded::Later, 1, 0),
        ("abhi nahi li", Reminded::Later, 1, 0),
        ("ruko", Reminded::Later, 1, 0),
        ("Asha ko phone karo", Reminded::Later, 1, 1),
        ("I have not taken it", Reminded::Later, 1, 0),
        ("", Reminded::Missed, 3, 0),
    ] {
        let (session, world) = setup([now(say("Theek hai."))], "change", 0.0, Voice::Quick);
        let how = Cell::new(None);
        join!(session.remind_until("BP ki dawai", nag, pending(), async |end| how.set(Some(end))), async {
            tick().await;
            assert!(world.asked.borrow()[0].as_ref().unwrap().contains("It is time: BP ki dawai"));
            if !words.is_empty() {
                session.submit(words).await;
            }
        });
        assert_eq!(how.get(), Some(ended), "{words}");
        let count = world.spoken.borrow().iter().filter(|(text, _)| text.contains("It is time: BP ki dawai")).count();
        assert_eq!((count, world.requests.borrow().len(), world.sent.get()), (spoken, requests, 0), "{words}");
        assert!(!session.busy() && !session.asks());
    }
}

/// "Theek hai" can also mean "I will take it". And a stop that comes before the reminder can speak must not lose it.
#[tokio::test]
async fn an_okay_is_no_medicine_taken_and_a_stop_before_the_reminder_keeps_it() {
    let nag = Nag { every_ms: 5000, times: 3, offer_ms: 5000 };
    let (session, world) = setup([], "yes", 0.0, Voice::Quick);
    let how = Cell::new(None);
    join!(session.remind_until("BP ki dawai", nag, pending(), async |end| how.set(Some(end))), async {
        tick().await;
        for okay in ["theek hai", "haan", "dawai khatam ho gayi"] {
            session.submit(okay).await;
            assert!(how.get().is_none() && session.reminds(), "{okay}");
            assert!(world.spoken.borrow().last().unwrap().0.contains("Say when it is done"));
        }
        session.submit("Haan, le li").await;
    });
    assert_eq!(how.take(), Some(Reminded::Done));

    let release = Rc::new(Notify::new());
    let (session, _world) = setup([held(&release, say("ok"))], "yes", 0.0, Voice::Quick);
    join!(session.submit("x"), session.remind_until("BP ki dawai", nag, pending(), async |end| how.set(Some(end))), async {
        tick().await;
        session.stop().await;
    });
    assert_eq!(how.get(), Some(Reminded::Later));
}

/// Dost asks in the moment in which the user says "haan" to something else. In elder mode the words arrive some seconds after they began.
#[tokio::test]
async fn a_yes_that_began_before_the_question_allows_nothing() {
    let (session, world) = setup([now(call()), now(say("ok"))], "yes", 1.0, Voice::Quick);
    let before = session.begins();
    join!(session.submit("x"), async {
        tick().await;
        assert!(session.asks());
        session.heard_since("haan", None, before).await;
        tick().await;
        assert!(session.asks() && world.sent.get() == 0, "the question stays open");
        session.heard("haan", None).await;
    });
    assert_eq!(world.sent.get(), 1);
}

#[tokio::test]
async fn a_stop_or_another_device_ends_a_reminder_of_elder_mode_and_nobody_takes_it_for_done() {
    let nag = Nag { every_ms: 5000, times: 3, offer_ms: 5000 };
    for (stop, ended) in [(true, Reminded::Later), (false, Reminded::Gone)] {
        let (session, world) = setup([], "yes", 0.0, Voice::Quick);
        let (how, answered) = (Cell::new(None), Notify::new());
        join!(session.remind_until("BP ki dawai", nag, answered.notified(), async |end| how.set(Some(end))), async {
            tick().await;
            if stop {
                session.stop().await;
            } else {
                answered.notify_one();
            }
        });
        assert_eq!((how.get(), world.requests.borrow().len()), (Some(ended), 0));
        // Without a trusted person there is no offer to call.
        let before = world.asked.borrow().len();
        session.offer_family("BP ki dawai", nag, pending()).await;
        assert_eq!(world.asked.borrow().len(), before);
    }
}

#[tokio::test]
async fn a_task_of_another_device_never_starts_here() {
    for (button, skipped) in [(Answer::Yes, 0), (Answer::No, 1)] {
        let (session, world) = setup([now(call()), now(say("ok"))], "yes", 0.0, Voice::Quick);
        let skip = async { world.settled.set(world.settled.get() + 1) };
        join!(async { assert!(session.point_to("bijli ka bill", "Laptop", pending(), skip).await) }, async {
            tick().await;
            assert!(world.asked.borrow()[0].as_ref().unwrap().contains("You can start it here: Laptop"));
            session.press(button);
        });
        assert_eq!((world.sent.get(), world.requests.borrow().len(), world.settled.get()), (0, 0, skipped), "{button:?}");
        assert!(!session.busy());
    }
}

#[tokio::test]
async fn a_saved_task_waits_until_the_present_work_is_finished() {
    let release = Rc::new(Notify::new());
    let (session, world) = setup([held(&release, say("theek hai"))], "yes", 0.9, Voice::Quick);
    join!(session.submit("x"), async {
        tick().await;
        join!(session.offer("bill", pending(), async {}), async {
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
    let (session, world) = setup([held(&release, say("theek hai"))], "yes", 0.9, Voice::Quick);
    join!(session.submit("x"), async {
        tick().await;
        join!(session.offer("bill", pending(), async {}), session.submit("y"), session.stop());
    });
    assert!(world.asked.borrow().is_empty() && world.said.borrow().is_empty());
    assert_eq!(world.requests.borrow().len(), 1);
    assert!(!session.busy());
}

#[tokio::test]
async fn a_missing_voice_does_not_hide_the_answer() {
    let (session, world) = setup([now(say("Theek hai"))], "yes", 0.9, Voice::Broken);
    session.submit("x").await;
    assert_eq!(*world.said.borrow(), ["Theek hai"]);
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
    let (session, world) = setup([now(say("bill bhar raha hoon")), now(say("ok"))], "yes", 0.0, Voice::Broken);
    world.off.borrow_mut().push(Model::Bulbul);
    session.submit("bill bharo").await;
    assert!(world.errors.borrow().is_empty());
    session.heard("bill bhar raha hoon", None).await;
    assert_eq!(*world.said.borrow(), ["bill bhar raha hoon", "ok"]);
}

#[tokio::test]
async fn a_pause_drops_the_late_answer_and_only_the_user_continues() {
    let release = Rc::new(Notify::new());
    let (session, world) = setup([held(&release, call()), now(say("Mail taiyaar hai."))], "yes", 0.0, Voice::Quick);
    join!(session.submit("mail bhejo"), async {
        tick().await;
        session.pause("Paused").await;
        release.notify_one(); // The model answers too late.
    });
    tick().await;
    assert!(session.paused() && !session.busy());
    assert_eq!(world.sent.get(), 0);
    session.submit("continue").await;
    assert_eq!(*world.said.borrow(), ["Mail taiyaar hai."]);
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

#[test]
fn a_wish_for_a_language_is_only_about_the_words_of_dost() {
    for (text, code) in [
        ("Hindi mein bolo.", "hi-IN"),
        ("Switch to Bengali.", "bn-IN"),
        ("Say that in Hindi.", "hi-IN"),
        ("Can you say it in Tamil please?", "ta-IN"),
        ("हिंदी में बताओ।", "hi-IN"),
        ("বাংলায় বলো", "bn-IN"),
        ("தமிழில் பேசு", "ta-IN"),
        ("ab se Marathi mein baat karo", "mr-IN"),
        ("Haan, English mein bolo", "en-IN"),
    ] {
        let wish = asks_for_language(text).unwrap_or_else(|| panic!("{text}"));
        assert_eq!((wish.code, wish.rest.as_str(), wish.sure), (code, "", true), "{text}");
    }
    for (text, code, rest) in [
        ("Hindi mein bolo aur Calculator kholo.", "hi-IN", "Calculator kholo"),
        ("Find my electricity bill of 1,240 rupees and tell me in Hindi", "hi-IN", "Find my electricity bill of 1,240 rupees"),
        ("Switch to Bengali, send it", "bn-IN", "send it"),
    ] {
        let wish = asks_for_language(text).unwrap_or_else(|| panic!("{text}"));
        assert_eq!((wish.code, wish.rest.as_str()), (code, rest), "{text}");
    }
    for text in [
        "Write the email in Hindi.",
        "Reply to Ravi in English",
        "Play Hindi songs",
        "Open the Hindi page",
        "Hindi mein mat bolo",
        "Can you speak Hindi?",
        "Tell Ravi in Hindi that I am late",
        "Speak in Hindi and English",
        "Translate this page to Tamil",
        "Hindi",
    ] {
        assert_eq!(asks_for_language(text), None, "{text}");
    }
    assert!(!asks_for_language("Hindi mein").unwrap().sure);
}

#[test]
fn clear_words_need_no_model() {
    for text in ["Continue.", "go on", "haan, aage badho", "जारी रखो"] {
        assert_eq!(clear_follow(text), Some(Follow::Continue), "{text}");
    }
    for text in ["Forget it, open Calculator.", "chhodo, Calculator kholo"] {
        assert_eq!(clear_follow(text), Some(Follow::New), "{text}");
    }
    for text in ["dusra wala kholo", "pehla kholo", "Open that one.", "isko download karo", "ऊपर वाला खोलो", "tum kar do"] {
        assert_eq!(clear_follow(text), Some(Follow::Change), "{text}");
    }
    assert_eq!(clear_follow("forget it"), Some(Follow::Drop));
    for text in ["Open Calculator.", "Notepad kholo", "Actually, make it for Asha.", "Leave that field empty"] {
        assert_eq!(clear_follow(text), None, "{text}");
    }
}

const BILL: &str = "Find my latest electricity bill and tell me the amount and due date.";
const FOUND: &str = "Your bill is 1,240 rupees, due on 5 January.";

fn open() -> Value {
    let mut open = call();
    open["message"]["tool_calls"][0]["function"]["name"] = "open".into();
    open
}

#[tokio::test]
async fn another_language_does_not_stop_the_task_and_its_late_answer_comes_in_that_language() {
    for (spoken, plans) in [(true, false), (true, true), (false, false), (false, true)] {
        let release = Rc::new(Notify::new());
        // The model wrote this answer before it knew about the wish.
        let (session, world) = setup([now(open()), held(&release, say(FOUND))], "yes", 0.0, Voice::Quick);
        world.plans.set(plans);
        join!(session.submit(BILL), async {
            tick().await;
            // The recognizer can hear the words as English. The words count.
            if spoken {
                session.heard("Hindi mein bolo.", Some("en-IN")).await
            } else {
                session.submit("Hindi mein bolo.").await
            }
            assert!(session.busy() && world.said.borrow().is_empty());
            release.notify_one();
        });
        assert_eq!(*world.said.borrow(), [format!("HI {FOUND}")]);
        assert_eq!(*world.spoken.borrow(), [(format!("HI {FOUND}"), "hi-IN".to_owned())]);
        // Two requests: nothing started again. The check still has the whole task and nothing else.
        assert_eq!((world.requests.borrow().len(), world.planned.get()), (2, u32::from(plans)));
        assert!(world.goals.borrow().iter().all(|goal| goal == BILL), "{:?}", world.goals.borrow());
    }
}

#[tokio::test]
async fn the_model_hears_about_the_language_and_it_stays() {
    let (session, world) = setup([now(say("আপনার বিল ১২৪০ টাকা।")), now(say("ঠিক আছে।"))], "yes", 0.0, Voice::Quick);
    session.submit("Switch to Bengali and find my bill").await;
    assert!(world.read.borrow().contains("talk to them in Bengali"));
    // An answer in the right letters stays as it is, and English words do not change the language back.
    session.heard("thank you so much", Some("en-IN")).await;
    assert_eq!(*world.said.borrow(), ["আপনার বিল ১২৪০ টাকা।", "ঠিক আছে।"]);
    assert!(world.spoken.borrow().iter().all(|(_, language)| language == "bn-IN"));
}

#[tokio::test]
async fn the_open_question_comes_again_in_the_new_language_and_nothing_is_allowed() {
    let (session, world) = setup([now(call()), now(say("ঠিক আছে।"))], "yes", 0.9, Voice::Quick);
    join!(session.submit("Draft an email to Ravi and send it"), async {
        tick().await;
        session.submit("Switch to Bengali.").await;
        tick().await;
        let asked: Vec<_> = world.asked.borrow().iter().flatten().cloned().collect();
        assert_eq!(asked.len(), 2);
        assert!(asked[0].starts_with("HI ") && asked[1].starts_with("BN "));
        assert_eq!(asked[0][3..], asked[1][3..]);
        assert_eq!(world.spoken.borrow().last().unwrap().1, "bn-IN");
        assert_eq!((world.sent.get(), session.busy()), (0, true));
        session.heard("haan bhej do", Some("hi-IN")).await;
    });
    assert_eq!(world.sent.get(), 1);
}

#[tokio::test]
async fn a_new_task_ends_the_old_one_while_it_works_waits_or_is_paused() {
    for paused in [false, true] {
        let release = Rc::new(Notify::new());
        let (session, world) = setup([held(&release, call()), now(open()), now(say("Calculator khul gaya."))], "yes", 0.0, Voice::Quick);
        world.follow.set(("new", 0.95));
        world.plans.set(true);
        join!(session.submit("Find my electricity bill."), async {
            tick().await;
            if paused {
                session.pause("Paused").await;
            }
            // The old answer comes too late, and it wants to send something.
            join!(session.submit("Open Calculator."), async { release.notify_one() });
        });
        assert_eq!(world.sent.get(), 0);
        assert_eq!(*world.said.borrow(), ["Calculator khul gaya."]);
        assert_eq!(world.goals.borrow().last().unwrap(), "Open Calculator.");
        assert!(world.read.borrow().contains("this is a new task") && !session.paused());
    }

    // The same while a question is open. A yes after that belongs to nothing.
    let (session, world) = setup([now(call()), now(open()), now(say("Calculator khul gaya."))], "change", 0.9, Voice::Quick);
    world.follow.set(("new", 0.95));
    join!(session.submit("Send the mail to Ravi"), async {
        tick().await;
        session.submit("Open Calculator.").await;
    });
    session.press(Answer::Yes);
    assert_eq!((world.sent.get(), world.asked.borrow().last().unwrap()), (0, &None));
    assert_eq!(*world.said.borrow(), ["Calculator khul gaya."]);
    assert_eq!(world.goals.borrow().last().unwrap(), "Open Calculator.");
}

#[tokio::test]
async fn a_correction_keeps_the_task_and_asks_again() {
    let (session, world) = setup([now(call()), now(call()), now(say("Bhej diya."))], "change", 0.9, Voice::Quick);
    join!(session.submit("Draft an email to Ravi."), async {
        tick().await;
        join!(session.submit("Actually, make it for Asha."), async {
            tick().await;
            // The first question is over. This is a new one, for the new draft.
            assert_eq!(world.asked.borrow().iter().flatten().count(), 2);
            assert_eq!(world.sent.get(), 0);
            session.press(Answer::Yes);
        });
    });
    assert_eq!(world.sent.get(), 1);
    assert_eq!(world.goals.borrow().last().unwrap(), "Draft an email to Ravi.\nActually, make it for Asha.");
    assert!(!world.read.borrow().contains("this is a new task"));
}

#[tokio::test]
async fn says_a_result_again_without_doing_it_again() {
    let (session, world) = setup([now(call()), now(say("I sent the mail."))], "yes", 0.0, Voice::Quick);
    session.submit("Send the mail").await;
    session.submit("Say that in Hindi.").await;
    // The script has no more answers, so the model was not asked again.
    assert_eq!((world.sent.get(), world.requests.borrow().len()), (1, 2));
    assert_eq!(*world.said.borrow(), ["I sent the mail.", "HI I sent the mail."]);
    assert_eq!(world.spoken.borrow().last().unwrap().1, "hi-IN");
    assert!(!session.busy());
}

#[tokio::test]
async fn a_language_wakes_no_paused_task() {
    let release = Rc::new(Notify::new());
    let (session, world) = setup([held(&release, call()), now(say("ভেজ দিয়েছি"))], "yes", 0.0, Voice::Quick);
    join!(session.submit("mail bhejo"), async {
        tick().await;
        session.pause("Paused").await;
        release.notify_one();
    });
    session.submit("Switch to Bengali.").await;
    assert!(session.paused() && !session.busy());
    assert_eq!((world.sent.get(), world.requests.borrow().len()), (0, 1));
    assert!(world.said.borrow()[0].contains("still paused"));
    assert_eq!(world.states.borrow().last(), Some(&"paused"));
    session.submit("continue").await;
    assert_eq!(world.said.borrow().last().unwrap(), "ভেজ দিয়েছি");
    assert_eq!(world.followed.get(), 0, "a plain continue needs no model");
}

#[tokio::test]
async fn a_language_and_a_task_in_one_sentence() {
    let release = Rc::new(Notify::new());
    let (session, world) = setup([held(&release, call()), now(open()), now(say("Calculator is open."))], "yes", 0.0, Voice::Quick);
    world.follow.set(("new", 0.95));
    join!(session.submit("Find my electricity bill."), async {
        tick().await;
        join!(session.submit("Hindi mein bolo aur Calculator kholo."), async { release.notify_one() });
    });
    assert_eq!(world.sent.get(), 0);
    assert_eq!(world.goals.borrow().last().unwrap(), "Calculator kholo");
    // The model did not follow the wish, so Dost translates its answer.
    assert_eq!(*world.said.borrow(), ["HI Calculator is open."]);
}

#[tokio::test]
async fn words_that_can_mean_two_things_go_on_alone_and_dost_asks_nothing() {
    let release = Rc::new(Notify::new());
    let (session, world) = setup([held(&release, call()), now(open()), now(say("ok"))], "yes", 0.0, Voice::Quick);
    world.follow.set(("new", 0.5));
    join!(session.submit("Find my electricity bill."), async {
        tick().await;
        join!(session.submit("Open the bank page"), async { release.notify_one() });
    });
    assert_eq!(world.sent.get(), 0);
    assert_eq!(world.goals.borrow().last().unwrap(), "Open the bank page");
    assert!(world.asked.borrow().is_empty() && !session.busy());
    assert_eq!(*world.said.borrow(), ["ok"]);
}

#[tokio::test]
async fn a_yes_counts_right_after_the_words_yes_or_no_and_a_longer_echo_does_not() {
    let (session, world) = setup([now(call()), now(say("ok"))], "yes", 0.9, Voice::Quick);
    join!(session.submit("mail bhejo"), async {
        tick().await;
        let question = world.spoken.borrow().last().unwrap().0.clone();
        session.heard(&question, None).await; // The microphone hears Dost.
        tick().await;
        assert_eq!(world.sent.get(), 0);
        session.heard("Yes.", None).await;
    });
    assert_eq!(world.sent.get(), 1);
}

#[tokio::test]
async fn a_plain_no_counts_also_right_after_the_words_yes_or_no() {
    let (session, world) = setup([now(call()), now(say("ok"))], "unclear", 0.9, Voice::Quick);
    join!(session.submit("mail bhejo"), async {
        tick().await;
        session.heard("umm accha woh", None).await;
        session.heard("No.", None).await;
        tick().await;
        assert!(!session.busy());
    });
    assert_eq!(world.sent.get(), 0);
}

#[tokio::test]
async fn a_new_tone_counts_from_the_next_answer_in_the_same_talk() {
    let (session, world) = setup([now(say("Namaste.")), now(say("Arre!")), now(say("Theek."))], "yes", 0.0, Voice::Quick);
    let ask = async |words: &str, style: &str| {
        session.set_style(style.into());
        session.submit(words).await;
        world.read.borrow().clone()
    };
    assert!(!ask("hello", "").await.contains("STYLE"));
    let read = ask("kaise ho", "STYLE one").await;
    assert!(read.contains("STYLE one") && read.contains("hello") && read.contains("Namaste."), "{read}");
    let read = ask("aur batao", "STYLE two").await;
    assert!(read.contains("STYLE two") && !read.contains("STYLE one") && read.contains("kaise ho"), "{read}");
}

#[test]
fn knows_typed_english_from_hindi_in_english_letters() {
    for text in ["Turn off the torch", "Call Swiggy customer care for me", "find a veg biryani near me"] {
        assert!(dost_core::agent::session::reads_english(text), "{text}");
    }
    for text in ["torch band karo", "mummy ko call karo", "Instagram kholo aur the reels dikhao", "मौसम बताओ", "YouTube", "kal 7 baje ka alarm lagao"]
    {
        assert!(!dost_core::agent::session::reads_english(text), "{text}");
    }
}

#[tokio::test]
async fn words_after_a_task_that_is_done_need_no_question_about_it() {
    let (session, world) = setup([now(say("The torch is on.")), now(say("The torch is off."))], "yes", 0.0, Voice::Quick);
    session.submit("Turn on the torch").await;
    world.follow.set(("new", 0.5));
    session.submit("Turn off the torch").await;
    assert!(world.asked.borrow().is_empty());
    assert_eq!(world.said.borrow().len(), 2);
}
