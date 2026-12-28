//! The tasks that wait for their turn: "after this, open Calendar", "do this next", "do this now, then go on with that".
//! One task works on the computer at a time, and the next one starts only when the one before worked. A stop takes everything out of the list.
//! After an error the list stays and waits for the user.
use std::{iter, mem};

use serde::Serialize;

use super::{Finally, Fresh, Left, NEW_TASK, Session, Show, State, only_looks};
use crate::agent::{
    follow::{When, asks_to_queue, cancels, names, opening},
    safety::Done,
};

const MOST: usize = 10;
const URGENT: &str = "(A note by Dost: the user wants this now. The task before waits, and Dost goes back to it by itself afterwards. \
                      Do only this. Read the screen again before you act.)";

/// A task in the list.
pub(super) struct Queued {
    id: u64,
    /// When the user asked for it. A task that goes back to the list keeps this number.
    born: u64,
    task: String,
    /// The task before it did not work, or it is from an older session. It does not start by itself.
    held: bool,
    /// The task began already, and an urgent one took its place.
    rest: Option<Rest>,
}

impl Queued {
    pub(super) fn new(id: u64, task: String) -> Self {
        Self { id, born: id, task, held: false, rest: None }
    }

    /// A task that goes back to the list before its first step. One that waited in the middle before keeps what is done.
    pub(super) fn back(id: u64, born: u64, task: String, done: Done, lesson: bool) -> Self {
        let begun = lesson || !done.borrow().is_empty();
        Self { born, rest: begun.then(|| Rest { steps: Vec::new(), done, lesson }), ..Self::new(id, task) }
    }

    /// It did something already that is hard to undo.
    pub(super) fn did(&self) -> bool {
        self.rest.as_ref().is_some_and(|rest| !rest.done.borrow().is_empty())
    }
}

/// What stays of a task that waits in the middle. A permission is not a part of it.
struct Rest {
    steps: Vec<String>,
    done: Done,
    lesson: bool,
}

/// A task in the list, for the screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Waits {
    pub id: u64,
    pub task: String,
    /// It starts only when the user says so.
    pub held: bool,
    /// It began already.
    pub begun: bool,
}

/// What a button in the list does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Remove(u64),
    /// To the front.
    Next(u64),
    /// At once. A task that runs waits until it is over.
    Now(u64),
    /// Starts what waits for the user.
    Start,
}

impl Session {
    pub fn list(&self) -> Vec<Waits> {
        let s = self.s.borrow();
        s.list.iter().map(|q| Waits { id: q.id, task: q.task.clone(), held: q.held, begun: q.rest.is_some() }).collect()
    }

    pub(super) fn show_list(&self) {
        self.deps.show(Show::List(self.list()));
    }

    /// Tasks from a session before this one, such as before a change in the settings. The user has to start them.
    pub fn keep(&self, tasks: impl IntoIterator<Item = String>) {
        let tasks: Vec<_> = tasks.into_iter().map(|task| Queued { held: true, ..Queued::new(self.id(), task) }).collect();
        if !tasks.is_empty() {
            self.s.borrow_mut().list.extend(tasks);
            self.show_list();
        }
    }

    /// A task is there that starts by itself when the open one worked.
    pub(super) fn waits(&self) -> bool {
        self.s.borrow().list.iter().any(|q| !q.held)
    }

    /// After a stop nothing is left that could start.
    pub(super) fn clear_list(&self) {
        if !mem::take(&mut self.s.borrow_mut().list).is_empty() {
            self.show_list();
        }
    }

    /// Nothing in the list starts by itself after this.
    pub(super) fn hold_list(&self) {
        let any = {
            let mut s = self.s.borrow_mut();
            s.list.iter_mut().for_each(|q| q.held = true);
            !s.list.is_empty()
        };
        if any {
            self.show_list();
        }
    }

    /// Something of the user is open: it runs, it is paused, or it asks.
    pub(super) fn open(&self) -> bool {
        let s = self.s.borrow();
        !s.request.is_empty() && (s.run.is_some() || s.paused)
    }

