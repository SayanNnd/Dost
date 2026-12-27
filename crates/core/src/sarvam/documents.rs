//! Sarvam Document AI: reads a bill that the user chose. Only the four values of the bill leave this file.
//! The answer of Sarvam also has signed links to the file. Nothing here logs the answer or keeps it.
use std::time::Duration;

use chrono::{Datelike, NaiveDate};
use serde::Serialize;
use serde_json::{Value, json};

use super::http::{get, post_as};
use crate::{
    Error, Result,
    languages::to_text_code,
    rt,
    settings::Settings,
    usage::{self, Count},
};

pub const MOST_BYTES: usize = 10 * 1024 * 1024;
/// Below this, Dost asks the user to check a value.
const SURE: f64 = 0.9;
const MONTHS: [&str; 12] = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];

/// How often Dost asks if Sarvam is ready, and when it gives up.
#[derive(Debug, Clone, Copy)]
pub struct Pace {
    pub every: Duration,
    pub most: Duration,
}

impl Default for Pace {
    fn default() -> Self {
        Self { every: Duration::from_millis(1500), most: Duration::from_secs(60) }
    }
}

/// One value of a bill, as printed. It is empty when Dost did not find it on the page.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Field {
    pub value: String,
    /// False means "Not sure, please check".
    pub sure: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bill {
    pub issuer: Field,
    /// To pay by the last date.
    pub amount: Field,
    pub amount_after: Field,
    pub due_date: Field,
    /// The last date as 2027-01-05, or None when the printed words do not name one day for sure.
    pub date: Option<String>,
    /// Sarvam read only a part of the file.
    pub partial: bool,
}

/// The name and the type that Sarvam gets. The name of the user's file stays on the computer.
fn kind(file: &[u8]) -> Result<(&'static str, &'static str)> {
    if file.len() > MOST_BYTES {
        return Err(Error::new("The file is larger than 10 MB. Choose a smaller one."));
    }
    if file.starts_with(b"%PDF-") {
        Ok(("bill.pdf", "application/pdf"))
    } else if file.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Ok(("bill.jpg", "image/jpeg"))
    } else if file.starts_with(b"\x89PNG\r\n\x1a\n") {
        Ok(("bill.png", "image/png"))
    } else {
        Err(Error::new("Choose a PDF, JPEG or PNG file."))
    }
}

fn schema() -> String {
    let text = |what: &str| json!({ "type": "string", "description": format!("{what}, exactly as printed, null when it is not readable") });
    json!({
        "type": "object",
        "properties": {
            "issuer": text("Who sent the bill"),
            "amount_payable": text("The amount to pay by the due date"),
            "amount_after_due_date": text("The amount to pay after the due date"),
            "due_date": text("The last date to pay without a late fee"),
        },
    })
    .to_string()
}

/// A multipart/form-data body with the parts `file`, `schema` and `language`.
fn form(boundary: &str, name: &str, mime: &str, file: &[u8], schema: &str, language: &str) -> Vec<u8> {
    let mut body = format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{name}\"\r\nContent-Type: {mime}\r\n\r\n").into_bytes();
    body.extend_from_slice(file);
    for (part, value) in [("schema", schema), ("language", language)] {
        body.extend(format!("\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"{part}\"\r\n\r\n{value}").into_bytes());
    }
    body.extend(format!("\r\n--{boundary}--\r\n").into_bytes());
    body
}

