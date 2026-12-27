//! What a Wayland desktop lets a program do after the user agreed: use the mouse and the keyboard, hear a shortcut and take
//! a picture. The portal of the desktop (`org.freedesktop.portal.*` on D-Bus) shows the questions, so nothing here can skip them.
use std::{
    collections::HashMap,
    fs::File,
    io::{Read, Write},
    os::{fd, unix::fs::OpenOptionsExt},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

use zbus::{
    MatchRule,
    blocking::{Connection, MessageIterator},
    export::serde::Serialize,
    message::Type,
    zvariant::{DynamicType, OwnedFd, OwnedObjectPath, OwnedValue, Value},
};

use super::native::Area;
use crate::Result;

const BUS: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const REMOTE: &str = "org.freedesktop.portal.RemoteDesktop";
const SCREENS: &str = "org.freedesktop.portal.ScreenCast";
const CLIPBOARD: &str = "org.freedesktop.portal.Clipboard";
const SHORTCUTS: &str = "org.freedesktop.portal.GlobalShortcuts";

const REFUSED: &str = "The user did not let Dost use the mouse and the keyboard. Tell the user: Dost needs both, and one display to know its places.";
const TEXTS: [&str; 3] = ["text/plain;charset=utf-8", "text/plain", "UTF8_STRING"];

type Options<'a> = HashMap<&'a str, Value<'a>>;
type Results = HashMap<String, OwnedValue>;

fn failed(error: impl std::fmt::Display) -> String {
    format!("The desktop did not let Dost do this: {error}")
}

/// Each request has a name of its own, so that its answer finds it.
fn token() -> String {
    static NEXT: AtomicU32 = AtomicU32::new(1);
    format!("dost_{}_{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed))
}

fn signals(conn: &Connection, interface: &str, member: &str, path: &str) -> zbus::Result<MessageIterator> {
    let rule = MatchRule::builder().msg_type(Type::Signal).interface(interface)?.member(member)?.path(path)?.build();
    MessageIterator::for_match_rule(rule, conn, Some(16))
}

/// The portal answers a request with a signal, after the user decided. `body` must have `token` in its options.
fn request(conn: &Connection, interface: &str, method: &str, token: &str, body: &(impl Serialize + DynamicType)) -> Result<Results> {
    let sender = conn.unique_name().map(|name| name.as_str().trim_start_matches(':').replace('.', "_")).unwrap_or_default();
    let path = format!("{PATH}/request/{sender}/{token}");
    let mut answers = signals(conn, "org.freedesktop.portal.Request", "Response", &path).map_err(failed)?;
    conn.call_method(Some(BUS), PATH, Some(interface), method, body).map_err(failed)?;
    let answer = answers.next().ok_or_else(|| failed("no answer"))?.map_err(failed)?;
    let body = answer.body();
    let (code, results): (u32, Results) = body.deserialize().map_err(failed)?;
    if code == 0 { Ok(results) } else { Err(REFUSED.into()) }
}

fn session(conn: &Connection, interface: &str) -> Result<OwnedObjectPath> {
    let (name, own) = (token(), token());
    let options = Options::from([("handle_token", name.as_str().into()), ("session_handle_token", own.as_str().into())]);
    let mut results = request(conn, interface, "CreateSession", &name, &(options,))?;
    let handle = results.remove("session_handle").and_then(|handle| String::try_from(handle).ok()).ok_or_else(|| failed("no session"))?;
    OwnedObjectPath::try_from(handle).map_err(failed)
}

/// With this the desktop does not ask again. It is good for one time, and each start gives a new one.
fn token_file() -> Option<PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| std::env::home_dir().map(|home| home.join(".config")))?;
    Some(config.join("Dost/wayland-permission"))
}

/// The permission to use the mouse and the keyboard. It ends with this process, or when the user takes it back.
pub struct Remote {
    conn: Connection,
    session: OwnedObjectPath,
    /// The displays that the user shares: the number of the stream and the place.
    screens: Vec<(u32, Area)>,
    /// The text that Dost has in the clipboard now. None when the desktop does not let it.
    copied: Option<Arc<Mutex<String>>>,
}

