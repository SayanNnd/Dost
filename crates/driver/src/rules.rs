//! The rules that do not depend on a model, and the names that people and models use. No system calls here.
use std::{sync::LazyLock, time::Duration};

use regex_lite::Regex;

use crate::Result;

/// Dost never types here: text plus Enter in a terminal is a command.
const TERMINALS: &[&str] = &[
    "cmd",
    "powershell",
    "pwsh",
    "powershell_ise",
    "windowsterminal",
    "conhost",
    "openconsole",
    "wsl",
    "bash",
    "mintty",
    "wezterm-gui",
    "alacritty",
    "regedit",
    // Linux, by the program file or the class of the window. Terminals that screen readers can read are also known by their role.
    "gnome-terminal",
    "gnome-terminal-server",
    "kgx",
    "gnome-console",
    "ptyxis",
    "konsole",
    "yakuake",
    "xfce4-terminal",
    "mate-terminal",
    "lxterminal",
    "qterminal",
    "terminator",
    "tilix",
    "guake",
    "tilda",
    "sakura",
    "terminology",
    "deepin-terminal",
    "io.elementary.terminal",
    "cool-retro-term",
    "x-terminal-emulator",
    "xterm",
    "uxterm",
    "lxterm",
    "rxvt",
    "urxvt",
    "kitty",
    "foot",
    "footclient",
    "st",
    "wezterm",
    "ghostty",
    // It changes the settings of the system, as regedit does.
    "dconf-editor",
];

pub const PRIVATE: &str = "This is a password, OTP or card field. Dost never fills these. Call wait_for_user, so that the user can type it.";

pub fn is_terminal(app: &str) -> bool {
    TERMINALS.contains(&app.to_lowercase().as_str())
}

/// Before a command the line must be empty, so that Enter runs only what the user saw. The shells of Linux clear it
/// with Ctrl+E and Ctrl+U, and the others with Escape.
pub fn is_linux_shell(app: &str, title: &str) -> bool {
    let (app, title) = (app.to_lowercase(), title.to_lowercase());
    ["bash", "wsl", "mintty"].contains(&app.as_str()) || ["ubuntu", "debian", "bash", "wsl", "mingw", "@"].iter().any(|w| title.contains(w))
}

