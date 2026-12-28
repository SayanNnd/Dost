//! Reads and uses any Windows program through UI Automation, the interface that screen readers use.
use std::{collections::HashMap, fmt::Write, sync::mpsc, thread, time::Duration};

use serde_json::{Value, json};
use windows::{
    Win32::{
        Foundation::{HWND, POINT, RECT},
        System::{
            Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize},
            Ole::{SafeArrayAccessData, SafeArrayDestroy, SafeArrayGetUBound, SafeArrayUnaccessData},
            Variant::VARIANT,
        },
        UI::{
            Accessibility::*,
            Shell::{IShellDispatch, Shell},
        },
    },
    core::{Error, HRESULT, Interface},
};

use crate::{Args, Commands, Result, rules::*, space, takeover};

use input::Press;

pub use hook::set as watch;
pub use native::use_real_pixels;

mod hook;
mod input;
mod native;

const MAX_CHARS: usize = 9000;
const MAX_ITEMS: usize = 4000;
/// A game shows only the buttons of its title bar. Every other program has more than this.
const GAME_ITEMS: usize = 8;
const GONE: HRESULT = HRESULT(0x80040201_u32 as i32);
const DISABLED: HRESULT = HRESULT(0x80040200_u32 as i32);

fn explain(error: Error) -> String {
    match error.code() {
        GONE => "The item is not on the screen any more. Read the screen again.".into(),
        DISABLED => "The item is disabled.".into(),
        code => format!("Windows error {:#010X}: {}", code.0, error.message()),
    }
}

/// Moves a COM object to another thread.
struct Carry<T>(T);
// SAFETY: UI Automation objects live in the multithreaded apartment, and every thread that gets one enters it first.
unsafe impl<T> Send for Carry<T> {}

impl<T> Carry<T> {
    fn open(self) -> T {
        self.0
    }
}

/// COM on this thread, as long as this value lives.
struct Com;

impl Com {
    fn enter(single: bool) -> Self {
        let _ = unsafe { CoInitializeEx(None, if single { COINIT_APARTMENTTHREADED } else { COINIT_MULTITHREADED }) };
        Self
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

/// Runs work on another thread and waits, but not for ever. None means that it still runs.
fn in_time<T: 'static>(limit: Duration, single: bool, work: impl FnOnce() -> T + 'static) -> Option<T> {
    let (sender, receiver) = mpsc::channel();
    let work = Carry(work);
    thread::spawn(move || {
        let _com = Com::enter(single);
        let result = Carry(work.open()());
        let _ = sender.send(result);
    });
    receiver.recv_timeout(limit).ok().map(Carry::open)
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
    area: RECT,
}

fn has_size(area: &RECT) -> bool {
    area.right > area.left && area.bottom > area.top
}

fn place_of(area: &RECT) -> Value {
    json!({ "x": area.left, "y": area.top, "width": area.right - area.left, "height": area.bottom - area.top })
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

fn center(area: &RECT) -> (i32, i32) {
    ((area.left + area.right) / 2, (area.top + area.bottom) / 2)
}

/// The place of the cursor, for dictation. An empty field means that no text field has it.
#[derive(Default)]
struct Cursor {
    window: String,
    field: String,
    private: bool,
    terminal: bool,
}

/// Can letters go here as text? Elsewhere they can be commands, such as the one-letter shortcuts of a mail page.
fn takes_text(e: &IUIAutomationElement) -> bool {
    let Ok(kind) = (unsafe { e.CurrentControlType() }) else { return false };
    let value = unsafe { e.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId).and_then(|p| p.CurrentIsReadOnly()) };
    let kinds = [UIA_EditControlTypeId, UIA_DocumentControlTypeId, UIA_ComboBoxControlTypeId, UIA_GroupControlTypeId, UIA_CustomControlTypeId];
    match value {
        // A web page is a document that is read only.
        Ok(read_only) => !read_only.as_bool() && kinds.contains(&kind),
        Err(_) => kind == UIA_EditControlTypeId || kind == UIA_DocumentControlTypeId,
    }
}

pub struct Desk {
    own_pid: u32,
    automation: IUIAutomation,
    request: IUIAutomationCacheRequest,
    items: HashMap<i32, IUIAutomationElement>,
    numbers: HashMap<Vec<i32>, i32>,
    /// What Dost typed in an item.
    typed: HashMap<i32, String>,
    next: i32,
    saw_page: bool,
    /// Where the page is, without the bars of the browser.
    page: RECT,
    target: HWND,
    /// The title of the target in the last view. A browser shows the open tab there.
    title: String,
    /// Where the target was when Dost took its picture.
    pictured: RECT,
    /// The target, when it shows a picture and almost no items, as a game does.
    game: HWND,
    /// The place for drawing in a program such as Paint.
    canvas: Option<(IUIAutomationElement, RECT)>,
    /// Where Dost pressed last, and where the mouse of the user was then.
    hand: Option<((i32, i32), (i32, i32))>,
    /// A menu can be open: for so many views Dost looks for one.
    menu: u8,
    /// Fields that the user filled through Dost, and the values, so that no view shows them.
    filled: Vec<IUIAutomationElement>,
    hidden: Vec<String>,
    _com: Com,
}

impl Desk {
    pub fn new(own_pid: u32) -> Self {
        native::use_real_pixels();
        let com = Com::enter(false);
        let make = || unsafe {
            let automation: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
            let request = automation.CreateCacheRequest()?;
            request.SetTreeScope(TreeScope_Subtree)?;
            request.SetTreeFilter(&automation.ControlViewCondition()?)?;
            request.SetAutomationElementMode(AutomationElementMode_Full)?;
            for property in [
                UIA_NamePropertyId,
                UIA_ControlTypePropertyId,
                UIA_IsOffscreenPropertyId,
                UIA_BoundingRectanglePropertyId,
                UIA_IsPasswordPropertyId,
                UIA_IsEnabledPropertyId,
                UIA_AutomationIdPropertyId,
                UIA_RuntimeIdPropertyId,
                UIA_IsKeyboardFocusablePropertyId,
                UIA_HasKeyboardFocusPropertyId,
                UIA_ValueValuePropertyId,
                UIA_ValueIsReadOnlyPropertyId,
                UIA_ToggleToggleStatePropertyId,
                UIA_SelectionItemIsSelectedPropertyId,
            ] {
                request.AddProperty(property)?;
            }
            for pattern in [UIA_ValuePatternId, UIA_TogglePatternId, UIA_SelectionItemPatternId] {
                request.AddPattern(pattern)?;
            }
            Ok::<_, Error>((automation, request))
        };
        let (automation, request) = make().expect("every Windows has UI Automation");
        Self {
            own_pid,
            automation,
            request,
            items: HashMap::new(),
            numbers: HashMap::new(),
            typed: HashMap::new(),
            next: 1,
            saw_page: false,
            page: RECT::default(),
            target: HWND::default(),
            title: String::new(),
            pictured: RECT::default(),
            game: HWND::default(),
            canvas: None,
            hand: None,
            menu: 0,
            filled: Vec::new(),
            hidden: Vec::new(),
            _com: com,
        }
    }

