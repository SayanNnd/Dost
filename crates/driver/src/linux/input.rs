//! Keys and the pointer. XTEST gives them to the X server as if they came from the keyboard and the mouse. On Wayland the portal of the
//! desktop does it, after the user agreed.
use std::time::{Duration, Instant};

use x11rb::{
    CURRENT_TIME, NONE,
    connection::Connection,
    protocol::{
        xproto::{
            BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT, ClientMessageEvent, ConnectionExt as _, EventMask, KEY_PRESS_EVENT, KEY_RELEASE_EVENT,
            MOTION_NOTIFY_EVENT, Window,
        },
        xtest::ConnectionExt as _,
    },
    wrapper::ConnectionExt as _,
};

use super::{
    hook,
    native::X,
    pause,
    wayland::{Wayland, is_kde},
};
use crate::{
    Result,
    rules::{drag_time, on_the_way},
    takeover,
};

/// A press for this long is a normal click.
const SHORT_MS: u64 = 40;
const LEFT: u8 = 1;
const SHIFT: u32 = 0xffe1;
const RETURN: u32 = 0xff0d;

fn broken(error: impl std::fmt::Display) -> String {
    format!("The X server did not take the input: {error}")
}

/// The X name (keysym) of a key that rules.rs names with its Windows code.
fn keysym(code: u16) -> Option<u32> {
    Some(match code {
        0x08 => 0xff08, // BackSpace
        0x09 => 0xff09, // Tab
        0x0D => RETURN,
        0x10 => SHIFT,
        0x11 => 0xffe3, // Control_L
        0x12 => 0xffe9, // Alt_L
        0x13 => 0xff13, // Pause
        0x14 => 0xffe5, // Caps_Lock
        0x1B => 0xff1b, // Escape
        0x20 => 0x20,
        0x21 => 0xff55,                                 // Prior
        0x22 => 0xff56,                                 // Next
        0x23 => 0xff57,                                 // End
        0x24 => 0xff50,                                 // Home
        0x25..=0x28 => 0xff51 + u32::from(code - 0x25), // Left, Up, Right, Down
        0x2C => 0xff61,                                 // Print
        0x2D => 0xff63,                                 // Insert
        0x2E => 0xffff,                                 // Delete
        0x30..=0x39 => code.into(),
        0x41..=0x5A => u32::from(code) + 0x20,               // The small letter: Ctrl+A is not Ctrl+Shift+A.
        0x5B | 0x5C => 0xffeb + u32::from(code - 0x5B),      // Super_L, Super_R
        0x5D => 0xff67,                                      // Menu
        0x60..=0x69 => 0xffb0 + u32::from(code - 0x60),      // The digits of the number pad
        0x6A => 0xffaa,                                      // KP_Multiply
        0x6B => 0xffab,                                      // KP_Add
        0x6D => 0xffad,                                      // KP_Subtract
        0x6E => 0xffae,                                      // KP_Decimal
        0x6F => 0xffaf,                                      // KP_Divide
        0x70..=0x87 => 0xffbe + u32::from(code - 0x70),      // F1 to F24
        0x90 => 0xff7f,                                      // Num_Lock
        0x91 => 0xff14,                                      // Scroll_Lock
        0xA0..=0xA3 => 0xffe1 + u32::from(code - 0xA0),      // Shift_L, Shift_R, Control_L, Control_R
        0xA4 | 0xA5 => 0xffe9 + u32::from(code - 0xA4),      // Alt_L, Alt_R
        0xA6 | 0xA7 => 0x1008_ff26 + u32::from(code - 0xA6), // XF86Back, XF86Forward
        0xAD => 0x1008_ff12,                                 // XF86AudioMute
        0xAE => 0x1008_ff11,                                 // XF86AudioLowerVolume
        0xAF => 0x1008_ff13,                                 // XF86AudioRaiseVolume
        0xB0 => 0x1008_ff17,                                 // XF86AudioNext
        0xB1 => 0x1008_ff16,                                 // XF86AudioPrev
        0xB3 => 0x1008_ff14,                                 // XF86AudioPlay
        0xBA => 0x3b,                                        // ;
        0xBB => 0x3d,                                        // =
        0xBC => 0x2c,                                        // ,
        0xBD => 0x2d,                                        // -
        0xBE => 0x2e,                                        // .
        0xBF => 0x2f,                                        // /
        0xC0 => 0x60,                                        // `
        0xDB => 0x5b,                                        // [
        0xDC => 0x5c,                                        // The other slash
        0xDD => 0x5d,                                        // ]
        0xDE => 0x27,                                        // '
        _ => return None,
    })
}

