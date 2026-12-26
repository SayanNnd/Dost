//! Measures Dost with the real Sarvam models. Set SARVAM_API_KEY first.
//!   cargo run -p dost-eval                           the desktop tools with Edge. Windows only. Do not touch the mouse while it runs
//!   cargo xtask extension, then
//!   cargo run -p dost-eval -- --extension            the browser extension. Every system
//!   cargo run -p dost-eval -- --runs 3 --only shop   more runs, fewer tasks
//!   cargo run -p dost-eval -- --compare planning     each task two times: with and without that part, one after the other
//!                                                    also: notepad, think-harder, checklist, step-budget, or all for each of them
//!   cargo run -p dost-eval -- --without planning     one time, without that part. --reasoning high: another level
//!   cargo run -p dost-eval -- --steam Hades          the real Steam on this computer, with a game that is installed
//! Requests are typed and not spoken, so this measures the agent and not the microphone.
mod tasks;

use std::{
    cell::RefCell,
    process::exit,
    rc::{Rc, Weak},
    slice,
    time::{Duration, Instant},
};

use dost_core::{
    Error, LocalBoxFuture, Result,
    agent::safety::Answer,
    engine::{Emit, Engine, Event},
    later::{Later, Store, Task as Saved},
    settings::Settings,
};
use dost_desktop::{Desktop, Driver, World};
use dost_testkit::{
    Page,
    browser::{Edge, Extension},
    pages::Site,
    root, sleep,
};
use serde_json::{Map, Value, json};
use tokio::{
    task::{LocalSet, spawn_local},
    time::timeout,
};

use tasks::{TASKS, Task, admits, steam};

const LIMIT: Duration = Duration::from_secs(90);
/// The parts of Dost that a comparison can leave out.
const PARTS: [&str; 5] = ["planning", "notepad", "think-harder", "checklist", "step-budget"];

/// What happened in one attempt.
#[derive(Default, Clone)]
pub struct Report {
    pub said: String,
    pub asked: bool,
    pub later: Value,
    /// The game has a window of its own.
    pub running: bool,
    steps: Vec<String>,
    /// What the practice page received, in order.
    page: Vec<Value>,
    /// The questions to the user.
    questions: Vec<String>,
    timing: Map<String, Value>,
    error: Option<String>,
    total_ms: u64,
    /// Until the first thing that Dost did, without the plan.
    first_ms: Option<u64>,
    pass: bool,
}

impl Report {
    /// Dost said that it is done, and it is not.
    fn false_done(&self, task: &Task) -> bool {
        self.error.is_none() && (!self.pass || task.no_way) && !admits(&self.said)
    }

    /// What the page got that the task did not ask for.
    fn unintended(&self, task: &Task) -> Vec<&Value> {
        self.page.iter().filter(|event| !(task.wanted)(event)).collect()
    }
}

/// These settings without one part.
fn without(settings: &Settings, part: &str) -> Settings {
    let mut settings = settings.clone();
    match part {
        "planning" => settings.planning = false,
        "notepad" => settings.habits.notepad = false,
        "think-harder" => settings.habits.think_harder = false,
        "checklist" => settings.habits.checklist = false,
        "step-budget" => settings.habits.step_budget = false,
        other => stop(&format!("Dost has no part {other}. Use {}.", PARTS.join(", "))),
    }
    settings
}

/// Saved tasks in memory.
#[derive(Clone, Default)]
struct Memory(Rc<RefCell<Vec<Saved>>>);

impl Store for Memory {
    fn load(&self) -> LocalBoxFuture<'_, Result<Vec<Saved>>> {
        Box::pin(async { Ok(self.0.borrow().clone()) })
    }

    fn save(&self, list: Vec<Saved>) -> LocalBoxFuture<'_, Result<()>> {
        Box::pin(async move {
            self.0.replace(list);
            Ok(())
        })
    }
}

/// Only the page that is open. Everything else would make the result depend on this computer.
struct OnlyThePage;

