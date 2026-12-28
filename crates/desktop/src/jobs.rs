//! Jobs that go on while the user does something else: one works, the others wait. The list is on the disk, so a job survives the end of Dost.
//!
//! What this file makes sure of:
//! - A worker gets the words of the job and what the user added, and nothing else.
//! - The same job twice is one job, and a result counts once. The user hears about each job one time.
//! - "Ready" means that a whole PDF is in its folder. Everything else is a failure, and Dost says so.
//! - A report that is written stays, so another try for the PDF costs nothing.
use std::{
    cell::{Cell, RefCell},
    fs,
    path::{Path, PathBuf},
    rc::{Rc, Weak},
    time::Duration,
};

use dost_core::{
    Error, LocalBoxFuture, Result, Signal,
    agent::tool::{Args, Output, Tool, text},
    jobs::{Labels, Link, Order, Report, Row, Worker, check_pdf, file_name},
    later::local,
    rt::{now_ms, sleep},
    until,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::task::spawn_local;

use crate::store::put;

/// How many jobs the list keeps, and how many can wait.
const KEEP: usize = 20;
const WAITING: usize = 5;
/// Making a PDF takes a second or two.
const PRINTING: Duration = Duration::from_secs(40);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    #[default]
    Waiting,
    Working,
    Done,
    Failed,
    Stopped,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Job {
    order: Order,
    /// Who works on it.
    worker: String,
    stage: Stage,
    /// What happens now, in words for the user.
    step: String,
    /// In rupees, from the public price list.
    spent: f64,
    at: i64,
    began: i64,
    ended: i64,
    problem: String,
    /// What the worker needs to go on after a break. Null when it cannot.
    mark: Value,
    /// It is written, also when the PDF did not come out.
    report: Option<Report>,
    file: Option<PathBuf>,
    /// The user knows how it ended.
    told: bool,
}

impl Job {
    fn is_over(&self) -> bool {
        !matches!(self.stage, Stage::Waiting | Stage::Working)
    }

    fn title(&self) -> &str {
        self.report.as_ref().map_or(self.order.request.as_str(), |report| report.title.as_str())
    }
}

/// How a job ended, for the one message to the user.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct News {
    pub id: String,
    pub title: String,
    pub good: bool,
    /// What went wrong, or how many prices nobody could verify.
    pub text: String,
}

/// What the jobs need from the app.
pub trait Office {
    fn worker(&self, name: &str) -> Result<Rc<dyn Worker>>;
    /// Makes a PDF of this page and writes it to `file`.
    fn print(&self, html: String, file: PathBuf) -> LocalBoxFuture<'static, Result<()>>;
    /// The list changed.
    fn show(&self, state: Value);
    fn news(&self, news: News);
}

pub struct Jobs {
    file: PathBuf,
    /// The file with `left`.
    rest: PathBuf,
    /// Where a PDF is before it is whole.
    desk: PathBuf,
    /// Where the user finds it.
    out: PathBuf,
    office: Box<dyn Office>,
    all: RefCell<Vec<Job>>,
    /// What can still be at the other side after a job: the worker and its mark. It stays until the worker says that it is gone.
    left: RefCell<Vec<(String, Value)>>,
    /// The job that works now, and what stops it.
    running: RefCell<Option<(String, Signal)>>,
    /// Nothing starts before Dost has its settings.
    open: Cell<bool>,
}

/// The way from a worker back to its job. After a cancel it leads nowhere.
struct Line {
    jobs: Weak<Jobs>,
    id: String,
    stop: Signal,
    mark: RefCell<Value>,
}

impl Line {
    fn change(&self, change: impl FnOnce(&mut Job)) -> Option<Rc<Jobs>> {
        let jobs = self.jobs.upgrade().filter(|_| !self.stop.is_cancelled())?;
        jobs.change(&self.id, change);
        jobs.show();
        Some(jobs)
    }
}

impl Link for Line {
    fn step(&self, text: &str) {
        self.change(|job| text.clone_into(&mut job.step));
    }