    // ---------------------------------------------------------------- windows

    fn is_other(&self, window: HWND) -> bool {
        native::pid_of(window) != self.own_pid && native::is_usable(window)
    }

    /// The program the user works in: the top window that is not Dost.
    fn find_target(&mut self) -> Result<HWND> {
        let front = native::front();
        let found = if !front.is_invalid() && self.is_other(front) {
            Some(front)
        } else {
            native::windows().into_iter().find(|w| !native::is_minimized(*w) && self.is_other(*w))
        };
        self.target = found.ok_or("No program window is open. Open an app or a website first.")?;
        Ok(self.target)
    }

    /// The user can go to another window or tab with the keyboard. Then the task pauses.
    fn changed_by_user(&self) -> Result<()> {
        let front = native::front();
        if self.title.is_empty() || !self.is_other(front) || front == self.target && native::title_of(front) == self.title {
            return Ok(());
        }
        takeover::switched()
    }

    /// Is the user still where the last view was? If not, the next click would land somewhere else.
    fn same_place(&self) -> Result<()> {
        let front = native::front();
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
        let window = id.trim().parse::<isize>().map(|n| HWND(n as *mut _)).ok().filter(|w| native::is_usable(*w));
        let window = window.ok_or("There is no such window. List the windows again.")?;
        input::activate(window)?;
        Ok(format!("Switched to \"{}\".", native::title_of(window)).into())
    }

    // ---------------------------------------------------------------- reading

    fn view(&mut self) -> Result<Value> {
        self.changed_by_user()?;
        let window = self.find_target()?;
        let app = native::app_of(window);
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
        let title = native::title_of(window);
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
        let window_area = native::area_of(window);
        let picture = if lines.iter().any(|line| line.private) || is_terminal(&app) { None } else { self.free_part(window, &lines) };
        let picture = picture.map(|area| place_of(&area));
        Ok(json!({ "text": text, "app": app, "title": title, "box": place_of(&window_area), "picture": picture }))
    }

    /// The largest part of the window without any item: a picture, a game or an empty sheet.
    fn free_part(&self, window: HWND, lines: &[Line]) -> Option<RECT> {
        let sides = |a: &RECT| [a.left, a.top, a.right, a.bottom];
        let used: Vec<_> = lines.iter().filter(|line| line.shown).map(|line| sides(&line.area)).collect();
        let whole = if is_browser(&native::app_of(window)) { self.page } else { native::area_of(window) };
        space::largest(sides(&whole), &used).map(|[left, top, right, bottom]| RECT { left, top, right, bottom })
    }

    /// The part of the canvas that shows. A canvas that is larger than its window goes on under the bars around it.
    fn canvas_part(&self) -> Option<RECT> {
        let (canvas, mut part) = self.canvas.clone()?;
        let mut around = canvas;
        unsafe {
            let walker = self.automation.ControlViewWalker().ok()?;
            for _ in 0..12 {
                let Ok(parent) = walker.GetParentElement(&around) else { break };
                around = parent;
                let area = around.CurrentBoundingRectangle().unwrap_or_default();
                if has_size(&area) {
                    part = RECT {
                        left: part.left.max(area.left),
                        top: part.top.max(area.top),
                        right: part.right.min(area.right),
                        bottom: part.bottom.min(area.bottom),
                    };
                }
            }
        }
        (part.right - part.left > 40 && part.bottom - part.top > 40).then_some(part)
    }

