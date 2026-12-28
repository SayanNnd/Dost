//! "Mujhe sikhao": the user does the steps, and Dost only looks, circles and says.
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    rc::Rc,
    time::Duration,
};

use dost_core::{
    LocalBoxFuture, Result,
    agent::{
        guide::{Card, Goal, Help, Pace, Screen, Until, asks_to_learn, guide_tool},
        run::Chat,
        safety::Decide,
        session::{Deps, Session, Show},
        tool::{Output, Tool},
    },
    memory::{Kind, Memo, Memory},
    sarvam::chat::{ChatReply, ChatRequest},
};
use serde_json::{Value, json};
use tokio::{join, time::sleep};

const START: &str = "Program: mail\nWindow: Test Mail\n\n[1] button \"Compose\"\n";
const OPENED: &str = "Program: mail\nWindow: Test Mail\n\n[1] button \"Compose\"\n[2] textbox \"To\" (empty)\n[3] button \"Send\"\n";
/// The focus went to another program, which also has a button with this name.
const ELSEWHERE: &str = "Program: browser\nWindow: Test Kirana\n\n[4] button \"Send\"\n";
/// Something else changed.
const STRAY: &str = "Program: mail\nWindow: Test Mail\n\n[1] button \"Compose\"\nMeera: a new mail\n";
const SENTENCE: &str = "Compose dabaiye.";

struct Computer {
    view: RefCell<String>,
    looks: Cell<u32>,
    circled: Cell<u32>,
    wiped: Cell<u32>,
    pace: Pace,
}

impl Screen for Computer {
    fn read_now(&self) -> LocalBoxFuture<'_, Result<String>> {
        self.looks.set(self.looks.get() + 1);
        Box::pin(async { Ok(self.view.borrow().clone()) })
    }

    fn circle(&self, _: Option<u64>) -> LocalBoxFuture<'_, Result<()>> {
        self.circled.set(self.circled.get() + 1);
        Box::pin(async { Ok(()) })
    }

    fn wipe(&self) {
        self.wiped.set(self.wiped.get() + 1);
    }

    fn pace(&self) -> Pace {
        self.pace
    }
}

#[derive(Default)]
struct World {
    answers: RefCell<VecDeque<Value>>,
    /// All that the model read.
    read: RefCell<String>,
    spoken: RefCell<Vec<String>>,
    /// How many sentences could have the voice of a family member.
    family: Cell<u32>,
    answered: RefCell<Vec<String>>,
    cards: RefCell<Vec<Option<Card>>>,
    asked: Cell<u32>,
    /// How often Dost checked the result of its own work.
    checked: Cell<u32>,
    memory: RefCell<Option<Rc<Memory>>>,
}

impl Chat for World {
    fn chat<'a>(&'a self, request: ChatRequest<'a>) -> LocalBoxFuture<'a, Result<ChatReply>> {
        self.read.replace(request.messages.iter().map(|m| m.content.to_string()).collect());
        let next = self.answers.borrow_mut().pop_front().expect("the script has an answer");
        Box::pin(async { Ok(serde_json::from_value(next).unwrap()) })
    }
}

impl Decide for World {
    fn decide(&self, _: Value, questions: Value) -> LocalBoxFuture<'_, Result<Value>> {
        if questions.get("worked").is_some() {
            self.checked.set(self.checked.get() + 1);
        }
        Box::pin(async { Ok(json!({ "worked": { "noul": 0.95 }, "commits": { "noul": 0.05 } })) })
    }
}

