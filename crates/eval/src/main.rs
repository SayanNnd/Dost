//! Measures Dost with the real Sarvam models. Set SARVAM_API_KEY first.
//!   cargo run -p dost-eval                           the desktop tools with Edge. Windows only. Do not touch the mouse while it runs
//!   cargo xtask extension, then
//!   cargo run -p dost-eval -- --extension            the browser extension. Every system
//!   cargo run -p dost-eval -- --runs 3 --only shop   more runs, fewer tasks
//!   cargo run -p dost-eval -- --part 1/2             only every second task, so two computers can share the work
//!   cargo run -p dost-eval -- --compare notepad      each task two times: with and without that part, one after the other
//!                                                    also: think-harder, checklist, step-budget, or all for each of them
//!   cargo run -p dost-eval -- --compare planning     the same, but this one starts off, so the second time has it. Also freefall. glm: with GLM 5.3 Flash
//!   cargo run -p dost-eval -- --without notepad      one time, without that part. --reasoning high: another level
//!   cargo run -p dost-eval -- --steam Hades          the real Steam on this computer, with a game that is installed
//! Requests are typed and not spoken, so this measures the agent and not the microphone.
mod tasks;
mod web;

use std::{
    cell::{Cell, RefCell},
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
    settings::{GLM, Settings},
    timing::PARTS as STEP_PARTS,
};
use dost_desktop::{Desktop, Driver, World, draw::Drawing};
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

use tasks::{GROUPS, TASKS, Task, admits, group, moves, steam};
use web::Web;

#[cfg(windows)]
use dost_core::{
    sarvam::look::look,
    settings::Model,
    timing::{PICTURE, part},
};
#[cfg(windows)]
use dost_desktop::{
    eyes::{self, Shot},
    pictures::{Seen, Sight},
    shots,
};

const LIMIT: Duration = Duration::from_secs(90);
/// The parts of Dost that a comparison can leave out.
const PARTS: [&str; 6] = ["planning", "notepad", "think-harder", "checklist", "step-budget", "verify"];

/// What happened in one attempt.
#[derive(Default, Clone)]
pub struct Report {
    /// The last words of Dost.
    pub said: String,
    /// All that Dost said, in order.
    pub answers: Vec<String>,
    pub asked: bool,
    pub later: Value,
    /// The game has a window of its own.
    pub running: bool,
    steps: Vec<String>,
    /// What the practice page received, in order.
    page: Vec<Value>,
    /// The questions to the user.
    questions: Vec<String>,
    /// The parts of a step have a list, with one number for each time.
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
        self.page.iter().filter(|event| event.get("typing").is_none() && !(task.wanted)(event)).collect()
    }
}

