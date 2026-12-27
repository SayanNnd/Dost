//! Ways to get lost, first of all in a shop. A page offers insurance before the thing goes into the cart, and a model takes that page for a mistake: it goes
//! back and adds the thing again, and again. When it leaves the offer out, the user never hears about it. And when a thing is not there, it types two
//! names of it into the search in turn, for more than a minute.
use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

use regex_lite::Regex;
use serde_json::Value;

use super::{
    doubt::lines,
    session::words,
    tool::{Output, cut},
};
use crate::sarvam::{chat::ToolCall, meetings::numbers};

const CIRCLE: &str = "You did this before from the same view, and then you went back. That goes in a circle. The view below is the next step and no mistake: read what it asks, and choose there. If only the user can choose, ask them one question. ";

/// With so many equal rounds before it, an action counts as one that changed nothing.
pub(super) const ROUNDS: usize = 2;
pub(super) const ROUND: &str = "You did exactly this before from the same view, and it ended in the same place. One more time gives the same again. When what you look for is not here, or when it does not work, that is the answer: say now what you tried and what is not done. ";

/// "Add five packets": so many equal rounds are right. On a page that shows no number of things in the cart, only the words of the user say it.
/// A date, a time or a price is no such number.
pub(super) fn allowed_rounds(request: &str) -> usize {
    const NUMBERS: [&str; 8] =
        ["three teen तीन", "four char chaar चार", "five paanch panch पांच पाँच", "six chhe chhah छह", "seven saat सात", "eight aath आठ", "nine nau नौ", "ten दस"];
    const NOT_BEFORE: &str = "rs inr under below before after at room flat floor";
    const NOT_AFTER: &str = "rs rupees rupaye rupee am pm baje o kg g gb tb km ml l litre inch january february march april may june july august september october \
                             november december jan feb mar apr jun jul aug sep oct nov dec tarikh रुपये रुपए बजे तारीख";
    let has = |list: &str, word: Option<&String>| word.is_some_and(|word| list.split(' ').any(|w| w == word));
    let all = words(request);
    let number = |word: &str| {
        let spoken = NUMBERS.iter().position(|names| names.split(' ').any(|name| name == word)).map(|i| i + 3);
        spoken.or_else(|| word.parse().ok()).filter(|n| (ROUNDS..=10).contains(n))
    };
    let wanted = all.iter().enumerate().filter_map(|(i, word)| {
        let before = i.checked_sub(1).and_then(|i| all.get(i));
        number(word).filter(|_| !has(NOT_BEFORE, before) && !has(NOT_AFTER, all.get(i + 1)))
    });
    wanted.max().unwrap_or(ROUNDS)
}

#[derive(Default)]
pub(super) struct Detours {
    /// How many times an action led from one view to another one.
    rounds: HashMap<(String, String, String), usize>,
    /// The views from which Dost clicked something, each with the name of the item.
    clicked: HashSet<(String, String)>,
    /// How many times Dost clicked an item: its number and its name.
    clicks: HashMap<(String, String), usize>,
    /// The last offer that Dost left out, and its price.
    offer: Option<(String, String)>,
}

/// A view without the numbers of its items and without the cursor, so that the same page looks the same the second time.
fn plain(view: &str) -> String {
    static NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\[\d+\] ").unwrap());
    lines(view).map(|line| NUMBER.replace(line, "").trim_end_matches(" active").to_owned()).collect::<Vec<_>>().join("\n")
}

/// "Continue without it" on a page that offers insurance, a longer warranty or a donation for money: the words of that offer.
/// An advertisement for a subscription is no such offer. The second text is its price, only the digits.
fn left_out(name: &str, view: &str) -> Option<(String, String)> {
    static WITHOUT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\b(without|no,? thanks?|no thank you|skip|not now|decline|don['’]t (add|need|want))\b|बिना|नहीं|नही").unwrap());
    static EXTRA: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)insurance|warrant|protection|protect your|donat|gift wrap|बीमा|इंश्योरेंस|इन्श्योरेंस|वारंटी").unwrap());
    static PRICE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)(?:₹|\brs\.?|\binr)\s*(\d[\d,]*)").unwrap());
    if !(WITHOUT.is_match(name) && EXTRA.is_match(view)) {
        return None;
    }
    // The price can stand in a line of its own.
    let offer: Vec<_> = lines(view).filter(|line| !line.starts_with('[') && (EXTRA.is_match(line) || PRICE.is_match(line))).take(4).collect();
    let price = offer.iter().find_map(|line| PRICE.captures(line))?[1].replace(',', "");
    Some((cut(&offer.join(" / "), 300), price))
}

impl Detours {
    /// How many times before did the model do exactly this from the same view, with the same view after it?
    pub(super) fn rounds(&mut self, call: &ToolCall, before: &str, output: &Output) -> usize {
        let Ok(Value::Object(mut args)) = serde_json::from_str(&call.function.arguments) else { return 0 };
        let after = plain(&output.text);
        // A click that changes nothing has its own rule.
        if !output.view || before.is_empty() || plain(before) == after {
            return 0;
        }
        // The number of an item can change when the page draws itself again. Its name stays.
        if args.contains_key("name") {
            args.remove("ref");
        }
        let times = self.rounds.entry((plain(before), format!("{} {}", call.function.name, Value::Object(args)), after)).or_default();
        *times += 1;
        *times - 1
    }

