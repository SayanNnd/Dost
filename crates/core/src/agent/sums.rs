//! Numbers. A language model adds 2,365 and 620 to 3,985 once in a while, and then a mail has the wrong sum in it. So code does each sum, and a
//! number that stands on no page and in no words of the user goes back to the model one time before Dost types or says it. So does a mail address:
//! the model wrote to aasha@example.in when the user said asha@example.in.
use std::{collections::HashSet, iter::Peekable, str::Chars, sync::LazyLock};

use regex_lite::Regex;
use serde_json::{Value, json};

use super::{
    run::Message,
    tool::{Output, Tool, text},
};
use crate::sarvam::meetings::{digit, numbers};

pub const CALCULATE: &str = "calculate";
/// A number with fewer digits is a time, a day or a count.
const DIGITS: usize = 3;
/// The start of the answer to an action that would write a number which stands nowhere.
pub(super) const NOT_TYPED: &str = "Not typed yet:";

pub fn calculate() -> Tool {
    Tool::new(
        CALCULATE,
        "Work out a sum, a difference, a share or a percentage exactly. Use it for every result that is not on the screen, also for an easy one, and never work it out yourself.",
        json!({ "sum": { "type": "string", "description": "Only numbers, + - * / %, and brackets, for example: 2365 + 620, or 1999 - 10%" } }),
        &["sum"],
        async |args| {
            let sum = text(&args, "sum");
            Ok(Output::text(match value(&sum) {
                Some(result) => format!("{} = {}", sum.trim(), written(result)),
                None => "Failed: this is not a sum. Use only numbers, + - * / %, and brackets.".into(),
            }))
        },
    )
}

/// What is left of a sum while Dost reads it.
struct Sum<'a>(Peekable<Chars<'a>>);

impl Sum<'_> {
    fn next_is(&mut self, any: &[char]) -> Option<char> {
        while self.0.next_if(|c| c.is_whitespace()).is_some() {}
        self.0.next_if(|c| any.contains(c))
    }

    fn whole(&mut self, depth: u8) -> Option<f64> {
        let (mut all, _) = self.product(depth)?;
        while let Some(sign) = self.next_is(&['+', '-', '−', '–']) {
            let (part, percent) = self.product(depth)?;
            // "1999 - 10%" means ten percent of 1999.
            let part = if percent { all * part } else { part };
            all += if sign == '+' { part } else { -part };
        }
        Some(all)
    }

    /// The value, and if it was nothing but a percentage.
    fn product(&mut self, depth: u8) -> Option<(f64, bool)> {
        let (mut all, mut percent) = self.part(depth)?;
        while let Some(sign) = self.next_is(&['*', '×', 'x', '/', '÷']) {
            let (part, _) = self.part(depth)?;
            all = if matches!(sign, '/' | '÷') { all / part } else { all * part };
            percent = false;
        }
        Some((all, percent))
    }

    fn part(&mut self, depth: u8) -> Option<(f64, bool)> {
        if depth > 20 {
            return None;
        }
        if self.next_is(&['-', '−', '–']).is_some() {
            return self.part(depth + 1).map(|(value, percent)| (-value, percent));
        }
        let value = if self.next_is(&['(']).is_some() {
            let value = self.whole(depth + 1)?;
            self.next_is(&[')'])?;
            value
        } else {
            self.next_is(&['₹']);
            let mut all = String::new();
            while let Some(c) = self.0.next_if(|c| digit(*c).is_some() || matches!(c, ',' | '.')) {
                all.extend(digit(c).or((c == '.').then_some('.')));
            }
            all.parse().ok()?
        };
        let percent = self.next_is(&['%']).is_some();
        Some((if percent { value / 100.0 } else { value }, percent))
    }
}

