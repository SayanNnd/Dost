//! Keys and mouse.
use std::time::{Duration, Instant};

use windows::Win32::{
    Foundation::HWND,
    UI::{
        Input::KeyboardAndMouse::*,
        WindowsAndMessaging::{
            GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SW_RESTORE, SetForegroundWindow, ShowWindow,
        },
    },
};

use super::{native, pause};
use crate::{
    Result,
    rules::{ENTER, SHIFT, drag_time, on_desk, on_the_way},
    takeover,
};

/// A press for this long is a normal click.
const SHORT_MS: u64 = 40;

/// Everything that Dost presses goes through here. Keys and buttons go down and up in one call, so nothing stays down. Only `drag` and `hold` let go by themselves.
fn send(inputs: &[INPUT]) -> Result<()> {
    takeover::allow()?;
    if unsafe { SendInput(inputs, size_of::<INPUT>() as i32) } as usize == inputs.len() {
        Ok(())
    } else {
        Err("Windows did not accept the input. The program may be running as administrator.".into())
    }
}

fn keyboard(ki: KEYBDINPUT) -> INPUT {
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } }
}

fn key(code: u16, up: bool) -> INPUT {
    let mut flags = KEYBD_EVENT_FLAGS(0);
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    // The arrows and their neighbours, not the number pad, and the keys that only newer keyboards have.
    if matches!(code, 0x21..=0x28 | 0x2C..=0x2E | 0x5B..=0x5D | 0x6F | 0x90 | 0xA3 | 0xA5..=0xB7) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    // Many games look only at the number that the keyboard itself gives a key.
    let scan = unsafe { MapVirtualKeyW(code.into(), MAPVK_VK_TO_VSC) } as u16;
    keyboard(KEYBDINPUT { wVk: VIRTUAL_KEY(code), wScan: scan, dwFlags: flags, ..Default::default() })
}

pub fn tap(code: u16) -> Result<()> {
    send(&[key(code, false), key(code, true)])
}

pub fn combo(held: &[u16], code: u16) -> Result<()> {
    let mut all: Vec<_> = held.iter().map(|h| key(*h, false)).collect();
    all.extend([key(code, false), key(code, true)]);
    all.extend(held.iter().rev().map(|h| key(*h, true)));
    send(&all)?;
    pause(30);
    Ok(())
}

/// Holds keys and buttons for some time. They always go up again, also when the user takes over or stops Dost.
fn hold(down: &[INPUT], up: &[INPUT], ms: u64) -> Result<()> {
    let mut done = send(down);
    let end = Instant::now() + Duration::from_millis(ms);
    while done.is_ok() && Instant::now() < end {
        pause(10);
        done = takeover::allow();
    }
    unsafe { SendInput(up, size_of::<INPUT>() as i32) };
    pause(30);
    done
}

/// Presses keys together, in this order.
pub fn press(keys: &[u16], ms: u64) -> Result<()> {
    let down: Vec<_> = keys.iter().map(|k| key(*k, false)).collect();
    let up: Vec<_> = keys.iter().rev().map(|k| key(*k, true)).collect();
    hold(&down, &up, ms)
}

pub fn text(text: &str) -> Result<()> {
    for unit in text.replace("\r\n", "\n").encode_utf16() {
        // Shift+Enter makes a new line. Enter alone sends the message in most chat programs.
        if unit == u16::from(b'\n') {
            combo(&[SHIFT], ENTER)?;
            continue;
        }
        unit_of_text(unit)?;
    }
    pause(60);
    Ok(())
}

fn unit_of_text(unit: u16) -> Result<()> {
    let stroke = |flags| keyboard(KEYBDINPUT { wScan: unit, dwFlags: flags, ..Default::default() });
    send(&[stroke(KEYEVENTF_UNICODE), stroke(KEYEVENTF_UNICODE | KEYEVENTF_KEYUP)])?;
    pause(3);
    Ok(())
}