/// The names of fields that only the user may fill, in small letters. A word of an Indian script can have an ending, but "footprint" has "otp" in it, so
/// the short Latin ones stand alone. extension/page/page.js has the same lists, and a test compares them.
#[rustfmt::skip]
pub const PRIVATE_NAMES: [&str; 13] = [
    "pass ?(?:word|code|phrase|key|wd)",
    "(?:^|[^a-z])(?:[mte]?otp|cvv|cvc|cvn|pwd|[mt] ?pin|(?:upi|atm|card|login|transaction|security|secret) ?pin|card ?(?:no|num|number)|digit code)(?:code)?(?:$|[^a-z])",
    "(?:^|[^a-z])(?:one ?time|security|verification|authentication|auth|login|sms|secret|two factor|2fa|backup|recovery) ?(?:pass|pin|code|key)s?(?:$|[^a-z])",
    "ओ ?टी ?पी|ओटिपी|पास ?वर्ड|पास ?कोड|सीवीवी|एम ?पिन|टी ?पिन|(?:यूपीआई|एटीएम|कार्ड|लॉगिन|गुप्त) पिन",
    "(?:सत्यापन|सुरक्षा|वेरिफिकेशन|सिक्योरिटी|लॉगिन|गुप्त|पडताळणी) कोड|कार्ड (?:नंबर|नम्बर|संख्या|क्रमांक)",
    "ও ?টি ?পি|পাসও.{2,3}র্ড|পাস ?কোড|সিভিভি|(?:যাচাইকরণ|নিরাপত্তা|ভেরিফিকেশন) কোড|কার্ড (?:নম্বর|নাম্বার)",
    "ஓ ?டி ?பி|ஒ ?டி ?பி|கடவுச் ?சொல்|பாஸ்வேர்ட்|சிவிவி|(?:யுபிஐ|ஏடிஎம்|அட்டை) பின்|(?:சரிபார்ப்பு|பாதுகாப்பு)(?:க்)? குறியீடு|(?:அட்டை|கார்டு) எண்",
    "ఓ ?టీ ?పీ|ఓటిపి|ఒటిపి|పాస్ ?వర్డ్|పాస్ ?కోడ్|సీవీవీ|(?:ధృవీకరణ|ధ్రువీకరణ|భద్రతా|వెరిఫికేషన్) కోడ్|కార్డ్ (?:నంబర్|నెంబర్|సంఖ్య)",
    "[ಒಓ] ?ಟಿ ?ಪಿ|ಪಾಸ್ ?ವರ್ಡ್|ಗುಪ್ತಪದ|ಸಿವಿವಿ|(?:ಪರಿಶೀಲನಾ|ಪರಿಶೀಲನೆ|ಭದ್ರತಾ) ಕೋಡ್|ಕಾರ್ಡ್ (?:ಸಂಖ್ಯೆ|ನಂಬರ್)",
    "ഒ ?ടി ?പി|ഒറ്റിപി|പാസ് ?വേ(?:ഡ്|ർഡ്|ര്ഡ്)|രഹസ്യവാക്ക്|അടയാളവാക്ക്|സിവിവി|(?:സ്ഥിരീകരണ|പരിശോധനാ|സുരക്ഷാ) കോഡ്|കാർഡ് നമ്പർ",
    "ઓ ?ટી ?પી|પાસ ?વર્ડ|પાસ ?કોડ|સીવીવી|(?:ચકાસણી|સુરક્ષા|વેરિફિકેશન) કોડ|કાર્ડ નંબર",
    "ਓ ?ਟੀ ?ਪੀ|ਪਾਸ ?ਵਰਡ|ਸੀਵੀਵੀ|(?:ਪੁਸ਼ਟੀਕਰਨ|ਤਸਦੀਕ|ਸੁਰੱਖਿਆ) ਕੋਡ|ਕਾਰਡ ਨੰਬਰ",
    "ଓ ?ଟି ?ପି|ପାସ ?ୱା?ର୍ଡ|(?:ଯାଞ୍ଚ|ସୁରକ୍ଷା) କୋଡ୍|କାର୍ଡ ନମ୍ବର",
];
/// A PIN alone is private.
pub const PIN: &str = "(?:^|[^a-z])pin(?:$|[^a-z])|(?:^|[ -@])(?:पिन|পিন|పిన్|ಪಿನ್|പിൻ|પિન|ਪਿੰ?ਨ|ପିନ୍?)(?:$|[ -@])";
/// A PIN with one of these is the number of a post office.
#[rustfmt::skip]
pub const POSTAL: &str = "pin ?code|postal|zip|पिन ?कोड|পিন ?কোড|పిన్ ?కోడ్|ಪಿನ್ ?ಕೋಡ್|പിൻ ?കോഡ്|પિન ?કોડ|ਪਿੰ?ਨ ?ਕੋਡ|ପିନ୍? ?କୋଡ୍?";
/// The same, but only in the name that the user sees. An id has such words by chance: "ContentArea_txtPin", "electricity-login".
pub const PLACE: &str = "(?:^|[^a-z])(?:post office|area|address|city|district|village|delivery)(?:$|[^a-z])|डाक";

/// Names and ids are written in many ways: "login_password-field", "loginOtp", "ENTER  PIN", or with a joiner that nobody sees.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last = ' ';
    for c in text.chars().filter(|c| !matches!(c, '\u{200c}' | '\u{200d}')) {
        let gap = c.is_whitespace() || matches!(c, '_' | '-');
        if (gap || c.is_ascii_uppercase() && last.is_ascii_lowercase()) && !out.ends_with(' ') {
            out.push(' ');
        }
        if !gap {
            out.extend(c.to_lowercase());
        }
        last = c;
    }
    out
}