    fn spent(&self, rupees: f64) {
        self.change(|job| job.spent = rupees);
    }

    fn mark(&self) -> Value {
        self.mark.borrow().clone()
    }

    fn keep(&self, mark: Value) -> Result<()> {
        self.mark.replace(mark.clone());
        self.change(|job| job.mark = mark).ok_or(Error::Aborted)?.save()
    }

    fn signal(&self) -> &Signal {
        &self.stop
    }
}

/// The same words with other spaces or capitals are the same job.
fn same(a: &Order, b: &Order) -> bool {
    let plain = |order: &Order| format!("{}\n{}", order.request, order.facts).to_lowercase().split_whitespace().map(str::to_owned).collect::<Vec<_>>();
    plain(a) == plain(b)
}

/// A name that no file in the folder has. A report never replaces another one.
fn free(folder: &Path, name: &str) -> PathBuf {
    let mut names = std::iter::once(format!("{name}.pdf")).chain((2..).map(|n| format!("{name} ({n}).pdf"))).map(|name| folder.join(name));
    names.find(|file| !file.exists()).expect("the numbers do not end")
}

impl Jobs {
    /// `folder` is the one of Dost, and `out` the one in the documents of the user.
    pub fn open(folder: &Path, out: PathBuf, office: impl Office + 'static) -> Rc<Self> {
        let (file, rest) = (folder.join("jobs.json"), folder.join("jobs-left.json"));
        let left = fs::read(&rest).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
        let mut all: Vec<Job> = fs::read(&file).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
        for job in all.iter_mut().filter(|job| job.stage == Stage::Working) {
            if job.report.is_some() || !job.mark.is_null() {
                (job.stage, job.step) = (Stage::Waiting, "Going on after a break".into());
            } else {
                (job.stage, job.ended) = (Stage::Failed, now_ms());
                job.problem = "Dost closed while it worked on this. Start it again.".into();
            }
        }
        Rc::new(Self {
            file,
            rest,
            left: RefCell::new(left),
            desk: folder.join("report.pdf"),
            out,
            office: Box::new(office),
            all: RefCell::new(all),
            running: RefCell::default(),
            open: Cell::default(),
        })
    }

    /// Dost is ready. What waits goes on, and the user hears what they do not know yet.
    pub fn wake(self: &Rc<Self>) {
        self.open.set(true);
        self.tell();
        self.clean();
        self.next();
    }

    /// A job is over, and its worker can have something at the other side. That is on the disk first, so a break or a bad line cannot make Dost
    /// forget it.
    fn leave(self: &Rc<Self>, worker: &str, mark: Value) {
        if mark.is_null() {
            return;
        }
        {
            let mut left = self.left.borrow_mut();
            left.push((worker.to_owned(), mark));
            let extra = left.len().saturating_sub(KEEP);
            left.drain(..extra);
        }
        let _ = put(&self.rest, &*self.left.borrow());
        self.clean();
    }

    fn clean(self: &Rc<Self>) {
        let left = self.left.borrow().clone();
        for one in left {
            let Ok(worker) = self.office.worker(&one.0) else { continue };
            let jobs = self.clone();
            spawn_local(async move {
                if worker.leave(one.1.clone()).await {
                    jobs.left.borrow_mut().retain(|other| *other != one);
                    let _ = put(&jobs.rest, &*jobs.left.borrow());
                }
            });
        }
    }

    fn save(&self) -> Result<()> {
        put(&self.file, &*self.all.borrow()).map_err(|error| Error::new(format!("Dost cannot save the job on this computer: {error}")))
    }

    fn find(&self, id: &str) -> Option<Job> {
        self.all.borrow().iter().find(|job| job.order.id == id).cloned()
    }

    fn change(&self, id: &str, change: impl FnOnce(&mut Job)) {
        if let Some(job) = self.all.borrow_mut().iter_mut().find(|job| job.order.id == id) {
            change(job);
        }
    }

    fn show(&self) {
        self.office.show(self.state());
    }

