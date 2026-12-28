//! A message to the family in a language that the user cannot read. Before it goes out, Dost says it in the language of the user.
//! A translation can change a number or a day. So code compares both texts here, and no model does.
use std::sync::LazyLock;

use regex_lite::Regex;

use crate::languages::can_be_in;

static LINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?:https?://|www\.)[^\s]+|[^\s]+@[^\s]+\.[A-Za-z]+").unwrap());
static NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[0-9]+(?:[.,:/][0-9]+)*").unwrap());
static HALF: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)[0-9] ?(a|p)\.?m\b").unwrap());

/// The days of the week, as the ten languages of Dost begin them. A day alone, such as "Ravi", can be a name.
const DAYS: [&str; 7] = [
    "sunday रविवार इतवार आइतबार রবিবার રવિવાર ରବିବାର ਐਤਵਾਰ ஞாயிற்று ஞாயிறு ఆదివార ಭಾನುವಾರ ರವಿವಾರ ഞായറാഴ്ച",
    "monday सोमवार सोमबार সোমবার સોમવાર ସୋମବାର ਸੋਮਵਾਰ திங்கட்கிழமை திங்கள் సోమవార ಸೋಮವಾರ തിങ്കളാഴ്ച",
    "tuesday मंगलवार मंगळवार मङ्गलबार মঙ্গলবার મંગળવાર ମଙ୍ଗଳବାର ਮੰਗਲਵਾਰ செவ்வாய் మంగళవార ಮಂಗಳವಾರ ചൊവ്വാഴ്ച",
    "wednesday बुधवार बुधबार বুধবার બુધવાર ବୁଧବାର ਬੁੱਧਵਾਰ ਬੁਧਵਾਰ புதன்கிழமை புதன் బుధవార ಬುಧವಾರ ബുധനാഴ്ച",
    "thursday गुरुवार गुरूवार बृहस्पतिवार वीरवार बिहीबार বৃহস্পতিবার ગુરુવાર ગુરૂવાર ଗୁରୁବାର ਵੀਰਵਾਰ வியாழ గురువార ಗುರುವಾರ വ്യാഴാഴ്ച",
    "friday शुक्रवार शुक्रबार শুক্রবার શુક્રવાર ଶୁକ୍ରବାର ਸ਼ੁੱਕਰਵਾਰ ਸ਼ੁਕਰਵਾਰ வெள்ளிக்கிழமை శుక్రవార ಶುಕ್ರವಾರ വെള്ളിയാഴ്ച",
    "saturday शनिवार शनिबार শনিবার શનિવાર ଶନିବାର ਸ਼ਨੀਵਾਰ ਸ਼ਨਿੱਚਰਵਾਰ சனிக்கிழமை శనివార ಶನಿವಾರ ശനിയാഴ്ച",
];
/// Words that only a time before noon has, and words that only a time after noon has. "Night" can be both.
const MORNING: &str = "morning सुबह प्रातः सकाळ সকাল સવાર ସକାଳ ਸਵੇਰ காலை ఉదయ ಬೆಳಿಗ್ಗೆ ಬೆಳಗ್ಗೆ രാവിലെ";
const EVENING: &str = "evening afternoon शाम दोपहर संध्याकाळ सायंकाळ दुपार সন্ধ্যা বিকেল বিকাল দুপুর સાંજ બપોર ସନ୍ଧ୍ୟା ଅପରାହ୍ନ ਸ਼ਾਮ ਦੁਪਹਿਰ மாலை மதிய பிற்பகல் సాయంత్ర మధ్యాహ్న ಸಂಜೆ ಮಧ್ಯಾಹ್ನ വൈകുന്നേര വൈകിട്ട് ഉച്ച";
/// "One packet" may become "1 packet".
const COUNT: [&str; 13] = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve"];

