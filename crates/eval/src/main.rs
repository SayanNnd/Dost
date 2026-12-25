//! Measures Dost with the real Sarvam models. Set SARVAM_API_KEY first.
//!   cargo run -p dost-eval                           the desktop tools with Edge. Windows only. Do not touch the mouse while it runs
//!   cargo xtask extension, then
//!   cargo run -p dost-eval -- --extension            the browser extension. Every system
//!   cargo run -p dost-eval -- --runs 3 --only shop   more runs, fewer tasks
//! Requests are typed and not spoken, so this measures the agent and not the microphone.
mod tasks;

use std::{
    cell::RefCell,
    process::exit,
    rc::{Rc, Weak},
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

use tasks::{TASKS, Task};

const LIMIT: Duration = Duration::from_secs(90);

/// What happened in one attempt.
#[derive(Default, Clone)]
pub struct Report {
    pub said: String,
    pub asked: bool,
    pub later: Value,
    steps: Vec<String>,
    /// What the practice page received, in order.
    page: Vec<Value>,
    /// The questions to the user.
    questions: Vec<String>,
    timing: Map<String, Value>,
    error: Option<String>,
    total_ms: u64,
    pass: bool,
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

    fn ring(&self, _: Value) -> LocalBoxFuture<'_, ()> {
        Box::pin(async {})
    }
}

async fn in_desktop(task: &Task, settings: &Settings) -> Report {
    let site = Site::serve().await;
    let program = std::env::current_exe().expect("this program");
    let driver = Rc::new(Driver::new(program, &["--driver", "0"]));
    let edge = Edge::open(&format!("{}/{}", site.url, task.page));
    for _ in 0..40 {
        sleep(250).await;
        let view = driver.call("view", json!({})).await.unwrap_or_default();
        if view["title"].as_str().is_some_and(|t| t.starts_with("Test ")) {
            break;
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
    let engine = Engine::new(settings.clone(), Desktop::new(driver.clone(), OnlyThePage).hands(settings), Rc::new(Later::new(memory.clone())), emit);
    engine_of_emit.replace(Rc::downgrade(&engine));

    let in_time = timeout(LIMIT, engine.clone().submit(task.say)).await.is_ok();
    sleep(300).await;
    engine.close().await;
    driver.stop();
    drop(edge);

    let mut report = report.borrow().clone();
    if !in_time {
        report.error = Some("It took more than 90 s.".into());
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
    drop((page, panel));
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
    let mut rest = args.into_iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--extension" => extension = true,
            "--runs" => runs = rest.next().and_then(|n| n.parse().ok()).unwrap_or_else(|| stop("--runs needs a number.")),
            "--only" => only = rest.next().unwrap_or_else(|| stop("--only needs a part of the name of a task.")),
            other => stop(&format!("Dost does not know {other}. Use --runs, --only or --extension.")),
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
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("a runtime");
    LocalSet::new().block_on(&runtime, measure(&settings, runs, &only, extension));
}

async fn measure(settings: &Settings, runs: usize, only: &str, extension: bool) {
    let mut results = Vec::new();
    for _ in 0..runs {
        for task in TASKS.iter().filter(|t| t.id.contains(only)) {
            let r = if extension { in_extension(task, settings).await } else { in_desktop(task, settings).await };
            let words: String = r.error.as_ref().unwrap_or(&r.said).chars().take(100).collect();
            println!("{}  {:15} {:.1} s  {} steps  {words}", if r.pass { "pass" } else { "FAIL" }, task.id, r.total_ms as f64 / 1000.0, r.steps.len());
            results.push(json!({
                "id": task.id, "pass": r.pass, "said": r.said, "asked": r.asked, "steps": r.steps, "page": r.page, "questions": r.questions, "timing": r.timing,
                "later": r.later, "error": r.error, "totalMs": r.total_ms,
            }));
        }
    }
    println!();
    for (name, hard) in [("Everyday", false), ("Hard", true)] {
        let group: Vec<_> = results.iter().filter(|r| r["id"].as_str().is_some_and(|id| id.starts_with("hard-")) == hard).collect();
        if group.is_empty() {
            continue;
        }
        let mut times: Vec<_> = group.iter().filter(|r| r["pass"] == true).filter_map(|r| r["totalMs"].as_u64()).collect();
        times.sort_unstable();
        let median = times.get(times.len() / 2).map_or_else(|| "-".to_owned(), |ms| format!("{:.1}", *ms as f64 / 1000.0));
        println!("{name}: {} of {} passed. Median time of a passed task: {median} s.", times.len(), group.len());
    }
    let folder = root().join("tests/eval/results");
    let file = folder.join(format!("{}.json", chrono::Utc::now().format("%Y-%m-%dT%H-%M-%S")));
    let saved = std::fs::create_dir_all(&folder).and_then(|()| std::fs::write(&file, format!("{:#}", Value::from(results))));
    if let Err(error) = saved {
        eprintln!("The results are not saved: {error}");
    }
}