pub fn is_secret_name(name: &str, id: &str) -> bool {
    static SECRET: LazyLock<Regex> = LazyLock::new(|| Regex::new(&PRIVATE_NAMES.join("|")).unwrap());
    static A_PIN: LazyLock<Regex> = LazyLock::new(|| Regex::new(PIN).unwrap());
    static POST: LazyLock<Regex> = LazyLock::new(|| Regex::new(POSTAL).unwrap());
    static IN_A_PLACE: LazyLock<Regex> = LazyLock::new(|| Regex::new(PLACE).unwrap());
    let all = plain(&format!("{name} {id}"));
    SECRET.is_match(&all) || A_PIN.is_match(&all) && !POST.is_match(&all) && !IN_A_PLACE.is_match(&plain(name))
}

/// The name of an item for a view and for a question. A quote in it could end the name early, and the page would write the rest of the line.
pub fn as_name(name: &str, n: usize) -> String {
    cut(name.replace('"', "'"), n)
}

/// A text of the window for a view. Only a real item starts with a number in brackets, so a text such as `[9] textbox "To" value="..."` loses them.
pub fn as_text(text: String, n: usize) -> String {
    let is_number = |number: &str| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit());
    let marked = text.strip_prefix('[').and_then(|rest| rest.split_once(']')).filter(|(number, _)| is_number(number));
    let text = marked.map(|(number, rest)| format!("({number}){rest}")).unwrap_or(text);
    cut(text, n)
}

pub fn is_browser(app: &str) -> bool {
    let app = app.to_lowercase();
    ["chrome", "edge", "brave", "opera", "firefox", "vivaldi"].iter().any(|b| app.contains(b))
}

/// One space between words, none around them.
pub fn squash(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for word in text.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    out
}

pub fn cut(text: String, n: usize) -> String {
    match text.char_indices().nth(n) {
        None => text,
        Some(_) => text.chars().take(n - 1).chain(['…']).collect(),
    }
}

/// How well the name of an installed program fits what the user asked for. 0 means not at all.
pub fn score(name: &str, wanted: &str) -> i32 {
    let (a, b) = (squash(name).to_lowercase(), squash(wanted).to_lowercase());
    let (long, short) = (a.chars().count() as i32, b.chars().count());
    if short < 2 || a.contains("uninstall") {
        0
    } else if a == b {
        1000
    } else if a.starts_with(&format!("{b} ")) {
        800 - long
    } else if format!(" {a} ").contains(&format!(" {b} ")) {
        600 - long
    } else if a.starts_with(&b) {
        400 - long
    } else if short >= 4 && a.contains(&b) {
        200 - long
    } else {
        0
    }
}

pub const CTRL: u16 = 0x11;
pub const SHIFT: u16 = 0x10;
pub const ALT: u16 = 0x12;
pub const ENTER: u16 = 0x0D;

pub const WIN: u16 = 0x5B;
pub const F10: u16 = 0x79;
/// The key that opens the menu of the right mouse button.
pub const APPS: u16 = 0x5D;