/// The words of a message that the user cannot read, from the fields that the gate shows (`written` in safety.rs). `code`: the language of the user.
pub fn foreign(shown: &str, code: &str) -> Option<String> {
    const TO: [&str; 8] = ["to", "cc", "bcc", "from", "name", "phone", "recipient", "recipients"];
    const TEXT: [&str; 11] = ["message", "body", "text", "subject", "comment", "compose", "chat", "reply", "संदेश", "मैसेज", "मेसेज"];
    if matches!(code, "" | "auto") {
        return None;
    }
    let read = |line: &str| {
        let (name, value) = line.split_once(": ").unwrap_or(("", line));
        let small = name.to_lowercase();
        if TO.contains(&small.as_str()) || value == "(empty)" {
            return None;
        }
        // Without a known name, the words before the colon can belong to the message.
        let value = if TEXT.iter().any(|word| small.contains(word)) { value } else { line };
        let words = LINK.replace_all(value, "");
        (words.chars().any(char::is_alphabetic) && !can_be_in(&words, code)).then(|| value.to_owned())
    };
    let parts: Vec<String> = shown.lines().filter_map(read).collect();
    (!parts.is_empty()).then(|| parts.join("\n"))
}

/// The translation when it has the same numbers, dates, times, days and links as the message, and else None. A name that it changed or left out
/// stands at the end, as the message has it.
pub fn kept(text: &str, told: &str, code: &str) -> Option<String> {
    let (mut from, mut to) = (western(text), western(told));
    if !can_be_in(told, code) {
        return None;
    }
    let links: Vec<String> = LINK.find_iter(&from).map(|link| link.as_str().trim_end_matches(['.', ',', ';', ':', '!', '?', ')']).to_owned()).collect();
    for link in links {
        if !to.contains(&link) {
            return None;
        }
        (from, to) = (from.replace(&link, " "), to.replace(&link, " "));
    }
    let mut new = numbers(&to);
    for number in numbers(&from) {
        let same = new.iter().position(|other| *other == number)?;
        new.swap_remove(same);
    }
    let words = small_words(&from);
    let counted = |number: &String| number.parse::<usize>().ok().and_then(|n| COUNT.get(n)).is_some_and(|name| words.iter().any(|word| word.starts_with(name)));
    if !new.iter().all(counted) {
        return None;
    }
    let (day, other) = (days(&from), days(&to));
    let (half, turned) = (halves(&from), halves(&to));
    if other != [false; 7] && other != day || half == (true, false) && turned == (false, true) || half == (false, true) && turned == (true, false) {
        return None;
    }
    let heard: Vec<String> = to.split_whitespace().map(sound).collect();
    let lost = names(&from).into_iter().filter(|name| {
        !name.split(' ').all(|word| {
            // Two months have another sound in some languages: "जनवरी" and "सितंबर".
            let wanted = [sound(word), if word == "January" { "snpr" } else { "stnpr" }.to_owned()];
            let wanted = if ["January", "September"].contains(&word) { &wanted[..] } else { &wanted[..1] };
            day == other && days(word) != [false; 7] || heard.iter().any(|word| wanted.iter().any(|name| word.starts_with(name)))
        })
    });
    let lost: Vec<String> = lost.collect();
    Some(if lost.is_empty() { told.to_owned() } else { format!("{told} ({})", lost.join(", ")) })
}

/// Each Indian script has its own digits, at the same place in its block.
fn western(text: &str) -> String {
    let digit = |c: char| match c as u32 {
        n @ 0x0966..=0x0D6F if (0x66..=0x6F).contains(&(n % 0x80)) => char::from_digit(n % 0x80 - 0x66, 10).unwrap_or(c),
        _ => c,
    };
    text.chars().map(digit).collect()
}

fn numbers(text: &str) -> Vec<String> {
    NUMBER.find_iter(text).map(|number| number.as_str().replace(',', "")).collect()
}

fn small_words(text: &str) -> Vec<String> {
    text.to_lowercase().split_whitespace().map(|word| word.trim_start_matches(|c: char| !c.is_alphanumeric()).to_owned()).collect()
}

fn has(words: &[String], list: &str) -> bool {
    // "शामिल" (with) is no evening.
    list.split(' ').any(|start| words.iter().any(|word| word.starts_with(start) && !word.starts_with("शामिल")))
}

fn days(text: &str) -> [bool; 7] {
    let words = small_words(text);
    DAYS.map(|day| has(&words, day))
}

/// Is there a time before noon, and one after noon?
fn halves(text: &str) -> (bool, bool) {
    let words = small_words(text);
    let clock = |half: &str| HALF.captures_iter(text).any(|found| found[1].eq_ignore_ascii_case(half));
    (clock("a") || has(&words, MORNING), clock("p") || has(&words, EVENING))
}