    /// Words about the list. They do not disturb the task that runs. False when they mean something else.
    pub(super) async fn about_list(&self, text: &str) -> bool {
        let question = self.s.borrow().waiting.as_ref().map(|w| w.asked.question.clone());
        let asked = question.is_some();
        // "Yes, send it now, then continue" and "nahi, iske baad gaana chalao" answer the open question first.
        if asked && opening(text).0.is_some() {
            return false;
        }
        if let Some((when, task)) = asks_to_queue(text) {
            // When nothing is in the way, "after this" is now. The last answer may end first.
            if task.is_empty() || self.open() || asked || self.list().iter().any(|task| !task.held) {
                self.queue(when, &task).await;
            } else if self.turn().await {
                self.start(&task, &task, None, false).await;
            }
            return true;
        }
        let gone = {
            let s = self.s.borrow();
            // "Cancel the mail" while a mail is open is about that one, also when only the question names it.
            let open = format!("{} {}", s.request, question.unwrap_or_default());
            let all = iter::once(open.as_str()).chain(s.list.iter().map(|q| q.task.as_str()));
            cancels(text, all, asked).filter(|i| *i > 0).map(|i| (s.list[i - 1].id, s.list[i - 1].task.clone()))
        };
        let Some((id, task)) = gone else { return false };
        self.change_list(Change::Remove(id)).await;
        self.mention(&format!("Okay, I took this off the list: {task}.")).await;
        self.ask_again().await;
        true
    }

    /// Another task beside the open one. Without words, it is the one that came last.
    pub(super) async fn queue(&self, when: When, task: &str) {
        let known = {
            let s = self.s.borrow();
            if task.is_empty() {
                s.list.iter().rev().find(|q| q.rest.is_none()).map(|q| q.id)
            } else {
                names(task, s.list.iter().map(|q| q.task.as_str())).map(|i| s.list[i].id)
            }
        };
        // "After this, open Calendar" is always a new one, also when Calendar was there before.
        let known = known.filter(|_| when != When::After);
        if task.is_empty() && known.is_none() {
            return self.mention("There is nothing in the list yet. Tell me what to do next.").await;
        }
        let id = match known {
            Some(id) => id,
            None if self.s.borrow().list.len() >= MOST => return self.mention("The list is full. Finish something first, or take something off it.").await,
            None => {
                let id = self.id();
                self.s.borrow_mut().list.push(Queued::new(id, task.to_owned()));
                id
            }
        };
        match when {
            When::Now => self.change_list(Change::Now(id)).await,
            When::After | When::Next => {
                let sentence = if when == When::Next {
                    self.to_front(id);
                    "Okay, I will do that next."
                } else {
                    "Okay, I will do that after this."
                };
                self.show_list();
                self.mention(sentence).await;
                self.ask_again().await;
                self.next_task().await; // The task before can be over by now.
            }
        }
    }

    fn to_front(&self, id: u64) {
        let mut s = self.s.borrow_mut();
        if let Some(at) = s.list.iter().position(|q| q.id == id) {
            let mut task = s.list.remove(at);
            task.held = false;
            s.list.insert(0, task);
        }
    }

    /// The buttons in the list, and the words that mean the same.
    pub async fn change_list(&self, change: Change) {
        match change {
            Change::Remove(id) => {
                self.s.borrow_mut().list.retain(|q| q.id != id);
                self.show_list();
            }
            Change::Next(id) => {
                self.to_front(id);
                self.show_list();
                self.next_task().await;
            }
            Change::Now(id) => {
                // The task can have started in this moment, or the user pressed two times. A second change of places would undo the first one.
                if !self.s.borrow().list.iter().any(|q| q.id == id) {
                    return self.show_list();
                }
                self.to_front(id);
                self.show_list();
                if self.trading.get() {
                    return;
                }
                if self.open() {
                    self.trading.set(true);
                    let _over = Finally(|| self.trading.set(false));
                    self.set_aside().await;
                }
                self.next_task().await;
            }
            Change::Start => {
                self.s.borrow_mut().list.iter_mut().for_each(|q| q.held = false);
                self.show_list();
                self.next_task().await;
            }
        }
    }

