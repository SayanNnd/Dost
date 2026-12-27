//! Who works now. During a task the app turns the watch on. Dost has a cursor of its own, so the user can move the mouse.
//! When the user clicks or goes to another window, every action stops until the user tells Dost to continue. No system calls here.
use std::{
    sync::{LazyLock, Mutex, MutexGuard},
    time::Instant,
};

use serde_json::json;

use crate::Result;

/// The hand is still on the mouse after a click on "Continue" or "Yes".
const GRACE_MS: u64 = 1200;

const TAKEN: &str = "The user took over, so Dost paused.";
const STOPPED: &str = "The user stopped this.";
const LOOK: &str = "The user worked on the computer in between. Read the screen again first.";

#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum Mode {
    /// Nobody asked for the watch: tests and tools use the driver directly.
    #[default]
    Free,
    On,
    Off,
    Taken,
}

#[derive(Default)]
pub struct Watch {
    mode: Mode,
    since: u64,
    typed: bool,
    look: bool,
    /// Goes up when the work ends, so that an action from before cannot go on after it.
    turn: u64,
    running: u64,
    /// The command that runs writes what the user dictated. That is the user's own action, so it needs no task, but a stop ends it.
    dictating: bool,
}

impl Watch {
    pub fn set(&mut self, on: bool, now: u64) {
        match (on, self.mode) {
            (true, Mode::On) => return,
            (true, mode) => {
                self.look |= mode == Mode::Taken;
                self.mode = Mode::On;
            }
            (false, Mode::Taken) => {
                // The task is paused already. A stop still ends a dictation.
                if self.dictating {
                    self.turn += 1;
                }
                return;
            }
            (false, _) => {
                self.mode = Mode::Off;
                self.turn += 1;
            }
        }
        (self.since, self.typed) = (now, false);
    }

    fn take(&mut self) -> bool {
        self.mode = Mode::Taken;
        self.turn += 1;
        true
    }

    /// The user pressed a mouse button or turned the wheel. True when Dost has to pause now.
    pub fn click(&mut self, now: u64) -> bool {
        self.mode == Mode::On && now >= self.since + GRACE_MS && self.take()
    }

    /// The user pressed a key. Which one does not matter and is not kept.
    pub fn key(&mut self) {
        self.typed = true;
    }

    /// Dost has read the window that is in front now.
    pub fn seen(&mut self) {
        self.typed = false;
    }

    pub fn is_on(&self) -> bool {
        self.mode == Mode::On
    }

    /// Another window or tab is in front. True when the user did it, and then Dost has to pause.
    pub fn switched(&mut self) -> bool {
        self.mode == Mode::On && self.typed && self.take()
    }

    pub fn allow(&self) -> Result<()> {
        if self.dictating {
            // Never beside a task of Dost.
            return if self.mode != Mode::On && self.running == self.turn { Ok(()) } else { Err(STOPPED.into()) };
        }
        match self.mode {
            Mode::Free => Ok(()),
            Mode::Taken => Err(TAKEN.into()),
            Mode::On if self.running == self.turn => Ok(()),
            _ => Err(STOPPED.into()),
        }
    }

    /// Before a command that arrived in this turn. `acts` is false for commands that only read.
    fn begin(&mut self, turn: u64, name: &str) -> Result<()> {
        self.running = turn;
        self.dictating = name == "dictate";
        match name {
            "dictate" => self.allow(),
            "view" => {
                self.look = false;
                Ok(())
            }
            "click" | "type" | "press" | "scroll" | "fill_private" | "enter_command" | "picture_place" | "click_at" | "drag" | "strokes" | "mouse" => {
                self.allow()?;
                if self.look { Err(LOOK.into()) } else { Ok(()) }
            }
            "open" | "focus" | "media" => self.allow(),
            _ => Ok(()),
        }
    }
}

static WATCH: LazyLock<Mutex<Watch>> = LazyLock::new(Mutex::default);

fn watch() -> MutexGuard<'static, Watch> {
    WATCH.lock().unwrap_or_else(|broken| broken.into_inner())
}

