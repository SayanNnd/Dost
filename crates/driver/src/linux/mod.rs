//! Reads and uses the programs of a Linux desktop. AT-SPI 2, the interface that screen readers use, reads the
//! controls. The X server tells which windows there are. Only X11: on Wayland the X server sees only some windows.
use std::{
    collections::HashMap,
    fmt::Write,
    thread,
    time::{Duration, Instant},
};

use serde_json::{Value, json};

use crate::{Args, Commands, Result, rules::*, takeover};
use atspi::{Bus, Node, States};
use native::X;

mod atspi;
mod native;

const MAX_CHARS: usize = 9000;
const MAX_ITEMS: usize = 4000;
/// A program that hangs must not hang the driver, so the reading of one window stops after this time.
const LIMIT: Duration = Duration::from_secs(9);
/// Objects without children whose name, or else whose text, is text on the screen.
const TEXTS: [u32; 7] = [atspi::LABEL, atspi::STATIC, atspi::TEXT, atspi::PARAGRAPH, atspi::HEADING, atspi::CAPTION, atspi::SECTION];

const WAYLAND: &str =
    "Dost works on Linux only in an X11 session for now. Tell the user to choose an X11 session, such as \"Ubuntu on Xorg\", on the login screen.";
const UNREADABLE: &str = "Dost cannot read this window: the program does not show its contents to screen readers. Use look_at_screen.";
const SLOW: &str = "This program does not answer. Wait a moment and try again.";

fn gone(error: zbus::Error) -> String {
    if atspi::is_slow(&error) { SLOW.into() } else { "The item is not on the screen any more. Read the screen again.".into() }
}

fn pause(ms: u64) {
    thread::sleep(Duration::from_millis(ms));
}

struct Line {
    text: String,
    /// The line without a value that Dost did not type.
    without_value: Option<String>,
    private: bool,
    shown: bool,
}

type Area = (i32, i32, i32, i32);

fn has_size(area: Area) -> bool {
    area.2 > 0 && area.3 > 0
}

/// Big enough to be a control or a text that the user sees.
fn big(area: Area) -> bool {
    area.2 >= 2 && area.3 >= 2
}

/// The desktop is reached at the first command, and again after a failure, so that the driver can say what is missing.
pub struct Lazy {
    own_pid: u32,
    desk: Option<Desk>,
}

impl Lazy {
    pub fn new(own_pid: u32) -> Self {
        Self { own_pid, desk: None }
    }
}

impl Commands for Lazy {
    fn run(&mut self, name: &str, args: &Args) -> Result<Value> {
        let desk = match &mut self.desk {
            Some(desk) => desk,
            empty => empty.insert(Desk::new(self.own_pid)?),
        };
        desk.run(name, args)
    }
}

pub struct Desk {
    own_pid: u32,
    x: X,
    bus: Bus,
    /// The process of each program on the accessibility bus.
    pids: HashMap<String, Option<u32>>,
    items: HashMap<i32, Node>,
    numbers: HashMap<Node, i32>,
    /// What Dost typed in an item.
    typed: HashMap<i32, String>,
    next: i32,
    saw_page: bool,
    target: u32,
    /// The title of the target in the last view. A browser shows the open tab there.
    title: String,
    /// Values that the user filled through Dost, so that no view shows them.
    hidden: Vec<String>,
    /// When the reading of the present window stops.
    until: Instant,
}

impl Desk {
    fn new(own_pid: u32) -> Result<Self> {
        if std::env::var("XDG_SESSION_TYPE").is_ok_and(|kind| kind == "wayland") {
            return Err(WAYLAND.into());
        }
        Ok(Self {
            own_pid,
            x: X::connect()?,
            bus: Bus::open()?,
            pids: HashMap::new(),
            items: HashMap::new(),
            numbers: HashMap::new(),
            typed: HashMap::new(),
            next: 1,
            saw_page: false,
            target: 0,
            title: String::new(),
            hidden: Vec::new(),
            until: Instant::now(),
        })
    }

    // ---------------------------------------------------------------- windows

