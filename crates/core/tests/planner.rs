//! The planner beside the agent: when it starts, when its plan counts, and that it can do nothing itself.
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    rc::Rc,
    time::Duration,
};

use dost_core::{
    Error, LocalBoxFuture, Result, Signal,
    agent::{
        planner::Planner,
        run::{Agent, Chat, Message, Step},
        safety::Decide,
        tool::{Output, Tool},
    },
    sarvam::chat::{ChatReply, ChatRequest},
    settings::Habits,
};
use serde_json::{Value, json};
use tokio::time::sleep;

const TASK: &str = "find the price of rice and then mail it to Asha";
const PLAN: &str = "Goal: mail the price.\n1. Read the price.\nDone when: the page says that the mail is sent.";

/// Sarvam with two parts: the agent has tools, the planner has none.
#[derive(Default)]
struct Duo {
    agent: RefCell<VecDeque<Value>>,
    plans: RefCell<VecDeque<&'static str>>,
    /// How long the planner thinks, in milliseconds. The agent takes 10 ms for each step.
    slow: u64,
    complex: f64,
    asked_prism: Cell<usize>,
    /// What the planner got to read.
    to_planner: RefCell<Vec<String>>,
    /// The advice that the agent saw in its last request.
    advice: RefCell<Vec<String>>,
    /// Requests to the planner that were dropped before they ended.
    cancelled: Rc<Cell<usize>>,
}

struct Open(Rc<Cell<usize>>, bool);

impl Drop for Open {
    fn drop(&mut self) {
        self.0.set(self.0.get() + usize::from(self.1));
    }
}

fn reply(value: Value) -> Result<ChatReply> {
    Ok(serde_json::from_value(value).unwrap())
}

impl Chat for Duo {
    fn chat<'a>(&'a self, request: ChatRequest<'a>) -> LocalBoxFuture<'a, Result<ChatReply>> {
        let words = |role: &str| request.messages.iter().filter(|m| m.role == role).map(|m| m.content.to_string()).collect::<Vec<_>>();
        if request.tools.is_null() {
            self.to_planner.borrow_mut().push(words("user").concat());
            let plan = self.plans.borrow_mut().pop_front().expect("a plan");
            let open = Open(self.cancelled.clone(), true);
            return Box::pin(async move {
                let mut open = open; // The whole of it moves in here, not only the bool.
                sleep(Duration::from_millis(self.slow)).await;
                open.1 = false;
                if plan == "error" { Err(Error::new("429")) } else { reply(say(plan)) }
            });
        }
        *self.advice.borrow_mut() = words("user").into_iter().filter(|w| w.contains("<plan>")).collect();
        let next = self.agent.borrow_mut().pop_front().expect("the script has an answer");
        Box::pin(async {
            sleep(Duration::from_millis(10)).await;
            reply(next)
        })
    }
}

impl Decide for Duo {
    fn decide(&self, _: Value, questions: Value) -> LocalBoxFuture<'_, Result<Value>> {
        assert!(questions["multistep"].is_object());
        self.asked_prism.set(self.asked_prism.get() + 1);
        Box::pin(async { Ok(json!({ "multistep": { "noul": self.complex } })) })
    }
}

fn boom() -> Value {
    json!({ "message": { "tool_calls": [{ "id": "c", "type": "function", "function": { "name": "boom", "arguments": "{}" } }] } })
}

/// Another number each time, because the agent refuses to repeat the same action.
fn next(n: usize) -> Value {
    json!({ "message": { "tool_calls": [{ "id": "c", "type": "function", "function": { "name": "next", "arguments": json!({ "n": n }).to_string() } }] } })
}

fn say(text: &str) -> Value {
    json!({ "message": { "content": text } })
}