    pub fn state(&self) -> Value {
        let all = self.all.borrow();
        let shown = all.iter().rev().map(|job| {
            json!({
                "id": job.order.id,
                "request": job.order.request,
                "facts": job.order.facts,
                "most": job.order.most,
                "worker": job.worker,
                "at": job.at,
                "stage": job.stage,
                "step": job.step,
                "spent": job.spent,
                "began": job.began,
                "ended": job.ended,
                "problem": job.problem,
                "title": job.title(),
                "written": job.report.is_some(),
                "unproven": job.report.as_ref().map_or(0, Report::unproven),
                "file": job.file.as_ref().and_then(|file| file.file_name()).map(|name| name.to_string_lossy()),
            })
        });
        Value::Array(shown.collect())
    }

    /// Gives the number of the job. When the same job waits or works already, it is that one.
    pub fn start(self: &Rc<Self>, mut order: Order, worker: &str) -> Result<String> {
        order.check()?;
        {
            let mut all = self.all.borrow_mut();
            if let Some(job) = all.iter().find(|job| !job.is_over() && same(&job.order, &order)) {
                return Ok(job.order.id.clone());
            }
            if all.iter().filter(|job| job.stage == Stage::Waiting).count() >= WAITING {
                return Err(Error::new("Five jobs wait already. Let one end first."));
            }
            order.id = (0..).map(|n| format!("job-{}", now_ms() + n)).find(|id| all.iter().all(|job| job.order.id != *id)).expect("the numbers do not end");
            all.push(Job { order: order.clone(), worker: worker.into(), at: now_ms(), ..Job::default() });
            while all.len() > KEEP
                && let Some(oldest) = all.iter().position(Job::is_over)
            {
                all.remove(oldest);
            }
        }
        if let Err(error) = self.save() {
            self.all.borrow_mut().retain(|job| job.order.id != order.id);
            return Err(error);
        }
        self.show();
        self.next();
        Ok(order.id)
    }

    /// Another try. A report that is there only needs its PDF.
    pub fn again(self: &Rc<Self>, id: &str) -> Result<()> {
        self.change(id, |job| {
            if matches!(job.stage, Stage::Failed | Stage::Stopped) {
                // What the last try cost is over. A new one has the whole limit.
                let old = std::mem::take(job);
                *job = Job { order: old.order, worker: old.worker, at: old.at, report: old.report, ..Job::default() };
            }
        });
        self.save()?;
        self.show();
        self.next();
        Ok(())
    }

    /// Ends a job. Nothing that its worker still finds counts.
    pub fn cancel(self: &Rc<Self>, id: &str) -> Result<()> {
        let Some(job) = self.find(id).filter(|job| !job.is_over()) else { return Ok(()) };
        self.change(id, |job| {
            (job.stage, job.step, job.ended, job.told) = (Stage::Stopped, String::new(), now_ms(), true);
            job.mark = Value::Null;
        });
        let works = self.running.borrow().as_ref().filter(|(running, _)| running == id).map(|(_, stop)| stop.clone());
        match works {
            Some(stop) => stop.cancel(),               // Its own end takes away what it has at the other side.
            None => self.leave(&job.worker, job.mark), // It waited to go on after a break.
        }
        let saved = self.save();
        self.show();
        saved
    }

    /// The user turned the jobs off.
    pub fn stop(self: &Rc<Self>) {
        let ids: Vec<_> = self.all.borrow().iter().filter(|job| !job.is_over()).map(|job| job.order.id.clone()).collect();
        for id in ids {
            let _ = self.cancel(&id);
        }
    }

    /// Takes a job out of the list. Its PDF stays where it is.
    pub fn remove(&self, id: &str) -> Result<()> {
        self.all.borrow_mut().retain(|job| job.order.id != id || !job.is_over());
        let saved = self.save();
        self.show();
        saved
    }

    /// The finished PDF. The user can have moved it.
    pub fn pdf(&self, id: &str) -> Result<PathBuf> {
        let file = self.find(id).and_then(|job| job.file).ok_or_else(|| Error::new("This job has no PDF."))?;
        if file.is_file() { Ok(file) } else { Err(Error::new(format!("The PDF is not in its place any more: {}", file.display()))) }
    }