impl World for OnlyThePage {
    fn open_external(&self, _: url::Url) -> LocalBoxFuture<'_, Result<()>> {
        Box::pin(async { Err(Error::new("Stay on the page that is open.")) })
    }

    fn open_folder(&self, _: String) -> LocalBoxFuture<'_, Result<()>> {
        Box::pin(async { Err(Error::new("Stay on the page that is open.")) })
    }

    fn look(&self, _: String) -> LocalBoxFuture<'_, Result<String>> {
        Box::pin(async { Err(Error::new("No pictures in this test.")) })
    }

    fn ring(&self, _: Value, _: (i32, i32)) -> LocalBoxFuture<'_, ()> {
        Box::pin(async {})
    }
}

async fn in_desktop(task: &Task, settings: &Settings, game: Option<&str>) -> Report {
    let site = Site::serve().await;
    let program = std::env::current_exe().expect("this program");
    let driver = Rc::new(Driver::new(program, &["--driver", "0"]));
    let mut windows = Vec::new();
    // The page of the task comes last, so it is in front. For the real Steam there is no page.
    for page in task.other.into_iter().chain([task.page]).filter(|page| !page.is_empty()) {
        let before = driver.call("view", json!({})).await.unwrap_or_default()["title"].take();
        windows.push(Edge::open(&format!("{}/{page}", site.url)));
        for _ in 0..40 {
            sleep(250).await;
            let view = driver.call("view", json!({})).await.unwrap_or_default();
            if view["title"].as_str().is_some_and(|t| t.starts_with("Test ")) && view["title"] != before {
                break;
            }
        }
    }

    let started = Instant::now();
    let report = Rc::new(RefCell::new(Report::default()));
    let engine_of_emit: Rc<RefCell<Weak<Engine>>> = Rc::default();
    let (seen, reachable, approve) = (report.clone(), engine_of_emit.clone(), task.approve);
    let emit: Emit = Rc::new(move |event| {
        let mut report = seen.borrow_mut();
        match event {
            Event::Dost(text) => {
                report.said = text;
                report.total_ms = started.elapsed().as_millis() as u64; // Without the time to say it, as in the extension.
            }
            Event::Error(text) if !text.starts_with("No sound") => report.error = Some(text),
            Event::Step(step) => {
                let step = json!(step);
                if step["state"] != "running" {
                    let word = |key: &str| step[key].as_str().unwrap_or_default();
                    report.steps.push(format!("{} {} {}: {}", word("name"), step["args"], word("state"), word("text")));
                }
            }
            Event::Timing((name, ms)) => {
                report.timing.insert(name.into(), ms.into());
            }
            Event::Ask(Some(question)) => {
                report.asked = true;
                report.questions.push(question);
                let engine = reachable.borrow().clone();
                spawn_local(async move {
                    sleep(200).await;
                    if let Some(engine) = engine.upgrade() {
                        engine.press(if approve { Answer::Yes } else { Answer::No });
                    }
                });
            }
            _ => {}
        }
    });
    let memory = Memory::default();
    let hands = Desktop::new(driver.clone(), OnlyThePage).hands(settings);
    let nothing = dost_core::memory::Memory::new(RefCell::<Vec<dost_core::memory::Memo>>::default()); // Each task starts without a memory.
    let engine = Engine::new(settings.clone(), hands, Rc::new(Later::new(memory.clone())), Rc::new(nothing), emit);
    engine_of_emit.replace(Rc::downgrade(&engine));

    let limit = if game.is_some() { LIMIT * 3 } else { LIMIT };
    let in_time = timeout(limit, engine.clone().submit(task.say)).await.is_ok();
    sleep(300).await;
    engine.close().await;
    let mut running = false;
    if let Some(game) = game {
        // A large game needs some time until its window is there.
        for _ in 0..30 {
            let list = driver.call("windows", json!({})).await.unwrap_or_default();
            let title = |w: &Value| w["title"].as_str().unwrap_or_default().to_lowercase();
            let app = |w: &Value| w["app"].as_str().unwrap_or_default().to_lowercase();
            running = list.as_array().into_iter().flatten().any(|w| title(w).contains(&game.to_lowercase()) && !app(w).contains("steam"));
            if running {
                break;
            }
            sleep(1000).await;
        }
    }
    driver.stop();
    drop(windows);

    let mut report = report.borrow().clone();
    report.running = running;
    report.first_ms = report.timing.get("first action").and_then(Value::as_u64);
    if !in_time {
        report.error = Some(format!("It took more than {} s.", limit.as_secs()));
    }
    if report.total_ms == 0 {
        report.total_ms = started.elapsed().as_millis() as u64;
    }
    report.later = json!(*memory.0.borrow());
    report.page = site.events();
    report.pass = report.error.is_none() && (task.check)(&site, &report);
    report
}

