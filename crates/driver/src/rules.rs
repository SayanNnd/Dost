//! The rules that do not depend on a model, and the names that people and models use. No system calls here.
use std::sync::LazyLock;

use regex_lite::Regex;

use crate::Result;

/// Dost never types here: text plus Enter in a terminal is a command.
const TERMINALS: [&str; 13] = [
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

pub fn is_secret_name(name: &str, id: &str) -> bool {
    static SECRET: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\b(otp|cvv|cvc|passwd|password|passcode|upi ?pin|card ?number|one[- ]time code)\b").unwrap());
    SECRET.is_match(name) || SECRET.is_match(&id.replace(['_', '-'], " "))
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

fn key(name: &str) -> Option<u16> {
    Some(match name {
        "ctrl" => CTRL,
        "shift" => SHIFT,
        "alt" => ALT,
        "enter" => ENTER,
        "escape" | "esc" => 0x1B,
        "tab" => 0x09,
        "space" => 0x20,
        "backspace" => 0x08,
        "delete" => 0x2E,
        "home" => 0x24,
        "end" => 0x23,
        "pageup" => 0x21,
        "pagedown" => 0x22,
        "left" => 0x25,
        "up" => 0x26,
        "right" => 0x27,
        "down" => 0x28,
        _ => match name.as_bytes() {
            [c @ (b'a'..=b'z' | b'0'..=b'9')] => c.to_ascii_uppercase().into(),
            [b'f', number @ ..] if !number.is_empty() => {
                let n: u16 = std::str::from_utf8(number).ok()?.parse().ok().filter(|n| (1..=12).contains(n))?;
                0x6F + n
            }
            _ => return None,
        },
    })
}

/// "ctrl+s" as the codes of the keys to hold and of the key to press.
pub fn parse_keys(keys: &str) -> Result<(Vec<u16>, u16)> {
    let lower = keys.to_lowercase();
    let code = |name: &str| key(name).ok_or_else(|| format!("Dost does not know the key \"{name}\". Use names such as enter, escape, tab, down, or ctrl+s."));
    let mut held = lower.split('+').map(|k| code(k.trim())).collect::<Result<Vec<_>>>()?;
    let last = held.pop().unwrap_or_default();
    if held.iter().any(|h| ![CTRL, SHIFT, ALT].contains(h)) {
        return Err("Only ctrl, shift and alt can be held.".into());
    }
    Ok((held, last))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_private_fields_and_terminals() {
        for name in ["Portal password", "Enter OTP", "UPI PIN", "CVV", "Card number", "One-time code"] {
            assert!(is_secret_name(name, ""), "{name}");
        }
        assert!(is_secret_name("", "login_password-field"));
        for name in ["Full name", "Shopping list", "Opinion"] {
            assert!(!is_secret_name(name, ""), "{name}");
        }
        assert!(is_terminal("WindowsTerminal") && is_terminal("PowerShell") && is_terminal("regedit"));
        assert!(!is_terminal("notepad"));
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
        assert!(parse_keys("win+r").unwrap_err().contains("does not know the key"));
        assert!(parse_keys("f13").is_err() && parse_keys("").is_err());
        assert!(parse_keys("a+b").unwrap_err().contains("can be held"));
    }
}