/// A letter that every keyboard with English letters has.
fn is_on_keyboard(letter: char) -> bool {
    matches!(letter, ' '..='~' | '\t')
}

/// The X names of keys that go down together, in this order.
fn keysyms(codes: &[u16]) -> Result<Vec<u32>> {
    codes.iter().map(|code| keysym(*code).ok_or_else(|| "Dost does not know this key.".to_owned())).collect()
}

/// The keysym of a letter: Latin-1 has its own numbers, every other letter is Unicode plus 0x01000000.
fn keysym_of(letter: char) -> u32 {
    match u32::from(letter) {
        0x09 => 0xff09,
        code @ (0x20..=0x7E | 0xA0..=0xFF) => code,
        code => 0x0100_0000 + code,
    }
}

/// The keyboard map of the X server. A letter that no key has goes on a free key until the typing ends.
// shortcut: Caps Lock and a second layout in use change the letters, upgrade to XKB state when users type with them.
pub struct Keys {
    min: u8,
    per: usize,
    syms: Vec<u32>,
    free: Vec<u8>,
    lent: Vec<u8>,
}

impl Keys {
    fn read(x: &X) -> Result<Self> {
        let (min, max) = (x.conn.setup().min_keycode, x.conn.setup().max_keycode);
        let map = x.conn.get_keyboard_mapping(min, max - min + 1).map_err(broken)?.reply().map_err(broken)?;
        let per = usize::from(map.keysyms_per_keycode).max(1);
        let free = (min..=max).rev().filter(|k| map.keysyms.chunks(per).nth(usize::from(k - min)).is_some_and(|s| s.iter().all(|s| *s == 0))).collect();
        Ok(Self { min, per, syms: map.keysyms, free, lent: Vec::new() })
    }

    /// The key for a keysym, and whether Shift goes with it.
    fn find(&self, sym: u32) -> Option<(u8, bool)> {
        let level = |level: usize| self.syms.chunks(self.per).position(|syms| syms.get(level) == Some(&sym)).map(|i| self.min + i as u8);
        level(0).map(|code| (code, false)).or_else(|| level(1).map(|code| (code, true)))
    }

    fn code(&mut self, x: &X, sym: u32) -> Result<(u8, bool)> {
        if let Some(found) = self.find(sym) {
            return Ok(found);
        }
        // The free keys in turn: a program that has not read the last key yet still finds its letter there.
        let code = *self.free.get(self.lent.len() % self.free.len().max(1)).ok_or("The keyboard has no free key for this letter.")?;
        let mut syms = vec![0; self.per];
        syms[..self.per.min(2)].fill(sym);
        x.conn.change_keyboard_mapping(1, code, self.per as u8, &syms).map_err(broken)?;
        x.conn.sync().map_err(broken)?;
        let at = usize::from(code - self.min) * self.per;
        self.syms[at..at + self.per].copy_from_slice(&syms);
        self.lent.push(code);
        pause(10);
        Ok((code, false))
    }

    /// The free keys become free again. The program reads the last keys with the map that has their letters, so this waits first.
    pub fn give_back(&mut self, x: &X) {
        if self.lent.is_empty() {
            return;
        }
        pause(60);
        let empty = vec![0; self.per];
        for code in self.lent.drain(..) {
            let _ = x.conn.change_keyboard_mapping(1, code, self.per as u8, &empty);
        }
        let _ = x.conn.sync();
    }
}