    fn collect(&mut self, window: HWND) -> Result<Vec<Line>> {
        if self.items.len() > MAX_ITEMS {
            self.items.clear();
            self.numbers.clear();
            self.typed.clear();
        }
        // A program that hangs would hang the driver too, so read on another thread and give up in time.
        let read = |window: HWND, limit: u64| {
            let (automation, request) = (self.automation.clone(), self.request.clone());
            in_time(Duration::from_secs(limit), false, move || unsafe { automation.ElementFromHandleBuildCache(window, &request) })
        };
        let root = read(window, 9)
            .ok_or("This program does not answer. Wait a moment and try again.")?
            .map_err(|_| "Dost cannot read this window. The program may be running as administrator.")?;
        let menus: Vec<_> = if self.menu > 0 { native::menus(window).into_iter().filter_map(|w| read(w, 1)?.ok()).collect() } else { Vec::new() };
        self.saw_page = false;
        self.canvas = None;
        self.page = RECT::default();
        let mut lines = Vec::new();
        self.walk(&root, &mut lines, "", 0);
        // The items of an open menu go first. Some programs also list them in their window.
        let mut open = Vec::new();
        for menu in &menus {
            self.walk(menu, &mut open, "", 0);
        }
        let few = lines.iter().filter(|line| line.shown).count() < GAME_ITEMS;
        self.game = if few && !is_browser(&native::app_of(window)) { window } else { HWND::default() };
        open.retain(|item| lines.iter().all(|line| line.text != item.text));
        if !open.is_empty() {
            let title = Line { text: "Open menu:".into(), without_value: None, private: false, shown: true, area: open[0].area };
            lines.splice(0..0, std::iter::once(title).chain(open));
            self.menu = 3;
        }
        self.menu = self.menu.saturating_sub(1);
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

    #[allow(non_upper_case_globals)]
    fn walk(&mut self, e: &IUIAutomationElement, lines: &mut Vec<Line>, parent_name: &str, depth: usize) {
        if depth > 60 || lines.len() > MAX_ITEMS {
            return;
        }
        let kind = unsafe { e.CachedControlType() }.unwrap_or_default();
        if kind == UIA_ScrollBarControlTypeId {
            return;
        }
        let children = children(e);
        if kind == UIA_DocumentControlTypeId && has_content(&children) {
            self.saw_page = true;
        }
        let name = squash(&unsafe { e.CachedName() }.unwrap_or_default().to_string());
        let area = unsafe { e.CachedBoundingRectangle() }.unwrap_or_default();
        // A frame in the page is a document too. The page is the largest one.
        let size = |a: &RECT| i64::from(a.right - a.left) * i64::from(a.bottom - a.top);
        if kind == UIA_DocumentControlTypeId && size(&area) > size(&self.page) {
            self.page = area;
        }
        let has_size = area.right - area.left >= 2 && area.bottom - area.top >= 2;
        // Such as "Using Brush tool on Canvas" in Paint.
        if name.to_lowercase().contains("canvas") && size(&area) > 40_000_i64.max(self.canvas.as_ref().map_or(0, |(_, known)| size(known))) {
            self.canvas = Some((e.clone(), area));
        }
        let shown = || !unsafe { e.CachedIsOffscreen() }.is_ok_and(|b| b.as_bool());
        let mut skip_text = parent_name;

        match role_of(e, kind, &children) {
            Some(role) if has_size && (!name.is_empty() || role == "textbox" || role == "dropdown") => {
                let number = self.number_of(e);
                let head = format!("[{number}] {role} \"{}\"", as_name(&name, 120));
                let State { value, more, private, empty } = state_of(e, role);
                let own = value.is_empty() || self.typed.get(&number).is_some_and(|typed| *typed == value);
                let shown_value = match value.as_str() {
                    "" if empty => " (empty)".to_owned(),
                    "" => String::new(),
                    value => format!(" value=\"{value}\""),
                };
                let without_value = (!own && role == "textbox").then(|| format!("{head} (filled){more}"));
                lines.push(Line { text: format!("{head}{shown_value}{more}"), without_value, private, shown: shown(), area });
                if !matches!(role, "item" | "dropdown" | "menu item") {
                    return;
                }
                skip_text = &name;
            }
            _ if matches!(kind, UIA_TextControlTypeId | UIA_EditControlTypeId) && has_size && name.chars().count() > 1 && !parent_name.contains(&name) => {
                lines.push(Line { text: as_text(name, 240), without_value: None, private: false, shown: shown(), area });
                return;
            }
            _ => {}
        }
        for child in &children {
            self.walk(child, lines, skip_text, depth + 1);
        }
    }

    fn number_of(&mut self, e: &IUIAutomationElement) -> i32 {
        let key = runtime_id(e).unwrap_or_else(|| vec![self.next]);
        let next = &mut self.next;
        let number = *self.numbers.entry(key).or_insert_with(|| {
            *next += 1;
            *next - 1
        });
        self.items.insert(number, e.clone());
        number
    }

    fn find(&self, args: &Args) -> Result<IUIAutomationElement> {
        let number = args.number("ref");
        self.items.get(&number).cloned().ok_or_else(|| format!("There is no item [{number}]. Read the screen again."))
    }

    fn describe(&self, e: &IUIAutomationElement) -> Result<Value> {
        unsafe {
            let area = e.CurrentBoundingRectangle().map_err(explain)?; // Fails when the item is gone.
            let kind = e.CurrentControlType().map_err(explain)?;
            let url = if kind == UIA_HyperlinkControlTypeId {
                e.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId).and_then(|p| p.CurrentValue()).unwrap_or_default().to_string()
            } else {
                String::new()
            };
            Ok(json!({
                "role": role_of(e, kind, &children(e)).unwrap_or("item"),
                "name": as_name(&squash(&e.CurrentName().unwrap_or_default().to_string()), 120),
                "url": url,
                "app": native::app_of(self.target),
                "title": native::title_of(self.target),
                "box": has_size(&area).then(|| place_of(&area)),
            }))
        }
    }

    // ---------------------------------------------------------------- acting

    fn click(&mut self, e: &IUIAutomationElement, args: &Args) -> Result<Value> {
        let (twice, button, keys) = (args.yes("double"), args.text("button"), held_keys(args)?);
        // Only the plain left click has another way than the mouse.
        let plain = matches!(button.as_str(), "" | "left") && keys.is_empty();
        if !plain {
            self.refuse_terminals()?; // There the right button pastes, and a pasted line is a command.
        }
        unsafe {
            if !e.CurrentIsEnabled().map_err(explain)?.as_bool() {
                return Err("The item is disabled.".into());
            }
            let name = cut(squash(&e.CurrentName().unwrap_or_default().to_string()), 60);
            if let Ok(scroll) = e.GetCurrentPatternAs::<IUIAutomationScrollItemPattern>(UIA_ScrollItemPatternId) {
                let _ = scroll.ScrollIntoView();
            }
            if twice || !plain || !use_pattern(e) {
                input::activate(self.target)?;
                let area = e.CurrentBoundingRectangle().map_err(explain)?;
                if !has_size(&area) || e.CurrentIsOffscreen().map_err(explain)?.as_bool() {
                    return Err("The item is outside the visible part of the window. Scroll to it first.".into());
                }
                self.click_mouse(center(&area), &button, &keys, twice)?;
            }
            if button == "right" {
                self.menu = 3;
                return Ok(format!("Right-clicked \"{name}\".").into());
            }
            Ok(format!("{} \"{name}\".", if twice { "Double-clicked" } else { "Clicked" }).into())
        }
    }