    fn is_other(&self, window: u32) -> bool {
        self.x.pid_of(window) != self.own_pid && self.x.is_usable(window)
    }

    /// The program the user works in: the top window that is not Dost.
    fn find_target(&mut self) -> Result<u32> {
        let front = self.x.front();
        let found =
            if front != 0 && self.is_other(front) { Some(front) } else { self.x.windows().into_iter().find(|w| !self.x.is_minimized(*w) && self.is_other(*w)) };
        self.target = found.ok_or("No program window is open. Open an app or a website first.")?;
        Ok(self.target)
    }

    /// The user can go to another window or tab with the keyboard. Then the task pauses.
    fn changed_by_user(&self) -> Result<()> {
        let front = self.x.front();
        if self.title.is_empty() || !self.is_other(front) || front == self.target && self.x.title_of(front) == self.title {
            return Ok(());
        }
        takeover::switched()
    }

    fn pid_of(&mut self, app: &str) -> Option<u32> {
        let bus = &self.bus;
        *self.pids.entry(app.to_owned()).or_insert_with(|| bus.pid_of(app))
    }

    /// The AT-SPI object of a window: a top object of the program with the same process, with the same title when
    /// the program has more than one window.
    fn frame_of(&mut self, window: u32) -> Option<Node> {
        let (pid, title) = (self.x.pid_of(window), self.x.title_of(window));
        let mut frames = Vec::new();
        for app in self.bus.apps() {
            if pid != 0 && self.pid_of(&app.0) == Some(pid) {
                frames.extend(self.bus.children(&app));
            }
        }
        if frames.is_empty() {
            // A program in a sandbox, such as Flatpak, has other process numbers. Then only the title can tell.
            return self.bus.apps().iter().flat_map(|app| self.bus.children(app)).find(|frame| self.bus.name(frame) == title);
        }
        let names: Vec<String> = frames.iter().map(|frame| self.bus.name(frame)).collect();
        let found = names.iter().position(|name| *name == title);
        let found = found.or_else(|| (frames.len() == 1).then_some(0)).or_else(|| frames.iter().position(|f| self.bus.states(f).has(atspi::ACTIVE)));
        let found = found.or_else(|| names.iter().position(|name| !name.is_empty() && (title.starts_with(name.as_str()) || name.starts_with(&title))));
        found.map(|i| frames.swap_remove(i))
    }

    // ---------------------------------------------------------------- reading

    fn view(&mut self) -> Result<Value> {
        self.changed_by_user()?;
        let window = self.find_target()?;
        let app = self.x.app_of(window);
        let mut lines = self.collect(window)?;
        // Browsers build their tree only after the first program asks for it.
        for _ in 0..4 {
            if self.saw_page || !is_browser(&app) {
                break;
            }
            pause(350);
            lines = self.collect(window)?;
        }

        // What is visible goes in first.
        let mut keep = vec![false; lines.len()];
        let (shown, hidden): (Vec<_>, Vec<_>) = (0..lines.len()).partition(|i| lines[*i].shown);
        let mut used = 0;
        for i in shown.into_iter().chain(hidden) {
            used += lines[i].text.chars().count() + 1;
            if used > MAX_CHARS {
                break;
            }
            keep[i] = true;
        }
        let title = self.x.title_of(window);
        self.title.clone_from(&title);
        takeover::seen();
        let mut text = format!("Program: {app}\nWindow: {title}\n\n");
        for (line, _) in lines.iter().zip(&keep).filter(|(_, keep)| **keep) {
            text.push_str(&line.text);
            text.push('\n');
        }
        let dropped = keep.iter().filter(|k| !**k).count();
        if dropped > 0 {
            let _ = writeln!(text, "({dropped} more lines. Scroll to see them.)");
        }
        for value in &self.hidden {
            text = text.replace(value, "•••");
        }
        Ok(json!({ "text": text, "app": app, "title": title }))
    }