fn value(sum: &str) -> Option<f64> {
    static RUPEES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(rs\.?|inr|rupees?)").unwrap());
    let plain = RUPEES.replace_all(sum, " ");
    let mut sum = Sum(plain.trim().trim_end_matches('=').chars().peekable());
    let value = sum.whole(0)?;
    while sum.0.next_if(|c| c.is_whitespace()).is_some() {}
    (sum.0.peek().is_none() && value.is_finite() && value.abs() < 1e15).then_some(value)
}

/// With commas as in India: 12,34,567.5
fn written(value: f64) -> String {
    let all = format!("{:.2}", value.abs());
    let (whole, rest) = all.split_once('.').unwrap_or((&all, ""));
    let (start, end) = whole.split_at(whole.len().saturating_sub(3));
    let mut out = String::new();
    for (i, c) in start.chars().enumerate() {
        out.push(c);
        if (start.len() - i) % 2 == 1 {
            out.push(',');
        }
    }
    out += end;
    let rest = rest.trim_end_matches('0');
    if !rest.is_empty() {
        out = format!("{out}.{rest}");
    }
    if value < 0.0 && out != "0" { format!("-{out}") } else { out }
}

/// The mail addresses of a text, in small letters.
fn addresses(text: &str) -> HashSet<String> {
    static ADDRESS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[A-Za-z0-9._%+-]+@[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)+").unwrap());
    ADDRESS.find_iter(text).map(|found| found.as_str().to_lowercase()).collect()
}

/// "Asha at example dot in": each part of the address is a word of the user.
fn spoken(mail: &str, messages: &[Message]) -> bool {
    let parts = |text: &str| text.split(|c: char| !c.is_alphanumeric()).filter(|part| !part.is_empty()).map(str::to_lowercase).collect::<HashSet<_>>();
    let mail = parts(mail);
    messages.iter().any(|message| matches!(message, Message::User(text) if mail.is_subset(&parts(text))))
}

/// The mail addresses and the large numbers of `words` that stand on no page, in no result of a tool and in nothing that the user said.
/// A year is no such number.
pub(super) fn unknown(words: &str, messages: &[Message]) -> Vec<String> {
    let mails = addresses(words);
    let rest = mails.iter().fold(words.to_lowercase(), |rest, mail| rest.replace(mail, " "));
    let year = |n: &str| n.len() == 4 && (n.starts_with("19") || n.starts_with("20")) && !rest.contains(&format!("{},{}", &n[..1], &n[1..]));
    let large: Vec<_> = numbers(&rest).into_iter().filter(|n| n.len() >= DIGITS && !year(n)).collect();
    if mails.is_empty() && large.is_empty() {
        return Vec::new();
    }
    let known: HashSet<String> = messages
        .iter()
        .filter_map(|message| match message {
            Message::System(text) | Message::User(text) | Message::Aside(text) | Message::Tool { content: text, .. } => Some(text),
            // An answer that the user heard. What the model thinks on its way to an action is no proof.
            Message::Assistant { content, calls } => calls.is_empty().then_some(content),
        })
        .flat_map(|text| numbers(text).into_iter().chain(addresses(text)))
        .collect();
    let mails = mails.into_iter().filter(|mail| !spoken(mail, messages));
    let mut new: Vec<_> = mails.chain(large).filter(|n| !known.contains(n)).collect();
    new.sort_unstable();
    new
}

/// The amounts of money in an answer. A number without a currency can be common knowledge, such as the height of a mountain.
pub(super) fn amounts(answer: &str) -> String {
    static MONEY: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)(?:₹|\brs\.?|\binr)\s*([0-9][0-9,]*)|([0-9][0-9,]*)\s*(?:rupee|rupay|rupiy|रुप|रूप|টাকা|ரூபா|రూపా|ರೂಪಾ|രൂപ|રૂપિ|ਰੁਪ|ଟଙ୍କା)").unwrap()
    });
    let plain: String = answer.chars().map(|c| digit(c).unwrap_or(c)).collect();
    MONEY.captures_iter(&plain).filter_map(|found| found.get(1).or(found.get(2))).map(|n| n.as_str().to_owned()).collect::<Vec<_>>().join(" ; ")
}

