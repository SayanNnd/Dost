//! Reads and uses the programs of a Linux desktop. AT-SPI 2, the interface that screen readers use, reads the
//! controls. The X server tells which windows there are. On Wayland it sees only some of them: see `wayland.rs`.
use std::{
    collections::{HashMap, HashSet},
    fmt::Write,
    os::unix::process::CommandExt,
    path::PathBuf,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use serde_json::{Value, json};

use crate::{Args, Commands, Result, outside, rules::*, space, takeover};
use atspi::{Bus, Node, States};
use input::Press;
use native::{Area, X};

pub use hook::set as watch;
pub use native::displays;
pub use portal::{hear_shortcuts, picture};
pub use wayland::is_wayland;

mod atspi;
mod hook;
mod input;
mod native;
mod portal;
mod wayland;

const MAX_CHARS: usize = 9000;
const MAX_ITEMS: usize = 4000;
/// A program that hangs must not hang the driver, so the reading of one window stops after this time.
const LIMIT: Duration = Duration::from_secs(9);
/// Objects without children whose name, or else whose text, is text on the screen.
const TEXTS: [u32; 7] = [atspi::LABEL, atspi::STATIC, atspi::TEXT, atspi::PARAGRAPH, atspi::HEADING, atspi::CAPTION, atspi::SECTION];

const UNREADABLE: &str = "Dost cannot read this window: the program does not show its contents to screen readers. A browser that was open \
                          before Dost shows them after a restart. Use look_at_screen.";
/// Games, drawings and old programs.
const NO_ITEMS: &str = "This program tells screen readers nothing, so it has no numbered items. Look at the screen, and use places in the picture.";
const TERMINAL: &str = "This is a terminal or a system tool. Dost never types there. Tell the user.";
const MOVED: &str = "The window moved, so nothing was done. Read the screen again.";
const SLOW: &str = "This program does not answer. Wait a moment and try again.";
/// The actions that do what a click does, the best first. GTK buttons also have "press", which does not let go.
const CLICKS: [&str; 10] = ["click", "press", "jump", "check", "uncheck", "toggle", "select", "activate", "open", "expand"];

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
    area: Area,
}

fn has_size(area: Area) -> bool {
    area.2 > 0 && area.3 > 0
}

/// Big enough to be a control or a text that the user sees.
fn big(area: Area) -> bool {
    area.2 >= 2 && area.3 >= 2
}

fn center(area: Area) -> (i32, i32) {
    (area.0 + area.2 / 2, area.1 + area.3 / 2)
}

fn holds(area: Area, (x, y): (i32, i32)) -> bool {
    (area.0..area.0 + area.2).contains(&x) && (area.1..area.1 + area.3).contains(&y)
}

fn place_of(area: Area) -> Value {
    json!({ "x": area.0, "y": area.1, "width": area.2, "height": area.3 })
}

/// Left, top, right and bottom.
fn sides((x, y, width, height): Area) -> space::Area {
    [x, y, x + width, y + height]
}

/// The keys that stay down during a click, such as "ctrl" or "ctrl+shift".
fn held_keys(args: &Args) -> Result<Vec<u16>> {
    let keys = args.text("hold_keys");
    if keys.trim().is_empty() {
        return Ok(Vec::new());
    }
    let (mut all, last) = parse_keys(&keys)?;
    all.push(last);
    Ok(all)
}

/// The place of the cursor, for dictation. An empty field means that no text field has it.
#[derive(Default)]
struct Cursor {
    window: String,
    field: String,
    private: bool,
    terminal: bool,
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
    /// From the places that the target tells to the ones on the screen. Zero on X11.
    shift: (i32, i32),
    /// The process of each program on the accessibility bus.
    pids: HashMap<String, Option<u32>>,
    items: HashMap<i32, Node>,
    numbers: HashMap<Node, i32>,
    /// What Dost typed in an item.
    typed: HashMap<i32, String>,
    next: i32,
    saw_page: bool,
    /// Where the page is, without the bars of the browser.
    page: Area,
    /// The pages of the present view, which can be found twice.
    pages: HashSet<Node>,
    saw_terminal: bool,
    /// Windows with a terminal inside, which only the role of a control shows.
    terminals: HashMap<u32, bool>,
    target: u32,
    /// The AT-SPI object of the target in the last view.
    frame: Option<Node>,
    /// The title of the target in the last view. A browser shows the open tab there.
    title: String,
    /// Where the target was when Dost took its picture.
    pictured: Area,
    /// The place for drawing in a program such as GIMP.
    canvas: Option<(Node, Area)>,
    /// Where Dost pressed last, and where the mouse of the user was then.
    hand: Option<((i32, i32), (i32, i32))>,
    /// A menu can be open: until then Dost looks for one. A slow computer opens it only after some views.
    menu: Option<Instant>,
    /// The object that had the cursor, so that dictation does not search for it before every letter.
    cursor: Option<Node>,
    /// Fields that the user filled through Dost, and the values, so that no view shows them.
    filled: Vec<Node>,
    hidden: Vec<String>,
    /// When the reading of the present window stops.
    until: Instant,
}

