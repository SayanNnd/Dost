//! Keys and the pointer. XTEST gives them to the X server as if they came from the keyboard and the mouse.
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

use super::{hook, native::X, pause};
use crate::{Result, takeover};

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
        0x1B => 0xff1b, // Escape
        0x20 => 0x20,
        0x21 => 0xff55,                                 // Prior
        0x22 => 0xff56,                                 // Next
        0x23 => 0xff57,                                 // End
        0x24 => 0xff50,                                 // Home
        0x25..=0x28 => 0xff51 + u32::from(code - 0x25), // Left, Up, Right, Down
        0x2E => 0xffff,                                 // Delete
        0x30..=0x39 => code.into(),
        0x41..=0x5A => u32::from(code) + 0x20,          // The small letter: Ctrl+A is not Ctrl+Shift+A.
        0x70..=0x7B => 0xffbe + u32::from(code - 0x70), // F1 to F12
        0xAD => 0x1008_ff12,                            // XF86AudioMute
        0xAE => 0x1008_ff11,                            // XF86AudioLowerVolume
        0xAF => 0x1008_ff13,                            // XF86AudioRaiseVolume
        0xB0 => 0x1008_ff17,                            // XF86AudioNext
        0xB1 => 0x1008_ff16,                            // XF86AudioPrev
        0xB3 => 0x1008_ff14,                            // XF86AudioPlay
        _ => return None,
    })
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
struct Keys {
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

    /// The free keys become free again.
    fn give_back(&mut self, x: &X) {
        let empty = vec![0; self.per];
        for code in self.lent.drain(..) {
            let _ = x.conn.change_keyboard_mapping(1, code, self.per as u8, &empty);
        }
        let _ = x.conn.sync();
    }
}

impl X {
    /// Everything that Dost presses goes through here. Keys and buttons go down and up in one call, so nothing stays down.
    fn send(&self, events: &[(u8, u8)]) -> Result<()> {
        takeover::allow()?;
        hook::mine();
        for &(kind, detail) in events {
            self.conn.xtest_fake_input(kind, detail, CURRENT_TIME, NONE, 0, 0, 0).map_err(broken)?;
        }
        self.conn.sync().map_err(broken)
    }

    fn keys(&self, keys: &mut Keys, held: &[u32], sym: u32) -> Result<()> {
        let mut down = held.iter().map(|h| Ok(keys.code(self, *h)?.0)).collect::<Result<Vec<_>>>()?;
        let (code, shift) = keys.code(self, sym)?;
        if shift && !held.contains(&SHIFT) {
            down.push(keys.code(self, SHIFT)?.0);
        }
        let mut events: Vec<_> = down.iter().map(|c| (KEY_PRESS_EVENT, *c)).collect();
        events.extend([(KEY_PRESS_EVENT, code), (KEY_RELEASE_EVENT, code)]);
        events.extend(down.iter().rev().map(|c| (KEY_RELEASE_EVENT, *c)));
        self.send(&events)
    }

    pub fn combo(&self, held: &[u16], code: u16) -> Result<()> {
        let unknown = || "Dost does not know this key.".to_owned();
        let held = held.iter().map(|h| keysym(*h).ok_or_else(unknown)).collect::<Result<Vec<_>>>()?;
        let sym = keysym(code).ok_or_else(unknown)?;
        let mut keys = Keys::read(self)?;
        let done = self.keys(&mut keys, &held, sym);
        pause(30);
        keys.give_back(self);
        done
    }

    pub fn tap(&self, code: u16) -> Result<()> {
        self.combo(&[], code)
    }

    pub fn text(&self, text: &str) -> Result<()> {
        let mut keys = Keys::read(self)?;
        let mut done = Ok(());
        for letter in text.replace("\r\n", "\n").chars() {
            // Shift+Enter makes a new line. Enter alone sends the message in most chat programs.
            done = if letter == '\n' { self.keys(&mut keys, &[SHIFT], RETURN) } else { self.keys(&mut keys, &[], keysym_of(letter)) };
            if done.is_err() {
                break;
            }
            pause(3);
        }
        // The program reads the last keys with the map that has their letters.
        pause(60);
        keys.give_back(self);
        done
    }

    /// Moves the pointer as input, like a mouse.
    fn go(&self, (x, y): (i32, i32)) -> Result<()> {
        takeover::allow()?;
        hook::mine();
        takeover::moved();
        self.conn.xtest_fake_input(MOTION_NOTIFY_EVENT, 0, CURRENT_TIME, self.root, x as i16, y as i16, 0).map_err(broken)?;
        self.conn.sync().map_err(broken)?;
        takeover::moved();
        pause(30);
        Ok(())
    }

    pub fn click(&self, at: (i32, i32), twice: bool) -> Result<()> {
        self.go(at)?;
        for _ in 0..if twice { 2 } else { 1 } {
            self.send(&[(BUTTON_PRESS_EVENT, 1), (BUTTON_RELEASE_EVENT, 1)])?;
        }
        pause(60);
        Ok(())
    }

    pub fn wheel(&self, at: (i32, i32), steps: i32) -> Result<()> {
        self.go(at)?;
        let button = if steps > 0 { 4 } else { 5 }; // 4 scrolls up.
        for _ in 0..steps.abs() {
            self.send(&[(BUTTON_PRESS_EVENT, button), (BUTTON_RELEASE_EVENT, button)])?;
            pause(20);
        }
        pause(150);
        Ok(())
    }

    pub fn activate(&self, window: Window) -> Result<()> {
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