/// Sends the file to Sarvam and waits for the values. `language` is the language of the user.
pub async fn read_bill(settings: &Settings, file: &[u8], language: &str, pace: Pace) -> Result<Bill> {
    let (name, mime) = kind(file)?;
    // "hi-IN" reads English too.
    let code = match to_text_code(language) {
        "" | "auto" => "hi-IN",
        code => code,
    };
    let boundary = format!("dost-{}", uuid::Uuid::new_v4().simple());
    let body = form(&boundary, name, mime, file, &schema(), code);
    let content = format!("multipart/form-data; boundary={boundary}");
    let started: Value = post_as(settings, "/doc-ai/v1/job/extract", &content, body).await?.json().await?;
    let job = started["job_id"]
        .as_str()
        .filter(|id| !id.is_empty() && !id.contains(['/', '\\', '?', '#', '%']))
        .ok_or_else(|| Error::new("Sarvam did not start to read the file."))?;
    let (status, answer) = rt::within(pace.most, finish(settings, job, pace.every))
        .await
        .ok_or_else(|| Error::new("Sarvam needs too long for this file. Please try again."))??;
    count(&status, &answer, file, mime);
    Ok(read_result(&answer, status_of(&status) == "partially_completed"))
}

fn status_of(answer: &Value) -> String {
    answer["status"].as_str().or_else(|| answer["job_state"].as_str()).unwrap_or_default().to_ascii_lowercase()
}

/// The last status and the results of a job.
async fn finish(settings: &Settings, job: &str, every: Duration) -> Result<(Value, Value)> {
    loop {
        rt::sleep(every).await;
        let status: Value = get(settings, &format!("/doc-ai/v1/job/{job}/status")).await?.json().await?;
        match status_of(&status).as_str() {
            "completed" | "partially_completed" => {
                let answer = get(settings, &format!("/doc-ai/v1/job/{job}/results")).await?.json().await?;
                return Ok((status, answer));
            }
            "failed" | "rejected" => return Err(Error::new("Sarvam could not read this file. Try a clearer picture or the PDF of the bill.")),
            _ => {}
        }
    }
}

/// The pages for the dashboard. When Sarvam does not say how many, Dost counts them in the file.
fn count(status: &Value, answer: &Value, file: &[u8], mime: &str) {
    let said = [status, answer]
        .iter()
        .find_map(|from| ["total_pages", "num_pages", "page_count", "pages_total", "pages_processed"].iter().find_map(|key| from[*key].as_u64()));
    let found = || -> u64 {
        if mime != "application/pdf" {
            return 1;
        }
        let marks: [&[u8]; 2] = [b"/Type /Page", b"/Type/Page"];
        marks.iter().map(|mark| file.windows(mark.len() + 1).filter(|w| w.starts_with(mark) && w[mark.len()] != b's').count() as u64).sum()
    };
    let pages = said.unwrap_or_else(found);
    // A PDF can hide its pages in a packed part. It has at least one.
    usage::count(usage::DOCUMENTS, Count { requests: 1, pages: pages.max(1), unknown: u64::from(pages == 0), ..Count::default() });
}

/// One line of at most 80 letters. The words come from a file that anybody can have made.
fn clean(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    line.chars().filter(|c| !c.is_control()).take(80).collect()
}

fn field(answer: &Value, name: &str) -> Field {
    let note = &answer["annotations"][name];
    let found = note["sources"].as_array().is_some_and(|sources| !sources.is_empty());
    let value = answer["result"][name].as_str().map(clean).unwrap_or_default();
    // A value that is nowhere on the page is a guess, so it is not filled in. Its confidence says nothing.
    if value.is_empty() || value.eq_ignore_ascii_case("null") || !found {
        return Field::default();
    }
    Field { sure: note["confidence"].as_f64().is_some_and(|confidence| confidence >= SURE), value }
}

/// The values in the results of a job. The signed links in the same answer stay where they are.
pub fn read_result(answer: &Value, partial: bool) -> Bill {
    let due_date = field(answer, "due_date");
    Bill {
        issuer: field(answer, "issuer"),
        amount: field(answer, "amount_payable"),
        amount_after: field(answer, "amount_after_due_date"),
        date: read_date(&due_date.value).map(|date| date.format("%Y-%m-%d").to_string()),
        due_date,
        partial,
    }
}

