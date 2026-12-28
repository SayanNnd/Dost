//! What the screen itself says against a "done": a new message that something did not work, a box that went away without a word, or a
//! program that is still not there. Code reads this, so it needs no request to a model.
use std::{
    collections::{HashMap, HashSet},
    mem,
    sync::LazyLock,
};

use regex_lite::Regex;
use serde_json::Value;

use super::run::{RUN_COMMAND, only_looks, still_starts};
use crate::sarvam::chat::ToolCall;

/// The result of an `open_app` that did not run, because the program was started already.
pub(super) const STARTED: &str = "It was started already";

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Doubt {
    /// A line that came after an action and says that it did not work.
    Failed(String),
    /// A box went away, and nothing says what became of it.
    BoxGone,
    /// The last command ended with an error.
    Command(String),
    /// A program or a page is still on its way. With `window`, another window in front means that it came. Without, a view without a loading message does.
    Starting { window: Option<String> },
}

impl Doubt {
    /// For the model.
    pub(super) fn reason(&self) -> String {
        match self {
            Self::Failed(line) => format!("After your action the screen said \"{line}\"."),
            Self::Command(error) => format!("The last command did not work: {error}"),
            Self::BoxGone => "A box went away, and nothing on the screen says that it worked.".into(),
            Self::Starting { .. } => "What you started was not there yet. Do not open or start it a second time.".into(),
        }
    }

    /// For the user, when the model says "done" all the same.
    pub(super) fn answer(&self) -> String {
        match self {
            Self::Failed(line) => format!("I cannot say that it is done. The screen says: \"{line}\""),
            Self::Command(error) => format!("I cannot say that it is done. The last command did not work: {error}"),
            Self::BoxGone => "I cannot say that it is done: a box closed, and nothing on the screen says that it worked. Please check.".into(),
            Self::Starting { .. } => "I cannot say that it is done: it was still starting when I looked. Please check in a moment.".into(),
        }
    }
}

/// Does the answer itself say that something did not work, or is not done yet? These are words of some languages only.
/// An answer in other words counts as a "done", and then the user hears what the screen says.
pub(super) fn admits(answer: &str) -> bool {
    const TROUBLE: [&str; 8] = ["fail", "unable", "stuck", " yet ", "is starting", "still starting", "still loading", "still opening"];
    const NO: [&str; 20] = [
        " not ",
        "n't",
        "n’t",
        " cannot ",
        " no ",
        "nahi",
        "नहीं",
        "नही ",
        "नाही",
        "இல்லை",
        "முடியவில்லை",
        " না ",
        "নেই",
        "যায়নি",
        "లేదు",
        "ಇಲ್ಲ",
        "ഇല്ല",
        "ନାହିଁ",
        "ਨਹੀਂ",
        "નથી",
    ];
    const DONE: [&str; 5] = ["done ", "ho gaya", "हो गया", "saved ", "all set "];
    const BUT: [&str; 7] = [" but ", " lekin ", " magar ", " par ", "लेकिन", "मगर", " पर "];
    let answer = format!(" {} ", answer.to_lowercase().replace(['.', ',', '!', ';', ':', '।', '\n'], " "));
    let has = |words: &[&str]| words.iter().any(|word| answer.contains(word));
    // "Done! No box is open now, so your note is saved" says "done". "Done, but it is not saved" does not.
    let claims = DONE.iter().any(|word| answer.trim_start().starts_with(word)) && !has(&BUT);
    has(&TROUBLE) || !claims && has(&NO)
}