fn key(name: &str) -> Option<u16> {
    // "caps lock", "Caps_Lock" and "caps-lock" are the same key. A key that is only a sign keeps it.
    let plain: String = if name.chars().count() > 1 { name.chars().filter(|c| !matches!(c, ' ' | '_' | '-')).collect() } else { name.to_owned() };
    Some(match plain.as_str() {
        "ctrl" | "control" => CTRL,
        "shift" => SHIFT,
        "alt" => ALT,
        "win" | "windows" | "super" | "meta" | "leftwin" => WIN,
        "rightwin" => 0x5C,
        "leftshift" | "lshift" => 0xA0,
        "rightshift" | "rshift" => 0xA1,
        "leftctrl" | "lctrl" => 0xA2,
        "rightctrl" | "rctrl" => 0xA3,
        "leftalt" | "lalt" => 0xA4,
        "rightalt" | "ralt" | "altgr" => 0xA5,
        "enter" | "return" | "numpadenter" => ENTER,
        "escape" | "esc" => 0x1B,
        "tab" => 0x09,
        "space" | "spacebar" => 0x20,
        "backspace" => 0x08,
        "delete" | "del" => 0x2E,
        "insert" | "ins" => 0x2D,
        "home" => 0x24,
        "end" => 0x23,
        "pageup" | "pgup" => 0x21,
        "pagedown" | "pgdn" | "pgdown" => 0x22,
        "left" | "arrowleft" | "leftarrow" => 0x25,
        "up" | "arrowup" | "uparrow" => 0x26,
        "right" | "arrowright" | "rightarrow" => 0x27,
        "down" | "arrowdown" | "downarrow" => 0x28,
        "capslock" | "caps" => 0x14,
        "numlock" => 0x90,
        "scrolllock" => 0x91,
        "pause" | "break" => 0x13,
        "printscreen" | "prtsc" | "prtscn" => 0x2C,
        "menu" | "apps" | "contextmenu" => APPS,
        "multiply" | "numpadmultiply" => 0x6A,
        "add" | "numpadadd" => 0x6B,
        "subtract" | "numpadsubtract" => 0x6D,
        "decimal" | "numpaddecimal" => 0x6E,
        "divide" | "numpaddivide" => 0x6F,
        "browserback" => 0xA6,
        "browserforward" => 0xA7,
        "volumemute" | "mute" => 0xAD,
        "volumedown" => 0xAE,
        "volumeup" => 0xAF,
        "nexttrack" => 0xB0,
        "previoustrack" => 0xB1,
        "playpause" => 0xB3,
        ";" | "semicolon" => 0xBA,
        "=" | "equals" | "plus" => 0xBB,
        "," | "comma" => 0xBC,
        "-" | "minus" => 0xBD,
        "." | "period" | "dot" => 0xBE,
        "/" | "slash" => 0xBF,
        "`" | "backtick" | "grave" => 0xC0,
        "[" => 0xDB,
        "\\" | "backslash" => 0xDC,
        "]" => 0xDD,
        "'" | "quote" => 0xDE,
        plain => match plain.as_bytes() {
            [c @ (b'a'..=b'z' | b'0'..=b'9')] => c.to_ascii_uppercase().into(),
            [b'n', b'u', b'm', b'p', b'a', b'd', c @ b'0'..=b'9'] => 0x60 + u16::from(c - b'0'),
            [b'f', number @ ..] if !number.is_empty() => {
                let n: u16 = std::str::from_utf8(number).ok()?.parse().ok().filter(|n| (1..=24).contains(n))?;
                0x6F + n
            }
            _ => return None,
        },
    })
}

/// "ctrl+s" as the codes of the keys to hold and of the key to press. In a game "w+space" holds W.
pub fn parse_keys(keys: &str) -> Result<(Vec<u16>, u16)> {
    let mut lower = keys.trim().to_lowercase();
    if lower == "+" || lower.ends_with("++") {
        lower.replace_range(lower.len() - 1.., "plus"); // The last one is the key and not the sign between two keys.
    }
    if lower.contains("mouse") {
        return Err("That is a button of the mouse. Use the mouse tool, or click with a button.".into());
    }
    let code = |name: &str| {
        key(name).ok_or_else(|| {
            format!("Dost does not know the key \"{name}\". Use names such as enter, escape, capslock, win, f5, or ctrl+shift+s. For text use type.")
        })
    };
    let mut held = lower.split('+').map(|k| code(k.trim())).collect::<Result<Vec<_>>>()?;
    let last = held.pop().unwrap_or_default();
    if held.len() > 4 {
        return Err("At most five keys at the same time.".into());
    }
    let has = |all: &[u16]| all.iter().any(|k| held.contains(k));
    // Text in the Run box is a command, as in a terminal.
    if has(&[WIN, 0x5C]) && matches!(last, 0x52 | 0x58) {
        return Err("Dost does not open the command box of Windows. Use open_app for a program.".into());
    }
    if has(&[CTRL, 0xA2, 0xA3]) && has(&[ALT, 0xA4, 0xA5]) && last == 0x2E {
        return Err("Windows lets only the user press Ctrl+Alt+Delete. Call wait_for_user.".into());
    }
    Ok((held, last))
}

