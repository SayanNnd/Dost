//! What people do with a phone each day, with the functions of Android itself: alarms, calls, SMS, dates and switches. It is faster and surer than
//! tapping through an app.
use std::rc::Rc;

use dost_core::{
    Error, Result,
    agent::tool::{Args, Facts, Output, Tool, text},
};
use serde_json::{Value, json};

use crate::tools::{Hand, sentence};

/// "18:05" or "6:05 pm" as minutes of the day.
fn minutes(time: &str) -> Option<u32> {
    let time = time.trim().to_lowercase();
    let (digits, half) = match (time.strip_suffix("am"), time.strip_suffix("pm")) {
        (Some(rest), _) => (rest, Some(0)),
        (_, Some(rest)) => (rest, Some(12)),
        _ => (time.as_str(), None),
    };
    let (hour, minute) = digits.trim().split_once(':').unwrap_or((digits.trim(), "0"));
    let (hour, minute): (u32, u32) = (hour.parse().ok()?, minute.parse().ok()?);
    let hour = match half {
        Some(add) if (1..=12).contains(&hour) => hour % 12 + add,
        Some(_) => return None,
        None => hour,
    };
    (hour < 24 && minute < 60).then_some(hour * 60 + minute)
}

/// A number as the user or a page writes it. None for a name.
fn as_number(to: &str) -> Result<Option<String>> {
    // *401*, *21* and others send the calls and codes of the user to somebody else. Fraud uses them.
    if to.contains(['*', '#']) {
        return Err(Error::new("Dost does not dial codes with * or #, because some of them send the user's calls to another phone. The user can dial it."));
    }
    let digits: String = to.chars().filter(char::is_ascii_digit).collect();
    let only = to.chars().all(|c| c.is_ascii_digit() || " +-()".contains(c));
    Ok((only && (3..=15).contains(&digits.len())).then(|| if to.trim().starts_with('+') { format!("+{digits}") } else { digits }))
}

fn end(number: &str) -> String {
    let digits: Vec<char> = number.chars().filter(char::is_ascii_digit).collect();
    digits[digits.len().saturating_sub(4)..].iter().collect()
}

struct Person {
    name: String,
    number: String,
}

impl Person {
    fn words(&self) -> String {
        if self.name.is_empty() { self.number.clone() } else { format!("{}, number ending in {}", self.name, end(&self.number)) }
    }
}

/// The one contact that is meant. The model sees only the last digits of the numbers.
fn choose(found: &Value, name: &str, ending: &str) -> Result<Person> {
    let word = |v: &Value, key: &str| v[key].as_str().unwrap_or_default().trim().to_owned();
    let plain = |name: &str| name.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    let ending: String = ending.chars().filter(char::is_ascii_digit).collect();
    let mut all: Vec<_> = found.as_array().into_iter().flatten().filter(|p| ending.is_empty() || end(&word(p, "number")).ends_with(&end(&ending))).collect();
    if all.iter().any(|p| plain(&word(p, "name")) == plain(name)) {
        all.retain(|p| plain(&word(p, "name")) == plain(name));
    }
    match all.as_slice() {
        [] => Err(Error::new(format!(
            "No contact with a phone number fits \"{name}\". Try the name in English letters or in another spelling one time. Then ask the user, and never guess a number."
        ))),
        [one] => Ok(Person { name: word(one, "name"), number: word(one, "number") }),
        _ => {
            let list: Vec<_> =
                all.iter().take(8).map(|p| format!("- {} ({}), number ending in {}", word(p, "name"), word(p, "kind"), end(&word(p, "number")))).collect();
            Err(Error::new(format!(
                "Several numbers fit, so nothing was done. Ask the user which one, then call this again with the full name, and with the last four digits as ending:\n{}",
                list.join("\n")
            )))
        }
    }
}

impl Hand {
    async fn person(&self, args: &Args) -> Result<Person> {
        let to = text(args, "to");
        if let Some(number) = as_number(&to)? {
            return Ok(Person { name: String::new(), number });
        }
        if to.trim().is_empty() {
            return Err(Error::new("Say who: a name from the contacts or a number."));
        }
        choose(&self.phone.call("contacts", json!({ "name": to.trim() })).await?, &to, &text(args, "ending"))
    }

    async fn alarm(&self, args: &Args) -> Result<Output> {
        let label = text(args, "label");
        let seconds = args.get("timer_seconds").and_then(|v| v.as_u64().or_else(|| v.as_str()?.parse().ok())).filter(|s| *s > 0);
        let call = match (seconds, minutes(&text(args, "time"))) {
            (Some(s), _) if s > 86_400 => return Err(Error::new("A timer can have 24 hours at most. Use time for an alarm.")),
            (Some(s), _) => json!({ "seconds": s, "label": label }),
            (None, Some(m)) => json!({ "hour": m / 60, "minute": m % 60, "label": label, "days": args.get("days").cloned().unwrap_or_else(|| json!([])) }),
            (None, None) => return Err(Error::new("Give time like 06:30, or timer_seconds.")),
        };
        Ok(Output::text(sentence(self.phone.call("alarm", call).await?)))
    }
}