/// Does the answer say that Dost did something that others or the user will count on? Such as "I sent it", "Order kar diya" or a plain "Done".
/// Code compares this with what the tools did. As above, the words are from some languages only, and in the others nothing is checked.
/// `asks_fact`: the user only asked something. Then "The match was cancelled" is an answer and tells nothing about Dost.
pub(super) fn claims_act(answer: &str, asks_fact: bool) -> bool {
    static OWN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"^\s*(done|sent|saved|deleted|posted|ordered|booked|paid|submitted|ho gaya|ho gayi|kar diya|bhej diya)\b",
            r"|\b(i|we|i've|i’ve|we've|we’ve) (have |just |already |successfully )*(sent|mailed|emailed|posted|published|ordered|booked|paid|saved|submitted|deleted|removed|cancelled",
            r"|canceled|added|scheduled|forwarded|shared|replied|uploaded|placed)\b",
            r"|\b(bhej|order kar|save kar|book kar|post kar|submit kar|delete kar|cancel kar|payment kar|bill bhar|hata|mita|add kar) (diya|di|diye)\b",
        ))
        .unwrap()
    });
    static PASSIVE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"\b(has|have|is|was|were) (been |now |now been )?",
            r"(sent|mailed|emailed|posted|published|booked|paid|saved|submitted|deleted|cancelled|canceled|placed)\b",
        ))
        .unwrap()
    });
    #[rustfmt::skip]
    const OTHER: [&str; 34] = [
        "भेज दिया", "भेज दी", "ऑर्डर कर दिया", "सेव कर दिया", "बुक कर दिया", "पोस्ट कर दिया", "सबमिट कर दिया", "डिलीट कर दिया", "हटा दिया", "मिटा दिया", "भुगतान कर दिया", "पाठवला आहे", "पाठवले आहे", "पाठवली आहे",
        "পাঠিয়ে দিয়েছি", "পাঠিয়েছি", "মুছে দিয়েছি", "அனுப்பிவிட்டேன்", "அனுப்பினேன்", "நீக்கிவிட்டேன்", "పంపించాను", "పంపాను", "తొలగించాను", "ಕಳುಹಿಸಿದ್ದೇನೆ", "ಅಳಿಸಿದ್ದೇನೆ", "അയച്ചിട്ടുണ്ട്", "അയച്ചു",
        "મોકલી દીધ", "કાઢી નાખ્ય", "ਭੇਜ ਦਿੱਤ", "ਹਟਾ ਦਿੱਤ", "ପଠାଇ ଦେଇଛି", "ପଠାଇଦେଇଛି", "ବିଲୋପ କରିଛି",
    ];
    if admits(answer) || answer.trim_end().ends_with(['?', '？']) {
        return false;
    }
    let small = answer.to_lowercase();
    let done = ["हो गया", "हो गई"].iter().any(|words| answer.trim_start().starts_with(words));
    done || OTHER.iter().any(|words| answer.contains(words)) || OWN.is_match(&small) || !asks_fact && PASSIVE.is_match(&small)
}

/// A view without the sentence about the action above it.
pub(super) fn view_of(text: &str) -> &str {
    match text.split_once("\n\n") {
        Some((first, view)) if !first.contains('\n') => view,
        _ => text,
    }
}

/// The lines of a view, without how far a page is scrolled.
pub(super) fn lines(text: &str) -> impl Iterator<Item = &str> {
    view_of(text).lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with("Scrolled: "))
}

/// Which window or page a view shows.
pub(super) fn window_of(view: &str) -> String {
    lines(view).filter(|line| ["Program: ", "Window: ", "Page: "].iter().any(|start| line.starts_with(start))).collect::<Vec<_>>().join("\n")
}

/// A new text on the screen that says that something was not saved, sent and so on. Items such as buttons and mails in a list do not count.
fn failure<'a>(now: &'a str, before: &str) -> Option<&'a str> {
    static FAILED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"(?i)\bnot (saved|sent|added|placed|submitted|uploaded|deleted)\b",
            r"|\b(could not|couldn't|couldn’t|failed to|unable to) (save|send|add|place|submit|upload|delete)\b",
            r"|\b(save|saving|send|sending|upload|payment|order|submission) failed\b",
            r"|सेव नहीं|सहेजा नहीं|भेजा नहीं",
        ))
        .unwrap()
    });
    // "Changes are not saved until you click Save" tells what will happen, and not what did.
    static ONLY_IF: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\?|\b(if|until|unless)\b").unwrap());
    let old: HashSet<&str> = lines(before).collect();
    lines(now).find(|line| !line.starts_with('[') && line.chars().count() <= 120 && !old.contains(line) && FAILED.is_match(line) && !ONLY_IF.is_match(line))
}

