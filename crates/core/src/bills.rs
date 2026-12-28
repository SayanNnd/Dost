//! Two bills of one company next to each other. Sarvam reads each file, the user can correct the values, and code compares them. So every number
//! comes from a bill that the user chose. A value that is missing or does not fit becomes a question, and never a guess. Nothing here sends anything.
use chrono::{Datelike, Months, NaiveDate};
use serde::{Deserialize, Serialize};

use crate::sarvam::documents::{ascii_digit, long_date};

/// The values as the user sees them.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Bill {
    pub issuer: String,
    /// The month of the bill, as 2026-12.
    pub month: String,
    pub amount: String,
    /// The last date to pay, as 2027-01-05. It can be empty.
    pub date: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Compared {
    /// What the user must answer first. Then there is no draft.
    pub question: String,
    /// The bills can be compared as they are, when the user says so.
    pub may_go_on: bool,
    /// A text for somebody else, which the user can edit.
    pub draft: String,
}

/// "₹1,550.00", "1,550/-" and "Rs. १,५५०" in paise. None when the text has no amount, more than one, one below zero, or a credit ("CR").
pub fn paise(amount: &str) -> Option<i64> {
    let credit = amount.to_lowercase().split(|c: char| !c.is_alphabetic()).any(|word| word == "cr" || word == "credit");
    if credit || amount.split_once(['-', '−']).is_some_and(|(_, rest)| rest.chars().any(char::is_numeric)) {
        return None;
    }
    let mut plain: String = amount.chars().map(ascii_digit).filter(|c| *c != ',').collect();
    // "₹.50" is half a rupee, and "Rs.50" is fifty.
    if let Some(rest) = plain.trim_start().strip_prefix("₹.").filter(|rest| rest.starts_with(|c: char| c.is_ascii_digit())) {
        plain = format!("0.{rest}");
    }
    let mut found = plain.split(|c: char| !c.is_ascii_digit() && c != '.').map(|part| part.trim_matches('.')).filter(|part| !part.is_empty());
    let (number, None) = (found.next()?, found.next()) else { return None };
    let (whole, part) = number.split_once('.').unwrap_or((number, ""));
    let part = match part.len() {
        0 => 0,
        1 => part.parse::<i64>().ok()? * 10,
        2 => part.parse().ok()?,
        _ => return None,
    };
    whole.parse::<i64>().ok()?.checked_mul(100)?.checked_add(part)
}

/// 12345650 paise are "₹1,23,456.50".
fn rupees(paise: i64) -> String {
    let (whole, part) = ((paise / 100).to_string(), paise % 100);
    let (start, end) = whole.split_at(whole.len().saturating_sub(3));
    let mut text = String::new();
    for (i, digit) in start.chars().enumerate() {
        if i > 0 && (start.len() - i) % 2 == 0 {
            text.push(',');
        }
        text.push(digit);
    }
    let comma = if start.is_empty() { "" } else { "," };
    let part = if part == 0 { String::new() } else { format!(".{part:02}") };
    format!("₹{text}{comma}{end}{part}")
}

fn month_name(month: NaiveDate) -> String {
    format!("{} {}", month.format("%B"), month.year())
}

/// "Bijli Board Ltd." and "BIJLI BOARD" are the same company.
fn same_company(one: &str, other: &str) -> bool {
    let plain = |name: &str| name.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    let (one, other) = (plain(one), plain(other));
    one.contains(&other) || other.contains(&one)
}

/// `anyway`: the user saw the question and wants the two bills as they are.
pub fn compare(bills: &[Bill; 2], anyway: bool) -> Compared {
    let ask = |question: String, may_go_on: bool| Compared { question, may_go_on, ..Compared::default() };
    let mut known = Vec::new();
    for (bill, name) in bills.iter().zip(["first", "second"]) {
        let Ok(month) = NaiveDate::parse_from_str(&format!("{}-01", bill.month.trim()), "%Y-%m-%d") else {
            return ask(format!("Which month is the {name} bill for? Choose the month."), false);
        };
        let Some(amount) = paise(&bill.amount) else {
            return ask(format!("What is the amount of the {name} bill? Write one amount, as it is on the paper."), false);
        };
        known.push((month, amount, bill));
    }
    known.sort_by_key(|(month, ..)| *month);
    let [(before, old, first), (month, new, last)] = known[..] else { return Compared::default() };
    if before == month {
        return ask(format!("Both bills are for {}. Choose the bill of another month, or correct the month.", month_name(month)), false);
    }
    if !anyway && !same_company(&first.issuer, &last.issuer) {
        return ask(
            format!(
                "One bill is from {} and the other one is from {}. Do they belong together?",
                first.issuer.trim(),
                last.issuer.trim().trim_end_matches('.')
            ),
            true,
        );
    }
    let next = before + Months::new(1);
    if !anyway && next != month {
        let more = if next + Months::new(1) == month { "is" } else { "and later months are" };
        return ask(format!("The bill for {} {more} missing. Choose it, or compare these two bills as they are.", month_name(next)), true);
    }
    let company = last.issuer.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut draft = if company.is_empty() { String::new() } else { format!("{company}: ") };
    draft.push_str(&format!("The bill for {} is {}. For {} it was {}. ", month_name(month), rupees(new), month_name(before), rupees(old)));
    let more = (new - old).abs();
    let share = if old > 0 { format!(" ({}%)", (more * 200 + old) / (old * 2)) } else { String::new() };
    draft.push_str(&match new.cmp(&old) {
        std::cmp::Ordering::Equal => "That is the same amount.".to_owned(),
        std::cmp::Ordering::Greater => format!("That is {} more{share}.", rupees(more)),
        std::cmp::Ordering::Less => format!("That is {} less{share}.", rupees(more)),
    });
    if let Ok(day) = NaiveDate::parse_from_str(last.date.trim(), "%Y-%m-%d") {
        draft.push_str(&format!(" The last date to pay is {}.", long_date(day)));
    }
    Compared { draft, ..Compared::default() }
}