pub(crate) fn daily_tools(hand: &Rc<Hand>) -> Vec<Tool> {
    macro_rules! with {
        (|$hand:ident, $args:pat_param| $body:expr) => {{
            let hand = hand.clone();
            move |$args| {
                let $hand = hand.clone();
                async move { $body }
            }
        }};
    }
    let to =
        json!({ "type": "string", "description": "The name in the contacts, as the user says it, in English letters: Mummy. Or a number that the user gave." });
    let ending = json!({ "type": "string", "description": "The last four digits, only when several numbers fit." });
    vec![
        Tool::new(
            "alarm",
            "Set an alarm or start a timer in the clock of the phone. To wake the user or to ring. To remind them of something or to do a task later, use do_later when you have it.",
            json!({
                "time": { "type": "string", "description": "When an alarm rings, 24 hours: 06:30. The next time that the clock shows it." },
                "days": { "type": "array", "items": { "type": "string", "enum": ["mon", "tue", "wed", "thu", "fri", "sat", "sun"] }, "description": "Only for an alarm that comes each week on these days." },
                "timer_seconds": { "type": "integer", "description": "For a timer: how long. 600 is ten minutes." },
                "label": { "type": "string" },
            }),
            &[],
            with!(|h, args| h.alarm(&args).await),
        ),
        Tool::new(
            "call",
            "Call a person or a number with the phone app. Dost asks the user before it dials. For a WhatsApp call, open the chat there.",
            json!({ "to": to, "ending": ending }),
            &["to"],
            with!(|h, args| {
                let person = h.person(&args).await?;
                let said = sentence(h.phone.call("dial", json!({ "number": person.number })).await?);
                Ok(Output::text(format!("{said} ({})", person.words())))
            }),
        )
        .always_ask(with!(|h, args| {
            let person = h.person(&args).await?;
            Ok(Some(Facts { action: format!("call {}", person.words()), app: "Phone".into(), place: person.words() }))
        }))
        .asks("call"),
        Tool::new(
            "sms",
            "Write an SMS: it opens the messages app with the person and the text filled in. It does not send. Read the view, then click Send if the user wanted to send it.",
            json!({ "to": to, "ending": ending, "text": { "type": "string" } }),
            &["to", "text"],
            with!(|h, args| {
                let person = h.person(&args).await?;
                h.opens(
                    "sms",
                    json!({ "number": person.number, "text": text(&args, "text") }),
                    Some(format!("The SMS to {} is written and not sent.", person.words())),
                )
                .await
            }),
        ),
        Tool::new(
            "event",
            "Put a date in the calendar of the phone: it opens the new event filled in. Read the view, then click Save.",
            json!({
                "title": { "type": "string" },
                "start": { "type": "string", "description": "Local date and time: 2026-12-31T18:00. Only a date means the whole day." },
                "minutes": { "type": "integer", "description": "How long. 60 when you leave it out." },
                "place": { "type": "string" },
            }),
            &["title", "start"],
            with!(|h, args| h.opens("event", Value::Object(args), Some("The event is filled in and not saved.".into())).await),
        ),
        Tool::new(
            "phone_setting",
            "Change something of the phone. torch and do_not_disturb: on or off. brightness, volume, ring_volume and alarm_volume: 0 to 100. ringer: normal, vibrate or silent. \
             For the others Android lets only a tap do it: this opens the right page, and then you click the switch there.",
            json!({
                "what": { "type": "string", "enum": ["torch", "brightness", "volume", "ring_volume", "alarm_volume", "ringer", "do_not_disturb",
                    "wifi", "bluetooth", "mobile_data", "airplane_mode", "hotspot", "location", "battery", "display", "sound", "storage", "date"] },
                "value": { "type": "string", "description": "on, off, a number, or normal, vibrate, silent." },
            }),
            &["what"],
            with!(|h, args| {
                let (what, value) = (text(&args, "what"), text(&args, "value").to_lowercase());
                let call = json!({ "what": what, "value": value });
                // These change at once. The others open a page.
                if ["torch", "brightness", "volume", "ring_volume", "alarm_volume", "ringer", "do_not_disturb"].contains(&what.as_str()) {
                    let said = sentence(h.phone.call("setting", call).await?);
                    // The first time, Android wants the user to allow it on a page.
                    return if said.starts_with("Opened") { h.with_view(said).await } else { Ok(Output::text(said)) };
                }
                h.opens("setting", call, None).await
            }),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_times_and_numbers() {
        assert_eq!(["06:30", "6:30 PM", "12 am", "12:15pm", "23:59"].map(minutes), [Some(390), Some(1110), Some(0), Some(735), Some(1439)]);
        assert_eq!(["25:00", "13 pm", "", "soon"].map(minutes), [None; 4]);
        assert_eq!(as_number("+91 98765-43210").unwrap().as_deref(), Some("+919876543210"));
        assert_eq!(as_number("112").unwrap().as_deref(), Some("112"));
        assert_eq!(as_number("Mummy").unwrap(), None);
        assert!(as_number("*401*9876543210#").is_err());
    }

    #[test]
    fn takes_the_person_who_is_meant_and_never_guesses() {
        let found = json!([
            { "name": "Mummy ❤️", "number": "+91 98765 43210", "kind": "Mobile" },
            { "name": "Mummy Office", "number": "011 2345 6789", "kind": "Work" },
        ]);
        assert_eq!(choose(&found, "mummy", "").unwrap().number, "+91 98765 43210");
        assert_eq!(choose(&found, "Mum", "6789").unwrap().name, "Mummy Office");
        let why = choose(&found, "Mum", "").err().unwrap().to_string();
        assert!(why.contains("ending in 3210") && why.contains("ending in 6789") && !why.contains("98765"), "{why}");
        assert!(choose(&json!([]), "Papa", "").is_err());
    }
}