    /// Starts the oldest job that waits, when nothing works.
    fn next(self: &Rc<Self>) {
        if !self.open.get() || self.running.borrow().is_some() {
            return;
        }
        let Some(job) = self.all.borrow().iter().find(|job| job.stage == Stage::Waiting).cloned() else { return };
        let id = job.order.id.clone();
        let worker = match self.office.worker(&job.worker) {
            Ok(worker) => worker,
            Err(error) => return self.end(&id, Err(error)),
        };
        let stop = Signal::new();
        self.running.replace(Some((id.clone(), stop.clone())));
        self.change(&id, |job| (job.stage, job.began) = (Stage::Working, if job.began == 0 { now_ms() } else { job.began }));
        let jobs = self.clone();
        spawn_local(async move {
            let line = Line { jobs: Rc::downgrade(&jobs), id: id.clone(), stop: stop.clone(), mark: RefCell::new(job.mark.clone()) };
            let result = match jobs.save() {
                Ok(()) => until(&stop, jobs.work(&job, &*worker, &line)).await,
                Err(error) => Err(error), // A job that is not on the disk could cost twice after a crash.
            };
            jobs.leave(&job.worker, line.mark());
            jobs.running.take();
            if stop.is_cancelled() {
                jobs.next();
            } else {
                jobs.end(&id, result);
            }
        });
        self.show();
    }

    async fn work(&self, job: &Job, worker: &dyn Worker, line: &Line) -> Result<PathBuf> {
        let report = match &job.report {
            Some(report) => report.clone(),
            None => {
                let report = worker.work(&job.order, line).await?;
                self.change(&line.id, |job| job.report = Some(report.clone()));
                self.save()?;
                report
            }
        };
        line.step("Making the PDF");
        self.export(&report).await.map_err(|error| Error::new(format!("The report is written, but its PDF did not come out: {error} Try the PDF again.")))
    }

    /// Makes the PDF at a place of its own, looks at it, and only then gives it its name.
    async fn export(&self, report: &Report) -> Result<PathBuf> {
        let sorry = |error: std::io::Error| Error::new(format!("Dost cannot write in {}: {error}.", self.out.display()));
        let _ = fs::remove_file(&self.desk); // From a try that ended in the middle. An old PDF must not count as this one.
        let html = report.html(&local(now_ms()).format("%-d %B %Y, %H:%M").to_string());
        dost_core::rt::within(PRINTING, self.office.print(html, self.desk.clone())).await.unwrap_or_else(|| Err(Error::new("It took too long.")))?;
        let bytes = fs::read(&self.desk).map_err(|_| Error::new("There is no file."))?;
        check_pdf(&bytes)?;
        fs::create_dir_all(&self.out).map_err(sorry)?;
        // The documents can be on another drive, so this is a copy, and it gets its name when it is whole.
        let part = self.out.join(".dost-report.part");
        fs::write(&part, &bytes).map_err(sorry)?;
        let file = free(&self.out, &file_name(&report.title));
        fs::rename(&part, &file).map_err(sorry)?;
        let _ = fs::remove_file(&self.desk);
        Ok(file)
    }

    fn end(self: &Rc<Self>, id: &str, result: Result<PathBuf>) {
        self.change(id, |job| {
            (job.ended, job.step, job.mark) = (now_ms(), String::new(), Value::Null);
            match result {
                Ok(file) => (job.stage, job.file) = (Stage::Done, Some(file)),
                Err(error) => (job.stage, job.problem) = (Stage::Failed, error.to_string()),
            }
        });
        if let Err(error) = self.save() {
            eprintln!("{error}");
        }
        self.show();
        self.tell();
        self.next();
    }