fn now() -> u64 {
    static START: LazyLock<Instant> = LazyLock::new(Instant::now);
    START.elapsed().as_millis() as u64
}

pub fn set(on: bool) {
    watch().set(on, now());
}

pub fn turn() -> u64 {
    watch().turn
}

pub fn begin(turn: u64, name: &str) -> Result<()> {
    watch().begin(turn, name)
}

/// Before each click and each key.
pub fn allow() -> Result<()> {
    watch().allow()
}

pub fn is_on() -> bool {
    watch().is_on()
}

pub fn key() {
    watch().key();
}

/// From a mouse hook, which must return at once, so another thread tells the app.
pub fn click() {
    if watch().click(now()) {
        std::thread::spawn(|| tell("mouse"));
    }
}

pub fn seen() {
    watch().seen();
}

pub fn switched() -> Result<()> {
    if watch().switched() {
        tell("window");
        return Err(TAKEN.into());
    }
    Ok(())
}

/// The practice computer has no mouse, so a test says that somebody clicked.
pub fn pretend() {
    if watch().is_on() {
        watch().take();
        tell("mouse");
    }
}

fn tell(what: &str) {
    crate::say(&json!({ "event": "takeover", "what": what }));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn working() -> Watch {
        let mut watch = Watch::default();
        watch.set(true, 0);
        watch
    }

    #[test]
    fn a_click_stops_everything_until_the_user_continues() {
        let mut watch = working();
        assert_eq!(watch.begin(0, "click"), Ok(()));
        assert!(watch.click(2020));
        assert!(!watch.click(2030), "one pause is enough");
        // The text that Dost types now, and a late command of the same task.
        assert_eq!(watch.allow(), Err(TAKEN.into()));
        assert!(watch.begin(0, "type").is_err());
        // Only the app turns the watch on again, after the user said so.
        watch.set(false, 9000);
        assert!(watch.begin(1, "click").is_err());
        watch.set(true, 9000);
        assert_eq!(watch.begin(1, "click"), Err(LOOK.into()));
        assert!(watch.begin(0, "view").is_ok() && watch.begin(0, "click").is_err(), "an old command stays stopped");
        assert_eq!(watch.begin(1, "click"), Ok(()));
    }

    #[test]
    fn the_click_on_continue_and_a_click_without_a_task_do_not_count() {
        assert!(!working().click(100), "the click on Continue");
        assert!(!Watch::default().click(5000), "no task runs");
    }

    #[test]
    fn a_new_window_counts_only_when_the_user_opened_it() {
        let mut watch = working();
        assert!(!watch.switched(), "a program did it");
        watch.key();
        assert!(watch.switched());
        assert_eq!(watch.allow(), Err(TAKEN.into()));
    }

    #[test]
    fn dictation_needs_no_task_never_runs_beside_one_and_stops() {
        let mut watch = Watch::default();
        watch.set(true, 0);
        watch.set(false, 10);
        assert!(watch.begin(1, "type").is_err());
        assert_eq!(watch.begin(1, "dictate"), Ok(()));
        watch.set(false, 20);
        assert_eq!(watch.allow(), Err(STOPPED.into()), "a stop");
        watch.set(true, 30);
        assert!(watch.begin(2, "dictate").is_err(), "Dost works");
        assert!(watch.click(5000));
        assert_eq!(watch.begin(3, "dictate"), Ok(()), "a paused task");
        watch.set(false, 5100);
        assert!(watch.allow().is_err(), "a stop during a pause");
    }

    #[test]
    fn a_stop_ends_an_action_that_still_runs() {
        let mut watch = working();
        watch.begin(0, "type").unwrap();
        watch.set(false, 10);
        assert_eq!(watch.allow(), Err(STOPPED.into()));
        watch.set(true, 20);
        assert_eq!(watch.allow(), Err(STOPPED.into()), "the next task does not wake it up");
        assert_eq!(watch.begin(1, "click"), Ok(()));
    }
}