impl Deps for World {
    fn translate<'a>(&'a self, text: &'a str, _: &'a str) -> LocalBoxFuture<'a, Result<String>> {
        Box::pin(async move { Ok(text.to_owned()) })
    }

    fn speak<'a>(&'a self, text: &'a str, _: &'a str, _: &'a dyn Fn()) -> LocalBoxFuture<'a, Result<()>> {
        self.spoken.borrow_mut().push(text.to_owned());
        Box::pin(async { Ok(()) })
    }

    fn speak_family<'a>(&'a self, text: &'a str, language: &'a str, on_start: &'a dyn Fn()) -> LocalBoxFuture<'a, Result<()>> {
        self.family.set(self.family.get() + 1);
        self.speak(text, language, on_start)
    }

    fn hush(&self) {}

    fn memory(&self) -> Option<Rc<Memory>> {
        self.memory.borrow().clone()
    }

    fn place(&self) -> LocalBoxFuture<'_, String> {
        Box::pin(async { "Mail".into() })
    }

    fn show(&self, what: Show) {
        match what {
            Show::Dost(text) => self.answered.borrow_mut().push(text),
            Show::Guide(card) => self.cards.borrow_mut().push(card),
            Show::Ask(Some(_)) => self.asked.set(self.asked.get() + 1),
            _ => {}
        }
    }
}

struct Lesson {
    session: Session,
    world: Rc<World>,
    screen: Rc<Computer>,
    clicks: Rc<Cell<u32>>,
}

fn setup(answers: impl IntoIterator<Item = Value>, give_up_after: u32) -> Lesson {
    let world = Rc::new(World { answers: RefCell::new(answers.into_iter().collect()), ..World::default() });
    let pace = Pace { look_ms: 1, remind_after: 5, give_up_after };
    let screen = Rc::new(Computer { view: RefCell::new(START.into()), looks: Cell::default(), circled: Cell::default(), wiped: Cell::default(), pace });
    let clicks = Rc::<Cell<u32>>::default();
    let count = clicks.clone();
    let click = Tool::new("click", "", json!({}), &[], move |_| {
        count.set(count.get() + 1);
        async { Ok(Output::text("Clicked.")) }
    });
    let seen = screen.clone();
    let read = Tool::new("read_screen", "", json!({}), &[], move |_| {
        let view = seen.view.borrow().clone();
        async move { Ok(Output::view(view)) }
    });
    let session = Session::new(world.clone(), "hi-IN", "You are Dost.", vec![read, click, guide_tool(screen.clone())]);
    Lesson { session, world, screen, clicks }
}

fn tool(name: &str, args: &Value) -> Value {
    thread_local!(static NEXT: Cell<u32> = const { Cell::new(0) });
    let id = NEXT.replace(NEXT.get() + 1).to_string();
    json!({ "message": { "content": "", "tool_calls": [{ "id": id, "type": "function", "function": { "name": name, "arguments": args.to_string() } }] } })
}

fn say(text: &str) -> Value {
    json!({ "message": { "content": text } })
}

fn guide(target: &str) -> Value {
    tool("guide", &json!({ "ref": 1, "say": SENTENCE, "step": 1, "steps": 1, "until": "there", "target": target }))
}

async fn a_while() {
    sleep(Duration::from_millis(60)).await;
}

#[test]
fn only_the_wanted_state_counts() {
    let goal = |until, target: &str, window: &str| Goal { until, target: target.into(), window: window.into() };
    let send = goal(Until::There, "send", "");
    assert!(send.met(START, OPENED));
    assert!(!send.met(START, START) && !send.met(START, STRAY), "another change");
    assert!(!send.met(START, ELSEWHERE), "a changed focus");
    assert!(goal(Until::There, "Send", "kirana").met(START, ELSEWHERE), "the step was to open it");

    let gone = goal(Until::Gone, "Send", "");
    assert!(gone.met(OPENED, START));
    assert!(!gone.met(OPENED, OPENED));
    assert!(!gone.met(OPENED, "Program: mail\nWindow: Inbox 2\n\n[9] button \"Back\"\n"), "another window");
    assert!(!gone.met(OPENED, "Program: mail\nWindow: Test Mail\n\n"), "an empty view");
    assert!(!gone.met(OPENED, &format!("{START}(12 more lines. Scroll to see them.)\n")), "not all is shown");

    let view = |to: &str| format!("Program: mail\nWindow: Test Mail\n\n[2] textbox \"To\"{to} (cursor is here)\n");
    let filled = goal(Until::Value("asha@example.in".into()), "To", "");
    assert!(filled.met(START, &view(" value=\"Asha@example.in\"")));
    assert!(!filled.met(START, &view(" value=\"asha@example\"")) && !filled.met(START, &view(" (empty)")));
    assert!(!filled.met(START, &view(" value=\"asha-example.in\"")), "marks count in a value");
    assert!(goal(Until::Value(String::new()), "To", "").met(START, &view(" (empty)")));
}

