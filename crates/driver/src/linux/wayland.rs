//! Windows on Wayland. No program may ask the desktop which windows there are, so the accessibility bus tells it. A window there does not
//! know its place on the screen either. Only a window that fills the screen has a known place, so Dost makes the window larger before it
//! uses the mouse. Programs that still use X11 run in XWayland, and for them everything is as on X11.
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    rc::Rc,
    sync::mpsc::{self, Receiver, RecvTimeoutError, TryRecvError},
    thread,
    time::Duration,
};

use super::{
    atspi::{self, Bus, Node},
    native::Area,
    portal::Remote,
};
use crate::Result;

/// The numbers of X11 windows are smaller than this, so a window of Wayland gets a number from here on.
const FIRST: u32 = 0x2000_0000;
/// The parts of the desktop itself.
const DESKTOP: [&str; 7] = ["gnome-shell", "plasmashell", "kwin_wayland", "xdg-desktop-portal", "ibus", "gsd-", "mutter"];
const ASKED: &str =
    "The desktop asks the user now if Dost can use the mouse and the keyboard. Call wait_for_user, so that they can allow it and share the display.";

pub fn is_wayland() -> bool {
    match std::env::var("XDG_SESSION_TYPE").as_deref() {
        Ok("wayland") => true,
        Ok("x11") => false,
        _ => std::env::var_os("WAYLAND_DISPLAY").is_some_and(|name| !name.is_empty()),
    }
}

pub fn is_kde() -> bool {
    std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|name| name.to_uppercase().contains("KDE"))
}

enum Stage {
    New,
    Asking(Receiver<Result<Remote>>),
    Ready(Rc<Remote>),
}

pub struct Wayland {
    own_pid: u32,
    pub bus: Bus,
    stage: RefCell<Stage>,
    windows: RefCell<HashMap<u32, Node>>,
    /// The windows that were in front, the last one first.
    recent: RefCell<Vec<u32>>,
    /// Windows that did not become larger. Dost does not try again.
    pub small: RefCell<HashSet<u32>>,
    /// Where Dost put the mouse. Nobody can ask where the user has it.
    pub mouse: Cell<(i32, i32)>,
}

impl Wayland {
    pub fn new(own_pid: u32, bus: Bus) -> Self {
        Self {
            own_pid,
            bus,
            stage: RefCell::new(Stage::New),
            windows: RefCell::default(),
            recent: RefCell::default(),
            small: RefCell::default(),
            mouse: Cell::new((-1, -1)),
        }
    }

    /// The permission of the user. The first time the desktop asks, and this waits so long for the answer.
    pub fn remote(&self, wait: Duration) -> Result<Rc<Remote>> {
        let mut stage = self.stage.borrow_mut();
        if matches!(*stage, Stage::New) {
            let (sender, answer) = mpsc::channel();
            thread::spawn(move || sender.send(Remote::open()));
            *stage = Stage::Asking(answer);
        }
        let answer = match &*stage {
            Stage::Ready(remote) => return Ok(remote.clone()),
            Stage::Asking(answer) if wait.is_zero() => answer.try_recv().map_err(|e| e == TryRecvError::Empty),
            Stage::Asking(answer) => answer.recv_timeout(wait).map_err(|e| e == RecvTimeoutError::Timeout),
            Stage::New => Err(false),
        };
        match answer {
            Ok(Ok(remote)) => {
                let remote = Rc::new(remote);
                *stage = Stage::Ready(remote.clone());
                Ok(remote)
            }
            Err(true) => Err(ASKED.into()),
            Ok(Err(error)) => {
                *stage = Stage::New;
                Err(error)
            }
            Err(false) => {
                *stage = Stage::New;
                Err("Dost lost the permission to use the mouse and the keyboard. Try again.".into())
            }
        }
    }

    /// The user can take the permission back at any time. Then the next action asks again.
    pub fn use_remote(&self, work: impl FnOnce(&Remote) -> Result<()>) -> Result<()> {
        let remote = self.remote(Duration::from_secs(12))?;
        let done = work(&remote);
        if done.is_err() && !remote.lives() {
            *self.stage.borrow_mut() = Stage::New;
        }
        done
    }

