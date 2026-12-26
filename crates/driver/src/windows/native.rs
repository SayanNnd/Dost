//! Questions about windows.
use std::path::Path;

use windows::{
    Win32::{
        Foundation::{CloseHandle, HWND, LPARAM, POINT, RECT},
        Graphics::{
            Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute},
            Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow},
        },
        System::Threading::{OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW},
        UI::{
            HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext},
            WindowsAndMessaging::*,
        },
    },
    core::{BOOL, PWSTR},
};

/// Real pixels on every screen.
pub fn use_real_pixels() {
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

pub fn front() -> HWND {
    unsafe { GetForegroundWindow() }
}

/// The window that has the cursor, in any program.
pub fn focused() -> HWND {
    let mut info = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    if unsafe { GetGUIThreadInfo(0, &mut info) }.is_ok() { info.hwndFocus } else { HWND::default() }
}

pub fn pid_of(window: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    pid
}

pub fn title_of(window: HWND) -> String {
    let mut text = [0; 512];
    let length = unsafe { GetWindowTextW(window, &mut text) };
    String::from_utf16_lossy(&text[..length.max(0) as usize])
}

fn class_of(window: HWND) -> String {
    let mut text = [0; 256];
    let length = unsafe { GetClassNameW(window, &mut text) };
    String::from_utf16_lossy(&text[..length.max(0) as usize])
}

/// The name of the program, without a folder and without ".exe".
pub fn app_of(window: HWND) -> String {
    let mut text = [0; 1024];
    let mut length = text.len() as u32;
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid_of(window)) else { return String::new() };
        let found = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(text.as_mut_ptr()), &mut length);
        let _ = CloseHandle(process);
        if found.is_err() {
            return String::new();
        }
    }
    let path = String::from_utf16_lossy(&text[..length as usize]);
    Path::new(&path).file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

pub fn area_of(window: HWND) -> RECT {
    let mut area = RECT::default();
    let _ = unsafe { GetWindowRect(window, &mut area) };
    area
}

pub fn pointer() -> (i32, i32) {
    let mut at = POINT::default();
    let _ = unsafe { GetCursorPos(&mut at) };
    (at.x, at.y)
}

/// A game that turns its camera with the mouse hides it.
pub fn pointer_shows() -> bool {
    let mut info = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..Default::default() };
    unsafe { GetCursorInfo(&mut info) }.is_err() || info.flags.0 & CURSOR_SHOWING.0 != 0
}

/// Open menus are windows of their own, in front of the window of their program.
pub fn menus(window: HWND) -> Vec<HWND> {
    let is_menu = |w: &HWND| unsafe {
        let area = area_of(*w);
        let mut cloaked = 0_i32;
        let _ = DwmGetWindowAttribute(*w, DWMWA_CLOAKED, (&raw mut cloaked).cast(), size_of::<i32>() as u32);
        IsWindowVisible(*w).as_bool()
            && cloaked == 0
            && pid_of(*w) == pid_of(window)
            && GetWindowLongW(*w, GWL_STYLE) as u32 & WS_CAPTION.0 != WS_CAPTION.0
            && area.right - area.left >= 40
            && area.bottom - area.top >= 20
            && class_of(*w) != "tooltips_class32"
    };
    windows().into_iter().take_while(|w| *w != window).filter(is_menu).take(4).collect()
}

/// The window that gets a click at this place.
pub fn window_at((x, y): (i32, i32)) -> HWND {
    unsafe { GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT) }
}

pub fn is_minimized(window: HWND) -> bool {
    unsafe { IsIconic(window) }.as_bool()
}

pub fn is_usable(window: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(window).as_bool() {
            return false;
        }
        let mut cloaked = 0_i32;
        let asked = DwmGetWindowAttribute(window, DWMWA_CLOAKED, (&raw mut cloaked).cast(), size_of::<i32>() as u32);
        if asked.is_ok() && cloaked != 0 {
            return false;
        }
        if GetWindowLongW(window, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0 {
            return false;
        }
    }
    !matches!(class_of(window).as_str(), "Shell_TrayWnd" | "Progman" | "WorkerW") && !title_of(window).is_empty()
}

/// All windows, the top one first.
pub fn windows() -> Vec<HWND> {
    extern "system" fn add(window: HWND, list: LPARAM) -> BOOL {
        // SAFETY: `list` is the vector below, which lives until EnumWindows returns.
        unsafe { &mut *(list.0 as *mut Vec<HWND>) }.push(window);
        true.into()
    }
    let mut list: Vec<HWND> = Vec::new();
    let _ = unsafe { EnumWindows(Some(add), LPARAM(&raw mut list as isize)) };
    list
}

/// The place of each display in real pixels, from left to right, and whether it is the main one.
pub fn displays() -> Vec<(HMONITOR, RECT, bool)> {
    extern "system" fn add(display: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
        // SAFETY: `list` is the vector below, which lives until EnumDisplayMonitors returns.
        unsafe { &mut *(list.0 as *mut Vec<HMONITOR>) }.push(display);
        true.into()
    }
    let mut list: Vec<HMONITOR> = Vec::new();
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(add), LPARAM(&raw mut list as isize)) };
    let mut all: Vec<_> = list
        .into_iter()
        .filter_map(|display| {
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let known = unsafe { GetMonitorInfoW(display, &mut info) }.as_bool();
            // The flag 1 is for the main display.
            known.then_some((display, info.rcMonitor, info.dwFlags & 1 != 0))
        })
        .collect();
    all.sort_by_key(|(_, area, _)| (area.left, area.top));
    all
}

/// The number of the display that shows this window, from 1. Zero when it is on none.
pub fn display_of(window: HWND, all: &[(HMONITOR, RECT, bool)]) -> usize {
    let on = unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST) };
    all.iter().position(|(display, ..)| *display == on).map_or(0, |i| i + 1)
}
