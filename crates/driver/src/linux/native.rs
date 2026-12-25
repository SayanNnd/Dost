//! Questions about windows, to the X server and to the window manager.
use x11rb::{
    connection::Connection,
    protocol::xproto::{Atom, AtomEnum, ConnectionExt as _, GetPropertyReply, Window},
    rust_connection::RustConnection,
};

use crate::Result;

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

    /// The name of the program file, without a folder.
    pub fn app_of(&self, window: Window) -> String {
        // shortcut: a program in Python or Java shows as its interpreter, upgrade to WM_CLASS for those when it matters.
        let file = std::fs::read_link(format!("/proc/{}/exe", self.pid_of(window))).ok();
        let name = file.and_then(|f| Some(f.file_name()?.to_string_lossy().trim_end_matches(" (deleted)").to_owned()));
        name.or_else(|| self.class_of(window).into_iter().next()).unwrap_or_default()
    }

    /// x, y, width and height on the screen.
    pub fn area_of(&self, window: Window) -> (i32, i32, i32, i32) {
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

    /// A window that the task bar shows: no panel, no desktop and no menu.
    pub fn is_usable(&self, window: Window) -> bool {
        let kinds = self.numbers(window, self.atoms._NET_WM_WINDOW_TYPE, AtomEnum::ATOM);
        let normal = kinds.is_empty() || kinds.iter().any(|k| [self.atoms._NET_WM_WINDOW_TYPE_NORMAL, self.atoms._NET_WM_WINDOW_TYPE_DIALOG].contains(k));
        normal && !self.states_of(window).contains(&self.atoms._NET_WM_STATE_SKIP_TASKBAR) && !self.title_of(window).is_empty()
    }
}