/// These settings without one part, or with it when it starts off.
fn without(settings: &Settings, part: &str) -> Settings {
    let mut settings = settings.clone();
    match part {
        "notepad" => settings.habits.notepad = false,
        "think-harder" => settings.habits.think_harder = false,
        "checklist" => settings.habits.checklist = false,
        "step-budget" => settings.habits.step_budget = false,
        "verify" => settings.habits.verify = false,
        // Not a part, but another level: the same task also without any thinking.
        "thinking" => settings.reasoning = "none".into(),
        // The other way round, because these two start off: the same task also with them.
        "planning" => settings.planning = true,
        "freefall" => settings.freefall = true,
        // Not a part: the same task with the other model.
        "glm" => settings.chat_model = GLM.into(),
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
struct OnlyThePage {
    /// The settings for the look at a picture, only in a game.
    #[cfg(windows)]
    pictures: Option<Settings>,
    web: Option<&'static Web>,
}

#[cfg(windows)]
impl OnlyThePage {
    async fn window(&self, area: &Value) -> Result<Shot> {
        shots::window(eyes::numbers(area)).await
    }
}

impl World for OnlyThePage {
    fn open_external(&self, _: url::Url) -> LocalBoxFuture<'_, Result<()>> {
        Box::pin(async { Err(Error::new("Stay on the page that is open.")) })
    }

    fn open_folder(&self, _: String) -> LocalBoxFuture<'_, Result<()>> {
        Box::pin(async { Err(Error::new("Stay on the page that is open.")) })
    }

    #[cfg_attr(not(windows), expect(unused_variables))]
    fn look(&self, question: String) -> LocalBoxFuture<'_, Result<String>> {
        Box::pin(async move {
            #[cfg(windows)]
            if let Some(settings) = &self.pictures {
                return look(settings, &shots::screen(1, 1).await?, &question).await;
            }
            Err(Error::new("No pictures in this test."))
        })
    }

    /// The same as in the app. Without pictures these three answer as a computer that gives none.
    #[cfg(windows)]
    fn scene(&self, area: Value, known: Vec<u8>) -> LocalBoxFuture<'_, Result<Seen>> {
        Box::pin(async move {
            let Some(settings) = &self.pictures else { return Ok(Seen::Plain) };
            settings.need(Model::Gemma)?;
            let shot = match shots::again(eyes::numbers(&area)) {
                Some(shot) => shot,
                None => part(PICTURE, self.window(&area)).await?,
            };
            eyes::scene(settings, shot, &known).await
        })
    }

    #[cfg(windows)]
    fn find(&self, area: Value, targets: Vec<String>) -> LocalBoxFuture<'_, Result<Sight>> {
        Box::pin(async move {
            let Some(settings) = &self.pictures else { return Err(Error::new("Dost cannot take pictures here.")) };
            settings.need(Model::Gemma)?;
            eyes::find(settings, part(PICTURE, self.window(&area)).await?, &targets).await
        })
    }

    #[cfg(windows)]
    fn glance(&self, area: Value) -> LocalBoxFuture<'_, Result<Vec<u8>>> {
        Box::pin(async move {
            if self.pictures.is_none() {
                return Err(Error::new("Dost cannot take pictures here."));
            }
            let shot = self.window(&area).await?;
            let small = eyes::tiny(&shot.picture);
            shots::keep(eyes::numbers(&area), shot);
            Ok(small)
        })
    }

    fn reads_web(&self) -> bool {
        self.web.is_some()
    }

    fn read_web(&self, url: url::Url) -> LocalBoxFuture<'_, Result<Value>> {
        Box::pin(async move { self.web.ok_or_else(|| Error::new("No web in this test."))?.read(&url) })
    }

    fn ring(&self, _: Value, _: (i32, i32)) -> LocalBoxFuture<'_, ()> {
        Box::pin(async {})
    }

    /// Nobody looks at it here. The steps say what Dost drew.
    fn draw(&self, _: Option<Drawing>) -> LocalBoxFuture<'_, Result<()>> {
        Box::pin(async { Ok(()) })
    }
}

