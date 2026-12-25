//! Reads and uses the programs of a Linux desktop. AT-SPI 2, the interface that screen readers use, reads the
//! controls. The X server tells which windows there are. Only X11: on Wayland the X server sees only some windows.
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

use crate::{Args, Commands, Result, rules::*, takeover};
use atspi::{Bus, Node, States};
use native::X;

pub use hook::set as watch;

mod atspi;
mod hook;
mod input;
mod native;

const MAX_CHARS: usize = 9000;
const MAX_ITEMS: usize = 4000;
/// A program that hangs must not hang the driver, so the reading of one window stops after this time.
const LIMIT: Duration = Duration::from_secs(9);
/// Objects without children whose name, or else whose text, is text on the screen.
const TEXTS: [u32; 7] = [atspi::LABEL, atspi::STATIC, atspi::TEXT, atspi::PARAGRAPH, atspi::HEADING, atspi::CAPTION, atspi::SECTION];

const WAYLAND: &str =
    "Dost works on Linux only in an X11 session for now. Tell the user to choose an X11 session, such as \"Ubuntu on Xorg\", on the login screen.";
const UNREADABLE: &str = "Dost cannot read this window: the program does not show its contents to screen readers. A browser that was open \
                          before Dost shows them after a restart. Use look_at_screen.";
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
}

type Area = (i32, i32, i32, i32);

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
    /// Fields that the user filled through Dost, and the values, so that no view shows them.
    filled: Vec<Node>,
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
            pages: HashSet::new(),
            saw_terminal: false,
            terminals: HashMap::new(),
            target: 0,
            frame: None,
            title: String::new(),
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
        self.frame = Some(frame.clone());
        (self.saw_page, self.saw_terminal) = (false, false);
        self.pages.clear();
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
    fn refuse_terminals(&mut self) -> Result<()> {
        let window = self.target;
        let named = std::iter::once(self.x.app_of(window)).chain(self.x.class_of(window)).any(|name| is_terminal(&name));
        if named || self.has_terminal(window) {
            return Err("This is a terminal or a system tool. Dost never types there. Tell the user.".into());
        }
        Ok(())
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

    fn click(&self, node: &Node, twice: bool) -> Result<Value> {
        let kind = self.bus.role(node).map_err(gone)?;
        let states = self.bus.states(node);
        if !states.has(atspi::ENABLED) {
            return Err("The item is disabled.".into());
        }
        let name = cut(squash(&self.name_of(node)), 60);
        self.bus.scroll_to(node);
        if twice || !self.use_action(node, role_of(kind, states)) {
            self.x.activate(self.target)?;
            let area = self.bus.extents(node).map_err(gone)?;
            if !has_size(area) || !self.bus.states(node).has(atspi::SHOWING) {
                return Err("The item is outside the visible part of the window. Scroll to it first.".into());
            }
            self.x.click(center(area), twice)?;
        }
        Ok(format!("{} \"{name}\".", if twice { "Double-clicked" } else { "Clicked" }).into())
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
            return Err("This is a terminal or a system tool. Dost never types there. Tell the user.".into());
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
            "name": cut(squash(&name), 80),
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
        for letter in value.chars() {
            if self.x.front() != self.target {
                return Err("Another window came to the front. The field is not complete.".into());
            }
            self.x.text(letter.encode_utf8(&mut [0; 4]))?;
        }
        Ok("Filled.".into())
    }

    fn put_cursor(&self, node: &Node) -> Result<()> {
        self.x.activate(self.target)?;
        self.bus.grab_focus(node);
        if !self.has_focus(node) {
            let area = self.bus.extents(node).map_err(gone)?;
            if has_size(area) {
                self.x.click(center(area), false)?;
            }
            // Never type without the cursor in the right place: the text would go somewhere else.
            if !self.has_focus(node) {
                let limit = Instant::now() + Duration::from_secs(2);
                let place = self.frame.as_ref().and_then(|frame| self.search(frame, 30, limit, &|_, s| s.has(atspi::FOCUSED)));
                let place = place.map(|f| self.name_of(&f)).unwrap_or_default();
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

    fn press(&mut self, keys: &str) -> Result<Value> {
        self.find_target()?;
        self.refuse_terminals()?;
        let (held, key) = parse_keys(keys)?;
        self.x.activate(self.target)?;
        self.x.combo(&held, key)?;
        Ok(format!("Pressed {keys}.").into())
    }

    fn scroll(&mut self, direction: &str) -> Result<Value> {
        let window = self.find_target()?;
        self.x.activate(window)?;
        self.x.wheel(center(self.x.area_of(window)), if direction == "up" { 5 } else { -5 })?;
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
        let before = self.x.front();
        // A group of its own: the program goes on when Dost ends.
        let mut child = Command::new(&command[0])
            .args(&command[1..])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .map_err(|e| format!("Could not open {wanted}: {e}"))?;
        thread::spawn(move || child.wait());
        for _ in 0..40 {
            let front = self.x.front();
            if front != before && self.x.is_usable(front) {
                break;
            }
            pause(100);
        }
        Ok(format!("Opened {name}.").into())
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
        if matches!(name, "click" | "type" | "press" | "scroll" | "fill_private") {
            self.same_place()?;
        }
        match name {
            "view" => self.view(),
            "describe" => self.describe(&self.find(args)?),
            "click" => self.click(&self.find(args)?, args.yes("double")),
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
            "press" => self.press(&args.text("keys")),
            "scroll" => self.scroll(&args.text("direction")),
            "windows" => Ok(self
                .x
                .windows()
                .into_iter()
                .filter(|w| self.is_other(*w))
                .map(|w| json!({ "window": w.to_string(), "title": self.x.title_of(w), "app": self.x.app_of(w) }))
                .collect()),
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

// ---------------------------------------------------------------- starting programs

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