impl Remote {
    /// Waits for the user, so this belongs on a thread of its own.
    pub fn open() -> Result<Self> {
        let conn = Connection::session().map_err(failed)?;
        let session = session(&conn, REMOTE)?;
        let file = token_file();
        let saved = file.as_ref().and_then(|file| std::fs::read_to_string(file).ok()).unwrap_or_default();

        let name = token();
        // The keyboard is 1 and the mouse is 2. The permission stays until the user takes it back.
        let mut options = Options::from([("handle_token", name.as_str().into()), ("types", 3_u32.into()), ("persist_mode", 2_u32.into())]);
        if !saved.is_empty() {
            options.insert("restore_token", saved.as_str().into());
        }
        request(&conn, REMOTE, "SelectDevices", &name, &(&session, options))?;
        // Places on the screen exist only together with a display. Dost does not open the picture of it.
        let name = token();
        let options = Options::from([("handle_token", name.as_str().into()), ("types", 1_u32.into()), ("multiple", true.into())]);
        request(&conn, SCREENS, "SelectSources", &name, &(&session, options))?;
        let _ = conn.call_method(Some(BUS), PATH, Some(CLIPBOARD), "RequestClipboard", &(&session, Options::new()));
        let wanted = signals(&conn, CLIPBOARD, "SelectionTransfer", PATH).map_err(failed)?;

        let name = token();
        let mut results = request(&conn, REMOTE, "Start", &name, &(&session, "", Options::from([("handle_token", name.as_str().into())])))?;
        let devices = results.remove("devices").and_then(|devices| u32::try_from(devices).ok()).unwrap_or(0);
        if devices & 3 != 3 {
            return Err(REFUSED.into());
        }
        if let (Some(file), Some(new)) = (file, results.remove("restore_token").and_then(|new| String::try_from(new).ok())) {
            let _ = file.parent().map(std::fs::create_dir_all);
            let opened = File::options().write(true).create(true).truncate(true).mode(0o600).open(file);
            let _ = opened.and_then(|mut file| file.write_all(new.as_bytes()));
        }
        let streams = results.remove("streams").and_then(|streams| Vec::<(u32, Results)>::try_from(streams).ok()).unwrap_or_default();
        let pair = |facts: &mut Results, key: &str| facts.remove(key).and_then(|pair| <(i32, i32)>::try_from(pair).ok());
        let screens = streams.into_iter().map(|(number, mut facts)| {
            let (x, y) = pair(&mut facts, "position").unwrap_or_default();
            let (width, height) = pair(&mut facts, "size").unwrap_or((16_384, 16_384));
            (number, (x, y, width, height))
        });
        let screens = screens.collect();
        let copies = results.remove("clipboard_enabled").and_then(|on| bool::try_from(on).ok()).unwrap_or(false);
        let copied = copies.then(|| give_copies(conn.clone(), session.clone(), wanted));
        Ok(Self { conn, session, screens, copied })
    }

    fn tell(&self, interface: &str, method: &str, body: &(impl Serialize + DynamicType)) -> Result<()> {
        self.conn.call_method(Some(BUS), PATH, Some(interface), method, body).map(drop).map_err(failed)
    }

    /// Is the permission still there?
    pub fn lives(&self) -> bool {
        self.tell(REMOTE, "NotifyPointerMotion", &(&self.session, Options::new(), 0.0_f64, 0.0_f64)).is_ok()
    }

    /// A key by its X name.
    pub fn key(&self, sym: u32, down: bool) -> Result<()> {
        self.tell(REMOTE, "NotifyKeyboardKeysym", &(&self.session, Options::new(), sym as i32, u32::from(down)))
    }

    /// A button by its number in the Linux kernel.
    pub fn button(&self, number: i32, down: bool) -> Result<()> {
        self.tell(REMOTE, "NotifyPointerButton", &(&self.session, Options::new(), number, u32::from(down)))
    }

    /// Down and right are above zero.
    pub fn wheel(&self, steps: i32, sideways: bool) -> Result<()> {
        self.tell(REMOTE, "NotifyPointerAxisDiscrete", &(&self.session, Options::new(), u32::from(sideways), steps))
    }

    pub fn move_by(&self, x: i32, y: i32) -> Result<()> {
        self.tell(REMOTE, "NotifyPointerMotion", &(&self.session, Options::new(), f64::from(x), f64::from(y)))
    }

    pub fn move_to(&self, (x, y): (i32, i32)) -> Result<()> {
        let holds = |(left, top, width, height): Area| (left..left + width).contains(&x) && (top..top + height).contains(&y);
        let (number, (left, top, ..)) =
            self.screens.iter().copied().find(|(_, area)| holds(*area)).ok_or("The user did not share this display with Dost, so Dost cannot click there.")?;
        self.tell(REMOTE, "NotifyPointerMotionAbsolute", &(&self.session, Options::new(), number, f64::from(x - left), f64::from(y - top)))
    }

    /// Puts a text in the clipboard. False when the desktop does not let Dost.
    pub fn copy(&self, text: &str) -> bool {
        let Some(copied) = &self.copied else { return false };
        if let Ok(mut now) = copied.lock() {
            text.clone_into(&mut now);
        }
        self.tell(CLIPBOARD, "SetSelection", &(&self.session, Options::from([("mime_types", Value::from(TEXTS.to_vec()))]))).is_ok()
    }