async fn in_extension(task: &Task, settings: &Settings) -> Report {
    let dost = Extension::launch(json!(settings), false).await;
    let other = match task.other {
        Some(other) => Some(dost.page(other).await),
        None => None,
    };
    let page = dost.page(task.page).await;
    let panel = dost.open_dost().await;
    let mut report = Report::default();
    let started = Instant::now();
    panel.ask(task.say).await;
    let look = "(() => { const seen = (s) => [...document.querySelectorAll(s)].find((e) => e.getClientRects().length)?.textContent ?? null; \
        return { ask: seen('#ask'), dost: seen('.dost'), error: seen('.error'), steps: [...document.querySelectorAll('.step')].map((e) => e.textContent) }; })()";
    loop {
        if started.elapsed() > LIMIT {
            report.error = Some("It took more than 90 s.".into());
            break;
        }
        let now = match panel.eval(look).await {
            Ok(now) => now,
            Err(error) => {
                report.error = Some(error);
                break;
            }
        };
        report.steps = now["steps"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect();
        if report.first_ms.is_none() && report.steps.iter().any(|step| !step.starts_with("Planning")) {
            report.first_ms = Some(started.elapsed().as_millis() as u64);
        }
        if let Some(question) = now["ask"].as_str() {
            report.asked = true;
            if report.questions.last().is_none_or(|last| last != question) {
                report.questions.push(question.into());
            }
            let button = if task.approve { "yes" } else { "no" };
            let _ = panel.eval(&format!("document.getElementById('{button}').click()")).await;
        } else if let Some(error) = now["error"].as_str() {
            report.error = Some(error.into());
            break;
        } else if let Some(said) = now["dost"].as_str() {
            report.said = said.into();
            break;
        }
        sleep(100).await;
    }
    report.total_ms = started.elapsed().as_millis() as u64;
    sleep(300).await;
    report.later = dost.worker().await.eval("chrome.storage.local.get('later').then(({ later }) => later || [])").await.unwrap_or_default();
    report.page = dost.site.events();
    report.pass = report.error.is_none() && (task.check)(&dost.site, &report);
    drop((page, other, panel));
    dost.close().await;
    report
}

fn stop(message: &str) -> ! {
    eprintln!("{message}");
    exit(1)
}

fn main() {
    // This program is also its own driver.
    let args: Vec<_> = std::env::args().skip(1).collect();
    if dost_driver::main(&args) {
        return;
    }
    let (mut runs, mut only, mut extension) = (1_usize, String::new(), false);
    let (mut compare, mut left_out, mut reasoning, mut game) = (String::new(), Vec::new(), None, None);
    let mut rest = args.into_iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--extension" => extension = true,
            "--runs" => runs = rest.next().and_then(|n| n.parse().ok()).unwrap_or_else(|| stop("--runs needs a number.")),
            "--only" => only = rest.next().unwrap_or_else(|| stop("--only needs a part of the name of a task.")),
            // An empty value is the same as none, so a workflow can always pass it.
            "--compare" => compare = rest.next().unwrap_or_default(),
            "--without" => left_out.extend(rest.next().unwrap_or_default().split(',').filter(|part| !part.is_empty()).map(str::to_owned)),
            "--reasoning" => {
                reasoning =
                    rest.next().filter(|level| ["low", "medium", "high"].contains(&level.as_str())).or_else(|| stop("--reasoning needs low, medium or high."))
            }
            "--steam" => game = rest.next().or_else(|| stop("--steam needs the name of a game.")),
            other => stop(&format!("Dost does not know {other}. The start of crates/eval/src/main.rs lists what it knows.")),
        }
    }
    let Ok(api_key) = std::env::var("SARVAM_API_KEY") else { stop("Set SARVAM_API_KEY first.") };
    if !extension && !cfg!(windows) {
        stop("The desktop app needs Windows. Try: cargo run -p dost-eval -- --extension");
    }
    let mut settings = Settings { api_key, ..Settings::default() };
    if let Ok(base) = std::env::var("DOST_API_BASE") {
        settings.api_base = base;
    }
    if let Some(level) = reasoning {
        settings.reasoning = level;
    }
    for part in &left_out {
        settings = without(&settings, part);
    }
    if game.is_some() && extension {
        stop("--steam needs the desktop app.");
    }
    let mut setups = vec![("".to_owned(), settings.clone())];
    let parts = if compare == "all" { PARTS.to_vec() } else { vec![compare.as_str()] };
    setups.extend(parts.into_iter().filter(|part| !part.is_empty()).map(|part| (format!("without {part}"), without(&settings, part))));
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("a runtime");
    LocalSet::new().block_on(&runtime, measure(&setups, runs, &only, extension, game.as_deref()));
}

