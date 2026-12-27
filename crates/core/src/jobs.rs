//! Work that goes on in the background while the user does something else: what goes in, what comes out, and what the pages prove.
//! The model writes the report. Code decides which price is proven, and the report says it for each one.
use std::{collections::HashMap, fmt::Write, sync::LazyLock};

use regex_lite::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    Error, LocalBoxFuture, Result, Signal,
    sarvam::{meetings::numbers, posts::MOST_LETTERS},
};

/// Everything that a worker gets. Nothing else of the user goes with it: no chat, no screen, no memory, no file.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Order {
    pub id: String,
    /// The words of the user.
    pub request: String,
    /// What the user added for the worker, or empty.
    pub facts: String,
    /// The most that this job may cost, in rupees.
    pub most: f64,
}

impl Order {
    pub fn check(&self) -> Result<()> {
        if self.request.trim().is_empty() {
            return Err(Error::new("Say what Dost should find out."));
        }
        if self.request.chars().count() + self.facts.chars().count() > MOST_LETTERS {
            return Err(Error::new("This is too long. Use at most 3000 letters."));
        }
        Ok(())
    }
}

/// One thing of a comparison, such as a laptop.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Row {
    pub name: String,
    /// With its currency, such as "₹74,990". Empty when there is none.
    pub price: String,
    /// The address of the page with this price.
    pub source: String,
    /// Two to five short facts, such as "16 GB RAM".
    pub facts: Vec<String>,
    /// The page that Dost read shows this price near this name.
    pub proven: bool,
}

/// A part of the text with its own title.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Part {
    pub title: String,
    pub text: String,
    pub sources: Vec<String>,
}

/// The fixed words of a report in its own language. The model gives them, because Dost speaks more languages than its code.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Labels {
    pub price: String,
    pub source: String,
    pub sources: String,
    pub unproven: String,
    pub missing: String,
}

impl Default for Labels {
    fn default() -> Self {
        let [price, source, sources, unproven, missing] = ["Price", "Source", "Sources", "Not verified", "Not found"].map(str::to_owned);
        Self { price, source, sources, unproven, missing }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Report {
    pub title: String,
    pub summary: String,
    pub rows: Vec<Row>,
    pub parts: Vec<Part>,
    /// What the user wanted and nobody found.
    pub missing: Vec<String>,
    pub labels: Labels,
}

/// The pages that a worker really read: the address and the text.
pub type Pages = HashMap<String, String>;

/// The same page can have a slash or a tracking word more. Every other word behind the question mark can mean another page.
fn same_page(address: &str) -> String {
    const EXTRA: [&str; 12] =
        ["fbclid", "gbraid", "gclid", "igshid", "mc_cid", "mc_eid", "msclkid", "ref", "ref_", "referrer", "srsltid", "wbraid"];
    let address = address.trim().split('#').next().unwrap_or_default();
    let (place, query) = address.split_once('?').unwrap_or((address, ""));
    let place = place.trim_start_matches("https://").trim_start_matches("http://").trim_start_matches("www.").trim_end_matches('/').to_lowercase();
    let is_extra = |word: &str| {
        let name = word.split('=').next().unwrap_or_default().to_lowercase();
        name.is_empty() || name.starts_with("utm_") || EXTRA.contains(&name.as_str())
    };
    let mut words: Vec<&str> = query.split('&').filter(|word| !is_extra(word)).collect();
    words.sort_unstable();
    if words.is_empty() { place } else { format!("{place}?{}", words.join("&")) }
}

/// The page that the worker read under this address: the address for the report, and the text. Models leave out what stands behind the
/// question mark. When Dost read only one page at that place, it is that one, and the report gets its whole address.
fn find_page<'a>(pages: &'a Pages, source: &str) -> Option<(String, &'a str)> {
    let wanted = same_page(source);
    if let Some((_, text)) = pages.iter().find(|(address, _)| same_page(address) == wanted) {
        return Some((source.to_owned(), text.as_str()));
    }
    if wanted.is_empty() || wanted.contains('?') {
        return None;
    }
    let near = pages.iter().filter(|(address, _)| same_page(address).split('?').next() == Some(wanted.as_str()));
    let near: Vec<(&String, &String)> = near.collect();
    // After a forwarding, the same text has two addresses.
    let (address, text) = near.iter().min()?;
    if near.iter().any(|(_, other)| other != text) { None } else { Some(((*address).clone(), text.as_str())) }
}

fn words(text: &str) -> Vec<String> {
    text.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|word| word.chars().count() > 1).map(str::to_owned).collect()
}