/// Does this write a letter, a digit or a sign in a field?
pub fn writes(held: &[u16], key: u16) -> bool {
    let shortcut = held.iter().any(|k| [CTRL, ALT, WIN, 0x5C, 0xA2, 0xA3, 0xA4].contains(k));
    !shortcut && matches!(key, 0x20 | 0x30..=0x39 | 0x41..=0x5A | 0x60..=0x6F | 0xBA..=0xC0 | 0xDB..=0xDE)
}

/// How long and how often a key or a button goes down. The app waits only 20 seconds for an answer.
pub fn how_long(hold_ms: i32, times: i32) -> Result<(u64, u32)> {
    // Games look at the keys only some times in each second, so a very short press can get lost.
    let (hold, times) = (hold_ms.clamp(40, 10_000) as u64, times.clamp(1, 100) as u32);
    if (hold + 40) * u64::from(times) > 12_000 {
        Err("That takes too long for one step. Hold it for less time, or press it less often.".into())
    } else {
        Ok((hold, times))
    }
}

/// A place for `SendInput`, which counts the whole desktop from 0 to 65535. `at` starts at the left or top edge of all displays together, so it is
/// never below zero, also for a display left of the main one. The half pixel makes Windows round to this pixel and not to the one before.
pub fn on_desk(at: i32, size: i32) -> i32 {
    ((f64::from(at) + 0.5) * 65536.0 / f64::from(size.max(1))) as i32
}

/// How long a drag takes: longer for a longer way, with a limit.
pub fn drag_time(from: (i32, i32), to: (i32, i32)) -> Duration {
    let far = f64::from(to.0 - from.0).hypot(f64::from(to.1 - from.1));
    Duration::from_millis((240.0 + 240.0 * (far / 1600.0).min(1.0).sqrt()) as u64)
}