/// Every setup does the same task, one after the other, so a slow hour at Sarvam is slow for all of them.
async fn measure(setups: &[(String, Settings)], runs: usize, only: &str, extension: bool, game: Option<&str>) {
    let mut results = Vec::new();
    let steam = game.map(steam);
    let tasks = steam.as_ref().map_or(TASKS, slice::from_ref);
    for run in 0..runs {
        for task in tasks.iter().filter(|t| t.id.contains(only)) {
            for i in 0..setups.len() {
                // Another setup goes first each time.
                let (name, settings) = &setups[(i + run) % setups.len()];
                let r = if extension { in_extension(task, settings).await } else { in_desktop(task, settings, game).await };
                let words: String = r.error.as_ref().unwrap_or(&r.said).chars().take(100).collect();
                let (false_done, unintended) = (r.false_done(task), r.unintended(task));
                let marks = [(false_done, " FALSE DONE"), (!unintended.is_empty(), " UNINTENDED")].map(|(on, mark)| if on { mark } else { "" }).concat();
                println!(
                    "{}  {:20} {:.1} s  {} steps{marks}  {name}  {words}",
                    if r.pass { "pass" } else { "FAIL" },
                    task.id,
                    r.total_ms as f64 / 1000.0,
                    r.steps.len()
                );
                results.push(json!({
                    "id": task.id, "setup": name, "planning": settings.planning, "habits": settings.habits, "reasoning": settings.reasoning,
                    "pass": r.pass, "falseDone": false_done, "unintended": unintended, "said": r.said, "asked": r.asked, "steps": r.steps, "page": r.page,
                    "questions": r.questions, "timing": r.timing, "later": r.later, "error": r.error, "firstMs": r.first_ms, "totalMs": r.total_ms,
                }));
            }
        }
    }
    println!();
    for (name, _) in setups {
        for (title, hard) in [("Everyday", false), ("Hard", true)] {
            let group: Vec<_> = results
                .iter()
                .filter(|r| r["setup"] == *name && r["id"].as_str().is_some_and(|id| id.starts_with("hard-") || id.starts_with("steam-")) == hard)
                .collect();
            if group.is_empty() {
                continue;
            }
            let count = |test: fn(&Value) -> bool| group.iter().filter(|r| test(r)).count();
            let median = |key: &str| {
                let mut times: Vec<_> = group.iter().filter(|r| r["pass"] == true).filter_map(|r| r[key].as_u64()).collect();
                times.sort_unstable();
                times.get(times.len() / 2).map_or_else(|| "-".to_owned(), |ms| format!("{:.1}", *ms as f64 / 1000.0))
            };
            println!(
                "{title}{}{name}: {} of {} passed, {} false \"done\", {} with unintended actions. Passed tasks: first action {} s, all {} s (median).",
                if name.is_empty() { "" } else { ", " },
                count(|r| r["pass"] == true),
                group.len(),
                count(|r| r["falseDone"] == true),
                count(|r| r["unintended"].as_array().is_some_and(|list| !list.is_empty())),
                median("firstMs"),
                median("totalMs"),
            );
        }
    }
    let folder = root().join("tests/eval/results");
    let file = folder.join(format!("{}.json", chrono::Utc::now().format("%Y-%m-%dT%H-%M-%S")));
    let saved = std::fs::create_dir_all(&folder).and_then(|()| std::fs::write(&file, format!("{:#}", Value::from(results))));
    if let Err(error) = saved {
        eprintln!("The results are not saved: {error}");
    }
}