    fn collect(&mut self, window: u32) -> Result<Vec<Line>> {
        if self.items.len() > MAX_ITEMS {
            self.items.clear();
            self.numbers.clear();
            self.typed.clear();
        }
        let frame = self.frame_of(window).ok_or(UNREADABLE)?;
        self.saw_page = false;
        self.until = Instant::now() + LIMIT;
        let mut lines = Vec::new();
        self.walk(&frame, &mut lines, "", 0);
        if lines.is_empty() && Instant::now() > self.until {
            return Err(SLOW.into());
        }
        // On a sign-in or payment form the browser fills in the user's name, mail and address. The model does not need them.
        if lines.iter().any(|l| l.private) {
            for line in &mut lines {
                if let Some(text) = line.without_value.take() {
                    line.text = text;
                }
            }
        }
        Ok(lines)
    }

    fn walk(&mut self, node: &Node, lines: &mut Vec<Line>, parent_name: &str, depth: usize) {
        if depth > 60 || lines.len() > MAX_ITEMS || Instant::now() > self.until {
            return;
        }
        let Ok(kind) = self.bus.role(node) else { return };
        let states = self.bus.states(node);
        // Parts that a program hides, such as a closed menu, are not VISIBLE.
        if kind == atspi::SCROLL_BAR || depth > 0 && !states.has(atspi::VISIBLE) {
            return;
        }
        let children = self.bus.children(node);
        if kind == atspi::DOCUMENT_WEB && !children.is_empty() {
            self.saw_page = true;
        }
        let shown = states.has(atspi::SHOWING);
        let mut skip_text = parent_name;
        let name;

        match role_of(kind, states) {
            Some(role) => {
                name = squash(&self.name_of(node));
                if self.bus.extents(node).is_ok_and(big) && (!name.is_empty() || role == "textbox" || role == "dropdown") {
                    let number = self.number_of(node);
                    let head = format!("[{number}] {role} \"{}\"", cut(name.clone(), 120));
                    let State { value, more, private, empty } = self.state_of(node, kind, role, states, &name);
                    let own = value.is_empty() || self.typed.get(&number).is_some_and(|typed| *typed == value);
                    let shown_value = match value.as_str() {
                        "" if empty => " (empty)".to_owned(),
                        "" => String::new(),
                        value => format!(" value=\"{value}\""),
                    };
                    let without_value = (!own && role == "textbox").then(|| format!("{head} (filled){more}"));
                    lines.push(Line { text: format!("{head}{shown_value}{more}"), without_value, private, shown });
                    if !matches!(role, "item" | "dropdown" | "menu item") {
                        return;
                    }
                    skip_text = &name;
                }
            }
            None if children.is_empty() && TEXTS.contains(&kind) => {
                // Firefox keeps the text of a paragraph in its Text interface, and gives it no name.
                let mut text = squash(&self.bus.name(node));
                if text.is_empty() {
                    text = squash(&self.bus.text(node, 2000).unwrap_or_default());
                }
                if text.chars().count() > 1 && !parent_name.contains(&text) && self.bus.extents(node).is_ok_and(big) {
                    lines.push(Line { text: cut(text, 240), without_value: None, private: false, shown });
                }
                return;
            }
            None => {}
        }
        for child in &children {
            self.walk(child, lines, skip_text, depth + 1);
        }
    }

    /// GTK names a field only through its label.
    fn name_of(&self, node: &Node) -> String {
        let name = self.bus.name(node);
        if name.trim().is_empty() { self.bus.labels(node) } else { name }
    }

    fn id_of(&self, node: &Node) -> String {
        self.bus.attributes(node).remove("id").unwrap_or_default()
    }

