//! Jobs in the background, with a worker that costs nothing, and with imitations of Sarvam and of its managed agents.
use std::{
    cell::{Cell, RefCell},
    fs,
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};

use dost_core::{
    Error, LocalBoxFuture, Result,
    agent::research::{Read, Researcher},
    jobs::{Order, Worker},
    settings::Settings,
};
use dost_desktop::{
    jobs::{Jobs, News, Office, Practice, fits, job_tool},
    managed::Managed,
};
use dost_testkit::{managed, sarvam, wait_for};
use serde_json::{Value, json};
use tokio::task::LocalSet;

const JOB: &str = "Compare three laptops under ₹80,000 and make me a PDF with prices and sources.";

/// How the printer behaves.
#[derive(Clone, Copy, PartialEq)]
enum Printer {
    Good,
    Refuses,
    /// It says that it is done, and there is only a part of a file.
    Half,
    /// It says that it is done, and there is nothing.
    Nothing,
}

struct Desk {
    worker: RefCell<Rc<dyn Worker>>,
    printer: Cell<Printer>,
    pages: RefCell<Vec<String>>,
    news: RefCell<Vec<News>>,
}

struct Shared(Rc<Desk>);

impl Office for Shared {
    fn worker(&self, _: &str) -> Result<Rc<dyn Worker>> {
        Ok(self.0.worker.borrow().clone())
    }

    fn print(&self, html: String, file: PathBuf) -> LocalBoxFuture<'static, Result<()>> {
        self.0.pages.borrow_mut().push(html);
        let whole = [&b"%PDF-1.7\n1 0 obj <</Type /Page>>\n"[..], &[b' '; 1000], b"%%EOF\n"].concat();
        let result = match self.0.printer.get() {
            Printer::Good => fs::write(file, whole).map_err(|e| Error::new(e.to_string())),
            Printer::Refuses => Err(Error::new("The printer is broken.")),
            Printer::Half => fs::write(file, &whole[..500]).map_err(|e| Error::new(e.to_string())),
            Printer::Nothing => Ok(()),
        };
        Box::pin(std::future::ready(result))
    }

    fn show(&self, _: Value) {}

    fn news(&self, news: News) {
        self.0.news.borrow_mut().push(news);
    }
}

fn practice(pause: u64, price: f64) -> Rc<dyn Worker> {
    Rc::new(Practice { pause: Duration::from_millis(pause), price })
}

fn desk(worker: Rc<dyn Worker>) -> Rc<Desk> {
    Rc::new(Desk { worker: RefCell::new(worker), printer: Cell::new(Printer::Good), pages: RefCell::default(), news: RefCell::default() })
}

/// One start of Dost.
fn open(folder: &Path, desk: &Rc<Desk>) -> Rc<Jobs> {
    let jobs = Jobs::open(folder, folder.join("Documents"), Shared(desk.clone()));
    jobs.wake();
    jobs
}

fn order(request: &str) -> Order {
    Order { request: request.into(), most: 10.0, ..Order::default() }
}

fn job(jobs: &Jobs, id: &str) -> Value {
    jobs.state().as_array().unwrap().iter().find(|job| job["id"] == id).cloned().unwrap_or_default()
}

async fn until_stage(jobs: &Jobs, id: &str, stage: &str) -> Value {
    wait_for(stage, 10_000, async || {
        let job = job(jobs, id);
        if job["stage"] == stage { Ok(Some(job)) } else { Err(job.to_string()) }
    })
    .await
}