    fn click_mouse(&mut self, at: (i32, i32), button: &str, keys: &[u16], twice: bool) -> Result<()> {
        self.press_mouse(at, &Press { button, keys, ms: 40, times: if twice { 2 } else { 1 }, game: self.game == self.target })
    }

    /// The mouse of the user does not stay at this place, so Dost remembers it for the next press.
    fn press_mouse(&mut self, at: (i32, i32), press: &Press) -> Result<()> {
        input::click(at, press)?;
        self.hand = Some((at, native::pointer()));
        Ok(())
    }

    fn refuse_terminals(&self) -> Result<()> {
        if is_terminal(&native::app_of(self.target)) {
            Err("This is a terminal or a system tool. Dost never types there. Tell the user.".into())
        } else {
            Ok(())
        }
    }

    fn is_inside(&self, inner: &IUIAutomationElement, outer: &IUIAutomationElement) -> bool {
        let Ok(walker) = (unsafe { self.automation.ControlViewWalker() }) else { return false };
        let mut at = Some(inner.clone());
        for _ in 0..6 {
            let Some(e) = at else { return false };
            if unsafe { self.automation.CompareElements(&e, outer) }.is_ok_and(|same| same.as_bool()) {
                return true;
            }
            at = unsafe { walker.GetParentElement(&e) }.ok();
        }
        false
    }

    fn has_focus(&self, e: &IUIAutomationElement) -> bool {
        let handle = unsafe { e.CurrentNativeWindowHandle() }.unwrap_or_default();
        for _ in 0..6 {
            // Older programs give every control its own window. Then Windows itself knows where the cursor is.
            if !handle.is_invalid() && native::focused() == handle {
                return true;
            }
            if let Ok(focused) = unsafe { self.automation.GetFocusedElement() } {
                let is_window = || unsafe { focused.CurrentControlType() }.is_ok_and(|k| k == UIA_WindowControlTypeId);
                if self.is_inside(&focused, e) || self.is_inside(e, &focused) && !is_window() {
                    return true;
                }
            }
            pause(50);
        }
        false
    }

    /// The address of the web page around an item, from the browser itself and not from the page.
    fn site_of(&self, e: &IUIAutomationElement) -> String {
        let Ok(walker) = (unsafe { self.automation.ControlViewWalker() }) else { return String::new() };
        let mut at = Some(e.clone());
        let mut site = String::new();
        // A page inside another page has an address too. The outer one is the one that the user sees.
        for _ in 0..60 {
            let Some(e) = at else { break };
            if unsafe { e.CurrentControlType() }.is_ok_and(|k| k == UIA_DocumentControlTypeId) {
                let value = unsafe { e.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId).and_then(|p| p.CurrentValue()) };
                let address = value.unwrap_or_default().to_string();
                if let Some((scheme, rest)) = address.split_once("://") {
                    site = format!("{scheme}://{}", rest.split(['/', '?', '#']).next().unwrap_or_default());
                }
            }
            at = unsafe { walker.GetParentElement(&e) }.ok();
        }
        site
    }

    /// Where a private value would go. The app shows this to the user, and `fill_private` compares it again.
    fn private(&self, e: &IUIAutomationElement) -> Result<Value> {
        let name = unsafe { e.CurrentName() }.map_err(explain)?.to_string();
        let id = unsafe { e.CurrentAutomationId() }.map_err(explain)?.to_string();
        if !unsafe { e.CurrentIsPassword() }.map_err(explain)?.as_bool() && !is_secret_name(&name, &id) {
            return Err("This is not a private field. Use type.".into());
        }
        let app = native::app_of(self.target);
        Ok(json!({
            "name": as_name(&squash(&name), 80),
            "site": self.site_of(e),
            "browser": is_browser(&app),
            "app": app,
            "title": native::title_of(self.target),
            "window": (self.target.0 as isize).to_string(),
        }))
    }

    fn fill_private(&mut self, e: &IUIAutomationElement, args: &Args) -> Result<Value> {
        self.refuse_terminals()?;
        let place = self.private(e)?;
        if ["window", "title", "site"].iter().any(|key| place[key].as_str().unwrap_or_default() != args.text(key)) {
            return Err("The window changed after the user agreed. Nothing was filled.".into());
        }
        let value = args.text("value");
        self.put_cursor(e)?;
        if value.chars().count() >= 3 {
            self.hidden.push(value.clone());
        }
        self.filled.push(e.clone());
        input::combo(&[CTRL], u16::from(b'A'))?;
        for letter in value.chars() {
            if native::front() != self.target {
                return Err("Another window came to the front. The field is not complete.".into());
            }
            input::text(letter.encode_utf8(&mut [0; 4]))?;
        }
        Ok("Filled.".into())
    }

    /// The terminal or the Registry Editor in front.
    fn command_place(&mut self, args: &Args) -> Result<Value> {
        let window = self.find_target()?;
        let app = native::app_of(window);
        if !is_terminal(&app) {
            return Err("There is no terminal in front. Use type for other programs.".into());
        }
        let name = if app.eq_ignore_ascii_case("regedit") {
            let e = self.find(args).map_err(|_| "Say in which field of the Registry Editor. Use its number.")?;
            squash(&unsafe { e.CurrentName() }.map_err(explain)?.to_string())
        } else {
            String::new()
        };
        Ok(json!({ "app": app, "title": native::title_of(window), "window": (window.0 as isize).to_string(), "name": name }))
    }