    fn state_of(&self, node: &Node, kind: u32, role: &str, states: States, name: &str) -> State {
        let mut found = String::new();
        let mut empty = false;
        let mut bits = String::new();
        if matches!(role, "textbox" | "dropdown") {
            if kind == atspi::PASSWORD_TEXT || is_secret_name(name, &self.id_of(node)) {
                return State { more: " (private field, only the user can fill it)".into(), private: true, ..State::default() };
            }
            // A web page gives the choice of a dropdown as "valuetext". Other programs have it as text.
            let value = if role == "dropdown" { self.bus.attributes(node).remove("valuetext") } else { None };
            let value = value.or_else(|| self.bus.text(node, 2000));
            let readable = value.is_some();
            found = cut(squash(&value.unwrap_or_default()), if states.has(atspi::MULTI_LINE) { 1500 } else { 200 });
            empty = role == "textbox" && readable && found.is_empty();
        }
        if role == "slider"
            && let Some(value) = self.bus.value(node)
        {
            found = value.to_string();
        }
        if matches!(role, "checkbox" | "button") && (states.has(atspi::CHECKED) || states.has(atspi::PRESSED)) {
            bits.push_str(" (on)");
        }
        if matches!(role, "tab" | "radio" | "item") && (states.has(atspi::SELECTED) || role == "radio" && states.has(atspi::CHECKED)) {
            bits.push_str(" (selected)");
        }
        if states.has(atspi::FOCUSED) {
            bits.push_str(" (cursor is here)");
        }
        if !states.has(atspi::ENABLED) {
            bits.push_str(" (disabled)");
        }
        State { value: found, more: bits, private: false, empty }
    }

    fn number_of(&mut self, node: &Node) -> i32 {
        let next = &mut self.next;
        let number = *self.numbers.entry(node.clone()).or_insert_with(|| {
            *next += 1;
            *next - 1
        });
        self.items.insert(number, node.clone());
        number
    }

    fn find(&self, args: &Args) -> Result<Node> {
        let number = args.number("ref");
        self.items.get(&number).cloned().ok_or_else(|| format!("There is no item [{number}]. Read the screen again."))
    }

    fn describe(&self, node: &Node) -> Result<Value> {
        let area = self.bus.extents(node).map_err(gone)?; // Fails when the item is gone.
        let kind = self.bus.role(node).map_err(gone)?;
        let url = if kind == atspi::LINK { self.bus.link(node) } else { String::new() };
        Ok(json!({
            "role": role_of(kind, self.bus.states(node)).unwrap_or("item"),
            "name": cut(squash(&self.name_of(node)), 120),
            "url": url,
            "app": self.x.app_of(self.target),
            "title": self.x.title_of(self.target),
            "box": has_size(area).then(|| json!({ "x": area.0, "y": area.1, "width": area.2, "height": area.3 })),
        }))
    }
}

impl Commands for Desk {
    fn run(&mut self, name: &str, args: &Args) -> Result<Value> {
        match name {
            "view" => self.view(),
            "describe" => self.describe(&self.find(args)?),
            "windows" => Ok(self
                .x
                .windows()
                .into_iter()
                .filter(|w| self.is_other(*w))
                .map(|w| json!({ "window": w.to_string(), "title": self.x.title_of(w), "app": self.x.app_of(w) }))
                .collect()),
            _ => Err(format!("There is no command {name}.")),
        }
    }
}

fn role_of(kind: u32, states: States) -> Option<&'static str> {
    use atspi::*;
    Some(match kind {
        PUSH_BUTTON | TOGGLE_BUTTON | PUSH_BUTTON_MENU => "button",
        LINK => "link",
        ENTRY | PASSWORD_TEXT | SPIN_BUTTON => "textbox",
        // Editors such as GTK text views, documents and the parts of a web page that the user can write in.
        TEXT | DOCUMENT_TEXT | SECTION | PARAGRAPH if states.has(EDITABLE) => "textbox",
        COMBO_BOX => "dropdown",
        CHECK_BOX => "checkbox",
        RADIO_BUTTON => "radio",
        PAGE_TAB => "tab",
        MENU_ITEM | CHECK_MENU_ITEM | RADIO_MENU_ITEM => "menu item",
        LIST_ITEM | TABLE_CELL | TREE_ITEM => "item",
        SLIDER => "slider",
        _ => return None,
    })
}

#[derive(Default)]
struct State {
    value: String,
    more: String,
    private: bool,
    /// A text field without any text.
    empty: bool,
}