impl Desk {
    fn new(own_pid: u32) -> Result<Self> {
        let bus = Bus::open()?;
        Ok(Self {
            own_pid,
            x: X::connect(own_pid, &bus)?,
            bus,
            shift: (0, 0),
            pids: HashMap::new(),
            items: HashMap::new(),
            numbers: HashMap::new(),
            typed: HashMap::new(),
            next: 1,
            saw_page: false,
            page: Area::default(),
            pages: HashSet::new(),
            saw_terminal: false,
            terminals: HashMap::new(),
            target: 0,
            frame: None,
            title: String::new(),
            pictured: Area::default(),
            canvas: None,
            hand: None,
            menu: None,
            cursor: None,
            filled: Vec::new(),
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
        // On Wayland Dost cannot hear a click. But when another window comes and Dost did nothing for some time, the user did it.
        if self.x.wayland.is_some() && front != self.target && hook::quiet_ms() > 3000 {
            takeover::key();
        }
        takeover::switched()
    }

    /// Is the user still where the last view was? If not, the next click would land somewhere else.
    fn same_place(&self) -> Result<()> {
        let front = self.x.front();
        if !takeover::is_on() || self.title.is_empty() || !self.is_other(front) {
            return Ok(());
        }
        self.changed_by_user()?;
        if front != self.target {
            return Err("Another window came to the front. Read the screen again.".into());
        }
        Ok(())
    }

    fn focus(&self, id: &str) -> Result<Value> {
        let window = id.trim().parse::<u32>().ok().filter(|w| self.x.windows().contains(w) && self.x.is_usable(*w));
        let window = window.ok_or("There is no such window. List the windows again.")?;
        self.x.activate(window)?;
        Ok(format!("Switched to \"{}\".", self.x.title_of(window)).into())
    }

    fn pid_of(&mut self, app: &str) -> Option<u32> {
        let bus = &self.bus;
        *self.pids.entry(app.to_owned()).or_insert_with(|| bus.pid_of(app))
    }

    /// The AT-SPI object of a window: a top object of the program with the same process, with the same title when
    /// the program has more than one window.
    fn frame_of(&mut self, window: u32) -> Option<Node> {
        if let Some(node) = self.x.node_of(window) {
            return Some(node);
        }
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
        // Without its place there is no picture of the window, and no cursor at the items. When it does not work, the text is enough.
        if takeover::is_on() {
            let _ = self.x.settle(window, Duration::ZERO);
        }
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
        if self.frame.is_none() {
            let _ = writeln!(text, "{NO_ITEMS}");
        }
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
        let closed = lines.iter().any(|line| line.private) || self.is_terminal(window);
        let placed = self.x.is_placed(window);
        let picture = if closed || !placed { None } else { self.free_part(window, &lines) };
        let area = placed.then(|| place_of(self.x.area_of(window)));
        Ok(json!({ "text": text, "app": app, "title": title, "box": area, "picture": picture.map(place_of) }))
    }

    /// The largest part of the window without any item: a picture, a game or an empty sheet.
    fn free_part(&self, window: u32, lines: &[Line]) -> Option<Area> {
        let used: Vec<_> = lines.iter().filter(|line| line.shown).map(|line| sides(line.area)).collect();
        let whole = if is_browser(&self.x.app_of(window)) { self.page } else { self.x.area_of(window) };
        space::largest(sides(whole), &used).map(|[left, top, right, bottom]| (left, top, right - left, bottom - top))
    }

    /// The part of the canvas that shows. A canvas that is larger than its window goes on under the bars around it.
    fn canvas_part(&self) -> Option<Area> {
        let (canvas, area) = self.canvas.clone()?;
        let [mut left, mut top, mut right, mut bottom] = sides(area);
        let mut around = canvas;
        for _ in 0..12 {
            let Some(parent) = self.bus.parent(&around) else { break };
            around = parent;
            if let Some(area) = self.extents(&around).ok().filter(|area| has_size(*area)) {
                let [l, t, r, b] = sides(area);
                (left, top, right, bottom) = (left.max(l), top.max(t), right.min(r), bottom.min(b));
            }
        }
        (right - left > 40 && bottom - top > 40).then_some((left, top, right - left, bottom - top))
    }

    fn collect(&mut self, window: u32) -> Result<Vec<Line>> {
        if self.items.len() > MAX_ITEMS {
            self.items.clear();
            self.numbers.clear();
            self.typed.clear();
        }
        (self.saw_page, self.saw_terminal) = (false, false);
        (self.page, self.canvas) = (Area::default(), None);
        self.pages.clear();
        self.shift = self.x.shift(window);
        self.frame = self.frame_of(window);
        let Some(frame) = self.frame.clone() else {
            // Browsers and programs made with one can show their contents. The others, such as games, never do.
            return if is_browser(&self.x.app_of(window)) || self.x.is_chromium(window) { Err(UNREADABLE.into()) } else { Ok(Vec::new()) };
        };
        self.until = Instant::now() + LIMIT;
        let mut lines = Vec::new();
        self.walk(&frame, &mut lines, "", 0);
        // Only a whole view can say that there is no terminal.
        if self.saw_terminal || Instant::now() <= self.until && lines.len() <= MAX_ITEMS {
            self.terminals.insert(window, self.saw_terminal);
        }
        if lines.is_empty() && Instant::now() > self.until {
            return Err(SLOW.into());
        }
        // The items of an open menu go first. Many programs open it as a window of its own.
        let mut open = Vec::new();
        if self.menu.is_some_and(|until| Instant::now() < until) {
            for menu in self.bus.siblings(&frame) {
                let is_menu = self.bus.role(&menu).is_ok_and(|kind| matches!(kind, atspi::WINDOW | atspi::MENU | atspi::POPUP_MENU));
                if is_menu && self.bus.states(&menu).has(atspi::SHOWING) {
                    self.walk(&menu, &mut open, "", 1);
                }
            }
        }
        open.retain(|item| item.shown && lines.iter().all(|line| line.text != item.text));
        if !open.is_empty() {
            let title = Line { text: "Open menu:".into(), without_value: None, private: false, shown: true, area: open[0].area };
            lines.splice(0..0, std::iter::once(title).chain(open));
            self.menu = menu_time();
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
        if kind == atspi::DOCUMENT_WEB && !self.pages.insert(node.clone()) {
            return;
        }
        let mut children = self.bus.children(node);
        // Chromium shows a page in a tree of its own, which the window names in a relation. Asking for it wakes it up.
        if depth == 0 {
            children.extend(self.bus.embedded(node));
        }
        if kind == atspi::DOCUMENT_WEB && !children.is_empty() {
            self.saw_page = true;
        }
        self.saw_terminal |= kind == atspi::TERMINAL;
        let size = |a: Area| i64::from(a.2) * i64::from(a.3);
        if matches!(kind, atspi::DOCUMENT_WEB | atspi::CANVAS | atspi::DRAWING_AREA)
            && let Ok(area) = self.extents(node)
        {
            // A frame in the page is a document too. The page is the largest one.
            if kind == atspi::DOCUMENT_WEB && size(area) > size(self.page) {
                self.page = area;
            }
            if kind != atspi::DOCUMENT_WEB && size(area) > 40_000_i64.max(self.canvas.as_ref().map_or(0, |(_, known)| size(*known))) {
                self.canvas = Some((node.clone(), area));
            }
        }
        let shown = states.has(atspi::SHOWING);
        let mut skip_text = parent_name;
        let name;

        match role_of(kind, states) {
            Some(role) => {
                name = squash(&self.name_of(node));
                let area = self.extents(node).ok().filter(|area| big(*area));
                if let Some(area) = area.filter(|_| !name.is_empty() || role == "textbox" || role == "dropdown") {
                    let number = self.number_of(node);
                    let head = format!("[{number}] {role} \"{}\"", as_name(&name, 120));
                    let State { value, more, private, empty } = self.state_of(node, kind, role, states, &name);
                    let own = value.is_empty() || self.typed.get(&number).is_some_and(|typed| *typed == value);
                    let shown_value = match value.as_str() {
                        "" if empty => " (empty)".to_owned(),
                        "" => String::new(),
                        value => format!(" value=\"{value}\""),
                    };
                    let without_value = (!own && role == "textbox").then(|| format!("{head} (filled){more}"));
                    lines.push(Line { text: format!("{head}{shown_value}{more}"), without_value, private, shown, area });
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
                let area = self.extents(node).ok().filter(|area| big(*area));
                if let Some(area) = area.filter(|_| text.chars().count() > 1 && !parent_name.contains(&text)) {
                    lines.push(Line { text: as_text(text, 240), without_value: None, private: false, shown, area });
                }
                return;
            }
            None => {}
        }
        for child in &children {
            self.walk(child, lines, skip_text, depth + 1);
        }
    }

    /// The place on the screen.
    fn extents(&self, node: &Node) -> zbus::Result<Area> {
        self.bus.extents(node).map(|(x, y, width, height)| (x + self.shift.0, y + self.shift.1, width, height))
    }

    /// Before Dost uses the mouse in a window: it is in front, and Dost knows its place.
    fn aim(&mut self, window: u32) -> Result<()> {
        self.x.activate(window)?;
        self.x.settle(window, Duration::from_secs(12))?;
        self.shift = self.x.shift(window);
        Ok(())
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
        let area = self.extents(node).map_err(gone)?; // Fails when the item is gone.
        let kind = self.bus.role(node).map_err(gone)?;
        let url = if kind == atspi::LINK { self.bus.link(node) } else { String::new() };
        Ok(json!({
            "role": role_of(kind, self.bus.states(node)).unwrap_or("item"),
            "name": as_name(&squash(&self.name_of(node)), 120),
            "url": url,
            "app": self.x.app_of(self.target),
            "title": self.x.title_of(self.target),
            "box": (has_size(area) && self.x.is_placed(self.target)).then(|| place_of(area)),
        }))
    }

    /// The first object here or below, not deeper than `depth`, that passes the test. Hidden parts are left out.
    fn search(&self, node: &Node, depth: usize, limit: Instant, test: &dyn Fn(u32, States) -> bool) -> Option<Node> {
        let (kind, states) = (self.bus.role(node).ok()?, self.bus.states(node));
        if test(kind, states) {
            return Some(node.clone());
        }
        if depth == 0 || !states.has(atspi::VISIBLE) || Instant::now() > limit {
            return None;
        }
        self.bus.children(node).iter().find_map(|child| self.search(child, depth - 1, limit, test))
    }

    /// A terminal, by the name of the program or of its window class, or by the role of a control inside.
    fn is_terminal(&mut self, window: u32) -> bool {
        std::iter::once(self.x.app_of(window)).chain(self.x.class_of(window)).any(|name| is_terminal(&name)) || self.has_terminal(window)
    }

    fn refuse_terminals(&mut self) -> Result<()> {
        if self.is_terminal(self.target) { Err(TERMINAL.into()) } else { Ok(()) }
    }

    /// The last view of the window knows. Before the first view, look for one, but not in a browser and not for long.
    fn has_terminal(&mut self, window: u32) -> bool {
        if let Some(found) = self.terminals.get(&window) {
            return *found;
        }
        if is_browser(&self.x.app_of(window)) {
            return false;
        }
        // A program that is not on the bus yet can still be a terminal, so only an answer is kept.
        let Some(frame) = self.frame_of(window) else { return false };
        let limit = Instant::now() + Duration::from_secs(3);
        let found = self.search(&frame, 20, limit, &|kind, _| kind == atspi::TERMINAL).is_some();
        if found || Instant::now() <= limit {
            self.terminals.insert(window, found);
        }
        found
    }

    // ---------------------------------------------------------------- acting

    fn click(&mut self, node: &Node, args: &Args) -> Result<Value> {
        let (twice, button, keys) = (args.yes("double"), args.text("button"), held_keys(args)?);
        // Only the plain left click has another way than the mouse.
        let plain = matches!(button.as_str(), "" | "left") && keys.is_empty();
        if !plain {
            self.refuse_terminals()?; // There the middle button pastes, and a pasted line is a command.
        }
        let kind = self.bus.role(node).map_err(gone)?;
        let states = self.bus.states(node);
        if !states.has(atspi::ENABLED) {
            return Err("The item is disabled.".into());
        }
        let name = cut(squash(&self.name_of(node)), 60);
        self.bus.scroll_to(node);
        if twice || !plain || !self.use_action(node, role_of(kind, states)) {
            self.aim(self.target)?;
            let area = self.at_rest(node).map_err(gone)?;
            if !has_size(area) || !holds(self.x.area_of(self.target), center(area)) || !self.bus.states(node).has(atspi::SHOWING) {
                return Err("The item is outside the visible part of the window. Scroll to it first.".into());
            }
            self.click_mouse(center(area), &button, &keys, twice)?;
        }
        if button == "right" {
            self.menu = menu_time();
            return Ok(format!("Right-clicked \"{name}\".").into());
        }
        Ok(format!("{} \"{name}\".", if twice { "Double-clicked" } else { "Clicked" }).into())
    }

    /// The place of an item after Dost scrolled to it. A page moves softly, and a click on its way would hit something else.
    fn at_rest(&self, node: &Node) -> zbus::Result<Area> {
        let window = self.x.area_of(self.target);
        let mut area = self.extents(node)?;
        let mut same = 0;
        for _ in 0..50 {
            if same >= 5 && holds(window, center(area)) {
                break;
            }
            pause(40);
            let now = self.extents(node)?;
            same = if now == area { same + 1 } else { 0 };
            area = now;
        }
        Ok(area)
    }

    fn click_mouse(&mut self, at: (i32, i32), button: &str, keys: &[u16], twice: bool) -> Result<()> {
        self.press_mouse(at, &Press { button, keys, ms: 40, times: if twice { 2 } else { 1 } })
    }

    /// The mouse of the user does not stay at this place, so Dost remembers it for the next press.
    fn press_mouse(&mut self, at: (i32, i32), press: &Press) -> Result<()> {
        self.x.click(at, press)?;
        self.hand = Some((at, self.x.pointer()));
        Ok(())
    }

    /// Uses the control without the pointer, so the user's pointer stays where it is. False means: use the pointer.
    fn use_action(&self, node: &Node, role: Option<&str>) -> bool {
        // Items take the pointer, as on Windows. A text field has only "activate", and that is Enter.
        if matches!(role, Some("item" | "textbox")) {
            return false;
        }
        let actions = self.bus.actions(node);
        let Some(index) = CLICKS.iter().find_map(|click| actions.iter().position(|a| a == click)) else { return false };
        // A dialog that the action opens can hold the answer back. Three seconds are enough to know that it started.
        self.bus.act(node, index).unwrap_or_else(|e| atspi::is_slow(&e))
    }

    fn type_text(&mut self, node: &Node, text: &str, replace: bool, submit: bool) -> Result<Value> {
        self.refuse_terminals()?;
        let kind = self.bus.role(node).map_err(gone)?;
        if kind == atspi::TERMINAL {
            return Err(TERMINAL.into());
        }
        // An item that cannot be read could be a password field.
        if kind == atspi::PASSWORD_TEXT || is_secret_name(&self.name_of(node), &self.id_of(node)) {
            return Err(PRIVATE.into());
        }
        self.put_cursor(node)?;
        if self.focused(node).is_some_and(|f| self.bus.role(&f).is_ok_and(|k| k == atspi::PASSWORD_TEXT)) {
            return Err("The cursor is in a password field. Dost never fills these.".into());
        }
        takeover::allow()?;
        if !self.bus.write(node, text, replace) {
            if replace {
                self.x.combo(&[CTRL], u16::from(b'A'))?;
            }
            self.x.text(text)?;
        }
        if submit {
            self.x.tap(ENTER)?;
        }
        Ok(format!("Typed the text{}", if submit { " and pressed Enter." } else { "." }).into())
    }

    /// The address of the web page around an item, from the browser itself and not from the page.
    fn site_of(&self, node: &Node) -> String {
        let mut at = Some(node.clone());
        let mut site = String::new();
        // A page inside another page has an address too. The outer one is the one that the user sees.
        for _ in 0..60 {
            let Some(node) = at else { break };
            if self.bus.role(&node).is_ok_and(|kind| kind == atspi::DOCUMENT_WEB) {
                let address = self.bus.address(&node);
                if let Some((scheme, rest)) = address.split_once("://") {
                    site = format!("{scheme}://{}", rest.split(['/', '?', '#']).next().unwrap_or_default());
                }
            }
            at = self.bus.parent(&node);
        }
        site
    }

    /// Where a private value would go. The app shows this to the user, and `fill_private` compares it again.
    fn private(&self, node: &Node) -> Result<Value> {
        let kind = self.bus.role(node).map_err(gone)?;
        let name = self.name_of(node);
        if kind != atspi::PASSWORD_TEXT && !is_secret_name(&name, &self.id_of(node)) {
            return Err("This is not a private field. Use type.".into());
        }
        let app = self.x.app_of(self.target);
        Ok(json!({
            "name": as_name(&squash(&name), 80),
            "site": self.site_of(node),
            "browser": is_browser(&app),
            "app": app,
            "title": self.x.title_of(self.target),
            "window": self.target.to_string(),
        }))
    }

    fn fill_private(&mut self, node: &Node, args: &Args) -> Result<Value> {
        self.refuse_terminals()?;
        let place = self.private(node)?;
        if ["window", "title", "site"].iter().any(|key| place[key].as_str().unwrap_or_default() != args.text(key)) {
            return Err("The window changed after the user agreed. Nothing was filled.".into());
        }
        let value = args.text("value");
        self.put_cursor(node)?;
        if value.chars().count() >= 3 {
            self.hidden.push(value.clone());
        }
        self.filled.push(node.clone());
        takeover::allow()?;
        if self.bus.write(node, &value, true) {
            return Ok("Filled.".into());
        }
        self.x.combo(&[CTRL], u16::from(b'A'))?;
        let mut keys = self.x.keyboard()?;
        let done = value.chars().try_for_each(|letter| {
            if self.x.front() != self.target {
                return Err("Another window came to the front. The field is not complete.".to_owned());
            }
            self.x.letter(&mut keys, letter)
        });
        keys.give_back(&self.x);
        done?;
        Ok("Filled.".into())
    }

    /// The terminal in front.
    fn command_place(&mut self) -> Result<Value> {
        let window = self.find_target()?;
        let app = self.x.app_of(window);
        if app.eq_ignore_ascii_case("dconf-editor") {
            return Err("Dost does not change the settings of the system there. Tell the user.".into());
        }
        if !self.is_terminal(window) {
            return Err("There is no terminal in front. Use type for other programs.".into());
        }
        Ok(json!({ "app": app, "title": self.x.title_of(window), "window": window.to_string(), "name": "" }))
    }

    fn enter_command(&mut self, args: &Args) -> Result<Value> {
        let place = self.command_place()?;
        if ["window", "title"].iter().any(|key| place[key].as_str().unwrap_or_default() != args.text(key)) {
            return Err("The window changed after the user agreed. Nothing was entered.".into());
        }
        let command = args.text("text");
        if command.chars().any(char::is_control) {
            return Err("Enter one command on one line.".into());
        }
        self.x.activate(self.target)?;
        // The line must be empty, so that Enter runs only what the user saw.
        self.x.combo(&[CTRL], u16::from(b'E'))?;
        self.x.combo(&[CTRL], u16::from(b'U'))?;
        self.x.write(&command, true)?;
        if self.x.front() != self.target {
            return Err("Another window came to the front. The command was not entered.".into());
        }
        self.x.tap(ENTER)?;
        Ok("Entered.".into())
    }

    fn put_cursor(&mut self, node: &Node) -> Result<()> {
        self.x.activate(self.target)?;
        self.bus.grab_focus(node);
        if !self.has_focus(node) {
            self.aim(self.target)?;
            let area = self.at_rest(node).map_err(gone)?;
            if has_size(area) && holds(self.x.area_of(self.target), center(area)) {
                self.click_mouse(center(area), "left", &[], false)?;
            }
            // Never type without the cursor in the right place: the text would go somewhere else.
            if !self.has_focus(node) {
                let place = self.frame.as_ref().and_then(|frame| self.focus_in(frame)).map(|f| self.name_of(&f)).unwrap_or_default();
                return Err(format!("Dost could not put the cursor in that field. It is in \"{}\".", cut(squash(&place), 60)));
            }
        }
        Ok(())
    }

    fn has_focus(&self, node: &Node) -> bool {
        for _ in 0..6 {
            if self.focused(node).is_some() {
                return true;
            }
            pause(50);
        }
        false
    }

    /// The object with the cursor: this one, or one inside it such as the field of a GTK dropdown.
    fn focused(&self, node: &Node) -> Option<Node> {
        self.search(node, 3, Instant::now() + Duration::from_secs(1), &|_, states| states.has(atspi::FOCUSED))
    }

    /// The object with the cursor in this window. A page of Chromium is in a tree of its own, and the cursor is mostly there.
    fn focus_in(&self, frame: &Node) -> Option<Node> {
        let limit = Instant::now() + Duration::from_secs(2);
        let pages = self.bus.embedded(frame);
        pages.iter().chain([frame]).find_map(|root| self.search(root, 60, limit, &|_, states| states.has(atspi::FOCUSED)))
    }

    /// The object with the cursor in the window in front. Mostly it is still the one of the last time.
    fn find_cursor(&mut self, window: u32) -> Option<Node> {
        if !self.cursor.as_ref().is_some_and(|node| self.bus.states(node).has(atspi::FOCUSED)) {
            self.cursor = self.frame_of(window).and_then(|frame| self.focus_in(&frame));
        }
        self.cursor.clone()
    }

    fn is_private(&self, node: &Node) -> bool {
        // A field that does not say what it is counts as private.
        !self.bus.role(node).is_ok_and(|kind| kind != atspi::PASSWORD_TEXT) || is_secret_name(&self.name_of(node), &self.id_of(node))
    }

    /// Can letters go here as text? Elsewhere they can be commands, such as the one-letter shortcuts of a mail page.
    fn takes_text(&self, node: &Node) -> bool {
        self.bus.states(node).has(atspi::EDITABLE) || self.bus.role(node).is_ok_and(|kind| kind == atspi::PASSWORD_TEXT)
    }

    fn press(&mut self, args: &Args) -> Result<Value> {
        let window = self.find_target()?;
        self.refuse_terminals()?;
        let keys = args.text("keys");
        let (mut all, key) = parse_keys(&keys)?;
        let (ms, times) = how_long(args.number("hold_ms"), args.number("times"))?;
        self.x.activate(window)?;
        // Letters one by one would be a way around the rule for `type`.
        if writes(&all, key) && self.find_cursor(window).is_some_and(|node| self.takes_text(&node) && self.is_private(&node)) {
            return Err(PRIVATE.into());
        }
        if key == APPS || key == F10 && all == [SHIFT] {
            self.menu = menu_time();
        }
        all.push(key);
        for _ in 0..times {
            self.x.press(&all, ms)?;
        }
        Ok(format!("Pressed {keys}{}.", if times > 1 { format!(" {times} times") } else { String::new() }).into())
    }

    // ---------------------------------------------------------------- dictation

    /// The window in front and the text field in it that has the cursor. It only reads.
    fn cursor(&mut self) -> Cursor {
        let window = self.x.front();
        // Not into Dost's own windows.
        if window == 0 || self.x.pid_of(window) == self.own_pid {
            return Cursor::default();
        }
        let named = std::iter::once(self.x.app_of(window)).chain(self.x.class_of(window)).any(|name| is_terminal(&name));
        let mut cursor = Cursor { window: window.to_string(), terminal: named, ..Cursor::default() };
        if named {
            return cursor;
        }
        let Some(node) = self.find_cursor(window) else { return cursor };
        cursor.terminal = self.bus.role(&node).is_ok_and(|kind| kind == atspi::TERMINAL);
        if self.takes_text(&node) {
            cursor.private = self.is_private(&node);
            cursor.field = format!("{}{}", node.0, node.1.as_str());
        }
        cursor
    }

    /// Types what the user dictated, letter by letter, and only while the cursor stays in the same field. Never Enter.
    fn dictate(&mut self, args: &Args) -> Result<Value> {
        // The keys of the shortcut can still be down.
        for _ in 0..150 {
            if self.x.modifiers_are_up() {
                break;
            }
            pause(20);
        }
        let (window, field) = (args.text("window"), args.text("field"));
        let mut keys = self.x.keyboard()?;
        let text: String = args.text("text").chars().filter(|c| !c.is_control()).collect();
        // On Wayland a word at once, because a letter that no key has needs the clipboard.
        let parts: Vec<String> =
            if self.x.wayland.is_some() { text.split_inclusive(' ').map(str::to_owned).collect() } else { text.chars().map(String::from).collect() };
        let done = parts.iter().try_for_each(|part| {
            let now = self.cursor();
            if now.terminal {
                return Err("This is a terminal or a system tool. Dost never types there.".to_owned());
            }
            if now.private {
                return Err("This is a password, OTP or card field. Dost never fills these.".into());
            }
            if field.is_empty() || now.window != window || now.field != field {
                return Err("The cursor left the field, so Dost stopped typing. A part of the text can be there.".into());
            }
            if !self.x.modifiers_are_up() {
                return Err("Ctrl, Shift, Alt or the Windows key is down, so Dost stopped typing. A part of the text can be there.".into());
            }
            if self.x.wayland.is_some() { self.x.text(part) } else { part.chars().try_for_each(|letter| self.x.letter(&mut keys, letter)) }
        });
        keys.give_back(&self.x);
        done?;
        Ok("Written.".into())
    }

    // ---------------------------------------------------------------- the mouse and places in a picture

    /// Where Dost pressed last, or where the user has put the mouse since then, when that is in the window of the task.
    /// If not, the middle of that window.
    fn pointer(&mut self) -> Result<(i32, i32)> {
        let window = self.find_target()?;
        let mouse = self.x.pointer();
        let hand = self.hand.filter(|(_, then)| *then == mouse && self.x.pointer_shows()).map(|(at, _)| at);
        hand.into_iter()
            .chain([mouse, center(self.x.area_of(window))])
            .find(|at| self.x.window_at(*at) == window)
            .ok_or_else(|| "Another window covers the middle of this one. Move it or switch to it first.".into())
    }

    /// What a press of a mouse button would use, for the risk check.
    fn under(&mut self) -> Result<Value> {
        let at = self.pointer()?;
        let Some(mut node) = self.frame_of(self.target) else {
            return Ok(json!({ "role": "item", "name": "", "url": "", "app": self.x.app_of(self.target), "title": self.x.title_of(self.target), "box": null }));
        };
        let around = |area: Area| holds(area, at);
        self.shift = self.x.shift(self.target);
        if let Some(page) = self.bus.embedded(&node).into_iter().find(|page| self.extents(page).is_ok_and(around)) {
            node = page;
        }
        // Some programs give the deepest child at once, and others only the next one.
        for _ in 0..60 {
            let Some(child) = self.bus.child_at(&node, (at.0 - self.shift.0, at.1 - self.shift.1)) else { break };
            node = child;
        }
        self.describe(&node)
    }

    /// The mouse without an item: a side button, a button that stays down, or a turn of the camera in a game.
    fn mouse(&mut self, args: &Args) -> Result<Value> {
        let (button, x, y) = (args.text("button"), args.number("move_x"), args.number("move_y"));
        let window = self.find_target()?;
        self.refuse_terminals()?;
        if button.is_empty() == (x == 0 && y == 0) {
            return Err("Give a button, or a way to move. For both, move first and then press the button.".into());
        }
        if button.is_empty() {
            self.x.activate(window)?;
            self.x.nudge(x.clamp(-4000, 4000), y.clamp(-4000, 4000))?;
            return Ok("Moved the mouse.".into());
        }
        let (ms, times) = how_long(args.number("hold_ms"), args.number("times"))?;
        self.aim(window)?;
        let at = self.pointer()?;
        self.press_mouse(at, &Press { button: &button, keys: &held_keys(args)?, ms, times })?;
        if button == "right" {
            self.menu = menu_time();
        }
        Ok(format!("Pressed the {button} mouse button.").into())
    }

    /// The box of the shortest line in view that has these words. Null when there is none.
    fn locate(&mut self, words: &str) -> Result<Value> {
        let window = self.find_target()?;
        let words = squash(words).to_lowercase();
        let lines = self.collect(window)?;
        let fits = |line: &&Line| !words.is_empty() && line.shown && has_size(line.area) && line.text.to_lowercase().contains(&words);
        let found = lines.iter().filter(fits).min_by_key(|line| line.text.len());
        let found = found.filter(|_| self.x.is_placed(window));
        Ok(json!({ "box": found.map(|line| place_of(line.area)) }))
    }

    /// The window that a picture shows. What the picture cannot say, the window can: is there a private field?
    fn picture_place(&mut self) -> Result<Value> {
        self.ready_for_picture()?;
        Ok(self.pictured_window())
    }

    fn pictured_window(&self) -> Value {
        json!({ "app": self.x.app_of(self.target), "title": self.title, "box": place_of(self.pictured) })
    }

    fn ready_for_picture(&mut self) -> Result<Vec<Line>> {
        self.changed_by_user()?;
        let window = self.find_target()?;
        self.refuse_terminals()?;
        self.aim(window)?;
        let lines = self.collect(window)?;
        if lines.iter().any(|line| line.private && line.shown) {
            return Err("This window has a password or payment field, so Dost does not click in a picture of it. Use the numbered items.".into());
        }
        self.title = self.x.title_of(window);
        self.pictured = self.x.area_of(window);
        takeover::seen();
        Ok(lines)
    }

    /// Where Dost can draw in this window, after the same checks as for a click in a picture.
    fn drawing_place(&mut self) -> Result<Value> {
        let lines = self.ready_for_picture()?;
        let mut place = self.pictured_window();
        let area = self.canvas_part().or_else(|| self.free_part(self.target, &lines)).ok_or("Dost sees no empty place to draw in this window.")?;
        place["canvas"] = place_of(area);
        Ok(place)
    }

    fn strokes(&mut self, args: &Args) -> Result<Value> {
        self.refuse_terminals()?;
        if self.x.area_of(self.target) != self.pictured {
            return Err(MOVED.into());
        }
        let lines = args.lines("lines");
        if lines.iter().flatten().any(|at| self.x.window_at(*at) != self.target) {
            return Err("Another window covers a part of that place. Look at the screen again.".into());
        }
        self.x.strokes(&lines)?;
        Ok("Drawn.".into())
    }

    /// A place on the screen, but only when a click there goes to the window of the task.
    fn point(&self, args: &Args, x: &str, y: &str) -> Result<(i32, i32)> {
        let at = (args.number(x), args.number(y));
        // The place comes from a picture, so it is wrong as soon as the window moves.
        if self.x.area_of(self.target) != self.pictured {
            return Err(MOVED.into());
        }
        if self.x.window_at(at) != self.target {
            return Err("Another window covers that place. Look at the screen again.".into());
        }
        Ok(at)
    }

    fn scroll(&mut self, direction: &str, amount: i32) -> Result<Value> {
        let window = self.find_target()?;
        self.aim(window)?;
        let steps = if amount == 0 { 5 } else { amount.clamp(1, 50) };
        let steps = if matches!(direction, "up" | "right") { steps } else { -steps };
        self.x.wheel(center(self.x.area_of(window)), steps, matches!(direction, "left" | "right"))?;
        Ok(format!("Scrolled {direction}.").into())
    }

    /// Starts a program by its name in the menu of the desktop. It takes no path and no arguments.
    fn open(&self, wanted: &str) -> Result<Value> {
        let programs = programs();
        let mut best = None;
        let mut most = 0;
        for (name, command) in &programs {
            let points = score(name, wanted);
            if points > most {
                (most, best) = (points, Some((name, command)));
            }
        }
        let Some((name, command)) = best else {
            let first = wanted.chars().next().map(|c| c.to_lowercase().to_string()).unwrap_or_default();
            let near: Vec<_> =
                programs.iter().map(|(n, _)| n.as_str()).filter(|n| !first.is_empty() && n.to_lowercase().starts_with(&first)).take(15).collect();
            return Err(format!("There is no program named {wanted} on this computer. Similar: {}.", near.join(", ")));
        };
        // The desktop can still name a window that is gone, and a new window can get the number of it.
        let before = Some(self.x.front()).filter(|w| self.x.is_usable(*w)).unwrap_or_default();
        let known: Vec<_> = self.x.windows().into_iter().filter(|w| self.x.is_usable(*w)).collect();
        // A group of its own: the program goes on when Dost ends.
        let mut child = Command::new(&command[0]);
        outside::clean(&mut child);
        // Through XWayland, Dost can see where the window is. Each of these programs still uses Wayland when it has to.
        if self.x.wayland.is_some() {
            child
                .env("GDK_BACKEND", "x11,wayland")
                .env("QT_QPA_PLATFORM", "xcb;wayland")
                .env("ELECTRON_OZONE_PLATFORM_HINT", "x11")
                .env("MOZ_ENABLE_WAYLAND", "0");
        }
        let mut child = child
            .args(&command[1..])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .map_err(|e| format!("Could not open {wanted}: {e}"))?;
        thread::spawn(move || child.wait());
        let words = name.to_lowercase();
        for i in 0..100 {
            let front = self.x.front();
            // After 4 seconds, a program that was in front already counts as the one that opened.
            if self.x.is_usable(front) && (front != before || i >= 40 && self.x.title_of(front).to_lowercase().contains(&words)) {
                return Ok(format!("Opened {name}.").into());
            }
            // Some window managers leave a new window behind the one that the user works in.
            if i % 5 == 4
                && let Some(new) = self.x.windows().into_iter().find(|w| !known.contains(w) && self.is_other(*w))
            {
                let _ = self.x.activate(new);
            }
            pause(100);
        }
        Ok(format!("Started {name}, but its window is not there yet. It can need more time. Read the screen again before you open it a second time.").into())
    }

    fn media(&self, action: &str) -> Result<Value> {
        let (key, times) = match action {
            "play_pause" => (0xB3, 1),
            "next" => (0xB0, 1),
            "previous" => (0xB1, 1),
            "volume_up" => (0xAF, 5),
            "volume_down" => (0xAE, 5),
            "mute" => (0xAD, 1),
            _ => return Err("Sound actions: play_pause, next, previous, volume_up, volume_down, mute.".into()),
        };
        for _ in 0..times {
            self.x.tap(key)?;
        }
        Ok("Done.".into())
    }
}

impl Commands for Desk {
    fn run(&mut self, name: &str, args: &Args) -> Result<Value> {
        if matches!(name, "click" | "type" | "press" | "scroll" | "fill_private" | "enter_command" | "click_at" | "drag" | "strokes" | "mouse") {
            self.same_place()?;
        }
        if matches!(name, "click" | "type" | "press" | "fill_private" | "enter_command" | "open" | "focus") {
            hook::mine();
        }
        match name {
            "view" => self.view(),
            "describe" => self.describe(&self.find(args)?),
            "click" => self.click(&self.find(args)?, args),
            "type" => {
                let done = self.type_text(&self.find(args)?, &args.text("text"), args.yes("replace"), args.yes("submit"))?;
                self.typed.insert(args.number("ref"), cut(squash(&args.text("text")), 200));
                Ok(done)
            }
            "private" => self.private(&self.find(args)?),
            "fill_private" => {
                let node = self.find(args)?;
                self.fill_private(&node, args)
            }
            // A password field shows dots. Every other field shows what is in it.
            "private_shown" => Ok(self.filled.iter().any(|n| self.bus.role(n).is_ok_and(|kind| kind != atspi::PASSWORD_TEXT)).into()),
            "command_place" => self.command_place(),
            "enter_command" => self.enter_command(args),
            "press" => self.press(args),
            "scroll" => self.scroll(&args.text("direction"), args.number("amount")),
            "under" => self.under(),
            "field" => {
                let Cursor { window, field, private, terminal } = self.cursor();
                Ok(json!({ "window": window, "field": field, "private": private, "terminal": terminal }))
            }
            "dictate" => self.dictate(args),
            "mouse" => self.mouse(args),
            "picture_place" => self.picture_place(),
            "drawing_place" => self.drawing_place(),
            "strokes" => self.strokes(args),
            "locate" => self.locate(&args.text("text")),
            "click_at" => {
                self.refuse_terminals()?;
                let (at, button, keys) = (self.point(args, "x", "y")?, args.text("button"), held_keys(args)?);
                self.click_mouse(at, &button, &keys, args.yes("double"))?;
                self.menu = if button == "right" { menu_time() } else { self.menu };
                Ok("Clicked.".into())
            }
            "drag" => {
                self.refuse_terminals()?;
                self.x.drag(self.point(args, "x", "y")?, self.point(args, "to_x", "to_y")?)?;
                Ok("Dragged.".into())
            }
            "windows" => {
                let displays = self.x.displays();
                let all = self.x.windows().into_iter().filter(|w| self.is_other(*w));
                Ok(all
                    .map(|w| json!({ "window": w.to_string(), "title": self.x.title_of(w), "app": self.x.app_of(w), "display": self.x.display_of(w, &displays) }))
                    .collect())
            }
            "displays" => {
                let displays = self.x.displays();
                let front = self.find_target().map_or(0, |w| self.x.display_of(w, &displays));
                let all: Vec<_> = displays.iter().map(|(area, main)| json!({ "box": place_of(*area), "main": main })).collect();
                Ok(json!({ "all": all, "front": front }))
            }
            "focus" => self.focus(&args.text("window")),
            "media" => self.media(&args.text("action")),
            "open" => self.open(&args.text("name")),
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
        MENU | MENU_ITEM | CHECK_MENU_ITEM | RADIO_MENU_ITEM => "menu item",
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

// ---------------------------------------------------------------- starting programs

/// How long Dost looks for a menu that can be open.
fn menu_time() -> Option<Instant> {
    Instant::now().checked_add(Duration::from_secs(30))
}

/// The programs in the menu of the desktop: the name and the command of each desktop entry.
fn programs() -> Vec<(String, Vec<String>)> {
    let home = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).or_else(|| std::env::home_dir().map(|h| h.join(".local/share")));
    let system = std::env::var("XDG_DATA_DIRS").ok().filter(|d| !d.is_empty()).unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    for folder in home.into_iter().chain(system.split(':').map(PathBuf::from)) {
        let Ok(files) = std::fs::read_dir(folder.join("applications")) else { continue };
        for file in files.flatten() {
            // The first folder wins: an entry in the home folder hides the one of the system.
            if file.path().extension().is_some_and(|e| e == "desktop") && seen.insert(file.file_name()) {
                found.extend(std::fs::read_to_string(file.path()).ok().as_deref().and_then(entry));
            }
        }
    }
    found
}

/// The name and the command of a desktop entry that the menu shows.
fn entry(text: &str) -> Option<(String, Vec<String>)> {
    let mut fields = HashMap::new();
    let mut inside = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = line == "[Desktop Entry]";
        } else if let Some((key, value)) = line.split_once('=').filter(|_| inside) {
            fields.entry(key.trim()).or_insert(value.trim());
        }
    }
    let yes = |key| fields.get(key) == Some(&"true");
    // A program for the terminal needs a terminal, and Dost does not type there.
    if fields.get("Type") != Some(&"Application") || yes("NoDisplay") || yes("Hidden") || yes("Terminal") {
        return None;
    }
    let command = command_line(fields.get("Exec")?);
    Some((fields.get("Name")?.to_string(), command)).filter(|(_, command)| !command.is_empty())
}

/// The words of an Exec line, without the codes for files and addresses such as %f and %U.
fn command_line(exec: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = None::<String>;
    let mut quoted = false;
    let mut letters = exec.chars();
    while let Some(letter) = letters.next() {
        match letter {
            '"' => {
                quoted = !quoted;
                word.get_or_insert_default();
            }
            '\\' if quoted => word.get_or_insert_default().extend(letters.next()),
            ' ' | '\t' if !quoted => words.extend(word.take()),
            letter => word.get_or_insert_default().push(letter),
        }
    }
    words.extend(word);
    let codes = ["%f", "%F", "%u", "%U", "%d", "%D", "%n", "%N", "%i", "%c", "%k", "%v", "%m"];
    words.into_iter().filter(|w| !codes.contains(&w.as_str())).map(|w| w.replace("%%", "%")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_command_of_a_desktop_entry() {
        assert_eq!(command_line(r#"gtk-builder-tool preview "/tmp/a b/window.ui" %U"#), ["gtk-builder-tool", "preview", "/tmp/a b/window.ui"]);
        assert_eq!(command_line(r#"env A=1 "say \"hi\"" 100%%"#), ["env", "A=1", r#"say "hi""#, "100%"]);
        let shown = "[Desktop Entry]\nType=Application\nName=Text Editor\nName[hi]=पाठ संपादक\nExec=gedit %U\n[Desktop Action new]\nName=New\nExec=gedit --new";
        assert_eq!(entry(shown), Some(("Text Editor".into(), vec!["gedit".into()])));
        assert_eq!(entry("[Desktop Entry]\nType=Application\nName=Top\nExec=htop\nTerminal=true"), None);
        assert_eq!(entry("[Desktop Entry]\nType=Application\nName=Hidden\nExec=x\nNoDisplay=true"), None);
    }
}