#[test]
fn knows_when_the_user_wants_to_learn() {
    for words in ["mujhe sikhao", "Show me how to send a mail.", "mail bhejna sikha do", "मुझे सिखाओ", "Mujhe Paint sikhaiye!"] {
        assert!(asks_to_learn(words), "{words}");
    }
    for words in ["Compose kahan hai?", "show me where the button is", "show me the bill", "mail bhejo"] {
        assert!(!asks_to_learn(words), "{words}");
    }
}

#[tokio::test]
async fn goes_on_only_when_the_user_has_done_the_step() {
    let lesson = setup([guide("Send"), say("Aapne kar liya.")], 100_000);
    let Lesson { session, world, screen, clicks } = &lesson;
    join!(session.submit("mujhe sikhao mail"), async {
        a_while().await;
        assert!(world.spoken.borrow().iter().any(|s| s == SENTENCE) && world.family.get() > 0, "a lesson can have the voice of the family");
        for view in [ELSEWHERE, STRAY] {
            screen.view.replace(view.into());
            a_while().await;
            assert!(world.answered.borrow().is_empty(), "{view}");
        }
        screen.view.replace(OPENED.into());
    });
    assert_eq!(*world.answered.borrow(), ["Aapne kar liya."]);
    assert!(world.read.borrow().contains("The user did step 1 of 1"));
    let card = Card { step: 1, steps: 1, say: SENTENCE.into() };
    assert_eq!(*world.cards.borrow(), [Some(card), None]);
    assert!(screen.circled.get() > 0 && screen.wiped.get() > 0);
    assert_eq!((clicks.get(), world.checked.get()), (0, 0));
}

#[tokio::test]
async fn a_stop_ends_the_lesson_at_once_and_takes_the_circle_away() {
    for words in [None, Some("ruko")] {
        let lesson = setup([guide("Send"), say("never")], 100_000);
        let Lesson { session, world, screen, .. } = &lesson;
        join!(session.submit("mujhe sikhao mail"), async {
            a_while().await;
            let wiped = screen.wiped.get();
            match words {
                Some(words) => session.submit(words).await,
                None => session.stop().await,
            }
            assert!(screen.wiped.get() > wiped);
        });
        let looks = screen.looks.get();
        a_while().await;
        assert_eq!(screen.looks.get(), looks, "it does not look any more");
        assert!(world.answered.borrow().is_empty());
        assert_eq!(world.cards.borrow().last(), Some(&None));
    }
}

#[tokio::test]
async fn clicks_nothing_in_a_lesson() {
    let lesson = setup([tool("click", &json!({})), say("Aap khud dabaiye.")], 100);
    lesson.session.submit("show me how to send a mail").await;
    assert_eq!((lesson.clicks.get(), lesson.world.asked.get()), (0, 0));
    assert!(lesson.world.read.borrow().contains("Dost teaches now"));
}

#[tokio::test]
async fn a_question_of_dost_keeps_the_lesson_until_the_user_wants_dost_to_do_it() {
    for (reply, clicks) in [("report wali", 0), ("rehne do, tum kar do", 1)] {
        let lesson = setup([say("Kaunsi file?"), tool("click", &json!({})), say("Theek.")], 100);
        lesson.session.submit("mujhe sikhao file kholna").await;
        lesson.session.submit(reply).await;
        assert_eq!(lesson.clicks.get(), clicks, "{reply}");
    }
}

