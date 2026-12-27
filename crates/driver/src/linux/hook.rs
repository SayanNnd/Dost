//! Hears that the user clicks or presses a key. XInput 2 gives the raw events of every device. Dost's own keys and
//! buttons come from the XTEST devices, so those count only when Dost gave no input just before. It runs only during
//! a task, and it does not look at which key it was. A mouse that only moves is no takeover: Dost has its own cursor.
use std::{
    sync::{
        Arc, LazyLock, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use x11rb::{
    connection::Connection,
    protocol::{
        Event,
        xinput::{ConnectionExt as _, EventMask, XIEventMask},
    },
};

use super::wayland::is_wayland;
use crate::takeover;

/// XIAllDevices and XIAllMasterDevices.
const ALL_DEVICES: u16 = 0;
const ALL_MASTERS: u16 = 1;
/// Dost's input reaches this thread a few milliseconds after Dost gave it.
const OWN_MS: u64 = 300;

/// The listening thread is told to stop through this.
static RUNNING: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);
static LAST_INPUT: AtomicU64 = AtomicU64::new(0);

fn now() -> u64 {
    static START: LazyLock<Instant> = LazyLock::new(Instant::now);
    START.elapsed().as_millis() as u64
}

/// How long ago Dost gave input. On Wayland a new window long after that is the work of the user.
pub fn quiet_ms() -> u64 {
    now() - LAST_INPUT.load(Ordering::Relaxed)
}

/// Dost gives input now: XTEST events in the next moment are its own.
pub fn mine() {
    LAST_INPUT.store(now().max(1), Ordering::Relaxed);
}

pub fn set(on: bool) {
    // Wayland lets no program hear the mouse and the keyboard. See `changed_by_user` for what Dost does there.
    if is_wayland() {
        return;
    }
    let Ok(mut running) = RUNNING.lock() else { return };
    match (on, running.as_ref()) {
        (true, None) => *running = start(),
        (false, Some(stop)) => {
            stop.store(true, Ordering::Relaxed);
            *running = None;
        }
        _ => {}
    }
}

fn start() -> Option<Arc<AtomicBool>> {
    let (conn, screen) = x11rb::connect(None).ok()?;
    let root = conn.setup().roots[screen].root;
    conn.xinput_xi_query_version(2, 2).ok()?.reply().ok()?;
    // Other programs can use XTEST too, and they count, as a remote desktop or a screen keyboard is the user.
    let devices = conn.xinput_xi_query_device(ALL_DEVICES).ok()?.reply().ok()?;
    let xtest: Vec<u16> = devices.infos.iter().filter(|d| String::from_utf8_lossy(&d.name).contains("XTEST")).map(|d| d.deviceid).collect();
    let mask = XIEventMask::RAW_KEY_PRESS | XIEventMask::RAW_BUTTON_PRESS;
    conn.xinput_xi_select_events(root, &[EventMask { deviceid: ALL_MASTERS, mask: vec![mask] }]).ok()?;
    conn.flush().ok()?;
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = stop.clone();
    thread::spawn(move || {
        let own = |source: u16| {
            let last = LAST_INPUT.load(Ordering::Relaxed);
            xtest.contains(&source) && last > 0 && now() < last + OWN_MS
        };
        while !stopped.load(Ordering::Relaxed) {
            while let Ok(Some(event)) = conn.poll_for_event() {
                match event {
                    Event::XinputRawKeyPress(key) if !own(key.sourceid) => takeover::key(),
                    // The wheel is a button too.
                    Event::XinputRawButtonPress(press) if !own(press.sourceid) => takeover::click(),
                    _ => {}
                }
            }
            thread::sleep(Duration::from_millis(20));
        }
    });
    Some(stop)
}