    /// The open task waits behind the first one in the list. The action that runs comes to its end first, and an open question is over.
    async fn set_aside(&self) {
        let stops = self.stops.get();
        let hold = self.hold();
        self.at_rest().await;
        self.stop_run().await;
        drop(hold);
        if self.stops.get() != stops {
            return; // The user stopped everything in that time.
        }
        let id = self.id();
        {
            let mut s = self.s.borrow_mut();
            // The task can end by itself in that last moment.
            if s.request.is_empty() {
                return;
            }
            let rest = Rest { steps: mem::take(&mut s.steps), done: mem::take(&mut s.done), lesson: s.lesson };
            let task = mem::take(&mut s.request);
            s.end_task();
            s.paused = false;
            let (at, born) = (s.list.len().min(1), s.born);
            s.list.insert(at, Queued { id, born, task, held: false, rest: Some(rest) });
        }
        self.show_list();
    }

    /// `take_next`, when nothing else is open.
    pub(super) fn take_next_if_free(&self) -> Option<String> {
        let free = !(self.busy() || self.open()) && self.s.borrow().waiting.is_none();
        if free { self.take_next() } else { None }
    }

    /// Starts the first task that may start by itself, when nothing else is open.
    pub(super) async fn next_task(&self) {
        if let Some(text) = self.take_next_if_free() {
            self.work_on(text, self.deps.clock()).await;
        }
    }

    /// Makes the first task of the list the open one. Returns what the model reads.
    pub(super) fn take_next(&self) -> Option<String> {
        if self.last.get() {
            return None; // The next session does it, with the new settings.
        }
        let (task, text) = {
            let mut s = self.s.borrow_mut();
            let at = s.list.iter().position(|q| !q.held)?;
            let next = s.list.remove(at);
            // Without a task before it, there is nothing to say about one.
            let urgent = s.list.first().is_some_and(|q| q.rest.is_some() && !q.held);
            s.end_task();
            s.born = next.born;
            s.queued = true;
            s.paused = false;
            s.no_step = false;
            let text = match next.rest {
                None => format!("{}\n\n{}", next.task, if urgent { URGENT } else { NEW_TASK }),
                Some(rest) => {
                    let done = if rest.steps.is_empty() { "nothing".to_owned() } else { rest.steps.join("; ") };
                    s.steps = rest.steps;
                    s.done = rest.done;
                    s.lesson = rest.lesson;
                    s.no_trust = true; // What was allowed before the break is over.
                    format!(
                        "{}\n\n(A note by Dost: go on with this task. You began it, and the user wanted something else first. You did already: {done}. \
                         The screen can be different now, so read it again before you act. Nothing that the user allowed before counts now. \
                         If you were about to send, buy, delete or submit something, look first if that happened already.)",
                        next.task
                    )
                }
            };
            s.request.clone_from(&next.task);
            (next.task, text)
        };
        self.show_list();
        self.deps.show(Show::User(task));
        Some(text)
    }

    /// "Don't do the last thing anymore": the newest wish that is not done goes away, and the others stay.
    pub(super) async fn cancel_last(&self) {
        let open = self.open();
        let (born, last) = {
            let s = self.s.borrow();
            (s.born, s.list.iter().max_by_key(|q| q.born).map(|q| (q.born, q.id, q.task.clone())))
        };
        match last {
            Some((asked, id, task)) if !open || asked > born => {
                self.change_list(Change::Remove(id)).await;
                self.mention(&format!("Okay, I took this off the list: {task}.")).await;
                self.ask_again().await;
            }
            _ if open => self.forget().await,
            _ => self.mention("There is nothing to cancel. Nothing runs and nothing waits. What is done stays done.").await,
        }
    }

    /// "Forget it": this task is over. What waits in the list goes on.
    pub(super) async fn forget(&self) {
        const LEFT: &str = "Okay, I left it.";
        let running = self.s.borrow().running.as_ref().is_some_and(|name| !only_looks(name));
        self.deps.hush();
        self.stop_run().await;
        let (left, waits) = {
            let mut s = self.s.borrow_mut();
            let left = s.left(running, false);
            s.end_task();
            s.fresh = Fresh::default();
            s.paused = false;
            (left, s.list.iter().any(|q| !q.held))
        };
        self.state(State::Idle);
        // What went out before stays out, and Dost says so.
        match left {
            Left::Did(_) | Left::Maybe => self.mention(&left.words(LEFT)).await,
            _ if !waits => self.mention(LEFT).await,
            _ => {}
        }
        self.next_task().await;
    }
}
