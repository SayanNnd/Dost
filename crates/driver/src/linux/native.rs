//! Questions about windows, to the X server and to the window manager.
use std::{path::PathBuf, time::Duration};

use x11rb::{
    connection::Connection,
    protocol::{
        randr::ConnectionExt as _,
        shape::{self, ConnectionExt as _},
        xfixes::ConnectionExt as _,
        xproto::{Atom, AtomEnum, ConnectionExt as _, GetPropertyReply, Window},
    },
    rust_connection::RustConnection,
};

use super::{
    atspi::{self, Bus, Node},
    wayland::{Wayland, is_kde, is_wayland, place_in},
};
use crate::{Result, rules::WIN};

/// x, y, width and height, in real pixels of the whole desktop.
pub type Area = (i32, i32, i32, i32);

x11rb::atom_manager! {
    pub Atoms: AtomsCookie {
        _NET_ACTIVE_WINDOW,
        _NET_CLIENT_LIST,
        _NET_CLIENT_LIST_STACKING,
        _NET_WORKAREA,
        _NET_WM_NAME,
        _NET_WM_PID,
        _NET_WM_STATE,
        _NET_WM_STATE_HIDDEN,
        _NET_WM_STATE_SKIP_TASKBAR,
        _NET_WM_WINDOW_TYPE,
        _NET_WM_WINDOW_TYPE_DIALOG,
        _NET_WM_WINDOW_TYPE_NORMAL,
        _GTK_FRAME_EXTENTS,
        _GTK_WORKAREAS_D0,
        UTF8_STRING,
    }
}

fn displays_of(conn: &RustConnection, root: Window) -> Vec<(Area, bool)> {
    let found = conn.randr_get_monitors(root, true).ok().and_then(|c| c.reply().ok());
    let mut all: Vec<_> =
        found.map(|found| found.monitors.iter().map(|m| ((m.x.into(), m.y.into(), m.width.into(), m.height.into()), m.primary)).collect()).unwrap_or_default();
    if all.is_empty() {
        let size = conn.get_geometry(root).ok().and_then(|c| c.reply().ok()).map(|size| (0, 0, size.width.into(), size.height.into()));
        all.push((size.unwrap_or_default(), true));
    }
    all.sort_by_key(|((x, y, ..), _)| (*x, *y));
    all
}

/// The same places for a caller without a driver.
pub fn displays() -> Vec<Area> {
    let Ok((conn, screen)) = x11rb::connect(None) else { return Vec::new() };
    let root = conn.setup().roots[screen].root;
    displays_of(&conn, root).into_iter().map(|(area, _)| area).collect()
}

pub struct X {
    pub conn: RustConnection,
    pub root: Window,
    pub atoms: Atoms,
    own_pid: u32,
    /// Only in a Wayland session. The X server is then XWayland and has only some of the windows.
    pub wayland: Option<Wayland>,
}

impl X {
    pub fn connect(own_pid: u32, bus: &Bus) -> Result<Self> {
        let failed = |e: &dyn std::fmt::Display| format!("Dost cannot reach the X server of the desktop: {e}");
        let (conn, screen) = x11rb::connect(None).map_err(|e| failed(&e))?;
        let root = conn.setup().roots[screen].root;
        let atoms = Atoms::new(&conn).map_err(|e| failed(&e))?.reply().map_err(|e| failed(&e))?;
        let wayland = is_wayland().then(|| Wayland::new(own_pid, bus.clone()));
        Ok(Self { conn, root, atoms, own_pid, wayland })
    }

    fn property(&self, window: Window, name: impl Into<Atom>, kind: impl Into<Atom>) -> Option<GetPropertyReply> {
        self.conn.get_property(false, window, name, kind, 0, 4096).ok()?.reply().ok()
    }

    fn numbers(&self, window: Window, name: Atom, kind: AtomEnum) -> Vec<u32> {
        self.property(window, name, kind).and_then(|p| p.value32().map(Iterator::collect)).unwrap_or_default()
    }

    /// The object of a window that is not one of X11.
    pub fn node_of(&self, window: Window) -> Option<Node> {
        self.wayland.as_ref()?.node(window)
    }

