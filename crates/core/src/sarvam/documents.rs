//! Sarvam Document AI: reads a paper that the user chose: a bill, a card for a visit, a letter or a box of medicine.
//! Only the values below leave this file. Of a medicine that is the name and the expiry date, and never a dose.
//! The answer of Sarvam also has signed links to the file. Nothing here logs the answer or keeps it.
use std::time::Duration;

use chrono::{Datelike, Months, NaiveDate};
use serde::{Deserialize, Serialize};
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
/// How the same months begin in Hindi and Marathi. One month has more than one spelling, such as सितंबर and सितम्बर. It can also be printed short.
const HINDI_MONTHS: [&str; 12] = [
    "जन जनव जाने",
    "फर फरव फेब",
    "मार्च",
    "अप्र एप्र",
    "मई मे",
    "जून",
    "जुल",
    "अग अगस ऑग",
    "सित सप्ट",
    "अक्ट अक्तू ऑक्ट",
    "नव नवं नवम नोव्ह",
    "दिस डिस",
];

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

/// One value of a paper, as printed. It is empty when Dost did not find it on the page.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Field {
    pub value: String,
    /// False means "Not sure, please check".
    pub sure: bool,
}

/// Code decides this from the values that are on the paper, not the model.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Bill,
    /// Somebody must come somewhere: a hospital, a school, an office.
    Visit,
    Medicine,
    Letter,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Paper {
    pub kind: Kind,
    pub issuer: Field,
    /// To pay by the last date.
    pub amount: Field,
    pub amount_after: Field,
    /// The last date to pay, the day of a visit, or the day that a letter is about.
    pub due_date: Field,
    /// The same day as 2027-01-05, or None when the printed words do not name one day for sure.
    pub date: Option<String>,
    /// The month of a bill as printed, and as 2026-12 when that names one month for sure.
    pub period: Field,
    pub month: Option<String>,
    /// The time of a visit.
    pub time: Field,
    /// What a letter is about, and its most important sentence.
    pub subject: Field,
    pub point: Field,
    pub medicine: Field,
    pub expiry: Field,
    /// Sarvam read only a part of the file.
    pub partial: bool,
}

/// The name and the type that Sarvam gets. The name of the user's file stays on the computer.
fn kind(file: &[u8]) -> Result<(&'static str, &'static str)> {
    if file.len() > MOST_BYTES {
        return Err(Error::new("The file is larger than 10 MB. Choose a smaller one."));
    }
    if file.starts_with(b"%PDF-") {
        Ok(("paper.pdf", "application/pdf"))
    } else if file.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Ok(("paper.jpg", "image/jpeg"))
    } else if file.starts_with(b"\x89PNG\r\n\x1a\n") {
        Ok(("paper.png", "image/png"))
    } else {
        Err(Error::new("Choose a PDF, JPEG or PNG file."))
    }
}

fn schema() -> String {
    let text = |what: &str| json!({ "type": "string", "description": format!("{what}, exactly as printed, null when it is not readable") });
    json!({
        "type": "object",
        "properties": {
            "issuer": text("Who sent the bill, letter or card"),
            "amount_payable": text("Only on a bill: the amount to pay by the due date"),
            "amount_after_due_date": text("Only on a bill: the amount to pay after the due date"),
            "due_date": text("Only on a bill: the last date to pay without a late fee"),
            "bill_month": text("Only on a bill: the month or the period that it is for. Never the last date to pay"),
            "visit_date": text("Only when a person must come somewhere, such as a next visit to a doctor: the date of that visit. Never the date on which the paper was written"),
            "visit_time": text("The time of that visit"),
            "medicine_name": text("Only on the box or strip of a medicine: its name"),
            "expiry_date": text("Only on the box or strip of a medicine: the expiry date"),
            "subject": text("Only on a letter or notice: what it is about"),
            "event_date": text("Only on a letter or notice: the date on which something happens or by which something must be done. Never the date of the letter"),
            "main_point": {
                "type": "string",
                "description": "Only on a letter or notice: its most important sentence for the reader, with the place and the time, copied as printed. null on every other paper",
            },
        },
    })
    .to_string()
}