/// What goes down (true) or up.
#[derive(Clone, Copy)]
enum Event {
    /// The number of a key for the X server. On Wayland it is the X name of the key.
    Key(u32, bool),
    Button(u8, bool),
}

/// A press of a mouse button.
pub struct Press<'a> {
    pub button: &'a str,
    /// Keys such as Ctrl that stay down during the press.
    pub keys: &'a [u16],
    pub ms: u64,
    pub times: u32,
}

/// The number that X gives a button of the mouse. 4 to 7 are the wheel.
fn button(name: &str) -> Result<u8> {
    Ok(match name {
        "" | "left" => LEFT,
        "middle" => 2,
        "right" => 3,
        // The two buttons on the side.
        "back" => 8,
        "forward" => 9,
        _ => return Err(format!("There is no mouse button \"{name}\". Use left, right, middle, back or forward.")),
    })
}

/// Brings the mouse of the user back to where it was, also after an error or a stop.
struct Borrowed<'a> {
    x: &'a X,
    at: (i32, i32),
}

impl Drop for Borrowed<'_> {
    fn drop(&mut self) {
        // On Wayland nobody knows where it was.
        if self.x.wayland.is_none() {
            let _ = self.x.put_pointer(self.at);
        }
    }
}

impl X {
    /// Without a look at who works now. Only for keys and buttons that go up again, and for the way back of the mouse.
    fn raw(&self, events: &[Event]) -> Result<()> {
        hook::mine();
        if let Some(wayland) = &self.wayland {
            return wayland.use_remote(|remote| {
                events.iter().try_for_each(|event| match *event {
                    Event::Key(sym, down) => remote.key(sym, down),
                    // The wheel: up, down, left and right.
                    Event::Button(button @ 4..=7, down) => {
                        if down {
                            remote.wheel(if button % 2 == 0 { -1 } else { 1 }, button > 5)
                        } else {
                            Ok(())
                        }
                    }
                    // The numbers of the kernel: BTN_LEFT, BTN_MIDDLE, BTN_RIGHT, BTN_SIDE and BTN_EXTRA.
                    Event::Button(button, down) => remote.button(
                        match button {
                            2 => 0x112,
                            3 => 0x111,
                            8 => 0x113,
                            9 => 0x114,
                            _ => 0x110,
                        },
                        down,
                    ),
                })
            });
        }
        for event in events {
            let (kind, detail) = match *event {
                Event::Key(code, down) => (if down { KEY_PRESS_EVENT } else { KEY_RELEASE_EVENT }, code as u8),
                Event::Button(button, down) => (if down { BUTTON_PRESS_EVENT } else { BUTTON_RELEASE_EVENT }, button),
            };
            self.conn.xtest_fake_input(kind, detail, CURRENT_TIME, NONE, 0, 0, 0).map_err(broken)?;
        }
        self.conn.sync().map_err(broken)
    }

    /// Everything that Dost presses goes through here.
    fn send(&self, events: &[Event]) -> Result<()> {
        takeover::allow()?;
        self.raw(events)
    }

    /// Holds keys and buttons for some time. They always go up again, also when the user takes over or stops Dost.
    fn hold(&self, down: &[Event], up: &[Event], ms: u64) -> Result<()> {
        let mut done = self.send(down);
        let end = Instant::now() + Duration::from_millis(ms);
        while done.is_ok() && Instant::now() < end {
            pause(10);
            done = takeover::allow();
        }
        let _ = self.raw(up);
        pause(30);
        done
    }

    pub fn keyboard(&self) -> Result<Keys> {
        Keys::read(self)
    }