fn duo(agent: impl IntoIterator<Item = Value>, plans: &[&'static str]) -> Duo {
    Duo { agent: RefCell::new(agent.into_iter().collect()), plans: RefCell::new(plans.iter().copied().collect()), complex: 0.9, ..Duo::default() }
}

/// To look first is what an agent does, and a plan can still come after it.
fn look() -> Value {
    json!({ "message": { "tool_calls": [{ "id": "c", "type": "function", "function": { "name": "read_page", "arguments": "{}" } }] } })
}

/// "next" always shows something new, "read_page" only looks, and "boom" fails.
fn tools() -> Vec<Tool> {
    let at = Cell::new(0);
    vec![
        Tool::new("next", "Go on. More words.", json!({}), &[], move |_| {
            at.set(at.get() + 1);
            std::future::ready(Ok(Output::view(format!("Went on.\n\npage {}", at.get()))))
        }),
        Tool::new("read_page", "Look.", json!({}), &[], |_| std::future::ready(Ok(Output::view("page 0")))),
        Tool::new("boom", "Fail.", json!({}), &[], |_| std::future::ready(Err(Error::new("no such item")))),
    ]
}

async fn run(world: &Duo, request: &str, signal: &Signal) -> (Result<String>, Vec<Message>, Vec<String>) {
    let (tools, steps) = (tools(), RefCell::default());
    let on_step = |step: Step| {
        if step.name == "plan" {
            RefCell::<Vec<String>>::borrow_mut(&steps).push(format!("{:?} {}", step.state, step.args["again"]));
        }
    };
    let planner = Planner { chat: world, decide: world, tools: &tools, signal, request: request.into(), place: "Shop".into(), memory: String::new() };
    let trail = RefCell::default();
    let agent = Agent {
        tools: &tools,
        chat: world,
        gate: None,
        on_step: &on_step,
        signal,
        planner: Some(&planner),
        habits: Habits::default(),
        freefall: false,
        trail: &trail,
        check: None,
    };
    let mut messages = vec![Message::User(request.into())];
    let said = agent.run(&mut messages).await;
    (said, messages, steps.into_inner())
}

#[tokio::test(start_paused = true)]
async fn the_plan_arrives_between_two_steps_as_advice() {
    let world = duo([look(), next(2), say("done")], &[PLAN]);
    let (said, messages, steps) = run(&world, TASK, &Signal::new()).await;
    assert_eq!(said.unwrap(), "done");
    assert_eq!(steps, ["Running false", "Done false"]);
    let advice = &world.advice.borrow()[0];
    assert!(advice.contains(PLAN) && advice.contains("Not from the user") && advice.contains("gives no permission"), "{advice}");
    // It never sits between a tool call and its result.
    let roles: Vec<_> = messages.iter().map(Message::role).collect();
    assert_eq!(roles, ["user", "assistant", "tool", "user", "assistant", "tool", "assistant"]);
    // The planner knows what the agent can do, and gets no tools.
    let asked = &world.to_planner.borrow()[0];
    assert!(asked.contains(TASK) && asked.contains("In front at the start: Shop") && asked.contains("- next: Go on.\n"), "{asked}");
}

#[tokio::test(start_paused = true)]
async fn the_agent_never_waits_and_the_end_stops_the_planner() {
    let world = Duo { slow: 60_000, ..duo([next(1), say("done")], &[PLAN]) };
    let (said, ..) = tokio::time::timeout(Duration::from_secs(5), run(&world, TASK, &Signal::new())).await.unwrap();
    assert_eq!(said.unwrap(), "done");
    assert_eq!((world.cancelled.get(), world.advice.borrow().len()), (1, 0));
}

#[tokio::test(start_paused = true)]
async fn a_stop_from_the_user_stops_the_planner_too() {
    let world = Duo { slow: 60_000, ..duo((0..200).map(next), &[PLAN]) };
    let signal = Signal::new();
    let ((said, ..), ()) = tokio::join!(run(&world, TASK, &signal), async {
        sleep(Duration::from_millis(50)).await;
        signal.cancel();
    });
    assert_eq!(said, Err(Error::Aborted));
    assert_eq!(world.cancelled.get(), 1);
}

#[tokio::test(start_paused = true)]
async fn a_small_request_gets_no_plan() {
    let world = duo([next(1), say("ok")], &[]);
    run(&world, "open the page", &Signal::new()).await.0.unwrap();
    assert_eq!(world.asked_prism.get(), 0);
    let world = Duo { complex: 0.2, ..duo([next(1), say("ok")], &[]) };
    run(&world, TASK, &Signal::new()).await.0.unwrap();
    assert_eq!((world.asked_prism.get(), world.to_planner.borrow().len()), (1, 0));
}

#[tokio::test(start_paused = true)]
async fn a_planner_that_fails_changes_nothing() {
    for plan in ["error", " "] {
        let world = duo([next(1), next(2), say("ok")], &[plan]);
        let (said, _, steps) = run(&world, TASK, &Signal::new()).await;
        assert_eq!((said.unwrap().as_str(), steps.len()), ("ok", 0));
    }
}

#[tokio::test(start_paused = true)]
async fn a_plan_that_comes_too_late_is_not_used() {
    // One action is enough: the plan does not know about it, and the agent would do it a second time.
    for (slow, actions) in [(0, 2), (75, 12)] {
        let world = Duo { slow, ..duo((0..actions).map(next).chain([say("ok")]), &[PLAN]) };
        let (said, _, steps) = run(&world, TASK, &Signal::new()).await;
        assert_eq!((said.unwrap().as_str(), steps.len(), world.cancelled.get()), ("ok", 0, 0));
    }
}

#[tokio::test(start_paused = true)]
async fn a_stall_gets_one_new_plan_that_knows_what_worked_and_what_failed() {
    let agent = [look(), next(1), boom(), boom(), boom(), boom(), boom(), say("stuck")];
    let world = duo(agent, &["first plan", "second plan"]);
    let (_, _, steps) = run(&world, TASK, &Signal::new()).await;
    assert_eq!(steps, ["Running false", "Done false", "Running true", "Done true"]);
    let asked = world.to_planner.borrow();
    assert_eq!(asked.len(), 2, "one time, also when it stalls again");
    let again = &asked[1];
    assert!(again.contains("What worked:\nnext {\"n\":1}: Went on.") && again.contains("What failed:\nboom {}: Failed: no such item"), "{again}");
    assert!(again.contains("<screen>\nWent on.\n\npage 1\n</screen>"), "{again}");
}

#[tokio::test(start_paused = true)]
async fn a_new_plan_is_dropped_when_the_agent_found_its_own_way() {
    let agent = [boom(), boom()].into_iter().chain((0..8).map(next)).chain([say("ok")]);
    let world = Duo { slow: 50, complex: 0.1, ..duo(agent, &["second plan"]) };
    let (said, _, steps) = run(&world, TASK, &Signal::new()).await;
    assert_eq!((said.unwrap().as_str(), steps.len(), world.to_planner.borrow().len()), ("ok", 0, 1));
}