    fn enter_command(&mut self, args: &Args) -> Result<Value> {
        let place = self.command_place(args)?;
        if ["window", "title"].iter().any(|key| place[key].as_str().unwrap_or_default() != args.text(key)) {
            return Err("The window changed after the user agreed. Nothing was entered.".into());
        }
        let (app, title, command) = (args.text("app"), args.text("title"), args.text("text"));
        if command.chars().any(char::is_control) {
            return Err("Enter one command on one line.".into());
        }
        let app = if app.is_empty() { native::app_of(self.target) } else { app };
        if app.eq_ignore_ascii_case("regedit") {
            self.put_cursor(&self.find(args)?)?;
            input::combo(&[CTRL], u16::from(b'A'))?;
        } else {
            input::activate(self.target)?;
            if is_linux_shell(&app, &title) {
                input::combo(&[CTRL], u16::from(b'E'))?;
                input::combo(&[CTRL], u16::from(b'U'))?;
            } else {
                input::tap(0x1B)?;
            }
        }
        input::text(&command)?;
        if native::front() != self.target {
            return Err("Another window came to the front. The command was not entered.".into());
        }
        input::tap(ENTER)?;
        Ok("Entered.".into())
    }

    fn type_text(&mut self, e: &IUIAutomationElement, text: &str, replace: bool, submit: bool) -> Result<Value> {
        self.refuse_terminals()?;
        unsafe {
            // An item that cannot be read could be a password field.
            let name = e.CurrentName().map_err(explain)?.to_string();
            let id = e.CurrentAutomationId().map_err(explain)?.to_string();
            if e.CurrentIsPassword().map_err(explain)?.as_bool() || is_secret_name(&name, &id) {
                return Err(PRIVATE.into());
            }
        }
        self.put_cursor(e)?;
        if unsafe { self.automation.GetFocusedElement().and_then(|f| f.CurrentIsPassword()) }.map_err(explain)?.as_bool() {
            return Err("The cursor is in a password field. Dost never fills these.".into());
        }
        if replace {
            input::combo(&[CTRL], u16::from(b'A'))?;
        }
        input::text(text)?;
        if submit {
            input::tap(ENTER)?;
        }
        Ok(format!("Typed the text{}", if submit { " and pressed Enter." } else { "." }).into())
    }

    fn put_cursor(&mut self, e: &IUIAutomationElement) -> Result<()> {
        unsafe {
            input::activate(self.target)?;
            let _ = e.SetFocus();
            if !self.has_focus(e) {
                let area = e.CurrentBoundingRectangle().map_err(explain)?;
                if has_size(&area) {
                    self.click_mouse(center(&area), "left", &[], false)?;
                }
                // Never type without the cursor in the right place: the text would go somewhere else.
                if !self.has_focus(e) {
                    let place = self.automation.GetFocusedElement().and_then(|f| f.CurrentName()).unwrap_or_default().to_string();
                    return Err(format!("Dost could not put the cursor in that field. It is in \"{}\".", cut(squash(&place), 60)));
                }
            }
        }
        Ok(())
    }

    fn press(&mut self, args: &Args) -> Result<Value> {
        self.find_target()?;
        self.refuse_terminals()?;
        let keys = args.text("keys");
        let (mut all, key) = parse_keys(&keys)?;
        let (ms, times) = how_long(args.number("hold_ms"), args.number("times"))?;
        input::activate(self.target)?;
        if writes(&all, key) && self.in_private_field() {
            return Err(PRIVATE.into());
        }
        if key == APPS || key == F10 && all == [SHIFT] {
            self.menu = 3;
        }
        all.push(key);
        for _ in 0..times {
            input::press(&all, ms)?;
        }
        Ok(format!("Pressed {keys}{}.", if times > 1 { format!(" {times} times") } else { String::new() }).into())
    }

    /// Letters one by one would be a way around the rule for `type`.
    fn in_private_field(&self) -> bool {
        unsafe {
            let Ok(e) = self.automation.GetFocusedElement() else { return false }; // Many games tell nothing.
            let word = |text: windows::core::Result<windows::core::BSTR>| text.unwrap_or_default().to_string();
            let is_field = e.CurrentControlType().is_ok_and(|k| k == UIA_EditControlTypeId);
            e.CurrentIsPassword().is_ok_and(|p| p.as_bool()) || is_field && is_secret_name(&word(e.CurrentName()), &word(e.CurrentAutomationId()))
        }
    }

    // ---------------------------------------------------------------- dictation

    /// The window in front and the text field in it that has the cursor. It only reads.
    fn cursor(&self) -> Cursor {
        let window = native::front();
        // Not into Dost's own windows.
        if window.is_invalid() || native::pid_of(window) == self.own_pid {
            return Cursor::default();
        }
        let mut cursor = Cursor { window: (window.0 as isize).to_string(), terminal: is_terminal(&native::app_of(window)), ..Cursor::default() };
        let Ok(e) = (unsafe { self.automation.GetFocusedElement() }) else { return cursor };
        // A field that does not say what it is counts as private.
        let password = !unsafe { e.CurrentIsPassword() }.is_ok_and(|p| !p.as_bool());
        let takes_text = takes_text(&e);
        let word = |text: windows::core::Result<windows::core::BSTR>| text.unwrap_or_default().to_string();
        cursor.private = takes_text && (password || is_secret_name(&word(unsafe { e.CurrentName() }), &word(unsafe { e.CurrentAutomationId() })));
        if takes_text {
            cursor.field = runtime_id(&e).map(|id| format!("{id:?}")).unwrap_or_default();
        }
        cursor
    }

    /// Types what the user dictated, letter by letter, and only while the cursor stays in the same field. Never Enter.
    fn dictate(&mut self, args: &Args) -> Result<Value> {
        let (window, field) = (args.text("window"), args.text("field"));
        // The keys of the shortcut can still be down.
        for _ in 0..150 {
            if input::modifiers_are_up() {
                break;
            }
            pause(20);
        }
        for letter in args.text("text").chars().filter(|c| !c.is_control()) {
            let now = self.cursor();
            if now.terminal {
                return Err("This is a terminal or a system tool. Dost never types there.".into());
            }
            if now.private {
                return Err("This is a password, OTP or card field. Dost never fills these.".into());
            }
            if field.is_empty() || now.window != window || now.field != field {
                return Err("The cursor left the field, so Dost stopped typing. A part of the text can be there.".into());
            }
            if !input::modifiers_are_up() {
                return Err("Ctrl, Shift, Alt or the Windows key is down, so Dost stopped typing. A part of the text can be there.".into());
            }
            input::letter(letter)?;
        }
        Ok("Written.".into())
    }