/// A multipart/form-data body with a file (its name, its kind and its bytes) and some short parts.
pub(super) fn form(boundary: &str, (name, mime, file): (&str, &str, &[u8]), parts: &[(&str, &str)]) -> Vec<u8> {
    let mut body = format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{name}\"\r\nContent-Type: {mime}\r\n\r\n").into_bytes();
    body.extend_from_slice(file);
    for (part, value) in parts {
        body.extend(format!("\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"{part}\"\r\n\r\n{value}").into_bytes());
    }
    body.extend(format!("\r\n--{boundary}--\r\n").into_bytes());
    body
}

/// Sends the file to Sarvam and waits for the values. `language` is the language of the user.
pub async fn read_paper(settings: &Settings, file: &[u8], language: &str, pace: Pace) -> Result<Paper> {
    let (name, mime) = kind(file)?;
    // "hi-IN" reads English too.
    let code = match to_text_code(language) {
        "" | "auto" => "hi-IN",
        code => code,
    };
    let boundary = format!("dost-{}", uuid::Uuid::new_v4().simple());
    let body = form(&boundary, (name, mime, file), &[("schema", &schema()), ("language", code)]);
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
            "failed" | "rejected" => return Err(Error::new("Sarvam could not read this file. Try a clearer picture, or the PDF of it.")),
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

/// One line of at most `most` letters. The words come from a file that anybody can have made.
fn clean(text: &str, most: usize) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    line.chars().filter(|c| !c.is_control()).take(most).collect()
}

const LINE: usize = 80;
/// The main sentence of a letter can be long.
const SENTENCE: usize = 300;

fn field(answer: &Value, name: &str, most: usize) -> Field {
    let note = &answer["annotations"][name];
    let found = note["sources"].as_array().is_some_and(|sources| !sources.is_empty());
    let value = answer["result"][name].as_str().map(|text| clean(text, most)).unwrap_or_default();
    // A value that is nowhere on the page is a guess, so it is not filled in. Its confidence says nothing.
    if value.is_empty() || value.eq_ignore_ascii_case("null") || !found {
        return Field::default();
    }
    Field { sure: note["confidence"].as_f64().is_some_and(|confidence| confidence >= SURE), value }
}

/// The values in the results of a job. The signed links in the same answer stay where they are.
pub fn read_result(answer: &Value, partial: bool) -> Paper {
    let line = |name: &str| field(answer, name, LINE);
    let is = |field: &Field| !field.value.is_empty();
    let (amount, last, visit, medicine) = (line("amount_payable"), line("due_date"), line("visit_date"), line("medicine_name"));
    // The card of a hospital can have a fee on it, and the bill of a chemist has medicines on it.
    let kind = if is(&last) || is(&amount) && !is(&visit) {
        Kind::Bill
    } else if is(&medicine) {
        Kind::Medicine
    } else if is(&visit) {
        Kind::Visit
    } else {
        Kind::Letter
    };
    let mut paper = Paper { kind, issuer: line("issuer"), partial, ..Paper::default() };
    match kind {
        Kind::Bill => {
            (paper.amount, paper.amount_after, paper.due_date, paper.period) = (amount, line("amount_after_due_date"), last, line("bill_month"));
            paper.month = read_month(&paper.period.value).map(|month| month.format("%Y-%m").to_string());
        }
        Kind::Visit => (paper.due_date, paper.time) = (visit, line("visit_time")),
        // Nothing else of a medicine counts, so nobody can take it for advice.
        Kind::Medicine => (paper.issuer, paper.medicine, paper.expiry) = (Field::default(), medicine, line("expiry_date")),
        Kind::Letter => {
            (paper.due_date, paper.subject, paper.point) = (line("event_date"), line("subject"), field(answer, "main_point", SENTENCE));
        }
    }
    paper.date = read_date(&paper.due_date.value).map(|date| date.format("%Y-%m-%d").to_string());
    paper
}