/// The digits of Indian scripts are at the same place in each block of 128 characters.
fn ascii_digit(c: char) -> char {
    let code = u32::from(c);
    match code % 0x80 {
        place @ 0x66..=0x6F if (0x900..0xD80).contains(&code) => char::from_digit(place - 0x66, 10).unwrap_or(c),
        _ => c,
    }
}

/// Day first, as in India. None when the printed words do not name one day for sure.
pub fn read_date(printed: &str) -> Option<NaiveDate> {
    let plain = printed.chars().map(ascii_digit).collect::<String>().to_lowercase();
    let parts: Vec<&str> = plain.split(|c: char| !c.is_alphanumeric()).filter(|part| !part.is_empty()).collect();
    let [first, second, third] = parts[..] else { return None };
    let number = |word: &str| {
        let digits = ["st", "nd", "rd", "th"].into_iter().find_map(|end| word.strip_suffix(end)).unwrap_or(word);
        digits.parse::<u32>().ok()
    };
    let month = |word: &str| (1u32..).zip(MONTHS).find(|(_, name)| word.len() >= 3 && name.starts_with(word)).map(|(month, _)| month);
    let year = |word: &str| match (word.len(), word.parse::<u32>().ok()?) {
        (4, year) => Some(year),
        (2, year) => Some(2000 + year),
        _ => None,
    };
    let (day, month, year) = match (number(first), number(second)) {
        (Some(y), Some(m)) if first.len() == 4 => (number(third)?, m, y),
        (Some(d), Some(m)) => (d, m, year(third)?),
        (Some(d), None) => (d, month(second)?, year(third)?),
        (None, Some(d)) => (d, month(first)?, year(third)?),
        (None, None) => return None,
    };
    NaiveDate::from_ymd_opt(i32::try_from(year).ok()?, month, day).filter(|date| (2000..2100).contains(&date.year()))
}

/// "5 January 2027"
pub fn long_date(date: NaiveDate) -> String {
    format!("{} {} {}", date.day(), date.format("%B"), date.year())
}

impl Bill {
    /// What Dost says about the bill, in English. A value that is not sure is never said as a fact.
    pub fn sentence(&self, today: NaiveDate) -> String {
        let mut said = Vec::new();
        if self.partial {
            said.push("Sarvam read only a part of the file.".to_owned());
        }
        if self.issuer.sure {
            said.push(format!("This bill is from {}.", self.issuer.value));
        }
        said.push(if self.amount.sure {
            format!("You have to pay {}.", self.amount.value)
        } else {
            "I could not read the amount for sure. Please check it on the bill.".to_owned()
        });
        let date = self.date.as_deref().and_then(|date| NaiveDate::parse_from_str(date, "%Y-%m-%d").ok());
        match date {
            Some(date) if self.due_date.sure => {
                said.push(format!("The last date is {}.", long_date(date)));
                if date < today {
                    said.push("That date is over.".to_owned());
                }
            }
            None if !self.due_date.value.is_empty() => {
                said.push(format!("The bill says \"{}\" as the last date. Which date is that? Please choose it.", self.due_date.value));
            }
            _ => said.push("I am not sure of the last date. Please check it.".to_owned()),
        }
        if self.amount_after.sure {
            said.push(format!("After the last date it is {}.", self.amount_after.value));
        }
        said.push("Check the values, then you can save a reminder.".to_owned());
        said.join(" ")
    }
}

/// The words of a reminder, from the values that the user saw and could correct.
pub fn reminder(issuer: &str, amount: &str, date: NaiveDate) -> String {
    let (issuer, amount) = (clean(issuer), clean(amount));
    let what = match (amount.is_empty(), issuer.is_empty()) {
        (false, false) => format!("{amount} to {issuer}"),
        (false, true) => amount,
        (true, false) => format!("the bill from {issuer}"),
        (true, true) => "the bill".to_owned(),
    };
    format!("Pay {what} by {}", long_date(date))
}