/// One letter and no wait after it, for a caller that looks at the field between the letters. Never a new line.
pub fn letter(letter: char) -> Result<()> {
    letter.encode_utf16(&mut [0; 2]).iter().try_for_each(|unit| unit_of_text(*unit))
}

/// Shift, Ctrl, Alt and the Windows keys. While one is down, a letter can be a command of the program.
pub fn modifiers_are_up() -> bool {
    [0x10, 0x11, 0x12, 0x5B, 0x5C].into_iter().all(|code| unsafe { GetAsyncKeyState(code) } >= 0)
}

fn mouse(flags: MOUSE_EVENT_FLAGS, data: i32) -> INPUT {
    INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: flags, mouseData: data as u32, ..Default::default() } } }
}

/// Moves the mouse as input and not with SetCursorPos, because only input has the mark that a program made it.
fn to((x, y): (i32, i32)) -> INPUT {
    let [left, top, width, height] = [SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN].map(|n| unsafe { GetSystemMetrics(n) });
    let flags = MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK;
    let mi = MOUSEINPUT { dx: on_desk(x - left, width), dy: on_desk(y - top, height), dwFlags: flags, ..Default::default() };
    INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } }
}

fn go(at: (i32, i32)) -> Result<()> {
    send(&[to(at)])?;
    pause(30);
    Ok(())
}

/// Brings the mouse of the user back to where it was, also after an error or a stop. Windows has only one mouse,
/// so Dost borrows it, and nothing that Dost does may leave it at another place.
struct Borrowed((i32, i32));

impl Borrowed {
    fn now() -> Self {
        Self(native::pointer())
    }
}

impl Drop for Borrowed {
    fn drop(&mut self) {
        unsafe { SendInput(&[to(self.0)], size_of::<INPUT>() as i32) };
    }
}

/// Goes there, acts and comes back in one call. Windows puts nothing between the parts, so the mouse is away only for some milliseconds.
fn at_once(at: (i32, i32), what: &[INPUT]) -> Result<()> {
    let all: Vec<_> = [to(at)].into_iter().chain(what.iter().copied()).chain([to(native::pointer())]).collect();
    send(&all)
}

/// The two halves of a click: the button goes down, and up.
fn button(name: &str) -> Result<[INPUT; 2]> {
    let (down, up, data) = match name {
        "" | "left" => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, 0),
        "right" => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, 0),
        "middle" => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, 0),
        // The two buttons on the side.
        "back" => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 1),
        "forward" => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 2),
        _ => return Err(format!("There is no mouse button \"{name}\". Use left, right, middle, back or forward.")),
    };
    Ok([mouse(down, data), mouse(up, data)])
}

/// A press of a mouse button.
pub struct Press<'a> {
    pub button: &'a str,
    /// Keys such as Ctrl that stay down during the press.
    pub keys: &'a [u16],
    pub ms: u64,
    pub times: u32,
    /// A game looks at the mouse only some times in each second, so the mouse has to stay there for a moment.
    pub game: bool,
}

pub fn click(at: (i32, i32), press: &Press) -> Result<()> {
    let [down, up] = button(press.button)?;
    let all_down: Vec<_> = press.keys.iter().map(|k| key(*k, false)).chain([down]).collect();
    let all_up: Vec<_> = [up].into_iter().chain(press.keys.iter().rev().map(|k| key(*k, true))).collect();
    if press.game || press.ms > SHORT_MS {
        let _back = Borrowed::now();
        go(at)?;
        return (0..press.times).try_for_each(|_| hold(&all_down, &all_up, press.ms));
    }
    let one: Vec<_> = all_down.into_iter().chain(all_up).collect();
    for i in 0..press.times {
        at_once(at, &one)?;
        // The second half of a double click comes at once.
        pause(if i + 1 == press.times { 60 } else { 30 });
    }
    Ok(())
}

