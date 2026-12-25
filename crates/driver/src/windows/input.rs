//! Keys and mouse.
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
    rules::{ENTER, SHIFT},
    takeover,
};

/// Everything that Dost presses goes through here. Keys and buttons go down and up in one call, so nothing stays down. Only `drag` lets go by itself.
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
    if matches!(code, 0x21..=0x28 | 0x2E) {
        flags |= KEYEVENTF_EXTENDEDKEY; // The arrows and their neighbours, not the number pad.
    }
    keyboard(KEYBDINPUT { wVk: VIRTUAL_KEY(code), dwFlags: flags, ..Default::default() })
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

pub fn text(text: &str) -> Result<()> {
    for unit in text.replace("\r\n", "\n").encode_utf16() {
        // Shift+Enter makes a new line. Enter alone sends the message in most chat programs.
        if unit == u16::from(b'\n') {
            combo(&[SHIFT], ENTER)?;
            continue;
        }
        let stroke = |flags| keyboard(KEYBDINPUT { wScan: unit, dwFlags: flags, ..Default::default() });
        send(&[stroke(KEYEVENTF_UNICODE), stroke(KEYEVENTF_UNICODE | KEYEVENTF_KEYUP)])?;
        pause(3);
    }
    pause(60);
    Ok(())
}

fn mouse(flags: MOUSE_EVENT_FLAGS, data: i32) -> INPUT {
    INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: flags, mouseData: data as u32, ..Default::default() } } }
}

/// Moves the mouse as input and not with SetCursorPos, because only input has the mark that a program made it.
fn go((x, y): (i32, i32)) -> Result<()> {
    let [left, top, width, height] = [SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN].map(|n| unsafe { GetSystemMetrics(n) });
    let part = |at: i32, size: i32| ((f64::from(at) + 0.5) * 65536.0 / f64::from(size.max(1))) as i32;
    let flags = MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK;
    let mi = MOUSEINPUT { dx: part(x - left, width), dy: part(y - top, height), dwFlags: flags, ..Default::default() };
    takeover::moved();
    send(&[INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } }])?;
    takeover::moved();
    pause(30);
    Ok(())
}

pub fn click((x, y): (i32, i32), twice: bool) -> Result<()> {
    go((x, y))?;
    for _ in 0..if twice { 2 } else { 1 } {
        send(&[mouse(MOUSEEVENTF_LEFTDOWN, 0), mouse(MOUSEEVENTF_LEFTUP, 0)])?;
    }
    pause(60);
    Ok(())
}

/// Goes there in small steps, because games look at the way and not only at the end.
pub fn drag(from: (i32, i32), to: (i32, i32)) -> Result<()> {
    const STEPS: i32 = 12;
    go(from)?;
    send(&[mouse(MOUSEEVENTF_LEFTDOWN, 0)])?;
    pause(60);
    let moved = (1..=STEPS).try_for_each(|i| go((from.0 + (to.0 - from.0) * i / STEPS, from.1 + (to.1 - from.1) * i / STEPS)));
    pause(80);
    // The button goes up also when the user took over on the way, so nothing stays down.
    unsafe { SendInput(&[mouse(MOUSEEVENTF_LEFTUP, 0)], size_of::<INPUT>() as i32) };
    pause(60);
    moved
}

pub fn wheel((x, y): (i32, i32), steps: i32) -> Result<()> {
    go((x, y))?;
    for _ in 0..steps.abs() {
        send(&[mouse(MOUSEEVENTF_WHEEL, steps.signum() * 120)])?;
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