    /// Where Dost pressed last, or where the user has put the mouse since then, when that is in the window of the task.
    /// If not, the middle of that window.
    fn pointer(&mut self) -> Result<(i32, i32)> {
        let window = self.find_target()?;
        let mouse = native::pointer();
        let hand = self.hand.filter(|(_, then)| *then == mouse && native::pointer_shows()).map(|(at, _)| at);
        hand.into_iter()
            .chain([mouse, center(&native::area_of(window))])
            .find(|at| native::window_at(*at) == window)
            .ok_or_else(|| "Another window covers the middle of this one. Move it or switch to it first.".into())
    }

    /// What a press of a mouse button would use, for the risk check.
    fn under(&mut self) -> Result<Value> {
        let (x, y) = self.pointer()?;
        self.describe(&unsafe { self.automation.ElementFromPoint(POINT { x, y }) }.map_err(explain)?)
    }

    /// The mouse without an item: a side button, a button that stays down, or a turn of the camera in a game.
    fn mouse(&mut self, args: &Args) -> Result<Value> {
        let (button, x, y) = (args.text("button"), args.number("move_x"), args.number("move_y"));
        let window = self.find_target()?;
        self.refuse_terminals()?;
        if button.is_empty() == (x == 0 && y == 0) {
            return Err("Give a button, or a way to move. For both, move first and then press the button.".into());
        }
        input::activate(window)?;
        if button.is_empty() {
            input::shift(x.clamp(-4000, 4000), y.clamp(-4000, 4000))?;
            return Ok("Moved the mouse.".into());
        }
        let (ms, times) = how_long(args.number("hold_ms"), args.number("times"))?;
        let at = self.pointer()?;
        self.press_mouse(at, &Press { button: &button, keys: &held_keys(args)?, ms, times, game: self.game == window })?;
        if button == "right" {
            self.menu = 3;
        }
        Ok(format!("Pressed the {button} mouse button.").into())
    }

    /// The box of the shortest line in view that has these words. Null when there is none.
    fn locate(&mut self, words: &str) -> Result<Value> {
        let window = self.find_target()?;
        let words = squash(words).to_lowercase();
        let lines = self.collect(window)?;
        let fits = |line: &&Line| !words.is_empty() && line.shown && has_size(&line.area) && line.text.to_lowercase().contains(&words);
        let found = lines.iter().filter(fits).min_by_key(|line| line.text.len());
        Ok(json!({ "box": found.map(|line| place_of(&line.area)) }))
    }

    /// The window that a picture shows. What the picture cannot say, the window can: is there a private field?
    fn picture_place(&mut self) -> Result<Value> {
        self.ready_for_picture()?;
        Ok(self.pictured_window())
    }

    fn pictured_window(&self) -> Value {
        json!({ "app": native::app_of(self.target), "title": self.title, "box": place_of(&self.pictured) })
    }

    fn ready_for_picture(&mut self) -> Result<Vec<Line>> {
        self.changed_by_user()?;
        let window = self.find_target()?;
        self.refuse_terminals()?;
        let lines = self.collect(window)?;
        if lines.iter().any(|line| line.private && line.shown) {
            return Err("This window has a password or payment field, so Dost does not click in a picture of it. Use the numbered items.".into());
        }
        input::activate(window)?;
        self.title = native::title_of(window);
        self.pictured = native::area_of(window);
        takeover::seen();
        Ok(lines)
    }

    /// Where Dost can draw in this window, after the same checks as for a click in a picture.
    fn drawing_place(&mut self) -> Result<Value> {
        let lines = self.ready_for_picture()?;
        let mut place = self.pictured_window();
        let area = self.canvas_part().or_else(|| self.free_part(self.target, &lines)).ok_or("Dost sees no empty place to draw in this window.")?;
        place["canvas"] = place_of(&area);
        Ok(place)
    }

    fn strokes(&mut self, args: &Args) -> Result<Value> {
        self.refuse_terminals()?;
        if native::area_of(self.target) != self.pictured {
            return Err("The window moved, so nothing was done. Read the screen again.".into());
        }
        let lines = args.lines("lines");
        if lines.iter().flatten().any(|at| native::window_at(*at) != self.target) {
            return Err("Another window covers a part of that place. Look at the screen again.".into());
        }
        input::strokes(&lines)?;
        Ok("Drawn.".into())
    }

    /// A place on the screen, but only when a click there goes to the window of the task.
    fn point(&self, args: &Args, x: &str, y: &str) -> Result<(i32, i32)> {
        let at = (args.number(x), args.number(y));
        // The place comes from a picture, so it is wrong as soon as the window moves.
        if native::area_of(self.target) != self.pictured {
            return Err("The window moved, so nothing was done. Read the screen again.".into());
        }
        if native::window_at(at) != self.target {
            return Err("Another window covers that place. Look at the screen again.".into());
        }
        Ok(at)
    }

    fn scroll(&mut self, direction: &str, amount: i32) -> Result<Value> {
        let window = self.find_target()?;
        input::activate(window)?;
        let steps = if amount == 0 { 5 } else { amount.clamp(1, 50) };
        let steps = if matches!(direction, "up" | "right") { steps } else { -steps };
        input::wheel(center(&native::area_of(window)), steps, matches!(direction, "left" | "right"))?;
        Ok(format!("Scrolled {direction}.").into())
    }
}