/// Letters around a price in which the name must stand. A page of a shop has many things and many prices.
const NEAR: usize = 700;

/// Does this text have the price near the name?
pub fn shows(text: &str, name: &str, price: &str) -> bool {
    // "₹74,990 (was ₹80,000)": the first number is the price.
    static NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d[\d,]*").unwrap());
    let Some(wanted) = NUMBER.find(price).map(|found| found.as_str().replace(',', "")).filter(|digits| digits.len() > 1) else { return false };
    let name = words(name);
    if name.is_empty() {
        return false;
    }
    NUMBER.find_iter(text).filter(|found| found.as_str().replace(',', "") == wanted).any(|found| {
        let before: String = text[..found.start()].chars().rev().take(NEAR).collect::<Vec<_>>().into_iter().rev().collect();
        let after: String = text[found.end()..].chars().take(NEAR).collect();
        let around = words(&format!("{before} {after}"));
        let there = name.iter().filter(|word| around.contains(word)).count();
        there * 10 >= name.len() * 6
    })
}

/// The most that the user wants to pay, when the request says it: "under ₹80,000", "80 hazar se kam", "₹1 lakh tak".
pub fn limit(request: &str) -> Option<f64> {
    static BEFORE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(?:under|below|less than|up ?to|within|at most|max(?:imum)?|not more than)\s*(?:of\s*)?(?:₹|rs\.?|inr)?\s*(\d[\d,]*(?:\.\d+)?)\s*(k\b|lakh|hazaa?r|thousand)?").unwrap()
    });
    static AFTER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)(?:₹|rs\.?|inr)?\s*(\d[\d,]*(?:\.\d+)?)\s*(k\b|lakh|hazaa?r|thousand|हज़ार|हजार|लाख)?\s*(?:₹|rupa?ye|rupees|rs\.?|रुपये|रुपए)?\s*(?:se kam|ke andar|ke neeche|ke under|tak\b|से कम|के अंदर|तक)").unwrap()
    });
    let found = BEFORE.captures(request).or_else(|| AFTER.captures(request))?;
    let number: f64 = found[1].replace(',', "").parse().ok()?;
    let times = match found.get(2).map(|word| word.as_str().to_lowercase()).as_deref() {
        Some("lakh" | "लाख") => 100_000.0,
        Some(_) => 1000.0,
        None => 1.0,
    };
    // "Under 3 hours" and "2 tak" are no money.
    Some(number * times).filter(|limit| *limit >= 100.0)
}

fn amount(price: &str) -> Option<f64> {
    static NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d[\d,]*(?:\.\d+)?").unwrap());
    NUMBER.find(price)?.as_str().replace(',', "").parse().ok()
}