#[tokio::test]
async fn where_is_it_stays_without_a_guide() {
    let lesson = setup([guide("Send"), say("Upar hai.")], 100);
    lesson.session.submit("Compose kahan hai?").await;
    assert_eq!((lesson.screen.circled.get(), lesson.screen.looks.get()), (0, 0));
    assert!(lesson.world.cards.borrow().is_empty());
    assert!(lesson.world.read.borrow().contains("did not ask to learn"));
}

#[tokio::test]
async fn a_goal_that_is_true_already_shows_nothing() {
    let lesson = setup([guide("Compose"), say("Theek.")], 100);
    lesson.session.submit("mujhe sikhao").await;
    assert_eq!(lesson.screen.circled.get(), 0);
    assert!(lesson.world.read.borrow().contains("true already"));
}

#[tokio::test]
async fn helps_again_after_some_time_and_ends_after_a_long_one() {
    let lesson = setup([guide("Send"), say("Phir kabhi.")], 25);
    lesson.session.submit("mujhe sikhao").await;
    // One time at the start and three reminders.
    assert_eq!(lesson.world.spoken.borrow().iter().filter(|s| *s == SENTENCE).count(), 4);
    assert!(lesson.world.read.borrow().contains("did not do this step"));
}

#[test]
fn each_lesson_to_the_end_takes_a_little_help_away() {
    let [first, second, third, tenth] = [0, 1, 2, 9].map(Help::after);
    assert_eq!(first, Help { say_after: 0, circle_after: 0 });
    assert!(second.say_after == 0 && second.circle_after > 0);
    assert!(third.say_after > 0 && third.circle_after > third.say_after);
    assert_eq!(third, tenth);
}

#[tokio::test]
async fn after_three_lessons_the_user_can_do_it_alone() {
    let memory = Rc::new(Memory::new(RefCell::<Vec<Memo>>::default()));
    for (times, words) in ["mujhe sikhao mail", "mail kaise karte hain sikhao", "mail sikhao", "mail sikhao"].into_iter().enumerate() {
        let lesson = setup([guide("Send"), say("Aapne kar liya.")], 100_000);
        lesson.world.memory.replace(Some(memory.clone()));
        let circled = Cell::new(0);
        join!(lesson.session.submit(words), async {
            sleep(Duration::from_millis(5)).await;
            circled.set(lesson.screen.circled.get());
            lesson.screen.view.replace(OPENED.into());
        });
        let read = lesson.world.read.borrow();
        assert_eq!(read.contains("they can do it alone now"), times >= 2, "lesson {times}: {read}");
        assert_eq!(circled.get() > 0, times == 0, "the first lesson circles at once: {times}");
        let heard = lesson.world.spoken.borrow().iter().any(|s| s.starts_with("You know this."));
        assert_eq!(heard, times >= 2);
    }
    let all = memory.list().await.unwrap();
    assert_eq!((all.len(), all[0].kind, all[0].times), (1, Kind::Lesson, 4));
    assert!(memory.recall("mail sikhao").await.unwrap().is_empty(), "the model does not get it");
}

#[tokio::test]
async fn help_comes_when_the_user_waits() {
    let memory = Rc::new(Memory::new(RefCell::<Vec<Memo>>::default()));
    for _ in 0..2 {
        memory.taught("mail sikhao", 1).await.unwrap();
    }
    let lesson = setup([guide("Send"), say("Phir kabhi.")], 30);
    lesson.world.memory.replace(Some(memory.clone()));
    lesson.session.submit("mail sikhao").await;
    assert!(lesson.world.spoken.borrow().iter().any(|s| s == SENTENCE) && lesson.screen.circled.get() > 0);
    let cards = lesson.world.cards.borrow();
    let said: Vec<_> = cards.iter().flatten().map(|card| card.say.as_str()).collect();
    assert!(said[0].starts_with("You know this.") && said[1] == SENTENCE, "{said:?}");
    assert_eq!(memory.lessons("mail sikhao").await, 2, "a lesson without its end does not count");
}