impl Commands for Desk {
    fn run(&mut self, name: &str, args: &Args) -> Result<Value> {
        if matches!(name, "click" | "type" | "press" | "scroll" | "fill_private" | "enter_command" | "click_at" | "drag" | "strokes" | "mouse") {
            self.same_place()?;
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
                let e = self.find(args)?;
                self.fill_private(&e, args)
            }
            // A password field shows dots. Every other field shows what is in it.
            "private_shown" => Ok(self.filled.iter().any(|e| unsafe { e.CurrentIsPassword() }.is_ok_and(|p| !p.as_bool())).into()),
            "command_place" => self.command_place(args),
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
                self.menu = if button == "right" { 3 } else { self.menu };
                Ok("Clicked.".into())
            }
            "drag" => {
                self.refuse_terminals()?;
                input::drag(self.point(args, "x", "y")?, self.point(args, "to_x", "to_y")?)?;
                Ok("Dragged.".into())
            }
            "windows" => {
                let displays = native::displays();
                let all = native::windows().into_iter().filter(|w| self.is_other(*w));
                Ok(all
                    .map(|w| json!({ "window": (w.0 as isize).to_string(), "title": native::title_of(w), "app": native::app_of(w), "display": native::display_of(w, &displays) }))
                    .collect())
            }
            "displays" => {
                let displays = native::displays();
                let front = self.find_target().map_or(0, |w| native::display_of(w, &displays));
                let all: Vec<_> = displays.iter().map(|(_, area, main)| json!({ "box": place_of(area), "main": main })).collect();
                Ok(json!({ "all": all, "front": front }))
            }
            "focus" => self.focus(&args.text("window")),
            "open" => open(args.text("name")),
            "media" => media(&args.text("action")),
            _ => Err(format!("There is no command {name}.")),
        }
    }
}

fn children(e: &IUIAutomationElement) -> Vec<IUIAutomationElement> {
    unsafe {
        let Ok(all) = e.GetCachedChildren() else { return Vec::new() };
        (0..all.Length().unwrap_or(0)).filter_map(|i| all.GetElement(i).ok()).collect()
    }
}

/// An empty editor such as Notepad has only scroll bars inside it. A web page has more.
fn has_content(children: &[IUIAutomationElement]) -> bool {
    children.iter().any(|c| unsafe { c.CachedControlType() }.is_ok_and(|k| k != UIA_ScrollBarControlTypeId))
}

fn cached<T: Interface>(e: &IUIAutomationElement, pattern: UIA_PATTERN_ID) -> Option<T> {
    unsafe { e.GetCachedPatternAs(pattern) }.ok()
}

#[allow(non_upper_case_globals)]
fn role_of(e: &IUIAutomationElement, kind: UIA_CONTROLTYPE_ID, children: &[IUIAutomationElement]) -> Option<&'static str> {
    let focusable = || unsafe { e.CachedIsKeyboardFocusable() }.is_ok_and(|b| b.as_bool());
    Some(match kind {
        UIA_ButtonControlTypeId | UIA_SplitButtonControlTypeId => "button",
        UIA_HyperlinkControlTypeId => "link",
        UIA_EditControlTypeId => {
            let fixed =
                || cached::<IUIAutomationValuePattern>(e, UIA_ValuePatternId).is_some_and(|p| unsafe { p.CachedIsReadOnly() }.is_ok_and(|b| b.as_bool()));
            return (focusable() || !fixed()).then_some("textbox");
        }
        UIA_ComboBoxControlTypeId => "dropdown",
        UIA_CheckBoxControlTypeId => "checkbox",
        UIA_RadioButtonControlTypeId => "radio",
        UIA_TabItemControlTypeId => "tab",
        UIA_MenuItemControlTypeId => "menu item",
        UIA_ListItemControlTypeId | UIA_DataItemControlTypeId | UIA_TreeItemControlTypeId => "item",
        UIA_SliderControlTypeId => "slider",
        UIA_DocumentControlTypeId if focusable() && !has_content(children) => "textbox",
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

fn state_of(e: &IUIAutomationElement, role: &str) -> State {
    let mut found = String::new();
    let mut empty = false;
    let mut bits = String::new();
    unsafe {
        if matches!(role, "textbox" | "dropdown") {
            let secret = e.CachedIsPassword().is_ok_and(|b| b.as_bool())
                || is_secret_name(&e.CachedName().unwrap_or_default().to_string(), &e.CachedAutomationId().unwrap_or_default().to_string());
            if secret {
                // Whether something is in it, and never what. A real password field often does not even tell that, so an empty answer means nothing there.
                let length = cached::<IUIAutomationValuePattern>(e, UIA_ValuePatternId).and_then(|p| p.CachedValue().ok()).map(|value| value.len());
                let state = match length {
                    Some(0) if !e.CachedIsPassword().is_ok_and(|b| b.as_bool()) => "still empty, ",
                    None | Some(0) => "",
                    Some(_) => "filled, ",
                };
                return State { more: format!(" (private field, {state}only the user can fill it)"), private: true, ..State::default() };
            }
            let editor = || e.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId).ok();
            let (value, limit) = if let Some(p) = cached::<IUIAutomationValuePattern>(e, UIA_ValuePatternId) {
                (p.CachedValue(), 200)
            } else if let Some(p) = editor() {
                (p.DocumentRange().and_then(|r| r.GetText(2000)), 1500) // Editors such as Notepad and Word.
            } else {
                (Ok(Default::default()), 0)
            };
            let readable = limit > 0 && value.is_ok();
            found = cut(squash(&value.unwrap_or_default().to_string()), limit.max(1));
            // Some editors have text but give an empty value. Only a field without any text is called empty.
            empty = role == "textbox"
                && readable
                && found.is_empty()
                && editor().is_none_or(|p| p.DocumentRange().and_then(|r| r.GetText(20)).is_ok_and(|t| squash(&t.to_string()).is_empty()));
        }
        if matches!(role, "checkbox" | "button")
            && cached::<IUIAutomationTogglePattern>(e, UIA_TogglePatternId).is_some_and(|p| p.CachedToggleState().is_ok_and(|s| s == ToggleState_On))
        {
            bits.push_str(" (on)");
        }
        if matches!(role, "tab" | "radio" | "item")
            && cached::<IUIAutomationSelectionItemPattern>(e, UIA_SelectionItemPatternId).is_some_and(|p| p.CachedIsSelected().is_ok_and(|b| b.as_bool()))
        {
            bits.push_str(" (selected)");
        }
        if e.CachedHasKeyboardFocus().is_ok_and(|b| b.as_bool()) {
            bits.push_str(" (cursor is here)");
        }
        if e.CachedIsEnabled().is_ok_and(|b| !b.as_bool()) {
            bits.push_str(" (disabled)");
        }
    }
    State { value: found, more: bits, private: false, empty }
}

/// The numbers that name an element as long as it exists.
fn runtime_id(e: &IUIAutomationElement) -> Option<Vec<i32>> {
    unsafe {
        let array = e.GetRuntimeId().ok().filter(|a| !a.is_null())?;
        let mut data = std::ptr::null_mut();
        let id = SafeArrayAccessData(array, &mut data).ok().and_then(|()| {
            let length = SafeArrayGetUBound(array, 1).ok()? + 1;
            let id = std::slice::from_raw_parts(data.cast::<i32>(), usize::try_from(length).ok()?).to_vec();
            let _ = SafeArrayUnaccessData(array);
            Some(id)
        });
        let _ = SafeArrayDestroy(array);
        id.filter(|id| !id.is_empty())
    }
}

/// Uses the control without the mouse, so the user's pointer stays where it is. False means: use the mouse.
#[allow(non_upper_case_globals)]
unsafe fn use_pattern(e: &IUIAutomationElement) -> bool {
    type Action = Box<dyn FnOnce() -> windows::core::Result<()>>;
    let kind = unsafe { e.CurrentControlType() }.unwrap_or_default();
    if matches!(kind, UIA_ListItemControlTypeId | UIA_DataItemControlTypeId | UIA_TreeItemControlTypeId) {
        return false;
    }
    let toggle = || {
        let p: IUIAutomationTogglePattern = unsafe { e.GetCurrentPatternAs(UIA_TogglePatternId) }.ok()?;
        Some(Box::new(move || unsafe { p.Toggle() }) as Action)
    };
    let select = || {
        let p: IUIAutomationSelectionItemPattern = unsafe { e.GetCurrentPatternAs(UIA_SelectionItemPatternId) }.ok()?;
        Some(Box::new(move || unsafe { p.Select() }) as Action)
    };
    let invoke = || {
        let p: IUIAutomationInvokePattern = unsafe { e.GetCurrentPatternAs(UIA_InvokePatternId) }.ok()?;
        Some(Box::new(move || unsafe { p.Invoke() }) as Action)
    };
    let expand = || {
        let p: IUIAutomationExpandCollapsePattern = unsafe { e.GetCurrentPatternAs(UIA_ExpandCollapsePatternId) }.ok()?;
        let open = unsafe { p.CurrentExpandCollapseState() }.is_ok_and(|s| s == ExpandCollapseState_Expanded);
        Some(Box::new(move || unsafe { if open { p.Collapse() } else { p.Expand() } }) as Action)
    };
    let first = match kind {
        UIA_CheckBoxControlTypeId => toggle(),
        UIA_RadioButtonControlTypeId | UIA_TabItemControlTypeId => select(),
        _ => None,
    };
    let Some(action) = first.or_else(invoke).or_else(expand) else { return false };
    // Invoke does not return while a dialog that it opened is on the screen. Two seconds are enough to know that it started.
    in_time(Duration::from_secs(2), false, action).is_none_or(|done| done.is_ok())
}

fn media(action: &str) -> Result<Value> {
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
        input::tap(key)?;
    }
    Ok("Done.".into())
}