fn files(folder: &Path) -> Vec<String> {
    let mut names: Vec<_> =
        fs::read_dir(folder.join("Documents")).into_iter().flatten().flatten().map(|f| f.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

const NAME: &str = "Practice three laptops अभ्यास";

#[tokio::test]
async fn a_job_goes_on_beside_the_user_and_ends_with_one_message() {
    let folder = tempfile::tempdir().unwrap();
    let work = async {
        let desk = desk(practice(20, 0.5));
        let jobs = open(folder.path(), &desk);
        let id = jobs.start(order(JOB), "dost").unwrap();
        assert_eq!((job(&jobs, &id)["stage"].as_str(), desk.news.borrow().len()), (Some("working"), 0));
        // The same job again, as from a second click or a second tool call.
        assert_eq!(jobs.start(order(&JOB.replace(' ', "  ").to_uppercase()), "dost").unwrap(), id);
        let second = jobs.start(order("Compare two phones"), "dost").unwrap();
        assert_eq!(job(&jobs, &second)["stage"], "waiting");

        let done = until_stage(&jobs, &id, "done").await;
        assert_eq!((done["file"].as_str(), done["unproven"].as_u64(), done["spent"].as_f64()), (Some(format!("{NAME}.pdf").as_str()), Some(1), Some(2.0)));
        assert!(desk.pages.borrow()[0].contains("Not verified") && desk.pages.borrow()[0].contains("₹49,990"));
        assert!(jobs.pdf(&id).unwrap().is_file());
        // The second one has the same title, and the first file stays.
        until_stage(&jobs, &second, "done").await;
        assert_eq!(files(folder.path()), [format!("{NAME} (2).pdf"), format!("{NAME}.pdf")]);
        let news = desk.news.borrow().clone();
        assert_eq!(news.iter().map(|news| news.id.as_str()).collect::<Vec<_>>(), [id.as_str(), second.as_str()]);
        assert!(news[0].good && news[0].text == "Dost could not verify 1 price. The report marks it.", "{news:?}");

        // After a restart the list is there, and nobody hears it again.
        drop(jobs);
        let jobs = open(folder.path(), &desk);
        assert_eq!((job(&jobs, &id)["stage"].as_str(), desk.news.borrow().len()), (Some("done"), 2));
        fs::remove_file(jobs.pdf(&id).unwrap()).unwrap();
        assert!(jobs.pdf(&id).unwrap_err().to_string().contains("not in its place"));
        jobs.remove(&id).unwrap();
        assert_eq!(jobs.state().as_array().unwrap().len(), 1);
    };
    LocalSet::new().run_until(work).await;
}

#[tokio::test]
async fn a_cancel_ends_the_job_and_the_next_one_begins() {
    let folder = tempfile::tempdir().unwrap();
    let work = async {
        let desk = desk(practice(60, 0.0));
        let jobs = open(folder.path(), &desk);
        let (first, second, third) =
            (jobs.start(order("One"), "dost").unwrap(), jobs.start(order("Two"), "dost").unwrap(), jobs.start(order("Three"), "dost").unwrap());
        jobs.cancel(&second).unwrap(); // It only waits.
        jobs.cancel(&first).unwrap();
        assert_eq!(job(&jobs, &first)["stage"], "stopped");
        until_stage(&jobs, &third, "done").await;
        assert_eq!((job(&jobs, &first)["stage"].as_str(), job(&jobs, &second)["stage"].as_str()), (Some("stopped"), Some("stopped")));
        // Who stops a job needs no message about it.
        assert_eq!((desk.news.borrow().len(), files(folder.path()).len(), desk.pages.borrow().len()), (1, 1, 1));
        jobs.cancel(&third).unwrap(); // Too late: the PDF is there.
        assert_eq!(job(&jobs, &third)["stage"], "done");
        jobs.again(&first).unwrap();
        until_stage(&jobs, &first, "done").await;
    };
    LocalSet::new().run_until(work).await;
}

#[tokio::test]
async fn a_pdf_that_did_not_come_out_whole_is_never_ready() {
    let folder = tempfile::tempdir().unwrap();
    let work = async {
        let desk = desk(practice(5, 0.5));
        let jobs = open(folder.path(), &desk);
        // A whole PDF from another job is on the desk. It must not count.
        fs::write(folder.path().join("report.pdf"), [&b"%PDF-1.7 /Page"[..], &[b' '; 1000], b"%%EOF"].concat()).unwrap();
        for (n, (printer, why)) in
            [(Printer::Refuses, "The printer is broken."), (Printer::Nothing, "There is no file."), (Printer::Half, "did not come out whole")]
                .into_iter()
                .enumerate()
        {
            desk.printer.set(printer);
            let id = jobs.start(order(&format!("Job {n}")), "dost").unwrap();
            let failed = until_stage(&jobs, &id, "failed").await;
            let problem = failed["problem"].as_str().unwrap();
            assert!(problem.contains(why) && problem.contains("Try the PDF again") && failed["file"].is_null(), "{problem}");
            let news = desk.news.borrow().last().cloned().unwrap();
            assert!(!news.good && news.id == id, "{news:?}");
            assert!(files(folder.path()).is_empty() && jobs.pdf(&id).is_err());

            // The report is written, so another try costs nothing.
            desk.printer.set(Printer::Good);
            jobs.again(&id).unwrap();
            let done = until_stage(&jobs, &id, "done").await;
            assert_eq!(done["spent"], 0.0);
            fs::remove_file(jobs.pdf(&id).unwrap()).unwrap();
        }
        // A folder that Dost cannot make.
        fs::remove_dir(folder.path().join("Documents")).unwrap();
        fs::write(folder.path().join("Documents"), "a file").unwrap();
        let id = jobs.start(order("No room"), "dost").unwrap();
        assert!(until_stage(&jobs, &id, "failed").await["problem"].as_str().unwrap().contains("cannot write in"));
    };
    LocalSet::new().run_until(work).await;
}

#[tokio::test]
async fn a_job_stops_at_its_limit_and_a_restart_does_not_lose_it() {
    let folder = tempfile::tempdir().unwrap();
    let work = async {
        let desk = desk(practice(5, 4.0));
        let jobs = open(folder.path(), &desk);
        let id = jobs.start(order("Too expensive"), "dost").unwrap();
        let failed = until_stage(&jobs, &id, "failed").await;
        assert_eq!((failed["problem"].as_str(), failed["spent"].as_f64()), (Some("The job reached its limit of ₹10 before the report was ready."), Some(12.0)));

        // Dost ends in the middle of the work.
        desk.worker.replace(practice(60_000, 0.0));
        let id = jobs.start(order("Long"), "dost").unwrap();
        let waits = jobs.start(order("Next"), "dost").unwrap();
        until_stage(&jobs, &id, "working").await;
        let saved = fs::read(folder.path().join("jobs.json")).unwrap();
        jobs.cancel(&waits).unwrap();
        jobs.cancel(&id).unwrap();
        fs::write(folder.path().join("jobs.json"), saved).unwrap();
        desk.news.borrow_mut().clear();
        desk.worker.replace(practice(5, 0.0));
        let jobs = open(folder.path(), &desk);
        assert_eq!((job(&jobs, &id)["stage"].as_str(), desk.news.borrow().len()), (Some("failed"), 1));
        assert!(desk.news.borrow()[0].text.contains("Dost closed"));
        until_stage(&jobs, &waits, "done").await;
        // An empty job and a very long one never start.
        assert!(jobs.start(order(" "), "dost").is_err() && jobs.start(order(&"x".repeat(4000)), "dost").is_err());
    };
    LocalSet::new().run_until(work).await;
}

// ---------------------------------------------------------------- the worker of Dost

const SHOP: &str = "Acme Book 14 laptop, 16 GB RAM, 512 GB SSD. Deal price ₹62,990 M.R.P. ₹80,990. Add to cart";

/// The web of these tests: a search and one shop.
fn web() -> (Read, Rc<RefCell<Vec<String>>>) {
    let opened = Rc::new(RefCell::new(Vec::new()));
    let seen = opened.clone();
    let read: Read = Rc::new(move |url| {
        seen.borrow_mut().push(url.to_string());
        let page = match url.host_str() {
            Some("duckduckgo.com") => Ok(
                json!({ "url": url.as_str(), "title": "Search", "text": "Acme Book 14 laptop at shop.example for ₹61,000. ".repeat(20), "links": [{ "name": "Acme Book 14 laptop", "url": "https://shop.example/acme" }] }),
            ),
            Some("shop.example") => Ok(json!({ "url": "https://shop.example/acme?ref=1", "title": "Acme", "text": SHOP, "links": [] })),
            _ => Err(Error::new("The website did not open or has no text.")),
        };
        Box::pin(std::future::ready(page))
    });
    (read, opened)
}

fn report(price: &str) -> Value {
    json!({
        "title": "Laptops", "summary": format!("The Acme Book 14 costs {price}."),
        "rows": [{ "name": "Acme Book 14", "price": price, "source": "https://shop.example/acme", "facts": ["16 GB RAM"] }],
        "labels": { "price": "Kimat", "unproven": "Pakka nahi" },
    })
}

fn settings(url: &str) -> Settings {
    Settings { api_key: "test-key".into(), api_base: url.into(), user_name: "Asha".into(), ..Settings::default() }
}

#[tokio::test]
async fn the_worker_of_dost_reads_the_pages_and_repairs_a_price_that_no_page_shows() {
    let (folder, mock) = (tempfile::tempdir().unwrap(), sarvam::Mock::start().await);
    let work = async {
        let tool = |name, args| sarvam::step(move |_| sarvam::Say::Tool(name, args));
        // First the price of the search, then the one of the shop.
        mock.plan([
            tool("look_up", json!({ "query": "laptop" })),
            tool("write_report", report("₹61,000")),
            tool("read_website", json!({ "url": "https://shop.example/acme" })),
            // Its thoughts take all the room. Dost asks again without them.
            sarvam::step(|_| sarvam::Say::Lost),
            tool("write_report", report("₹62,990")),
            sarvam::step(|_| sarvam::words("done")),
        ]);
        let (read, opened) = web();
        let desk = desk(Rc::new(Researcher::new(settings(&mock.url), read)));
        let jobs = open(folder.path(), &desk);
        let id = jobs.start(Order { facts: "I travel a lot.".into(), ..order(JOB) }, "dost").unwrap();
        let done = until_stage(&jobs, &id, "done").await;
        assert_eq!((done["unproven"].as_u64(), opened.borrow().len()), (Some(0), 2), "{done}");
        let page = desk.pages.borrow()[0].clone();
        assert!(page.contains("₹62,990") && page.contains("Kimat") && !page.contains("Pakka nahi") && !page.contains("61,000"), "{page}");
        // 6 requests of 1000 tokens in and 50 out.
        assert!((done["spent"].as_f64().unwrap() - 6.0 * 0.01125).abs() < 1e-9, "{done}");
        let calm: Vec<_> = mock.state().bodies.iter().map(|body| body.contains("\"enable_thinking\":false")).collect();
        assert_eq!(calm, [false, false, false, false, true, false]);

        let bodies = mock.state().bodies.join("\n");
        assert!(bodies.contains("I travel a lot.") && bodies.contains("you did not read a page that shows ₹61,000"));
        for private in ["Asha", "read_screen", "run_command", "remember", "open_website"] {
            assert!(!bodies.contains(private), "the worker knows about {private}");
        }

        // A model that never repairs it: the price goes in with its mark.
        mock.plan((0..3).map(|_| tool("write_report", report("₹61,000"))).chain([sarvam::step(|_| sarvam::words("done"))]));
        let id = jobs.start(order("Laptops again"), "dost").unwrap();
        assert_eq!(until_stage(&jobs, &id, "done").await["unproven"], 1);
        assert!(desk.pages.borrow()[1].contains("Pakka nahi"));

        // No report at all, and a limit that the first request passes.
        mock.plan([]);
        let id = jobs.start(order("Nothing"), "dost").unwrap();
        assert!(until_stage(&jobs, &id, "failed").await["problem"].as_str().unwrap().contains("found nothing for a report"));
        mock.plan((0..9).map(|_| tool("look_up", json!({ "query": "laptop" }))));
        let id = jobs.start(Order { most: 0.02, ..order("Cheap") }, "dost").unwrap();
        assert!(until_stage(&jobs, &id, "failed").await["problem"].as_str().unwrap().contains("reached its limit"));
        assert_eq!(mock.state().plan.len(), 8, "the second request would pass the limit");
    };
    LocalSet::new().run_until(work).await;
}

// ---------------------------------------------------------------- Sarvam's managed agents

fn agents(mock: &managed::Mock) -> (Rc<dyn Worker>, Rc<RefCell<Vec<String>>>) {
    let (read, opened) = web();
    (Rc::new(Managed::new(&mock.url, settings(""), read, Duration::from_millis(10))), opened)
}

fn usage() -> Value {
    json!({ "inputTokens": 100_000, "cachedInputTokens": 60_000, "outputTokens": 4000, "webSearchRequests": 2 })
}

/// Dost stopped the agent and took it away with its conversation.
async fn gone(mock: &managed::Mock) {
    wait_for("the end of the agent", 5000, async || {
        let state = mock.state();
        Ok((state.stopped && state.alive.is_empty()).then_some(()))
    })
    .await;
}

#[tokio::test]
async fn an_agent_at_sarvam_works_one_time_also_when_answers_get_lost() {
    let (folder, mock) = (tempfile::tempdir().unwrap(), managed::Mock::start().await);
    let work = async {
        {
            let mut state = mock.state();
            state.answers = [format!("```json\n{}\n```", report("₹62,990"))].into();
            (state.waits, state.usage) = (3, usage());
        }
        let (worker, opened) = agents(&mock);
        let desk = desk(worker);
        let jobs = open(folder.path(), &desk);
        let id = jobs.start(order(JOB), "managed").unwrap();
        // The question arrives, and its answer gets lost two times.
        wait_for("the conversation", 5000, async || Ok(mock.state().calls.iter().any(|call| call == "POST /v1/conversations").then_some(()))).await;
        mock.state().lose = 2;
        let done = until_stage(&jobs, &id, "done").await;
        assert_eq!((done["unproven"].as_u64(), opened.borrow().as_slice()), (Some(0), &["https://shop.example/acme".to_owned()][..]));
        assert!((done["spent"].as_f64().unwrap() - 0.515).abs() < 1e-9, "{done}");
        assert_eq!(mock.state().runs, 1);
        let questions = mock.state().questions.clone();
        assert!(questions.iter().all(|question| question["message"]["id"] == questions[0]["message"]["id"]), "{questions:?}");
        // Nothing of the job stays at Sarvam.
        gone(&mock).await;
    };
    LocalSet::new().run_until(work).await;
}

#[tokio::test]
async fn the_computer_can_be_off_or_offline_while_the_agent_works() {
    let (folder, mock) = (tempfile::tempdir().unwrap(), managed::Mock::start().await);
    let work = async {
        {
            let mut state = mock.state();
            state.answers = [report("₹62,990").to_string()].into();
            (state.waits, state.usage) = (100_000, usage());
        }
        let desk = desk(agents(&mock).0);
        let jobs = open(folder.path(), &desk);
        let id = jobs.start(order(JOB), "managed").unwrap();
        wait_for("the work", 5000, async || Ok((mock.state().runs == 1).then_some(()))).await;
        wait_for("the searches", 5000, async || Ok((job(&jobs, &id)["step"] == "The agent at Sarvam searched 2 times").then_some(()))).await;
        mock.state().offline = true;
        wait_for("the wait", 5000, async || Ok((job(&jobs, &id)["step"] == "Waiting for the internet").then_some(()))).await;
        let saved = fs::read(folder.path().join("jobs.json")).unwrap();
        mock.state().offline = false;
        wait_for("the internet", 5000, async || Ok((job(&jobs, &id)["step"] != "Waiting for the internet").then_some(()))).await;

        // The computer goes off: here Dost only forgets the job, because a real end sends nothing.
        mock.state().offline = true;
        jobs.cancel(&id).unwrap();
        tokio::time::sleep(Duration::from_millis(100)).await;
        drop(jobs);
        fs::write(folder.path().join("jobs.json"), saved).unwrap();
        fs::remove_file(folder.path().join("jobs-left.json")).unwrap();
        {
            let mut state = mock.state();
            (state.offline, state.waits) = (false, 0);
        }
        let jobs = open(folder.path(), &desk);
        until_stage(&jobs, &id, "done").await;
        assert_eq!(mock.state().runs, 1);
        assert_eq!(mock.state().questions.len(), 1);
        assert_eq!((desk.news.borrow().len(), files(folder.path()).len()), (1, 1));
    };
    LocalSet::new().run_until(work).await;
}

#[tokio::test]
async fn an_agent_that_talks_gets_one_more_question_and_a_cancel_reaches_sarvam() {
    let (folder, mock) = (tempfile::tempdir().unwrap(), managed::Mock::start().await);
    let work = async {
        let desk = desk(agents(&mock).0);
        let jobs = open(folder.path(), &desk);
        mock.state().answers = ["I will make the PDF in the next step.".into(), report("₹99,999").to_string()].into();
        let id = jobs.start(order("Talks first"), "managed").unwrap();
        // The page does not show this price, and Dost says so.
        assert_eq!(until_stage(&jobs, &id, "done").await["unproven"], 1);
        assert_eq!(mock.state().runs, 2);

        mock.state().answers = ["Hm.".into(), "Hm.".into()].into();
        let id = jobs.start(order("Only talks"), "managed").unwrap();
        assert!(until_stage(&jobs, &id, "failed").await["problem"].as_str().unwrap().contains("gave no report"));

        for (end, why) in [("requires_action", "asked a question"), ("failed", "failed"), ("stopped", "stopped")] {
            end.clone_into(&mut mock.state().end);
            let id = jobs.start(order(end), "managed").unwrap();
            assert!(until_stage(&jobs, &id, "failed").await["problem"].as_str().unwrap().contains(why));
        }
        {
            let mut state = mock.state();
            (state.end, state.waits, state.stopped) = (String::new(), 100_000, false);
            // Much more than the limit of the job.
            state.usage = json!({ "inputTokens": 5_000_000, "outputTokens": 0 });
        }
        let id = jobs.start(order("Expensive"), "managed").unwrap();
        assert!(until_stage(&jobs, &id, "failed").await["problem"].as_str().unwrap().contains("reached its limit"));
        gone(&mock).await;

        let runs = {
            let mut state = mock.state();
            (state.usage, state.stopped) = (usage(), false);
            state.runs
        };
        let id = jobs.start(order("Not wanted"), "managed").unwrap();
        wait_for("the work", 5000, async || Ok((mock.state().runs > runs).then_some(()))).await;
        jobs.cancel(&id).unwrap();
        gone(&mock).await;
        assert_eq!(job(&jobs, &id)["stage"], "stopped");
    };
    LocalSet::new().run_until(work).await;
}

#[tokio::test]
async fn the_agent_gets_the_tool_only_for_such_words_and_no_result_yet() {
    let folder = tempfile::tempdir().unwrap();
    let work = async {
        let jobs = open(folder.path(), &desk(practice(60_000, 0.0)));
        let tool = job_tool(&jobs, |request| (order(&request), "dost".into()));
        for said in ["mujhe ek pdf bana do", "compare three laptops", "फ़ोन की तुलना करो", "research karo"] {
            assert!(tool.fits(said) && fits(said), "{said}");
        }
        assert!(!tool.fits("open notepad") && !tool.fits("aaj mausam kaisa hai"));
        let args = json!({ "request": JOB }).as_object().unwrap().clone();
        let said = tool.run(args).await.unwrap();
        assert!(said.text.contains("NO result yet"), "{}", said.text);
        assert_eq!((jobs.state()[0]["request"].as_str(), jobs.state()[0]["facts"].as_str()), (Some(JOB), Some("")));
    };
    LocalSet::new().run_until(work).await;
}

#[tokio::test]
async fn an_agent_does_not_stay_at_sarvam_when_the_internet_is_away_at_the_cancel() {
    let (folder, mock) = (tempfile::tempdir().unwrap(), managed::Mock::start().await);
    let work = async {
        {
            let mut state = mock.state();
            (state.waits, state.usage) = (100_000, usage());
        }
        let desk = desk(agents(&mock).0);
        let left = || fs::read_to_string(folder.path().join("jobs-left.json")).unwrap_or_default();
        let jobs = open(folder.path(), &desk);
        let id = jobs.start(order(JOB), "managed").unwrap();
        wait_for("the work", 5000, async || Ok((mock.state().runs == 1).then_some(()))).await;
        let working = fs::read(folder.path().join("jobs.json")).unwrap();
        mock.state().offline = true;
        jobs.cancel(&id).unwrap();
        wait_for("the note on the disk", 5000, async || Ok(left().contains("talk-").then_some(()))).await;
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(!mock.state().alive.is_empty() && left().contains("agent-"));
        // The job goes out of the list, and Dost closes. The next start still knows what to take away.
        jobs.remove(&id).unwrap();
        drop(jobs);
        mock.state().offline = false;
        let jobs = open(folder.path(), &desk);
        gone(&mock).await;
        wait_for("the empty note", 5000, async || Ok((left().trim() == "[]").then_some(()))).await;
        drop(jobs);

        // A job that waits to go on after a break has an agent too.
        let mut again: Value = serde_json::from_slice(&working).unwrap();
        again[0]["mark"]["agent"] = "agent-old".into();
        again[0]["mark"]["conversation"] = "talk-old".into();
        fs::write(folder.path().join("jobs.json"), again.to_string()).unwrap();
        {
            let mut state = mock.state();
            state.alive.extend(["agent-old".to_owned(), "talk-old".to_owned()]);
            state.stopped = false;
        }
        let jobs = Jobs::open(folder.path(), folder.path().join("Documents"), Shared(desk.clone()));
        jobs.cancel(&id).unwrap();
        gone(&mock).await;
        assert_eq!((job(&jobs, &id)["stage"].as_str(), mock.state().runs), (Some("stopped"), 1));
    };
    LocalSet::new().run_until(work).await;
}