/// Where the mouse is after this part of a drag, from 0 to 1. The speed is zero at both ends, and the end is exact.
pub fn on_the_way(from: (i32, i32), to: (i32, i32), part: f64) -> (i32, i32) {
    let t = part.clamp(0.0, 1.0);
    let way = t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let between = |a: i32, b: i32| (f64::from(a) + f64::from(b - a) * way).round() as i32;
    (between(from.0, to.0), between(from.1, to.1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_private_fields_and_terminals() {
        let fields: serde_json::Value = serde_json::from_str(include_str!("../tests/private-fields.json")).unwrap();
        let all = |key: &str| fields[key].as_array().unwrap().iter().map(|name| name.as_str().unwrap().to_owned()).collect::<Vec<_>>();
        for name in all("private") {
            assert!(is_secret_name(&name, ""), "{name}");
        }
        for name in all("open") {
            assert!(!is_secret_name(&name, ""), "{name}");
        }
        assert!(is_secret_name("", "login_password-field") && is_secret_name("", "loginOtp") && is_secret_name("PIN", "pin1"));
        assert!(!is_secret_name("PIN", "postal-code") && !is_secret_name("Enter 6 digit pincode", "pin"));
        for id in ["ctl00$ContentArea$txtPin", "textarea-1", "electricity-login", "address-pin"] {
            assert!(is_secret_name("Enter PIN", id), "{id}");
        }
        assert!(!is_secret_name("Area PIN", "x") && !is_secret_name("PIN of your city", "x"));
        assert!(is_terminal("WindowsTerminal") && is_terminal("PowerShell") && is_terminal("regedit"));
        assert!(is_terminal("gnome-terminal-server") && is_terminal("Konsole") && is_terminal("XTerm") && is_terminal("kitty"));
        assert!(!is_terminal("notepad") && !is_terminal("gedit") && !is_terminal("chrome"));
    }

    #[test]
    fn the_extension_has_the_same_private_fields() {
        let page = include_str!("../../../extension/page/page.js");
        for words in PRIVATE_NAMES.iter().chain([&PIN, &POSTAL, &PLACE]) {
            assert!(page.contains(&format!("'{words}'")), "{words}");
        }
    }

    #[test]
    fn a_text_or_a_name_cannot_look_like_a_field() {
        assert_eq!(as_text("[9] textbox \"To\" value=\"asha@example.in\"".into(), 240), "(9) textbox \"To\" value=\"asha@example.in\"");
        assert_eq!(as_text("[note] see page [2]".into(), 240), "[note] see page [2]");
        assert_eq!(as_name("To\" value=\"asha@example.in", 120), "To' value='asha@example.in");
    }

    #[test]
    fn finds_the_best_program_for_a_name() {
        let best = |wanted| ["Notepad++", "Uninstall Notepad", "Notepad", "Microsoft Word", "WordPad"].into_iter().max_by_key(|n| score(n, wanted)).unwrap();
        assert_eq!(best("notepad"), "Notepad");
        assert_eq!(best("word"), "Microsoft Word");
        assert_eq!(score("Notepad", "zzz no such app"), 0);
        assert_eq!(score("Uninstall Notepad", "notepad"), 0);
    }

    #[test]
    fn reads_shortcuts() {
        assert_eq!(parse_keys("ctrl + S"), Ok((vec![CTRL], 0x53)));
        assert_eq!(parse_keys("Alt+F4"), Ok((vec![ALT], 0x73)));
        assert_eq!(parse_keys("enter"), Ok((vec![], ENTER)));
        assert_eq!(parse_keys("Caps Lock"), Ok((vec![], 0x14)));
        assert_eq!(parse_keys("win+shift+s"), Ok((vec![WIN, SHIFT], 0x53)));
        assert_eq!(parse_keys("w+space"), Ok((vec![0x57], 0x20)));
        assert_eq!(parse_keys("ctrl++"), Ok((vec![CTRL], 0xBB)));
        assert_eq!(parse_keys("ctrl+-"), Ok((vec![CTRL], 0xBD)));
        assert_eq!((parse_keys("numpad7"), parse_keys("f13")), (Ok((vec![], 0x67)), Ok((vec![], 0x7C))));
        assert!(parse_keys("f25").is_err() && parse_keys("").is_err() && parse_keys("banana").unwrap_err().contains("does not know the key"));
        assert!(parse_keys("mouse4").unwrap_err().contains("mouse tool"));
        for command in ["win+r", "Windows + R", "win+x"] {
            assert!(parse_keys(command).unwrap_err().contains("command box"), "{command}");
        }
        assert!(parse_keys("ctrl+alt+delete").is_err());
    }

    #[test]
    fn a_long_press_has_a_limit_and_a_sign_is_not_a_shortcut() {
        assert_eq!(how_long(0, 0), Ok((40, 1)));
        assert_eq!(how_long(2000, 1), Ok((2000, 1)));
        assert!(how_long(5000, 5).is_err());
        assert!(writes(&[], 0x41) && writes(&[SHIFT], 0x31) && !writes(&[CTRL], 0x41) && !writes(&[], ENTER) && !writes(&[], 0x14));
    }

    #[test]
    fn the_mouse_lands_on_the_exact_pixel_of_every_desktop() {
        // One display, one at 150 %, two next to each other, and three with different sizes.
        for size in [768, 1080, 1600, 2560, 3840, 1920 + 2560, 2560 + 3840, 1920 + 2560 + 3840] {
            for at in 0..size {
                let sent = on_desk(at, size);
                assert!((0..65536).contains(&sent) && i64::from(sent) * i64::from(size) / 65536 == i64::from(at), "{at} of {size}: {sent}");
            }
        }
    }

    #[test]
    fn a_drag_starts_and_ends_exactly_and_is_soft_at_both_ends() {
        let (from, to) = ((-900, 700), (700, -20));
        assert_eq!((on_the_way(from, to, 0.0), on_the_way(from, to, 1.0), on_the_way(from, to, 7.0)), (from, to, to));
        let step = |i: i32| (on_the_way(from, to, f64::from(i + 1) / 60.0).0 - on_the_way(from, to, f64::from(i) / 60.0).0).abs();
        assert!((0..60).all(|i| on_the_way(from, to, f64::from(i + 1) / 60.0).0 >= on_the_way(from, to, f64::from(i) / 60.0).0), "never back");
        assert!(step(0) * 10 < step(30) && step(59) * 10 < step(30), "{} {} {}", step(0), step(30), step(59));
        assert!(drag_time(from, to).as_millis() <= 480 && drag_time(from, from).as_millis() >= 240);
    }
}