/// Moves the mouse from where it is, as a hand does. A game turns its camera with this.
pub fn shift(x: i32, y: i32) -> Result<()> {
    const STEPS: i32 = 12;
    // A game that turns its camera hides the mouse. A mouse that shows is the one of the user, so it goes back.
    let _back = native::pointer_shows().then(Borrowed::now);
    let part = |all: i32, i: i32| all * i / STEPS - all * (i - 1) / STEPS;
    for i in 1..=STEPS {
        let mi = MOUSEINPUT { dx: part(x, i), dy: part(y, i), dwFlags: MOUSEEVENTF_MOVE, ..Default::default() };
        send(&[INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } }])?;
        pause(12);
    }
    Ok(())
}

/// Goes there as a hand does: slow, fast, slow. Games look at the way and not only at the end.
pub fn drag(from: (i32, i32), end: (i32, i32)) -> Result<()> {
    let _back = Borrowed::now();
    go(from)?;
    send(&[mouse(MOUSEEVENTF_LEFTDOWN, 0)])?;
    pause(60);
    let (start, time) = (Instant::now(), drag_time(from, end));
    let moved = loop {
        // The place depends on the clock, so a slow moment makes one longer step and not a later end.
        let part = start.elapsed().as_secs_f64() / time.as_secs_f64();
        let sent = send(&[to(on_the_way(from, end, part))]);
        if sent.is_err() || part >= 1.0 {
            break sent;
        }
        pause(8);
    };
    pause(80);
    // The button goes up also when the user took over on the way, so nothing stays down.
    unsafe { SendInput(&[mouse(MOUSEEVENTF_LEFTUP, 0)], size_of::<INPUT>() as i32) };
    pause(60);
    moved
}

/// Draws lines with the left button, as a hand with a pen does. The caller has checked every place.
pub fn strokes(lines: &[Vec<(i32, i32)>]) -> Result<()> {
    const STEP: f64 = 12.0;
    let _back = Borrowed::now();
    for line in lines {
        let Some(first) = line.first() else { continue };
        go(*first)?;
        send(&[mouse(MOUSEEVENTF_LEFTDOWN, 0)])?;
        pause(30);
        let drawn: Result<()> = line.windows(2).try_for_each(|pair| {
            let [(ax, ay), (bx, by)] = [pair[0], pair[1]].map(|(x, y)| (f64::from(x), f64::from(y)));
            let parts = ((bx - ax).hypot(by - ay) / STEP).ceil().max(1.0) as i32;
            (1..=parts).try_for_each(|i| -> Result<()> {
                let part = f64::from(i) / f64::from(parts);
                send(&[to(((ax + (bx - ax) * part).round() as i32, (ay + (by - ay) * part).round() as i32))])?;
                pause(6);
                Ok(())
            })
        });
        pause(30);
        // The button goes up also after a stop, so nothing stays down.
        unsafe { SendInput(&[mouse(MOUSEEVENTF_LEFTUP, 0)], size_of::<INPUT>() as i32) };
        pause(40);
        drawn?;
    }
    Ok(())
}

/// Up and right are above zero.
pub fn wheel(at: (i32, i32), steps: i32, sideways: bool) -> Result<()> {
    let turn = mouse(if sideways { MOUSEEVENTF_HWHEEL } else { MOUSEEVENTF_WHEEL }, steps.signum() * 120);
    for _ in 0..steps.abs() {
        at_once(at, &[turn])?;
        pause(20);
    }
    pause(150);
    Ok(())
}

pub fn activate(window: HWND) -> Result<()> {
    unsafe {
        if native::is_minimized(window) {
            let _ = ShowWindow(window, SW_RESTORE);
        }
        for _ in 0..5 {
            if native::front() == window {
                return Ok(());
            }
            // Windows lets a program change the front window only just after input, so tap a key that does nothing.
            tap(0xE8)?;
            let _ = SetForegroundWindow(window);
            pause(60);
        }
    }
    if native::front() == window { Ok(()) } else { Err("Windows did not let Dost bring that program to the front.".into()) }
}