    /// The text that is in the clipboard. None for a picture, or when there is nothing.
    pub fn copied(&self) -> Option<String> {
        self.copied.as_ref()?;
        let answer = self.conn.call_method(Some(BUS), PATH, Some(CLIPBOARD), "SelectionRead", &(&self.session, TEXTS[0])).ok()?;
        let pipe: OwnedFd = answer.body().deserialize().ok()?;
        // The program that has the text can be slow.
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            let mut text = String::new();
            let read = File::from(fd::OwnedFd::from(pipe)).read_to_string(&mut text);
            let _ = sender.send(read.ok().map(|_| text));
        });
        receiver.recv_timeout(Duration::from_millis(700)).ok()?.filter(|text| !text.is_empty())
    }
}

/// A program that pastes asks for the text then. This thread gives it.
fn give_copies(conn: Connection, session: OwnedObjectPath, wanted: MessageIterator) -> Arc<Mutex<String>> {
    let copied = Arc::new(Mutex::new(String::new()));
    let text = copied.clone();
    thread::spawn(move || {
        for message in wanted.flatten() {
            let body = message.body();
            let Ok((_, _, number)) = body.deserialize::<(OwnedObjectPath, String, u32)>() else { continue };
            let text = text.lock().map(|text| text.clone()).unwrap_or_default();
            let pipe = conn.call_method(Some(BUS), PATH, Some(CLIPBOARD), "SelectionWrite", &(&session, number));
            let pipe = pipe.ok().and_then(|answer| answer.body().deserialize::<OwnedFd>().ok());
            let done = pipe.is_some_and(|pipe| File::from(fd::OwnedFd::from(pipe)).write_all(text.as_bytes()).is_ok());
            let _ = conn.call_method(Some(BUS), PATH, Some(CLIPBOARD), "SelectionWriteDone", &(&session, number, done));
        }
    });
    copied
}

/// A picture of all displays together, as a PNG file. The desktop asks the user the first time.
pub fn picture() -> Result<Vec<u8>> {
    let conn = Connection::session().map_err(failed)?;
    let name = token();
    let options = Options::from([("handle_token", name.as_str().into()), ("interactive", false.into())]);
    let mut results = request(&conn, "org.freedesktop.portal.Screenshot", "Screenshot", &name, &("", options))?;
    let address = results.remove("uri").and_then(|uri| String::try_from(uri).ok()).ok_or_else(|| failed("no picture"))?;
    let file = PathBuf::from(plain(address.strip_prefix("file://").unwrap_or(&address)));
    let picture = std::fs::read(&file).map_err(failed);
    // The desktop puts it with the pictures of the user, and it is not theirs.
    let _ = std::fs::remove_file(file);
    picture
}

/// The path in an address: %20 is a space.
fn plain(address: &str) -> String {
    let mut bytes = Vec::new();
    let mut rest = address.as_bytes();
    while let [first, more @ ..] = rest {
        let code = more.get(..2).filter(|_| *first == b'%').and_then(|two| std::str::from_utf8(two).ok()).and_then(|two| u8::from_str_radix(two, 16).ok());
        bytes.push(code.unwrap_or(*first));
        rest = if code.is_some() { &more[2..] } else { more };
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Asks the desktop for shortcuts: a name, what it does, and the keys as the portal writes them, such as "CTRL+SHIFT+space".
/// The user can choose other keys. Calls back with the name, and true when the keys go down. It returns only when that is over.
pub fn hear_shortcuts(shortcuts: &[(&str, &str, &str)], heard: impl Fn(&str, bool)) -> Result<()> {
    let conn = Connection::session().map_err(failed)?;
    let session = session(&conn, SHORTCUTS)?;
    let rule = MatchRule::builder().msg_type(Type::Signal).interface(SHORTCUTS).map_err(failed)?.path(PATH).map_err(failed)?.build();
    let events = MessageIterator::for_match_rule(rule, &conn, Some(16)).map_err(failed)?;
    let name = token();
    let list: Vec<_> =
        shortcuts.iter().map(|(id, what, keys)| (*id, Options::from([("description", (*what).into()), ("preferred_trigger", (*keys).into())]))).collect();
    request(&conn, SHORTCUTS, "BindShortcuts", &name, &(&session, list, "", Options::from([("handle_token", name.as_str().into())])))?;
    for event in events.flatten() {
        let header = event.header();
        let down = match header.member().map(|member| member.as_str()) {
            Some("Activated") => true,
            Some("Deactivated") => false,
            _ => continue,
        };
        let body = event.body();
        if let Ok((_, id, _, _)) = body.deserialize::<(OwnedObjectPath, String, u64, Results)>() {
            heard(&id, down);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_the_path_of_a_picture() {
        assert_eq!(super::plain("/home/asha/Pictures/Screenshot%20of%20%E0%A4%98%E0%A4%B0.png"), "/home/asha/Pictures/Screenshot of घर.png");
        assert_eq!(super::plain("/a/100%/b%2"), "/a/100%/b%2");
    }
}
