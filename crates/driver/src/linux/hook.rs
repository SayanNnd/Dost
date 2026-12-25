//! Hears that the user moves the mouse or presses a key. XInput 2 gives the raw events of every device. Dost's own
//! keys and pointer come from the XTEST devices, so those count only when Dost gave no input just before. It runs
//! only during a task, and it does not look at which key it was.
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
        xproto::ConnectionExt as _,
    },
};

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

/// Dost gives input now: XTEST events in the next moment are its own.
pub fn mine() {
    LAST_INPUT.store(now().max(1), Ordering::Relaxed);
}

pub fn set(on: bool) {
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
    let mask = XIEventMask::RAW_KEY_PRESS | XIEventMask::RAW_BUTTON_PRESS | XIEventMask::RAW_MOTION;
    conn.xinput_xi_select_events(root, &[EventMask { deviceid: ALL_MASTERS, mask: vec![mask] }]).ok()?;
    conn.flush().ok()?;
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = stop.clone();
    thread::spawn(move || {
        let own = |source: u16| {
            let last = LAST_INPUT.load(Ordering::Relaxed);
            xtest.contains(&source) && last > 0 && now() < last + OWN_MS
        };
        let mut asked = 0;
        while !stopped.load(Ordering::Relaxed) {
            while let Ok(Some(event)) = conn.poll_for_event() {
                let (source, button) = match event {
                    Event::XinputRawKeyPress(key) => {
                        if !own(key.sourceid) {
                            takeover::key();
                        }
                        continue;
                    }
                    Event::XinputRawButtonPress(press) => (press.sourceid, true),
                    Event::XinputRawMotion(motion) => (motion.sourceid, false),
                    _ => continue,
                };
                // Raw events have no place on the screen, so ask for it, but not for every small move.
                if own(source) || !button && now() < asked + 30 {
                    continue;
                }
                asked = now();
                if let Some(pointer) = conn.query_pointer(root).ok().and_then(|c| c.reply().ok()) {
                    takeover::mouse((pointer.root_x.into(), pointer.root_y.into()), button);
                }
            }
            thread::sleep(Duration::from_millis(20));
        }
    });
    Some(stop)
}