    /// The one message for each job that ended. The disk knows about it first, so a crash cannot make a second one.
    fn tell(&self) {
        let news: Vec<News> = self
            .all
            .borrow_mut()
            .iter_mut()
            .filter(|job| matches!(job.stage, Stage::Done | Stage::Failed) && !job.told)
            .map(|job| {
                job.told = true;
                let good = job.stage == Stage::Done;
                let text = match job.report.as_ref().map_or(0, Report::unproven) {
                    _ if !good => job.problem.clone(),
                    0 => String::new(),
                    1 => "Dost could not verify 1 price. The report marks it.".into(),
                    n => format!("Dost could not verify {n} prices. The report marks them."),
                };
                News { id: job.order.id.clone(), title: job.title().to_owned(), good, text }
            })
            .collect();
        if news.is_empty() {
            return;
        }
        let _ = self.save();
        for news in news {
            self.office.news(news);
        }
    }
}

/// Do these words ask for work that can go on in the background? They come in small letters.
pub fn fits(said: &str) -> bool {
    const WORDS: [&str; 17] = [
        "pdf",
        "report",
        "research",
        "background",
        "compar",
        "tulna",
        "document",
        "पीडीएफ",
        "रिपोर्ट",
        "तुलना",
        "रिसर्च",
        "பிடிஎஃப்",
        "அறிக்கை",
        "నివేదిక",
        "ವರದಿ",
        "রিপোর্ট",
        "અહેવાલ",
    ];
    WORDS.iter().any(|word| said.contains(word))
}

/// The tool for the agent. `order` gives the limit and the worker from the settings.
pub fn job_tool(jobs: &Rc<Jobs>, order: impl Fn(String) -> (Order, String) + 'static) -> Tool {
    let jobs = jobs.clone();
    let order = Rc::new(order);
    Tool::new(
        "background_report",
        "Start a research job that goes on in the background and ends with a PDF: a comparison, prices with their sources, a report about a subject. Use it when the user asks for a PDF, \
         a report or a comparison of things from the web. It needs some minutes, and the user goes on with other things. For one quick fact use look_up. \
         The job knows nothing about this conversation, the screen or the user.",
        json!({ "request": { "type": "string", "description": "The whole job in the words and the language of the user, with every limit they named. Nothing private, and nothing that the user did not say for it." } }),
        &["request"],
        move |args: Args| {
            let (jobs, order) = (jobs.clone(), order.clone());
            async move {
                let (order, worker) = order(text(&args, "request"));
                jobs.start(order, &worker)?;
                Ok(Output::text(
                    "The job works in the background now. Say in one short sentence that you started it and that you tell the user when the PDF is there. There is NO result yet: do not say that it is ready.",
                ))
            }
        },
    )
    .about(fits)
}

/// A worker that costs nothing: it imitates each part of a job. For tests, and to see the whole way of a job without a paid request.
#[derive(Clone)]
pub struct Practice {
    /// How long each step takes.
    pub pause: Duration,
    /// In rupees, for each step.
    pub price: f64,
}

impl Worker for Practice {
    fn work<'a>(&'a self, order: &'a Order, link: &'a dyn Link) -> LocalBoxFuture<'a, Result<Report>> {
        Box::pin(async move {
            let mut spent = 0.0;
            for step in ["Searching: laptops", "Reading shop.example", "Reading other.example", "Writing the report"] {
                link.step(step);
                sleep(self.pause).await;
                spent += self.price;
                link.spent(spent);
                if spent > order.most {
                    return Err(Error::new(format!("The job reached its limit of ₹{:.0} before the report was ready.", order.most)));
                }
            }
            let row = |name: &str, price: &str, proven| Row {
                name: name.into(),
                price: price.into(),
                source: "https://shop.example/laptops".into(),
                facts: vec!["16 GB RAM".into(), "512 GB SSD".into()],
                proven,
            };
            Ok(Report {
                title: "Practice: three laptops / अभ्यास".into(),
                summary: format!("This is no real report. The job was: {}", order.request),
                rows: vec![row("Laptop A", "₹49,990", true), row("Laptop B", "₹59,990", true), row("Laptop C", "₹74,990", false)],
                missing: vec!["Battery life of laptop C".into()],
                labels: Labels::default(),
                ..Report::default()
            })
        })
    }
}