    /// The window that has the keyboard. 0 when there is none.
    pub fn front(&self) -> Window {
        let front = self.numbers(self.root, self.atoms._NET_ACTIVE_WINDOW, AtomEnum::WINDOW).first().copied().unwrap_or(0);
        let Some(wayland) = &self.wayland else { return front };
        let front = if front == 0 { wayland.front(&self.titles()) } else { front };
        if self.pid_of(front) != self.own_pid {
            wayland.was_in_front(front);
        }
        front
    }

    fn titles(&self) -> Vec<String> {
        self.x_windows().into_iter().map(|window| self.title_of(window)).collect()
    }

    /// All windows of programs, the top one first.
    pub fn windows(&self) -> Vec<Window> {
        let mut all = self.x_windows();
        if let Some(wayland) = &self.wayland {
            let titles: Vec<_> = all.iter().map(|window| self.title_of(*window)).collect();
            all.extend(wayland.windows(&titles));
            wayland.sort(&mut all);
        }
        all
    }

    fn x_windows(&self) -> Vec<Window> {
        let mut all = self.numbers(self.root, self.atoms._NET_CLIENT_LIST_STACKING, AtomEnum::WINDOW);
        if all.is_empty() {
            all = self.numbers(self.root, self.atoms._NET_CLIENT_LIST, AtomEnum::WINDOW);
        }
        all.reverse();
        all
    }

    pub fn title_of(&self, window: Window) -> String {
        if let (Some(wayland), Some(node)) = (&self.wayland, self.node_of(window)) {
            return wayland.bus.name(&node);
        }
        if let Some(title) = self.property(window, self.atoms._NET_WM_NAME, self.atoms.UTF8_STRING).filter(|p| !p.value.is_empty()) {
            return String::from_utf8_lossy(&title.value).into_owned();
        }
        // Old programs write Latin-1.
        let old = self.property(window, AtomEnum::WM_NAME, AtomEnum::STRING).map(|p| p.value).unwrap_or_default();
        old.into_iter().map(char::from).collect()
    }

    pub fn pid_of(&self, window: Window) -> u32 {
        if let (Some(wayland), Some(node)) = (&self.wayland, self.node_of(window)) {
            return wayland.bus.pid_of(&node.0).unwrap_or(0);
        }
        self.numbers(window, self.atoms._NET_WM_PID, AtomEnum::CARDINAL).first().copied().unwrap_or(0)
    }

    /// WM_CLASS: the name of the program and its class, as the program says them.
    pub fn class_of(&self, window: Window) -> Vec<String> {
        let value = self.property(window, AtomEnum::WM_CLASS, AtomEnum::STRING).map(|p| p.value).unwrap_or_default();
        value.split(|b| *b == 0).filter(|part| !part.is_empty()).map(|part| String::from_utf8_lossy(part).into_owned()).collect()
    }

    fn file_of(&self, window: Window) -> Option<PathBuf> {
        std::fs::read_link(format!("/proc/{}/exe", self.pid_of(window))).ok()
    }

    /// Chromium and the programs made with it, such as VS Code, have this file next to their own.
    pub fn is_chromium(&self, window: Window) -> bool {
        self.file_of(window).is_some_and(|file| file.with_file_name("chrome_100_percent.pak").exists())
    }

    /// The name of the program file, without a folder.
    pub fn app_of(&self, window: Window) -> String {
        // shortcut: a program in Python or Java shows as its interpreter, upgrade to WM_CLASS for those when it matters.
        let name = self.file_of(window).and_then(|f| Some(f.file_name()?.to_string_lossy().trim_end_matches(" (deleted)").to_owned()));
        name.or_else(|| self.class_of(window).into_iter().next()).unwrap_or_default()
    }