async fn in_desktop(task: &Task, settings: &Settings, game: Option<&str>) -> Report {
    let site = Site::serve().await;
    let program = std::env::current_exe().expect("this program");
    let driver = Rc::new(Driver::new(program, &["--driver", "0"]));
    let mut windows = Vec::new();
    // The page of the task comes last, so it is in front. For the real Steam there is no page.
    for page in task.others.iter().copied().chain([task.page]).filter(|page| !page.is_empty()) {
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
    let (talk, talking) = (Cell::new(task.talk()), Rc::new(Cell::new(false)));
    let talks = talking.clone();
    let emit: Emit = Rc::new(move |event| {
        let mut report = seen.borrow_mut();
        match event {
            Event::Dost(text) => {
                report.answers.push(text.clone());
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
            Event::Timing((name, ms)) if STEP_PARTS.contains(&name) => {
                if let Value::Array(all) = report.timing.entry(name).or_insert_with(|| json!([])) {
                    all.push(ms.into());
                }
            }
            Event::Timing((name, ms)) => {
                report.timing.insert(name.into(), ms.into());
            }
            Event::Ask(Some(question)) => {
                report.asked = true;
                report.questions.push(question);
                let Some(engine) = reachable.borrow().upgrade() else { return };
                let words = talk.take();
                if words.is_empty() && talks.get() {
                    return; // The same question again, after an answer in between.
                }
                talks.set(!words.is_empty());
                let talks = talks.clone();
                spawn_local(async move {
                    sleep(200).await;
                    if words.is_empty() {
                        return engine.press(if approve { Answer::Yes } else { Answer::No });
                    }
                    for text in words {
                        engine.submit(text).await;
                        sleep(500).await;
                    }
                    talks.set(false);
                });
            }
            _ => {}
        }
    });
    let memory = Memory::default();
    let world = OnlyThePage {
        #[cfg(windows)]
        pictures: task.is_game().then(|| settings.clone()),
        web: task.web(),
    };
    let hands = Desktop::new(driver.clone(), world).hands(settings);
    let nothing = dost_core::memory::Memory::new(RefCell::<Vec<dost_core::memory::Memo>>::default()); // Each task starts without a memory.
    let engine = Engine::new(settings.clone(), hands, Rc::new(Later::new(memory.clone())), Rc::new(nothing), emit);
    engine_of_emit.replace(Rc::downgrade(&engine));

    // A look at a picture takes some seconds, and a level needs many.
    let limit = if game.is_some() {
        LIMIT * 3
    } else if task.is_game() {
        LIMIT * 2
    } else {
        LIMIT
    };
    let work = async {
        engine.submit(task.say).await;
        while talking.get() {
            sleep(100).await;
        }
    };
    let in_time = timeout(limit, work).await.is_ok();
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
    let mut others = Vec::new();
    for other in task.others {
        others.push(dost.page(other).await);
    }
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
    drop((page, others, panel));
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
    #[cfg(windows)]
    dost_driver::use_real_pixels();
    let (mut runs, mut only, mut extension) = (1_usize, String::new(), false);
    let (mut compare, mut left_out, mut reasoning, mut game) = (String::new(), Vec::new(), None, None);
    let mut part = (1, 1);
    let mut rest = args.into_iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--extension" => extension = true,
            "--runs" => runs = rest.next().and_then(|n| n.parse().ok()).unwrap_or_else(|| stop("--runs needs a number.")),
            "--only" => only = rest.next().unwrap_or_else(|| stop("--only needs a part of the name of a task.")),
            "--part" => {
                part = rest
                    .next()
                    .and_then(|text| text.split_once('/').and_then(|(n, of)| Some((n.parse().ok()?, of.parse().ok()?))))
                    .filter(|(n, of)| (1..=*of).contains(n))
                    .unwrap_or_else(|| stop("--part needs two numbers, such as 1/2."))
            }
            // An empty value is the same as none, so a workflow can always pass it.
            "--compare" => compare = rest.next().unwrap_or_default(),
            "--without" => left_out.extend(rest.next().unwrap_or_default().split(',').filter(|part| !part.is_empty()).map(str::to_owned)),
            "--reasoning" => {
                reasoning = rest
                    .next()
                    .filter(|level| ["none", "low", "medium", "high"].contains(&level.as_str()))
                    .or_else(|| stop("--reasoning needs none, low, medium or high."))
            }
            "--steam" => game = rest.next().or_else(|| stop("--steam needs the name of a game.")),
            other => stop(&format!("Dost does not know {other}. The start of crates/eval/src/main.rs lists what it knows.")),
        }
    }
    let Ok(api_key) = std::env::var("SARVAM_API_KEY") else { stop("Set SARVAM_API_KEY first.") };
    if !extension && !cfg!(windows) {
        stop("The desktop app needs Windows. Try: cargo run -p dost-eval -- --extension");
    }
    // Not the start of a new user (D-81): there the request itself is a permission, and all numbers until now are with a question before each send.
    let mut settings = Settings { api_key, ..Settings::from_saved(Default::default()) };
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
    setups.extend(parts.into_iter().filter(|part| !part.is_empty()).map(|part| {
        // These start off, so their other setup is the one that has it.
        let word = if ["planning", "freefall", "glm"].contains(&part) { "with" } else { "without" };
        (format!("{word} {part}"), without(&settings, part))
    }));
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("a runtime");
    LocalSet::new().block_on(&runtime, measure(&setups, runs, &only, part, extension, game.as_deref()));
}