    /// The two halves of a press of keys together. The last key gets Shift when it needs it.
    fn chord(&self, keys: &mut Keys, all: &[u32]) -> Result<(Vec<Event>, Vec<Event>)> {
        let halves = |codes: Vec<u32>| {
            let (down, up) = (codes.iter().map(|c| Event::Key(*c, true)), codes.iter().rev().map(|c| Event::Key(*c, false)));
            (down.collect(), up.collect())
        };
        if self.wayland.is_some() {
            return Ok(halves(all.to_vec())); // The desktop finds the keys, also the Shift for a large letter.
        }
        let mut codes = Vec::new();
        for (i, sym) in all.iter().enumerate() {
            let (code, shift) = keys.code(self, *sym)?;
            if shift && i + 1 == all.len() && !all.contains(&SHIFT) {
                codes.push(keys.code(self, SHIFT)?.0.into());
            }
            codes.push(code.into());
        }
        Ok(halves(codes))
    }

    /// Down and up in one call, so nothing stays down.
    fn strike(&self, keys: &mut Keys, all: &[u32]) -> Result<()> {
        let (mut events, up) = self.chord(keys, all)?;
        events.extend(up);
        self.send(&events)
    }

    /// Presses keys together, in this order.
    pub fn press(&self, codes: &[u16], ms: u64) -> Result<()> {
        let all = keysyms(codes)?;
        let mut keys = self.keyboard()?;
        let done = self.chord(&mut keys, &all).and_then(|(down, up)| self.hold(&down, &up, ms));
        keys.give_back(self);
        done
    }

    pub fn combo(&self, held: &[u16], code: u16) -> Result<()> {
        let all = keysyms(&[held, &[code]].concat())?;
        let mut keys = self.keyboard()?;
        let done = self.strike(&mut keys, &all);
        pause(30);
        keys.give_back(self);
        done
    }

    pub fn tap(&self, code: u16) -> Result<()> {
        self.combo(&[], code)
    }

    /// One letter, for a caller that looks at the field between the letters and gives the keys back at the end. Never a new line.
    pub fn letter(&self, keys: &mut Keys, letter: char) -> Result<()> {
        if self.wayland.is_some() && !is_on_keyboard(letter) {
            return Err(format!("Dost cannot type \"{letter}\" with keys on Wayland. The user has to type it."));
        }
        self.strike(keys, &[keysym_of(letter)])?;
        pause(3);
        Ok(())
    }

    pub fn text(&self, text: &str) -> Result<()> {
        self.write(text, false)
    }

    /// Pastes or types. A terminal has other keys to paste.
    pub fn write(&self, text: &str, terminal: bool) -> Result<()> {
        let mut keys = self.keyboard()?;
        let text = text.replace("\r\n", "\n");
        let done = text.split('\n').enumerate().try_for_each(|(i, line)| {
            // Shift+Enter makes a new line. Enter alone sends the message in most chat programs.
            if i > 0 {
                self.strike(&mut keys, &[SHIFT, RETURN])?;
            }
            if self.wayland.is_some() && !line.chars().all(is_on_keyboard) {
                return self.paste(&mut keys, line, terminal);
            }
            line.chars().try_for_each(|letter| self.letter(&mut keys, letter))
        });
        pause(60);
        keys.give_back(self);
        done
    }

    /// Wayland has no free keys for letters such as Hindi, so they go through the clipboard. The text of the user comes back after it.
    fn paste(&self, keys: &mut Keys, text: &str, terminal: bool) -> Result<()> {
        let Some(wayland) = &self.wayland else { return Ok(()) };
        wayland.use_remote(|remote| {
            takeover::allow()?;
            let before = remote.copied();
            if !remote.copy(text) {
                return Err("This desktop does not let Dost use the clipboard, so Dost can type only English letters in this program.".into());
            }
            pause(60);
            let control = 0xffe3;
            let (plain, shifted) = ([control, 0x76], [control, SHIFT, 0x76]);
            self.strike(keys, if terminal { &shifted } else { &plain })?;
            pause(300); // The program asks for the text now.
            if let Some(before) = before {
                remote.copy(&before);
            }
            Ok(())
        })
    }

    /// Shift, Ctrl, Alt and Super. While one is down, a letter can be a command of the program.
    pub fn modifiers_are_up(&self) -> bool {
        if self.wayland.is_some() {
            return true; // Nobody can ask there. The text comes only after the user let go of the shortcut.
        }
        /// Shift, Control, Mod1 (Alt) and Mod4 (Super). Mod2 is Num Lock.
        const HELD: u16 = 1 | 4 | 8 | 64;
        let state = self.conn.query_pointer(self.root).ok().and_then(|c| c.reply().ok());
        state.is_some_and(|state| u16::from(state.mask) & HELD == 0)
    }