impl Report {
    /// Reads what a model gave. Models sometimes put a list in quotation marks.
    pub fn read(mut given: Value) -> Result<Self> {
        for key in ["rows", "parts", "missing", "labels"] {
            if let Some(inside) = given[key].as_str().and_then(|text| serde_json::from_str::<Value>(text).ok()) {
                given[key] = inside;
            }
            if let Some(all) = given.as_object_mut().filter(|all| all.get(key).is_some_and(|part| part.is_null() || part.is_string())) {
                all.remove(key);
            }
        }
        let mut report: Self = serde_json::from_value(given).map_err(|error| Error::new(format!("The report has the wrong form: {error}. Send it again.")))?;
        // "Not found" is no price. The page then shows an empty place, and the word for it in the language of the user.
        for row in report.rows.iter_mut().filter(|row| !row.price.contains(|c: char| c.is_numeric())) {
            row.price.clear();
        }
        let (labels, usual) = (&mut report.labels, Labels::default());
        // A label is one or two words. A sentence there is an explanation that nobody wants in a table.
        for (label, usual) in [
            (&mut labels.price, usual.price),
            (&mut labels.source, usual.source),
            (&mut labels.sources, usual.sources),
            (&mut labels.unproven, usual.unproven),
            (&mut labels.missing, usual.missing),
        ] {
            if label.trim().is_empty() || label.chars().count() > 24 {
                *label = usual;
            }
        }
        Ok(report)
    }

    /// Finds the report in an answer in words. A model can put a sentence or a block of code around it.
    pub fn find(answer: &str) -> Result<Self> {
        let form = || Error::new("The answer has no report in it.");
        let (from, to) = (answer.find('{').ok_or_else(form)?, answer.rfind('}').ok_or_else(form)?);
        let given = answer.get(from..=to).and_then(|text| serde_json::from_str(text).ok()).ok_or_else(form)?;
        Self::read(given)
    }

    /// Decides for each price if the pages prove it, and takes sources away that nobody read. What the model says about that counts nothing.
    pub fn prove(&mut self, pages: &Pages) {
        for row in &mut self.rows {
            row.proven = false;
            if let Some((address, text)) = find_page(pages, &row.source) {
                (row.source, row.proven) = (address, shows(text, &row.name, &row.price));
            }
        }
        for part in &mut self.parts {
            part.sources = part.sources.iter().filter_map(|source| Some(find_page(pages, source)?.0)).collect();
        }
    }

    /// What the worker should do better before the report is good, in words for the model.
    pub fn problems(&self, request: &str) -> Vec<String> {
        let mut all = Vec::new();
        if self.title.trim().is_empty() || self.summary.trim().is_empty() {
            all.push("The title and the summary must not be empty.".to_owned());
        }
        if self.rows.is_empty() && self.parts.is_empty() {
            all.push("The report has no rows and no parts.".to_owned());
        }
        let most = limit(request);
        for row in &self.rows {
            if row.price.trim().is_empty() {
                continue;
            }
            if !row.proven {
                all.push(format!(
                    "{}: you did not read a page that shows {} near this name. Read its page with read_website, and give the price that stands there.",
                    row.name, row.price
                ));
            }
            if let (Some(most), Some(amount)) = (most, amount(&row.price))
                && amount > most
            {
                all.push(format!("{}: {} is more than the user wants to pay. Take another one.", row.name, row.price));
            }
        }
        // A number in the summary that no row has is a guess, or a sum that nobody can check.
        let known = numbers(&self.rows.iter().map(|row| format!("{} {} {}", row.name, row.price, row.facts.join(" "))).collect::<Vec<_>>().join(" "));
        let asked = numbers(request);
        let year = |n: &str| n.len() == 4 && n.starts_with("20");
        let loose: Vec<_> = numbers(&self.summary).into_iter().filter(|n| n.len() > 3 && !year(n) && !known.contains(n) && !asked.contains(n)).collect();
        if !self.rows.is_empty() && !loose.is_empty() {
            all.push(format!("The summary has numbers that are in no row: {}.", loose.join(", ")));
        }
        all
    }

    pub fn unproven(&self) -> usize {
        self.rows.iter().filter(|row| !row.price.trim().is_empty() && !row.proven).count()
    }

    fn sources(&self) -> Vec<&str> {
        let mut all: Vec<&str> = Vec::new();
        for source in self.rows.iter().map(|row| row.source.as_str()).chain(self.parts.iter().flat_map(|part| part.sources.iter().map(String::as_str))) {
            if !source.is_empty() && !all.contains(&source) {
                all.push(source);
            }
        }
        all
    }

