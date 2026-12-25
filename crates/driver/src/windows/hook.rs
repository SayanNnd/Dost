//! Hears that the user moves the mouse or presses a key. Windows marks input that a program made, so Dost does not
//! hear itself. It runs only during a task, and it does not look at which key it was.
use std::{
    sync::{Mutex, mpsc},
    thread,
};

use windows::Win32::{
    Foundation::{LPARAM, LRESULT, WPARAM},
    System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentThreadId},
    UI::WindowsAndMessaging::*,
};

use crate::takeover;

/// The thread that has the hooks.
static THREAD: Mutex<Option<u32>> = Mutex::new(None);

pub fn set(on: bool) {
    let Ok(mut thread) = THREAD.lock() else { return };
    match (on, *thread) {
        (true, None) => *thread = start(),
        (false, Some(id)) => {
            let _ = unsafe { PostThreadMessageW(id, WM_QUIT, WPARAM(0), LPARAM(0)) };
            *thread = None;
        }
        _ => {}
    }
}

fn start() -> Option<u32> {
    let (sender, ready) = mpsc::channel();
    thread::spawn(move || unsafe {
        let module = GetModuleHandleW(None).ok().map(Into::into);
        let hooks = [SetWindowsHookExW(WH_MOUSE_LL, Some(on_mouse), module, 0), SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), module, 0)];
        let mut message = MSG::default();
        let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE); // Makes the queue, so that WM_QUIT can arrive.
        let _ = sender.send(GetCurrentThreadId());
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {}
        for hook in hooks.into_iter().flatten() {
            let _ = UnhookWindowsHookEx(hook);
        }
    });
    ready.recv().ok()
}

unsafe extern "system" fn on_mouse(code: i32, what: WPARAM, data: LPARAM) -> LRESULT {
    if code >= 0 {
        // SAFETY: Windows gives this struct to every mouse hook.
        let event = unsafe { &*(data.0 as *const MSLLHOOKSTRUCT) };
        if event.flags & LLMHF_INJECTED == 0 {
            takeover::mouse((event.pt.x, event.pt.y), what.0 as u32 != WM_MOUSEMOVE);
        }
    }
    unsafe { CallNextHookEx(None, code, what, data) }
}

unsafe extern "system" fn on_key(code: i32, what: WPARAM, data: LPARAM) -> LRESULT {
    if code >= 0 {
        // SAFETY: Windows gives this struct to every keyboard hook.
        let event = unsafe { &*(data.0 as *const KBDLLHOOKSTRUCT) };
        if !event.flags.contains(LLKHF_INJECTED) {
            takeover::key();
        }
    }
    unsafe { CallNextHookEx(None, code, what, data) }
}