    /// Moves the pointer as input, like a mouse.
    fn put_pointer(&self, (x, y): (i32, i32)) -> Result<()> {
        if let Some(wayland) = &self.wayland {
            hook::mine();
            wayland.mouse.set((x, y));
            return wayland.use_remote(|remote| remote.move_to((x, y)));
        }
        self.conn.xtest_fake_input(MOTION_NOTIFY_EVENT, 0, CURRENT_TIME, self.root, x as i16, y as i16, 0).map_err(broken)?;
        self.conn.sync().map_err(broken)
    }

    fn move_to(&self, at: (i32, i32)) -> Result<()> {
        takeover::allow()?;
        self.put_pointer(at)
    }

    fn go(&self, at: (i32, i32)) -> Result<()> {
        self.move_to(at)?;
        pause(30);
        Ok(())
    }

    /// There is only one mouse, so Dost borrows it, and nothing that Dost does may leave it at another place.
    fn borrow(&self) -> Borrowed<'_> {
        Borrowed { x: self, at: self.pointer() }
    }

    pub fn click(&self, at: (i32, i32), press: &Press) -> Result<()> {
        let button = button(press.button)?;
        let held = keysyms(press.keys)?;
        let mut keys = self.keyboard()?;
        let done = self.chord(&mut keys, &held).and_then(|(mut down, key_up)| {
            down.push(Event::Button(button, true));
            let up: Vec<_> = [Event::Button(button, false)].into_iter().chain(key_up).collect();
            let _back = self.borrow();
            self.go(at)?;
            // A program can look where the pointer is when the button goes up, so the pointer stays until then.
            (0..press.times).try_for_each(|_| self.hold(&down, &up, press.ms.max(SHORT_MS)))
        });
        keys.give_back(self);
        pause(30);
        done
    }

    /// Moves the mouse from where it is, as a hand does. A game turns its camera with this.
    pub fn nudge(&self, x: i32, y: i32) -> Result<()> {
        const STEPS: i32 = 12;
        // A game that turns its camera hides the mouse. A mouse that shows is the one of the user, so it goes back.
        let _back = self.pointer_shows().then(|| self.borrow());
        let part = |all: i32, i: i32| all * i / STEPS - all * (i - 1) / STEPS;
        for i in 1..=STEPS {
            takeover::allow()?;
            if let Some(wayland) = &self.wayland {
                hook::mine();
                wayland.use_remote(|remote| remote.move_by(part(x, i), part(y, i)))?;
                pause(12);
                continue;
            }
            // The 1 says that the numbers are a way and not a place.
            self.conn.xtest_fake_input(MOTION_NOTIFY_EVENT, 1, CURRENT_TIME, NONE, part(x, i) as i16, part(y, i) as i16, 0).map_err(broken)?;
            self.conn.sync().map_err(broken)?;
            pause(12);
        }
        Ok(())
    }

    /// Goes there as a hand does: slow, fast, slow. Games look at the way and not only at the end.
    pub fn drag(&self, from: (i32, i32), end: (i32, i32)) -> Result<()> {
        let _back = self.borrow();
        self.go(from)?;
        self.send(&[Event::Button(LEFT, true)])?;
        pause(60);
        let (start, time) = (Instant::now(), drag_time(from, end));
        let moved = loop {
            // The place depends on the clock, so a slow moment makes one longer step and not a later end.
            let part = start.elapsed().as_secs_f64() / time.as_secs_f64();
            let sent = self.move_to(on_the_way(from, end, part));
            if sent.is_err() || part >= 1.0 {
                break sent;
            }
            pause(8);
        };
        pause(80);
        // The button goes up also when the user took over on the way, so nothing stays down.
        let _ = self.raw(&[Event::Button(LEFT, false)]);
        pause(60);
        moved
    }

    /// Draws lines with the left button, as a hand with a pen does. The caller has checked every place.
    pub fn strokes(&self, lines: &[Vec<(i32, i32)>]) -> Result<()> {
        const STEP: f64 = 12.0;
        let _back = self.borrow();
        for line in lines {
            let Some(first) = line.first() else { continue };
            self.go(*first)?;
            self.send(&[Event::Button(LEFT, true)])?;
            pause(30);
            let drawn: Result<()> = line.windows(2).try_for_each(|pair| {
                let [(ax, ay), (bx, by)] = [pair[0], pair[1]].map(|(x, y)| (f64::from(x), f64::from(y)));
                let parts = ((bx - ax).hypot(by - ay) / STEP).ceil().max(1.0) as i32;
                (1..=parts).try_for_each(|i| -> Result<()> {
                    let part = f64::from(i) / f64::from(parts);
                    self.move_to(((ax + (bx - ax) * part).round() as i32, (ay + (by - ay) * part).round() as i32))?;
                    pause(6);
                    Ok(())
                })
            });
            pause(30);
            // The button goes up also after a stop, so nothing stays down.
            let _ = self.raw(&[Event::Button(LEFT, false)]);
            pause(40);
            drawn?;
        }
        Ok(())
    }

    /// Up and right are above zero.
    pub fn wheel(&self, at: (i32, i32), steps: i32, sideways: bool) -> Result<()> {
        let _back = self.borrow();
        self.go(at)?;
        let button = match (sideways, steps > 0) {
            (false, true) => 4,
            (false, false) => 5,
            (true, false) => 6,
            (true, true) => 7,
        };
        for _ in 0..steps.abs() {
            self.send(&[Event::Button(button, true), Event::Button(button, false)])?;
            pause(20);
        }
        pause(150);
        Ok(())
    }

    /// Wayland lets no program bring a window to the front, so Dost does it with the keys of the desktop, as the user does. The window at
    /// place 2 of the list needs two presses, and until then its place does not change.
    fn switch_to(&self, wayland: &Wayland, window: Window) -> Result<()> {
        const MOST: usize = 12;
        if let Some(node) = wayland.node(window) {
            wayland.bus.grab_focus(&node);
            pause(100);
        }
        // Alt+Escape of GNOME goes through windows, and its Alt+Tab through programs.
        let next = if is_kde() { 0xff09 } else { 0xff1b };
        for presses in 1..=(self.windows().len() + 1).min(MOST) {
            if self.front() == window {
                return Ok(());
            }
            let done = (|| -> Result<()> {
                self.send(&[Event::Key(0xffe9, true)])?;
                for _ in 0..presses {
                    pause(50);
                    self.send(&[Event::Key(next, true), Event::Key(next, false)])?;
                }
                pause(120);
                Ok(())
            })();
            let _ = self.raw(&[Event::Key(0xffe9, false)]);
            done?;
            pause(300);
        }
        if self.front() == window { Ok(()) } else { Err("The desktop did not let Dost bring that program to the front. Ask the user to do it.".into()) }
    }

    pub fn activate(&self, window: Window) -> Result<()> {
        if let Some(wayland) = self.wayland.as_ref().filter(|wayland| self.front() != window && wayland.node(window).is_some()) {
            return self.switch_to(wayland, window);
        }
        for _ in 0..5 {
            if self.front() == window {
                return Ok(());
            }
            takeover::allow()?;
            // Source 2 is a pager such as a task bar, which window managers obey. A program that asks for itself can be refused.
            let event = ClientMessageEvent::new(32, window, self.atoms._NET_ACTIVE_WINDOW, [2, CURRENT_TIME, 0, 0, 0]);
            self.conn.send_event(false, self.root, EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY, event).map_err(broken)?;
            self.conn.flush().map_err(broken)?;
            pause(60);
        }
        if self.front() == window { Ok(()) } else { Err("The window manager did not let Dost bring that program to the front.".into()) }
    }
}