/// The names in a text with Latin letters: words with a capital letter that do not begin a sentence, and "Asha, ...". Other scripts have no capitals.
fn names(text: &str) -> Vec<String> {
    const TITLES: [&str; 5] = ["Mr", "Mrs", "Ms", "Dr", "Rs"];
    const OPENING: [&str; 13] = ["Hi", "Hello", "Hey", "Dear", "Yes", "No", "Ok", "Okay", "Please", "Thanks", "Sorry", "Namaste", "Also"];
    let mut names: Vec<String> = Vec::new();
    for line in text.lines() {
        // `begins`: a sentence begins here. `goes_on`: the word before belongs to the same name.
        let (mut begins, mut goes_on) = (true, false);
        for whole in line.split_whitespace() {
            let word = whole.trim_matches(|c: char| !c.is_alphanumeric());
            let word = word.strip_suffix("'s").or_else(|| word.strip_suffix("’s")).unwrap_or(word);
            let title = TITLES.contains(&word);
            let capital = word.len() > 1 && word.starts_with(|c: char| c.is_ascii_uppercase()) && word.chars().all(|c| c.is_ascii_alphabetic());
            let name = capital && !title && !["PM", "AM", "OK"].contains(&word) && (!begins || whole.ends_with(',') && !OPENING.contains(&word));
            if name {
                match names.last_mut().filter(|_| goes_on) {
                    Some(last) => *last = format!("{last} {word}"),
                    None => names.push(word.to_owned()),
                }
            }
            begins = !title && whole.ends_with(['.', '!', '?', ':']);
            goes_on = name && whole.ends_with(word);
        }
    }
    names
}

/// The consonants of a word, roughly: the same for "Vikram" and "বিক্রম". Tamil writes k and g with one letter, and Bengali has no v.
fn sound(word: &str) -> String {
    let mut sound = String::new();
    let letters: Vec<char> = word.to_lowercase().chars().filter(|c| c.is_ascii_alphabetic() || ('\u{900}'..='\u{D7F}').contains(c)).collect();
    for (i, &letter) in letters.iter().enumerate() {
        let next = letters.get(i + 1).copied().unwrap_or(' ');
        let first = i == 0;
        let codes = if letter.is_ascii() {
            match letter {
                'a' | 'e' | 'i' | 'o' | 'u' | 'h' if first => "a", // "Hospital" is "अस्पताल" in Hindi.
                'y' if first => "y",
                'c' if matches!(next, 'h' | 'e' | 'i' | 'y') => "s",
                'k' | 'g' | 'q' | 'c' => "k",
                'x' => "ks",
                's' | 'z' | 'j' => "s",
                't' | 'd' => "t",
                'p' | 'b' | 'f' | 'v' | 'w' => "p",
                'm' | 'n' => "n",
                'r' => "r",
                'l' => "l",
                _ => "",
            }
        } else {
            let (block, place) = (letter as u32 / 0x80, letter as u32 % 0x80);
            match place {
                0x05..=0x14 | 0x39 if first => "a",
                0x2F | 0x5F if first => "y",
                0x15..=0x18 | 0x58..=0x5A => "k",
                0x1A..=0x1D | 0x36..=0x38 | 0x5B => "s",
                0x21 | 0x22 if next as u32 % 0x80 == 0x3C && !next.is_ascii() => "r", // A dot under it makes it another letter.
                0x5E if block == 0x0900 / 0x80 => "p",
                0x7A | 0x7B if block == 0x0D00 / 0x80 => "n", // The letters of Malayalam without a vowel.
                0x7C if block == 0x0D00 / 0x80 => "r",
                0x7D | 0x7E if block == 0x0D00 / 0x80 => "l",
                0x1F..=0x22 | 0x24..=0x27 | 0x4E => "t",
                0x01 | 0x02 | 0x19 | 0x1E | 0x23 | 0x28 | 0x29 | 0x2E | 0x70 => "n",
                0x2A..=0x2D | 0x35 => "p",
                0x30 | 0x31 | 0x5C | 0x5D => "r",
                0x32..=0x34 => "l",
                _ => "",
            }
        };
        for code in codes.chars() {
            if !sound.ends_with(code) {
                sound.push(code);
            }
        }
    }
    sound
}