    pub fn node(&self, window: u32) -> Option<Node> {
        if window < FIRST { None } else { self.windows.borrow().get(&window).cloned() }
    }

    fn number_of(&self, node: &Node) -> u32 {
        let mut windows = self.windows.borrow_mut();
        if let Some((number, _)) = windows.iter().find(|(_, known)| *known == node) {
            return *number;
        }
        let number = FIRST + windows.len() as u32;
        windows.insert(number, node.clone());
        number
    }

    /// The windows of programs that do not use X11. `others` are the titles of the X11 windows, which are on the bus too.
    pub fn windows(&self, others: &[String]) -> Vec<u32> {
        let mut found = Vec::new();
        for app in self.bus.apps() {
            let name = self.bus.name(&app).to_lowercase();
            if DESKTOP.iter().any(|part| name.starts_with(part)) || self.bus.pid_of(&app.0) == Some(self.own_pid) {
                continue;
            }
            for frame in self.bus.children(&app) {
                let is_window = self.bus.role(&frame).is_ok_and(|kind| [atspi::FRAME, atspi::DIALOG, atspi::ALERT].contains(&kind));
                let title = self.bus.name(&frame);
                if is_window && !title.is_empty() && !others.contains(&title) && self.bus.states(&frame).has(atspi::VISIBLE) {
                    found.push(self.number_of(&frame));
                }
            }
        }
        found
    }

    fn is_active(&self, window: u32) -> bool {
        self.node(window).is_some_and(|node| self.bus.states(&node).has(atspi::ACTIVE))
    }

    /// The window in front, when it is not one of X11. 0 when there is none.
    pub fn front(&self, others: &[String]) -> u32 {
        // Mostly it is still the same one, and that is one question instead of many.
        let last = self.recent.borrow().first().copied().filter(|window| self.is_active(*window));
        last.or_else(|| self.windows(others).into_iter().find(|window| self.is_active(*window))).unwrap_or(0)
    }

    pub fn was_in_front(&self, window: u32) {
        let mut recent = self.recent.borrow_mut();
        if window != 0 && recent.first() != Some(&window) {
            recent.retain(|known| *known != window);
            recent.insert(0, window);
        }
    }

    /// The last one in front first. The order of the others does not change.
    pub fn sort(&self, windows: &mut [u32]) {
        let recent = self.recent.borrow();
        windows.sort_by_key(|window| recent.iter().position(|known| known == window).unwrap_or(usize::MAX));
    }
}

/// Where a window of this size is, when it fills one of the free parts of the screen. Some desktops draw the title bar outside the
/// window, so it can be a little lower. None when it is smaller, or when two places fit.
pub fn place_in(size: (i32, i32), free: &[Area]) -> Option<(i32, i32)> {
    const TITLE: i32 = 60;
    let fits = |lower: i32| {
        let mut all = free.iter().filter(move |(_, _, width, height)| (width - size.0).abs() <= 4 && (-4..=lower).contains(&(height - size.1)));
        let first = all.next()?;
        all.next().is_none().then_some((first.0, first.1 + (first.3 - size.1).max(0)))
    };
    fits(4).or_else(|| fits(TITLE))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_window_that_fills_the_screen_has_a_place() {
        // The dock is on the left and the bar at the top. The second display has neither.
        let free = [(66, 32, 1854, 1048), (1920, 0, 1920, 1080)];
        assert_eq!(place_in((1854, 1048), &free), Some((66, 32)));
        assert_eq!(place_in((1920, 1080), &free), Some((1920, 0)));
        assert_eq!(place_in((1920, 1050), &free), Some((1920, 30)), "a title bar outside the window");
        assert_eq!(place_in((900, 600), &free), None);
        assert_eq!(place_in((1920, 1080), &[(0, 0, 1920, 1080), (1920, 0, 1920, 1080)]), None, "it can be on either");
    }
}