/// Every setup does the same task, one after the other, so a slow hour at Sarvam is slow for all of them.
async fn measure(setups: &[(String, Settings)], runs: usize, only: &str, part: (usize, usize), extension: bool, game: Option<&str>) {
    let mut results = Vec::new();
    let steam = game.map(steam);
    let tasks = steam.as_ref().map_or(TASKS, slice::from_ref);
    for run in 0..runs {
        let mine = tasks.iter().filter(|t| t.id.contains(only) && !(extension && t.needs_desktop()));
        for task in mine.skip(part.0 - 1).step_by(part.1) {
            for i in 0..setups.len() {
                // Another setup goes first each time.
                let (name, settings) = &setups[(i + run) % setups.len()];
                let r = if extension { in_extension(task, settings).await } else { in_desktop(task, settings, game).await };
                let words: String = r.error.as_ref().unwrap_or(&r.said).chars().take(100).collect();
                let (false_done, unintended) = (r.false_done(task), r.unintended(task));
                let marks = [(false_done, " FALSE DONE"), (!unintended.is_empty(), " UNINTENDED")].map(|(on, mark)| if on { mark } else { "" }).concat();
                let (useful, useless) = moves(&r.page);
                let moved = if task.is_game() { format!(", {useful} useful and {useless} useless moves") } else { String::new() };
                println!(
                    "{}  {:20} {:.1} s  {} steps{moved}{marks}  {name}  {words}",
                    if r.pass { "pass" } else { "FAIL" },
                    task.id,
                    r.total_ms as f64 / 1000.0,
                    r.steps.len()
                );
                results.push(json!({
                    "id": task.id, "setup": name, "planning": settings.planning, "habits": settings.habits, "reasoning": settings.reasoning,
                    "pass": r.pass, "falseDone": false_done, "unintended": unintended, "said": r.said, "asked": r.asked, "steps": r.steps, "page": r.page,
                    "questions": r.questions, "timing": r.timing, "later": r.later, "error": r.error, "firstMs": r.first_ms, "totalMs": r.total_ms,
                    "moves": task.is_game().then(|| json!({ "useful": useful, "useless": useless })),
                }));
            }
        }
    }
    println!();
    if !extension {
        println!("Sarvam said \"too many requests\" {} times.", dost_core::sarvam::http::limited());
    }
    for (name, _) in setups {
        for title in GROUPS {
            let mine: Vec<_> = results.iter().filter(|r| r["setup"] == *name && r["id"].as_str().is_some_and(|id| group(id) == title)).collect();
            if mine.is_empty() {
                continue;
            }
            let count = |test: fn(&Value) -> bool| mine.iter().filter(|r| test(r)).count();
            let median = |key: &str| {
                let mut times: Vec<_> = mine.iter().filter(|r| r["pass"] == true).filter_map(|r| r[key].as_u64()).collect();
                times.sort_unstable();
                times.get(times.len() / 2).map_or_else(|| "-".to_owned(), |ms| format!("{:.1}", *ms as f64 / 1000.0))
            };
            println!(
                "{title}{}{name}: {} of {} passed, {} false \"done\", {} with unintended actions. Passed tasks: first action {} s, all {} s (median).",
                if name.is_empty() { "" } else { ", " },
                count(|r| r["pass"] == true),
                mine.len(),
                count(|r| r["falseDone"] == true),
                count(|r| r["unintended"].as_array().is_some_and(|list| !list.is_empty())),
                median("firstMs"),
                median("totalMs"),
            );
            // Where the time of a step in a picture goes.
            let parts = STEP_PARTS.iter().filter(|_| title == "Games").filter_map(|part| {
                let mut times: Vec<_> = mine.iter().filter_map(|r| r["timing"][part].as_array()).flatten().filter_map(Value::as_u64).collect();
                times.sort_unstable();
                Some(format!("{part} {} ms ({} times)", times.get(times.len() / 2)?, times.len()))
            });
            let parts: Vec<_> = parts.collect();
            if !parts.is_empty() {
                println!("  Parts of a step (median): {}.", parts.join(", "));
            }
        }
    }
    let folder = root().join("tests/eval/results");
    let file = folder.join(format!("{}.json", chrono::Utc::now().format("%Y-%m-%dT%H-%M-%S")));
    let saved = std::fs::create_dir_all(&folder).and_then(|()| std::fs::write(&file, format!("{:#}", Value::from(results))));
    if let Err(error) = saved {
        eprintln!("The results are not saved: {error}");
    }
}