/// The digits of Indian scripts are at the same place in each block of 128 characters.
pub(crate) fn ascii_digit(c: char) -> char {
    let code = u32::from(c);
    match code % 0x80 {
        place @ 0x66..=0x6F if (0x900..0xD80).contains(&code) => char::from_digit(place - 0x66, 10).unwrap_or(c),
        _ => c,
    }
}

/// Day first, as in India. None when the printed words do not name one day for sure.
pub fn read_date(printed: &str) -> Option<NaiveDate> {
    // "फ़रवरी" and "फरवरी" are the same word.
    let plain = printed.chars().map(ascii_digit).collect::<String>().to_lowercase().replace('\u{93c}', "").replace('\u{95e}', "फ");
    // The virama is a part of a Hindi word, not a space.
    let parts: Vec<&str> = plain.split(|c: char| !c.is_alphanumeric() && c != '\u{94d}').filter(|part| !part.is_empty()).collect();
    let [first, second, third] = parts[..] else { return None };
    let number = |word: &str| {
        let digits = ["st", "nd", "rd", "th"].into_iter().find_map(|end| word.strip_suffix(end)).unwrap_or(word);
        digits.parse::<u32>().ok()
    };
    let month = |word: &str| {
        // A name of two letters is a whole word: "मे" is May, and "मेरा" and "माह" (month) are not.
        let begins = |hindi: &str| word == hindi || hindi.chars().count() > 2 && word.starts_with(hindi);
        let is = |(name, hindi): (&str, &str)| word.len() >= 3 && name.starts_with(word) || hindi.split(' ').any(begins);
        (1u32..).zip(MONTHS.into_iter().zip(HINDI_MONTHS)).find(|(_, names)| is(*names)).map(|(month, _)| month)
    };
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

/// The month of a bill: "Dec 2026", "12/2026" or "01/12/2026 to 31/12/2026". Of a period it is the month in which it ends.
pub fn read_month(printed: &str) -> Option<NaiveDate> {
    let day = |text: &str| read_date(text).or_else(|| read_date(&format!("1 {text}")));
    let ends = [" to ", " - ", " – ", " से "].into_iter().filter_map(|word| printed.rsplit_once(word));
    ends.map(|(_, end)| end).chain([printed]).find_map(|text| day(text.trim()))?.with_day(1)
}

/// The first day after the month of an expiry date: "02/2027", "FEB 2027", "02/27". A full date counts as its own month.
fn end_of_month(printed: &str) -> Option<NaiveDate> {
    let day = read_date(printed).or_else(|| read_date(&format!("1 {printed}")))?;
    day.with_day(1)?.checked_add_months(Months::new(1))
}

/// "5 January 2027"
pub fn long_date(date: NaiveDate) -> String {
    format!("{} {} {}", date.day(), date.format("%B"), date.year())
}

impl Paper {
    /// The day that counts, when it was read for sure and is not over.
    pub fn day(&self, today: NaiveDate) -> Option<NaiveDate> {
        self.known().filter(|day| self.due_date.sure && *day >= today)
    }

    fn known(&self) -> Option<NaiveDate> {
        self.date.as_deref().and_then(|date| NaiveDate::parse_from_str(date, "%Y-%m-%d").ok())
    }

    /// Does the user see fields that they can correct, and a button for a reminder?
    pub fn has_form(&self) -> bool {
        self.kind != Kind::Medicine && !self.is_empty()
    }

    fn is_empty(&self) -> bool {
        [&self.issuer, &self.amount, &self.due_date, &self.subject, &self.point, &self.medicine].iter().all(|field| field.value.is_empty())
    }

    /// What Dost says about the paper, in English. A value that is not sure is never said as a fact.
    pub fn sentence(&self, today: NaiveDate) -> String {
        if self.is_empty() {
            return "I could not read this paper. Take the picture again in good light, with the whole paper in it.".to_owned();
        }
        let mut said = Vec::new();
        if self.partial {
            said.push("Sarvam read only a part of the file.".to_owned());
        }
        let what = match self.kind {
            Kind::Bill => "bill",
            Kind::Visit | Kind::Medicine => "paper",
            Kind::Letter => "letter",
        };
        if self.issuer.sure {
            said.push(format!("This {what} is from {}.", self.issuer.value));
        }
        match self.kind {
            Kind::Bill => {
                said.push(if self.amount.sure {
                    format!("You have to pay {}.", self.amount.value)
                } else {
                    "I could not read the amount for sure. Please check it on the bill.".to_owned()
                });
                self.say_day(&mut said, "The last date is", "the last date", today);
                if self.amount_after.sure {
                    said.push(format!("After the last date it is {}.", self.amount_after.value));
                }
            }
            Kind::Visit => {
                self.say_day(&mut said, "The visit is on", "the date of the visit", today);
                if self.time.sure {
                    said.push(format!("The time is {}.", self.time.value));
                }
            }
            Kind::Medicine => {
                said.push(if self.medicine.sure {
                    format!("The name of this medicine is {}.", self.medicine.value)
                } else {
                    "I could not read the name of this medicine for sure.".to_owned()
                });
                said.push(if self.expiry.sure {
                    format!("The expiry date on it is {}.", self.expiry.value)
                } else {
                    "I could not read the expiry date for sure. Please check it.".to_owned()
                });
                if self.expiry.sure && end_of_month(&self.expiry.value).is_some_and(|end| end <= today) {
                    said.push("That date is over.".to_owned());
                }
                said.push("I do not say how to take it. Please ask your doctor or your chemist.".to_owned());
            }
            Kind::Letter if self.due_date.value.is_empty() => {}
            Kind::Letter => self.say_day(&mut said, "The day in it is", "the day in it", today),
        }
        said.join(" ")
    }

    fn say_day(&self, said: &mut Vec<String>, is: &str, what: &str, today: NaiveDate) {
        match self.known() {
            Some(day) if self.due_date.sure => {
                said.push(format!("{is} {}.", long_date(day)));
                match (day - today).num_days() {
                    ..0 => said.push("That date is over.".to_owned()),
                    0 => said.push("That is today.".to_owned()),
                    1 => said.push("That is tomorrow.".to_owned()),
                    _ => {}
                }
            }
            None if !self.due_date.value.is_empty() => {
                said.push(format!("The paper says \"{}\" as {what}. Which date is that? Please choose it.", self.due_date.value));
            }
            _ => said.push(format!("I am not sure of {what}. Please check it.")),
        }
    }

    /// The words of a reminder for this paper.
    pub fn reminder(&self, date: NaiveDate) -> String {
        let detail = match self.kind {
            Kind::Bill => &self.amount,
            Kind::Visit => &self.time,
            Kind::Medicine | Kind::Letter => &self.subject,
        };
        reminder(self.kind, &self.issuer.value, &detail.value, date)
    }
}

/// The words of a reminder, from the values that the user saw and could correct. `detail` is the amount of a bill, the time of a visit
/// or the subject of a letter.
pub fn reminder(kind: Kind, issuer: &str, detail: &str, date: NaiveDate) -> String {
    let (issuer, detail, day) = (clean(issuer, LINE), clean(detail, LINE), long_date(date));
    let with = |before: &str, words: &str| if words.is_empty() { String::new() } else { format!("{before}{words}") };
    match kind {
        Kind::Bill => {
            let what = match (detail.is_empty(), issuer.is_empty()) {
                (false, false) => format!("{detail} to {issuer}"),
                (false, true) => detail,
                (true, false) => format!("the bill from {issuer}"),
                (true, true) => "the bill".to_owned(),
            };
            format!("Pay {what} by {day}")
        }
        Kind::Visit => format!("Visit{} on {day}{}", with(" to ", &issuer), with(" at ", &detail)),
        Kind::Medicine | Kind::Letter => format!("Letter{}{}: {day}", with(" from ", &issuer), with(" about ", &detail)),
    }
}