    /// x, y, width and height on the screen, without the shadow that some programs draw around their window themselves.
    pub fn area_of(&self, window: Window) -> Area {
        if let (Some(wayland), Some(node)) = (&self.wayland, self.node_of(window)) {
            let (_, _, width, height) = wayland.bus.extents(&node).unwrap_or_default();
            let (x, y) = self.place_of((width, height)).unwrap_or_default();
            return (x, y, width, height);
        }
        let (x, y, width, height) = self.whole(window);
        match self.numbers(window, self.atoms._GTK_FRAME_EXTENTS, AtomEnum::CARDINAL)[..] {
            [left, right, top, bottom] => {
                let [left, right, top, bottom] = [left, right, top, bottom].map(|n| n as i32);
                (x + left, y + top, width - left - right, height - top - bottom)
            }
            _ => (x, y, width, height),
        }
    }

    /// The free parts of the screen, without bars and docks.
    fn free_parts(&self) -> Vec<Area> {
        let list = |name: Atom| {
            let numbers = self.numbers(self.root, name, AtomEnum::CARDINAL);
            numbers.as_chunks::<4>().0.iter().map(|n| (n[0] as i32, n[1] as i32, n[2] as i32, n[3] as i32)).collect::<Vec<_>>()
        };
        // GNOME has one part for each display here.
        let parts = list(self.atoms._GTK_WORKAREAS_D0);
        if !parts.is_empty() {
            return parts;
        }
        let displays: Vec<_> = self.displays().into_iter().map(|(area, _)| area).collect();
        // The other list has one part for each desktop and not for each display.
        if let ([_], Some(part)) = (&displays[..], list(self.atoms._NET_WORKAREA).first()) { vec![*part] } else { displays }
    }

    fn place_of(&self, size: (i32, i32)) -> Option<(i32, i32)> {
        place_in(size, &self.free_parts())
    }

    /// Does Dost know where this window is? On Wayland only when it fills the screen.
    pub fn is_placed(&self, window: Window) -> bool {
        self.node_of(window).is_none() || {
            let (_, _, width, height) = self.area_of(window);
            self.place_of((width, height)).is_some()
        }
    }

    /// What to add to the places on the accessibility bus, so that they are places on the screen.
    pub fn shift(&self, window: Window) -> (i32, i32) {
        let (Some(wayland), Some(node)) = (&self.wayland, self.node_of(window)) else { return (0, 0) };
        let (left, top, width, height) = wayland.bus.extents(&node).unwrap_or_default();
        let (x, y) = self.place_of((width, height)).unwrap_or_default();
        (x - left, y - top)
    }

    /// Makes a window of Wayland fill the screen, because Dost knows its place only then. `wait` is for the permission of the user.
    pub fn settle(&self, window: Window, wait: Duration) -> Result<()> {
        const SMALL: &str = "This window has no known place on the screen, so Dost cannot use the mouse in it. Use the numbered items and keys, or ask the user to make the window fill the screen.";
        let Some(wayland) = &self.wayland else { return Ok(()) };
        if self.is_placed(window) {
            return Ok(());
        }
        if wayland.small.borrow().contains(&window) {
            return Err(SMALL.into());
        }
        wayland.remote(wait)?;
        if self.front() != window {
            return Err(SMALL.into());
        }
        self.combo(&[WIN], if is_kde() { 0x21 } else { 0x26 })?; // Page Up or the arrow up.
        for _ in 0..10 {
            super::pause(100);
            if self.is_placed(window) {
                super::pause(200); // The end of the animation.
                return Ok(());
            }
        }
        wayland.small.borrow_mut().insert(window);
        Err(SMALL.into())
    }

    fn whole(&self, window: Window) -> Area {
        let size = self.conn.get_geometry(window).ok().and_then(|c| c.reply().ok());
        let place = self.conn.translate_coordinates(window, self.root, 0, 0).ok().and_then(|c| c.reply().ok());
        match (size, place) {
            (Some(size), Some(place)) => (place.dst_x.into(), place.dst_y.into(), size.width.into(), size.height.into()),
            _ => (0, 0, 0, 0),
        }
    }

    fn states_of(&self, window: Window) -> Vec<u32> {
        self.numbers(window, self.atoms._NET_WM_STATE, AtomEnum::ATOM)
    }

    pub fn is_minimized(&self, window: Window) -> bool {
        if let (Some(wayland), Some(node)) = (&self.wayland, self.node_of(window)) {
            return !wayland.bus.states(&node).has(atspi::SHOWING);
        }
        self.states_of(window).contains(&self.atoms._NET_WM_STATE_HIDDEN)
    }