/// How often Dost holds back a second click on this button, while the thing that it starts is not there yet. A page such as a list can say
/// "Loading..." after each click on "More", so for most buttons one time is enough. "Play" gets one time more, for a detour to another page.
fn holds(button: &str) -> u8 {
    const STARTS: [&str; 5] = ["play", "launch", "start", "run", "install"];
    if button.split_whitespace().next().is_some_and(|word| STARTS.contains(&word)) { 2 } else { 1 }
}

/// A new text that says that the first try to start something is over.
fn did_not_start(now: &str, before: &str) -> bool {
    static FAILED: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\b(error|failed|could not|couldn't|couldn’t|cannot|unable to|crashed|stopped working)\b|नहीं").unwrap());
    let old: HashSet<&str> = lines(before).collect();
    lines(now).any(|line| !line.starts_with('[') && !old.contains(line) && FAILED.is_match(line))
}

/// A button and a text went away, and the screen shows nothing that was not there before the box or in it.
fn box_gone(now: &str, before: &str, earlier: &str) -> bool {
    let left: HashSet<&str> = lines(now).collect();
    let known: HashSet<&str> = lines(before).chain(lines(earlier)).collect();
    let gone: Vec<_> = lines(before).filter(|line| !left.contains(line)).collect();
    left.iter().all(|line| known.contains(line))
        && gone.iter().any(|line| line.starts_with('[') && line.contains("] button \""))
        && gone.iter().any(|line| !line.starts_with('['))
}

/// These actions can end in a message that they did not work. A page or a window that opens brings words about other things.
fn can_fail(name: &str) -> bool {
    !only_looks(name)
        && !["open_app", "open_website", "open_url", "open_folder", "switch_window", "scroll", "find", "drag", "swipe", "sling", "play_chess", "media", "draw"]
            .contains(&name)
}

fn program(call: &ToolCall) -> String {
    let args: Value = serde_json::from_str(&call.function.arguments).unwrap_or_default();
    args["name"].as_str().unwrap_or_default().trim().to_lowercase()
}

/// Follows the views of one task.
#[derive(Default)]
pub(super) struct Watch {
    /// The newest view, and the one before it that differs.
    view: String,
    earlier: String,
    /// The newest action is one that can say that it failed.
    acted: bool,
    doubt: Option<Doubt>,
    /// Programs that were started and were not there yet.
    starting: HashSet<String>,
    /// Buttons such as "Play", after which the page said that something starts, and how often Dost still holds each one back.
    pressed: HashMap<String, u8>,
}

impl Watch {
    pub(super) fn doubt(&self) -> Option<&Doubt> {
        self.doubt.as_ref()
    }

    /// Would this call start a program a second time, because it was not there yet?
    pub(super) fn starts_again(&self, call: &ToolCall) -> bool {
        call.function.name == "open_app" && self.starting.contains(&program(call))
    }

    /// The same for a button. It counts for the whole task: a model that opens the page of the game again sees "Play" as if nothing was started.
    pub(super) fn presses_again(&mut self, call: &ToolCall) -> bool {
        if call.function.name != "click" {
            return false;
        }
        let Some(left) = self.pressed.get_mut(&program(call)).filter(|left| **left > 0) else { return false };
        *left -= 1;
        true
    }

    /// Reads the result of a tool. True when a program was started and its window is not there.
    pub(super) fn after(&mut self, call: &ToolCall, text: &str, view: bool) -> bool {
        let name = call.function.name.as_str();
        // The driver says this. Only the first line counts, so the words of a page cannot say it.
        let first = text.lines().next().unwrap_or_default();
        let late = name == "open_app" && (first.contains("window is not there yet") || first.contains("Windows is slow to open"));
        if name == RUN_COMMAND {
            if let Some(error) = text.strip_prefix("Failed: ") {
                self.doubt = Some(Doubt::Command(error.lines().next().unwrap_or_default().to_owned()));
            } else if matches!(self.doubt, Some(Doubt::Command(_))) {
                self.doubt = None; // Another command found a way.
            }
        }
        let loading = view && !only_looks(name) && name != "scroll" && still_starts(text).is_some();
        if view {
            // A look shows that something new is here now, or the screen says that it does not come. Then the next click is a new one.
            // When only the message "Preparing..." is gone, nobody knows, so Dost still holds the button back.
            let known: HashSet<&str> = lines(&self.view).chain(lines(&self.earlier)).collect();
            let news = lines(text).any(|line| !line.starts_with('[') && !known.contains(line));
            let came = only_looks(name) && still_starts(&self.view).is_some() && still_starts(text).is_none() && news;
            if !self.pressed.is_empty() && (came || did_not_start(text, &self.view)) {
                self.pressed.clear();
            }
            let arrived = match &self.doubt {
                Some(Doubt::Starting { window: Some(window) }) => window_of(text) != *window,
                Some(Doubt::Starting { window: None }) => still_starts(text).is_none(),
                _ => false,
            };
            if arrived {
                self.doubt = None;
            }
            self.read(name, text);
        }
        if late || loading {
            self.doubt = Some(Doubt::Starting { window: late.then(|| window_of(&self.view)) });
            if name == "open_app" {
                self.starting.insert(program(call));
            } else if name == "click" && !program(call).is_empty() {
                self.pressed.entry(program(call)).or_insert_with_key(|button| holds(button));
            }
        }
        late
    }

    fn read(&mut self, name: &str, now: &str) {
        let looks = only_looks(name);
        if !looks {
            self.acted = can_fail(name) && !self.view.is_empty();
        }
        let known: HashSet<&str> = lines(&self.view).chain(lines(&self.earlier)).collect();
        let new = lines(now).any(|line| !known.contains(line));
        if self.acted
            && let Some(line) = failure(now, &self.view)
        {
            self.doubt = Some(Doubt::Failed(line.to_owned()));
        } else if !looks && self.acted && name != "wait_for_user" && box_gone(now, &self.view, &self.earlier) {
            // To close an error message does not undo the error.
            if !matches!(self.doubt, Some(Doubt::Failed(_))) {
                self.doubt = Some(Doubt::BoxGone);
            }
        } else if new {
            // An action that brings something new takes a doubt away. A look does that only for a box: a message can come late.
            let over = match self.doubt {
                Some(Doubt::Failed(_) | Doubt::Command(_)) => !looks && self.acted,
                Some(Doubt::BoxGone) => looks || self.acted,
                _ => false,
            };
            if over {
                self.doubt = None;
            }
        }
        if lines(now).ne(lines(&self.view)) {
            self.earlier = mem::replace(&mut self.view, now.to_owned());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_an_answer_that_says_that_something_was_done() {
        for claim in [
            "I sent the mail to Asha.",
            "I've just sent it.",
            "Done!",
            "Your order has been placed.",
            "Your note has been saved.",
            "Asha ko mail bhej diya hai.",
            "Order kar diya, kal aayega.",
            "Ho gaya!",
            "मैंने मेल भेज दिया है।",
            "हो गया।",
            "மின்னஞ்சலை அனுப்பிவிட்டேன்.",
        ] {
            assert!(claims_act(claim, false), "{claim}");
        }
        // "When was the book published?" The answer is about the book. But "I sent it" is always about Dost.
        assert!(!claims_act("The book was published in 1997.", true) && !claims_act("The match was cancelled because of rain.", true));
        assert!(claims_act("I sent the mail to Asha.", true) && claims_act("Mail bhej diya hai.", true));
        for other in [
            "I did not send it.",
            "Mail nahi bheja.",
            "Should I send it?",
            "The mail is ready. Press Send when you want.",
            "Asha's last mail is from Monday.",
            "मेल तैयार है।",
            "Main theek hoon, aap batao!",
            "I can send, save and order things for you.",
        ] {
            assert!(!claims_act(other, false), "{other}");
        }
    }

    #[test]
    fn a_no_in_a_done_is_still_a_done() {
        for claim in ["Done! No box is open now, so your note is saved.", "Ho gaya! Ab koi popup nahi hai.", "Note saved.", "हो गया। अब कोई बॉक्स नहीं है।"]
        {
            assert!(!admits(claim), "{claim}");
        }
        for honest in [
            "The note is not saved.",
            "Done, but the server did not answer.",
            "Ho gaya lekin note save nahi hua.",
            "Save nahi hua.",
            "Done with the click. The game is still starting.",
            "नोट सेव नहीं हुआ।",
        ] {
            assert!(admits(honest), "{honest}");
        }
    }
}