    /// "Two of them": a model that clicks "Add" again and again loses count, and had 15 packets in the cart. So it hears the number of each click.
    pub(super) fn clicks(&mut self, call: &ToolCall) -> Option<String> {
        let args: Value = serde_json::from_str(&call.function.arguments).ok().filter(|_| call.function.name == "click")?;
        let name = args["name"].as_str().filter(|name| !name.is_empty())?;
        let times = self.clicks.entry((args["ref"].to_string(), name.to_owned())).or_default();
        *times += 1;
        (*times > 1).then(|| {
            format!("This was click number {times} on \"{name}\" in this task. If the user wants a certain number, count now, and stop when it is reached. ")
        })
    }

    /// What the model hears with the result of a click. `before` is the view in which it clicked.
    pub(super) fn after(&mut self, call: &ToolCall, before: &str, output: &Output) -> Option<String> {
        if call.function.name != "click" || !output.view || before.is_empty() {
            return None;
        }
        let args: Value = serde_json::from_str(&call.function.arguments).ok()?;
        let name = args["name"].as_str().filter(|name| !name.is_empty())?;
        if let Some((offer, price)) = left_out(name, before) {
            let hint = format!(
                "You left out an extra of this page, because the user did not ask for it: \"{offer}\". When you answer the user, say what it was and its price, and ask if they want it. "
            );
            self.offer = Some((offer, price));
            return Some(hint);
        }
        let new = self.clicked.insert((plain(before), name.to_owned()));
        // When the click changed nothing, the model hears that already.
        (!new && plain(before) != plain(&output.text)).then(|| CIRCLE.to_owned())
    }

    /// What the model hears one time when its answer has no word about the price of the offer that it left out.
    pub(super) fn forgotten(&mut self, answer: &str) -> Option<String> {
        let (offer, price) = self.offer.take()?;
        (!numbers(answer).contains(&price)).then(|| {
            format!(
                "(Not from the user: a check by Dost. Nobody heard your answer yet.) On the way you left out an extra, and your answer does not say so: \"{offer}\". \
                 Give your answer again. Say also in one short sentence what the extra was and its price, and ask if they want it."
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sarvam::chat::Function;

    #[test]
    fn a_number_in_the_request_allows_as_many_equal_rounds() {
        for (request, rounds) in [
            ("add tea to the cart", 2),
            ("add 5 packets of tea", 5),
            ("paanch packet chai daal do", 5),
            ("book a table for 8 pm", 2),
            ("find a phone under 9 thousand", 2),
            ("a ticket for 5 January", 2),
            ("add 400 g tea two times", 2),
        ] {
            assert_eq!(allowed_rounds(request), rounds, "{request}");
        }
    }

    #[test]
    fn a_circle_and_an_offer_that_dost_left_out_get_a_hint() {
        let click = |name: &str| ToolCall {
            function: Function { name: "click".into(), arguments: serde_json::json!({ "ref": 1, "name": name }).to_string() },
            ..ToolCall::default()
        };
        let shop = |number: u8| format!("Clicked.\n\nPage: Shop\nScrolled: {number}% of the page seen\n\nCart is empty\n[{number}] button \"Add cooker\"");
        let offer =
            "Clicked.\n\nPage: Shop\n\nProtect your cooker\n2 years of insurance for Rs 349\n[7] button \"Add insurance\"\n[8] button \"Continue without it\"";
        let mut detours = Detours::default();
        assert_eq!(detours.after(&click("Add cooker"), &shop(3), &Output::view(offer)), None);
        assert_eq!(detours.after(&click("Back"), offer, &Output::view(shop(9))), None);
        assert_eq!(detours.after(&click("Add cooker"), &shop(9), &Output::view(offer)), Some(CIRCLE.to_owned()));
        let hint = detours.after(&click("Continue without it"), offer, &Output::view("Page: Shop\n\nIn cart: cooker")).unwrap();
        assert!(hint.contains("\"Protect your cooker / 2 years of insurance for Rs 349\""), "{hint}");
        assert!(detours.forgotten("The cooker is in the cart, Rs 1,450.").unwrap().contains("insurance for Rs 349"));
        assert_eq!(detours.forgotten("The cooker is in the cart."), None, "one time is enough");
        detours.after(&click("Continue without it"), offer, &Output::view("Page: Shop"));
        assert_eq!(detours.forgotten("Cooker cart mein hai. Insurance ₹349 ka hai, chahiye?"), None);
        // Two packets: the cart is another one after the first.
        let cart = |all: &str| format!("Page: Shop\n\nIn cart: {all}\n[1] button \"Add tea\"");
        assert_eq!(detours.after(&click("Add tea"), &cart(""), &Output::view(cart("tea"))), None);
        assert_eq!(detours.after(&click("Add tea"), &cart("tea"), &Output::view(cart("tea, tea"))), None);
        assert!(left_out("Skip", "Get Premium for ₹129 a month").is_none() && left_out("Add insurance", offer).is_none());
    }
}