/// The words that a tool would write somewhere, if it writes.
pub(super) fn writes(name: &str, arguments: &str) -> Option<String> {
    const WRITES: [&str; 2] = ["type", "linkedin_draft"];
    let args: Value = WRITES.contains(&name).then(|| serde_json::from_str(arguments).ok())??;
    args["text"].as_str().map(str::to_owned)
}

/// What the model hears before Dost types it. The numbers stand in it, so the same words go through when it stays with them.
pub(super) fn not_typed(new: &[String]) -> String {
    let (are, they) = if new.len() == 1 { ("is", "it is") } else { ("are", "they are") };
    format!(
        "{NOT_TYPED} {} {are} on no page that you saw, and the user did not write that. If {they} the result of a sum, work it out with {CALCULATE} and use what it says. \
         If {they} from a page or from the user, compare each letter and digit. If you are sure, because the user said it in words, give the same again.",
        new.join(", ")
    )
}

/// What the model hears before Dost says it. Without the last sentences, it answered this check and not the user.
pub(super) fn not_said(new: &[String]) -> String {
    format!(
        "(Not from the user: a check by Dost. Nobody heard your answer yet, and the user knows nothing about this check.) Your answer has an amount that is on no page \
         that you saw: {}. If it is the result of a sum, work it out with {CALCULATE}. If not, take the right one from the page, or leave it out. \
         Then answer the user again, as if this were your first answer. Do not speak about the wrong amount.",
        new.join(", ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_does_the_sum() {
        for (sum, result) in [
            ("2365 + 620", "2,985"),
            ("Rs 2,365 + ₹620", "2,985"),
            ("2 * 48 + 240", "336"),
            ("(1999 - 10%) x 2", "3,598.2"),
            ("18% * 1999", "359.82"),
            ("१२ + ५", "17"),
            ("-5 + 3", "-2"),
            ("10 / 4 =", "2.5"),
            ("1200000 + 34567", "12,34,567"),
            ("0.1 + 0.2", "0.3"),
        ] {
            assert_eq!(value(sum).map(written).as_deref(), Some(result), "{sum}");
        }
        for no in ["", "1 / 0", "2 +", "two plus two", "5 5", "((1)", "alert(1)"] {
            assert_eq!(value(no), None, "{no}");
        }
    }

    #[test]
    fn only_a_number_that_stands_nowhere_is_unknown() {
        let messages = [
            Message::User("Bill aur chawal ka total asha@example.in aur ravi12345@example.in ko mail karo, phone 98765 43210".into()),
            Message::Tool { id: "1".into(), content: "Amount due: Rs 2,365\nLast date: 14 January".into(), view: true },
            Message::Tool { id: "2".into(), content: "Basmati rice 5 kg Rs 620".into(), view: true },
            Message::Assistant { content: "The total is Rs 3,985.".into(), calls: vec![crate::sarvam::chat::ToolCall::default()] },
        ];
        assert_eq!(unknown("Bill 2365, rice ६२०, total 3,985 by 14 January 2027 at 5:30", &messages), ["3985"]);
        assert_eq!(unknown("Write to Ravi12345@example.in and aasha@example.in", &messages), ["aasha@example.in"]);
        assert_eq!(unknown("It costs Rs 1,999 in 2026", &messages), ["1999"]);
        let said = [Message::User("Meera at example dot in ko likho".into())];
        assert!(unknown("meera@example.in", &said).is_empty());
        assert_eq!(unknown("mira@example.in", &said), ["mira@example.in"]);
        assert!(unknown("Call 98765 43210 about 2,365", &messages).is_empty());
        assert_eq!(amounts("Everest 8849 m hai, aur total Rs 3,985 ya ₹40 ya 500 rupaye ya १,२०० रुपये"), "3,985 ; 40 ; 500 ; 1,200");
    }
}