    /// The page that becomes the PDF. Everything from the model and from the web is text here, and never a tag.
    pub fn html(&self, when: &str) -> String {
        let labels = &self.labels;
        let mut out = format!("<h1>{}</h1><p class=\"when\">{}</p><p class=\"summary\">{}</p>", plain(&self.title), plain(when), plain(&self.summary));
        if !self.rows.is_empty() {
            let _ = write!(out, "<table><thead><tr><th></th><th>{}</th><th>{}</th></tr></thead><tbody>", plain(&labels.price), plain(&labels.source));
            for row in &self.rows {
                let mark = if row.proven || row.price.trim().is_empty() {
                    String::new()
                } else {
                    format!("<small class=\"unproven\">{}</small>", plain(&labels.unproven))
                };
                let facts: String = row.facts.iter().map(|fact| format!("<li>{}</li>", plain(fact))).collect();
                let _ = write!(
                    out,
                    "<tr><td><b>{}</b><ul>{facts}</ul></td><td class=\"price\">{}{mark}</td><td class=\"source\">{}</td></tr>",
                    plain(&row.name),
                    plain(if row.price.trim().is_empty() { "–" } else { &row.price }),
                    link(&row.source, &site(&row.source)),
                );
            }
            out.push_str("</tbody></table>");
        }
        for part in &self.parts {
            let _ = write!(out, "<h2>{}</h2>", plain(&part.title));
            for text in part.text.split('\n').map(str::trim).filter(|text| !text.is_empty()) {
                let _ = write!(out, "<p>{}</p>", plain(text));
            }
        }
        if !self.missing.is_empty() {
            let list: String = self.missing.iter().map(|gap| format!("<li>{}</li>", plain(gap))).collect();
            let _ = write!(out, "<h2>{}</h2><ul>{list}</ul>", plain(&labels.missing));
        }
        let sources = self.sources();
        if !sources.is_empty() {
            let list: String = sources.iter().map(|source| format!("<li>{}</li>", link(source, source))).collect();
            let _ = write!(out, "<h2>{}</h2><ol class=\"sources\">{list}</ol>", plain(&labels.sources));
        }
        out
    }
}

fn plain(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).fold(String::with_capacity(text.len()), |mut out, c| {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
        out
    })
}

fn site(address: &str) -> String {
    url::Url::parse(address).ok().and_then(|url| url.host_str().map(|host| host.trim_start_matches("www.").to_owned())).unwrap_or_default()
}

/// Only a real web address becomes a link.
fn link(address: &str, text: &str) -> String {
    match url::Url::parse(address) {
        Ok(url) if matches!(url.scheme(), "http" | "https") => format!("<a href=\"{}\">{}</a>", plain(url.as_str()), plain(text)),
        _ => plain(text),
    }
}

/// A name for the file, from the title. Windows allows no such signs, and some short names mean a device.
pub fn file_name(title: &str) -> String {
    let name: String = title.chars().map(|c| if c.is_control() || "<>:\"/\\|?*.".contains(c) { ' ' } else { c }).collect();
    let name: String = name.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(70).collect();
    let device = ["con", "prn", "aux", "nul", "com1", "lpt1"].contains(&name.to_lowercase().as_str());
    if name.trim().is_empty() || device { "Dost report".into() } else { name.trim().into() }
}

/// Is this a whole PDF with at least one page? A file that only exists is no report.
pub fn check_pdf(bytes: &[u8]) -> Result<()> {
    let has = |part: &[u8], what: &[u8]| part.windows(what.len()).any(|window| window == what);
    let end = &bytes[bytes.len().saturating_sub(1024)..];
    if bytes.len() > 800 && bytes.starts_with(b"%PDF-") && has(end, b"%%EOF") && has(bytes, b"/Page") {
        return Ok(());
    }
    Err(Error::new("The PDF did not come out whole."))
}

