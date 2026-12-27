//! Questions about windows, to the X server and to the window manager.
use std::path::PathBuf;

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

use crate::Result;

/// x, y, width and height, in real pixels of the whole desktop.
pub type Area = (i32, i32, i32, i32);

x11rb::atom_manager! {
    pub Atoms: AtomsCookie {
        _NET_ACTIVE_WINDOW,
        _NET_CLIENT_LIST,
        _NET_CLIENT_LIST_STACKING,
        _NET_WM_NAME,
        _NET_WM_PID,
        _NET_WM_STATE,
        _NET_WM_STATE_HIDDEN,
        _NET_WM_STATE_SKIP_TASKBAR,
        _NET_WM_WINDOW_TYPE,
        _NET_WM_WINDOW_TYPE_DIALOG,
        _NET_WM_WINDOW_TYPE_NORMAL,
        _GTK_FRAME_EXTENTS,
        UTF8_STRING,
    }
}

pub struct X {
    pub conn: RustConnection,
    pub root: Window,
    pub atoms: Atoms,
}

impl X {
    pub fn connect() -> Result<Self> {
        let failed = |e: &dyn std::fmt::Display| format!("Dost cannot reach the X server of the desktop: {e}");
        let (conn, screen) = x11rb::connect(None).map_err(|e| failed(&e))?;
        let root = conn.setup().roots[screen].root;
        let atoms = Atoms::new(&conn).map_err(|e| failed(&e))?.reply().map_err(|e| failed(&e))?;
        Ok(Self { conn, root, atoms })
    }

    fn property(&self, window: Window, name: impl Into<Atom>, kind: impl Into<Atom>) -> Option<GetPropertyReply> {
        self.conn.get_property(false, window, name, kind, 0, 4096).ok()?.reply().ok()
    }

    fn numbers(&self, window: Window, name: Atom, kind: AtomEnum) -> Vec<u32> {
        self.property(window, name, kind).and_then(|p| p.value32().map(Iterator::collect)).unwrap_or_default()
    }

    /// The window that has the keyboard. 0 when there is none.
    pub fn front(&self) -> Window {
        self.numbers(self.root, self.atoms._NET_ACTIVE_WINDOW, AtomEnum::WINDOW).first().copied().unwrap_or(0)
    }

    /// All windows of programs, the top one first.
    pub fn windows(&self) -> Vec<Window> {
        let mut all = self.numbers(self.root, self.atoms._NET_CLIENT_LIST_STACKING, AtomEnum::WINDOW);
        if all.is_empty() {
            all = self.numbers(self.root, self.atoms._NET_CLIENT_LIST, AtomEnum::WINDOW);
        }
        all.reverse();
        all
    }

    pub fn title_of(&self, window: Window) -> String {
        if let Some(title) = self.property(window, self.atoms._NET_WM_NAME, self.atoms.UTF8_STRING).filter(|p| !p.value.is_empty()) {
            return String::from_utf8_lossy(&title.value).into_owned();
        }
        // Old programs write Latin-1.
        let old = self.property(window, AtomEnum::WM_NAME, AtomEnum::STRING).map(|p| p.value).unwrap_or_default();
        old.into_iter().map(char::from).collect()
    }

    pub fn pid_of(&self, window: Window) -> u32 {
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
        let (x, y, width, height) = self.whole(window);
        match self.numbers(window, self.atoms._GTK_FRAME_EXTENTS, AtomEnum::CARDINAL)[..] {
            [left, right, top, bottom] => {
                let [left, right, top, bottom] = [left, right, top, bottom].map(|n| n as i32);
                (x + left, y + top, width - left - right, height - top - bottom)
            }
            _ => (x, y, width, height),
        }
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
        self.states_of(window).contains(&self.atoms._NET_WM_STATE_HIDDEN)
    }

    pub fn pointer(&self) -> (i32, i32) {
        let place = self.conn.query_pointer(self.root).ok().and_then(|c| c.reply().ok());
        place.map_or((0, 0), |place| (place.root_x.into(), place.root_y.into()))
    }

    /// A game that turns its camera with the mouse hides it: its cursor has no pixel that shows.
    pub fn pointer_shows(&self) -> bool {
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
        self.windows().into_iter().find(takes).unwrap_or(0)
    }

    /// The place of each display, from left to right, and whether it is the main one.
    pub fn displays(&self) -> Vec<(Area, bool)> {
        let found = self.conn.randr_get_monitors(self.root, true).ok().and_then(|c| c.reply().ok());
        let mut all: Vec<_> = found
            .map(|found| found.monitors.iter().map(|m| ((m.x.into(), m.y.into(), m.width.into(), m.height.into()), m.primary)).collect())
            .unwrap_or_default();
        if all.is_empty() {
            all.push((self.area_of(self.root), true));
        }
        all.sort_by_key(|((x, y, ..), _)| (*x, *y));
        all
    }

    /// The number of the display that shows most of this window, from 1. Zero when it is on none.
    pub fn display_of(&self, window: Window, all: &[(Area, bool)]) -> usize {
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
        let kinds = self.numbers(window, self.atoms._NET_WM_WINDOW_TYPE, AtomEnum::ATOM);
        let normal = kinds.is_empty() || kinds.iter().any(|k| [self.atoms._NET_WM_WINDOW_TYPE_NORMAL, self.atoms._NET_WM_WINDOW_TYPE_DIALOG].contains(k));
        normal && !self.states_of(window).contains(&self.atoms._NET_WM_STATE_SKIP_TASKBAR) && !self.title_of(window).is_empty()
    }
}