    /// Where the mouse is. On Wayland, where Dost put it last.
    pub fn pointer(&self) -> (i32, i32) {
        if let Some(wayland) = &self.wayland {
            return wayland.mouse.get();
        }
        let place = self.conn.query_pointer(self.root).ok().and_then(|c| c.reply().ok());
        place.map_or((0, 0), |place| (place.root_x.into(), place.root_y.into()))
    }

    /// A game that turns its camera with the mouse hides it: its cursor has no pixel that shows.
    pub fn pointer_shows(&self) -> bool {
        if self.wayland.is_some() {
            return true;
        }
        let known = self.conn.xfixes_query_version(5, 0).ok().and_then(|c| c.reply().ok()).is_some();
        let image = known.then(|| self.conn.xfixes_get_cursor_image().ok()?.reply().ok()).flatten();
        image.is_none_or(|image| image.cursor_image.iter().any(|pixel| pixel >> 24 != 0))
    }

    /// The window that gets a click at this place. 0 when there is none. Dost's own cursor and frame let clicks through, and so
    /// can other windows: the part that takes clicks is the input shape.
    pub fn window_at(&self, (x, y): (i32, i32)) -> Window {
        let takes = |window: &Window| {
            let (left, top, width, height) = self.whole(*window);
            let (x, y) = (x - left, y - top);
            if self.is_minimized(*window) || x < 0 || y < 0 || x >= width || y >= height {
                return false;
            }
            let shape = self.conn.shape_get_rectangles(*window, shape::SK::INPUT).ok().and_then(|c| c.reply().ok());
            let inside = |at: i32, from: i16, size: u16| (0..i32::from(size)).contains(&(at - i32::from(from)));
            shape.is_none_or(|shape| shape.rectangles.iter().any(|r| inside(x, r.x, r.width) && inside(y, r.y, r.height)))
        };
        let found = self.x_windows().into_iter().find(takes).unwrap_or(0);
        if self.wayland.is_none() || found != 0 && self.pid_of(found) == self.own_pid {
            return found;
        }
        // XWayland does not know what covers its windows. The window in front is the top one.
        let front = self.front();
        let (left, top, width, height) = self.area_of(front);
        if (left..left + width).contains(&x) && (top..top + height).contains(&y) { front } else { 0 }
    }

    /// The place of each display, from left to right, and whether it is the main one.
    pub fn displays(&self) -> Vec<(Area, bool)> {
        displays_of(&self.conn, self.root)
    }

    /// The number of the display that shows most of this window, from 1. Zero when it is on none.
    pub fn display_of(&self, window: Window, all: &[(Area, bool)]) -> usize {
        if !self.is_placed(window) {
            return if all.len() == 1 { 1 } else { 0 };
        }
        let (left, top, width, height) = self.area_of(window);
        let shared = |(x, y, w, h): Area| {
            let (across, down) = ((left + width).min(x + w) - left.max(x), (top + height).min(y + h) - top.max(y));
            i64::from(across.max(0)) * i64::from(down.max(0))
        };
        let best = all.iter().enumerate().map(|(i, (area, _))| (shared(*area), i + 1)).filter(|(size, _)| *size > 0);
        best.max_by_key(|(size, i)| (*size, std::cmp::Reverse(*i))).map_or(0, |(_, i)| i)
    }

    /// A window that the task bar shows: no panel, no desktop and no menu.
    pub fn is_usable(&self, window: Window) -> bool {
        if self.node_of(window).is_some() {
            return !self.title_of(window).is_empty();
        }
        let kinds = self.numbers(window, self.atoms._NET_WM_WINDOW_TYPE, AtomEnum::ATOM);
        let normal = kinds.is_empty() || kinds.iter().any(|k| [self.atoms._NET_WM_WINDOW_TYPE_NORMAL, self.atoms._NET_WM_WINDOW_TYPE_DIALOG].contains(k));
        normal && !self.states_of(window).contains(&self.atoms._NET_WM_STATE_SKIP_TASKBAR) && !self.title_of(window).is_empty()
    }
}