/// How a worker tells what it does, and what it has to know when it goes on after a break.
pub trait Link {
    /// One short line for the user: what happens now.
    fn step(&self, text: &str);
    /// What the job has cost so far, in rupees.
    fn spent(&self, rupees: f64);
    /// What an earlier start of the same job kept, or null.
    fn mark(&self) -> Value;
    /// Keeps something for the time after a break. It is on the disk when this returns.
    fn keep(&self, mark: Value) -> Result<()>;
    fn signal(&self) -> &Signal;
}

/// Who does the work.
pub trait Worker {
    /// Ends with a report, or with an error in words for the user. A cancel drops this.
    fn work<'a>(&'a self, order: &'a Order, link: &'a dyn Link) -> LocalBoxFuture<'a, Result<Report>>;
    /// The job is over here, with or without a report: ends what still goes on at the other side, and takes it away.
    /// False when something can still be there, so Dost tries it again later.
    fn leave(&self, _mark: Value) -> LocalBoxFuture<'_, bool> {
        Box::pin(async { true })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "Laptops under 80000. Asus Vivobook 15 OLED Ryzen 7, 16 GB RAM, 512 GB SSD. Deal price ₹74,990 M.R.P. ₹1,02,990 ... Add to cart";

    fn row(name: &str, price: &str, source: &str) -> Row {
        Row { name: name.into(), price: price.into(), source: source.into(), facts: vec!["16 GB RAM".into()], proven: true }
    }

    fn report(rows: Vec<Row>) -> Report {
        Report { title: "Laptops".into(), summary: "Three laptops.".into(), rows, ..Report::default() }
    }

    #[test]
    fn a_price_counts_only_when_its_page_shows_it_near_the_name() {
        assert!(shows(PAGE, "ASUS Vivobook 15 OLED", "₹74,990"));
        assert!(!shows(PAGE, "ASUS Vivobook 15 OLED", "₹74,999"));
        assert!(!shows(PAGE, "Lenovo IdeaPad Slim 5", "₹74,990"));
        let far = format!("Lenovo IdeaPad Slim 5 {} ₹74,990 HP Pavilion", "x ".repeat(NEAR));
        assert!(!shows(&far, "Lenovo IdeaPad Slim 5", "₹74,990") && shows(&far, "HP Pavilion", "74990"));

        let pages = Pages::from([("https://www.shop.example/vivobook/?ref=ad".to_owned(), PAGE.to_owned())]);
        let mut report = report(vec![
            row("Asus Vivobook 15 OLED", "₹74,990", "https://shop.example/vivobook"),
            row("Asus Vivobook 15 OLED", "₹74,990", "https://other.example/vivobook"),
            row("Asus Vivobook 15 OLED", "₹69,990", "https://shop.example/vivobook"),
        ]);
        report.prove(&pages);
        assert_eq!(report.rows.iter().map(|row| row.proven).collect::<Vec<_>>(), [true, false, false]);
        assert_eq!((report.unproven(), report.problems("laptops").len()), (2, 2));
    }

    #[test]
    fn another_product_of_the_same_shop_proves_nothing() {
        let page = |address: &str, price: &str| (address.to_owned(), format!("Asus Vivobook 15 OLED ₹{price} Add to cart"));
        let one = "https://shop.example/product?id=1&utm_source=mail";
        let mut pages = Pages::from([page(one, "74,990")]);
        let proof = |pages: &Pages, source: &str| {
            let mut report = report(vec![row("Asus Vivobook 15 OLED", "₹74,990", source)]);
            report.parts = vec![Part { sources: vec![source.into()], ..Part::default() }];
            report.prove(pages);
            (report.rows[0].proven, report.rows[0].source.clone(), report.parts[0].sources.len())
        };
        let same = "https://www.shop.example/product/?gclid=x&id=1#price";
        assert_eq!(proof(&pages, same), (true, same.to_owned(), 1));
        let other = "https://shop.example/product?id=2";
        assert_eq!(proof(&pages, other), (false, other.to_owned(), 0));
        // The model left the number out. Only one page can be meant, and the user gets an address that works.
        let short = "https://shop.example/product";
        assert_eq!(proof(&pages, short), (true, one.to_owned(), 1));
        pages.extend([page(other, "82,990")]);
        assert_eq!(proof(&pages, short), (false, short.to_owned(), 0));
    }

    #[test]
    fn the_limit_of_the_user_counts() {
        for (request, most) in [
            ("Compare three laptops under ₹80,000 and make a PDF", Some(80_000.0)),
            ("80 hazar se kam ke laptop", Some(80_000.0)),
            ("₹1.5 lakh tak ki bike", Some(150_000.0)),
            ("phone below 20k", Some(20_000.0)),
            ("80,000 रुपये से कम के लैपटॉप", Some(80_000.0)),
            ("trains that take under 3 hours", None),
            ("Tell me about Jaipur", None),
        ] {
            assert_eq!(limit(request), most, "{request}");
        }
        let too_much = report(vec![row("A", "₹84,990", "https://a.example")]);
        assert!(too_much.problems("laptops under ₹80,000")[0].contains("more than the user wants to pay"));
        let mut guess = report(vec![row("A", "₹74,990", "https://a.example")]);
        guess.summary = "A costs ₹74,990, and you save ₹12,345.".into();
        assert_eq!(guess.problems("laptops under ₹80,000"), ["The summary has numbers that are in no row: 12345."]);
    }

    #[test]
    fn finds_the_report_in_what_a_model_says() {
        let report = Report::find("Here it is:\n```json\n{\"title\":\"T\",\"summary\":\"S\",\"rows\":\"[{\\\"name\\\":\\\"A\\\"}]\",\"missing\":null,\"labels\":{\"price\":\"Kimat\",\"source\":\"URL where the price was found\"}}\n```").unwrap();
        assert_eq!((report.title.as_str(), report.rows[0].name.as_str(), report.missing.len()), ("T", "A", 0));
        assert_eq!((report.labels.price.as_str(), report.labels.source.as_str(), report.labels.missing.as_str()), ("Kimat", "Source", "Not found"));
        for bad in ["I will make the PDF in the next step.", "} {", "{\"rows\": 5}", "{broken}"] {
            assert!(Report::find(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn words_from_the_web_are_text_in_the_report() {
        let mut report = report(vec![row("<img src=x onerror=alert(1)>", "₹1 & \"more\"", "javascript:alert(1)")]);
        report.rows[0].proven = false;
        report.missing = vec!["Battery <b>life</b>".into()];
        report.parts = vec![Part { title: "Why".into(), text: "One.\n\nTwo.".into(), sources: vec!["https://a.example/?x=1&y=2".into()] }];
        let html = report.html("28 December 2026");
        assert!(!html.contains("<img") && !html.contains("href=\"javascript") && !html.contains("<b>life"), "{html}");
        assert!(html.contains("Not verified") && html.contains("<p>One.</p><p>Two.</p>") && html.contains("href=\"https://a.example/?x=1&amp;y=2\""), "{html}");
    }

    #[test]
    fn a_file_has_a_good_name_and_a_pdf_is_whole() {
        assert_eq!(file_name("Laptops: under ₹80,000 / 2026?"), "Laptops under ₹80,000 2026");
        assert_eq!((file_name("../.."), file_name("CON")), ("Dost report".to_owned(), "Dost report".to_owned()));
        let good = [&b"%PDF-1.4\n1 0 obj <</Type /Page>>"[..], &[b' '; 900], b"%%EOF\n"].concat();
        assert!(check_pdf(&good).is_ok());
        for bad in [&good[..700], &good[..good.len() - 6], b"", b"<html>"] {
            assert!(check_pdf(bad).is_err());
        }
    }
}