// ---------------------------------------------------------------- starting programs

/// Starts an installed program by its name in the Start menu. It takes no path and no arguments.
fn open(wanted: String) -> Result<Value> {
    let before = native::front();
    let name = wanted.clone();
    // The shell needs a thread of its own kind.
    let opened = in_time(Duration::from_secs(12), true, move || start(&name))
        .ok_or_else(|| format!("Windows is slow to open {wanted}. Look at the screen again in a moment."))??;
    let name = opened.to_lowercase();
    for i in 0..100 {
        let front = native::front();
        // After 4 seconds, a program that was in front already counts as the one that opened.
        if native::is_usable(front) && (front != before || i >= 40 && native::title_of(front).to_lowercase().contains(&name)) {
            return Ok(format!("Opened {opened}.").into());
        }
        pause(100);
    }
    Ok(format!("Started {opened}, but its window is not there yet. It can need more time. Read the screen again before you open it a second time.").into())
}

fn start(wanted: &str) -> Result<String> {
    let mut names = Vec::new();
    let best = unsafe {
        let mut find = || {
            let shell: IShellDispatch = CoCreateInstance(&Shell, None, CLSCTX_INPROC_SERVER)?;
            let items = shell.NameSpace(&VARIANT::from("shell:AppsFolder"))?.Items()?;
            let mut best = None;
            let mut most = 0;
            for i in 0..items.Count()? {
                let Ok(item) = items.Item(&VARIANT::from(i)) else { continue };
                let name = item.Name()?.to_string();
                let points = score(&name, wanted);
                if points > most {
                    most = points;
                    best = Some((item, name.clone()));
                }
                names.push(name);
            }
            Ok::<_, Error>(best)
        };
        find().map_err(|e| format!("Could not open {wanted}: {}", e.message()))?
    };
    let Some((item, name)) = best else {
        let first = wanted.chars().next().map(|c| c.to_lowercase().to_string()).unwrap_or_default();
        let near: Vec<_> = names.into_iter().filter(|n| !first.is_empty() && n.to_lowercase().starts_with(&first)).take(15).collect();
        return Err(format!("There is no program named {wanted} on this computer. Similar: {}.", near.join(", ")));
    };
    unsafe { item.InvokeVerb(&VARIANT::default()) }.map_err(|e| format!("Could not open {wanted}: {}", e.message()))?;
    Ok(name)
}
