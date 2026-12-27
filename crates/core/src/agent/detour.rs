//! Two ways to get lost in a shop. A page offers insurance before the thing goes into the cart, and a model takes that page for a mistake: it goes
//! back and adds the thing again, and again. And when it leaves the offer out, the user never hears about it.
use std::{collections::HashSet, sync::LazyLock};

use regex_lite::Regex;
use serde_json::Value;

use super::{
    doubt::lines,
    tool::{Output, cut},
};
use crate::sarvam::chat::ToolCall;

const CIRCLE: &str = "You did this before from the same view, and then you went back. That goes in a circle. The view below is the next step and no mistake: read what it asks, and choose there. If only the user can choose, ask them one question. ";

/// The views from which Dost clicked something, each with the name of the item.
#[derive(Default)]
pub(super) struct Detours(HashSet<(String, String)>);

/// A view without the numbers of its items and without the cursor, so that the same page looks the same the second time.
fn plain(view: &str) -> String {
    static NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\[\d+\] ").unwrap());
    lines(view).map(|line| NUMBER.replace(line, "").trim_end_matches(" active").to_owned()).collect::<Vec<_>>().join("\n")
}

/// "Continue without it" on a page that offers insurance, a longer warranty or a donation for money: the words of that offer.
/// An advertisement for a subscription is no such offer.
fn left_out(name: &str, view: &str) -> Option<String> {
    static WITHOUT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\b(without|no,? thanks?|no thank you|skip|not now|decline|don['’]t (add|need|want))\b|बिना|नहीं|नही").unwrap());
    static EXTRA: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)insurance|warrant|protection|protect your|donat|gift wrap|बीमा|इंश्योरेंस|इन्श्योरेंस|वारंटी").unwrap());
    static PRICE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)(₹|\brs\.?|\binr)\s*\d").unwrap());
    if !(WITHOUT.is_match(name) && EXTRA.is_match(view)) {
        return None;
    }
    // The price can stand in a line of its own.
    let offer: Vec<_> = lines(view).filter(|line| !line.starts_with('[') && (EXTRA.is_match(line) || PRICE.is_match(line))).take(4).collect();
    offer.iter().any(|line| PRICE.is_match(line)).then(|| cut(&offer.join(" / "), 300))
}

impl Detours {
    /// What the model hears with the result of a click. `before` is the view in which it clicked.
    pub(super) fn after(&mut self, call: &ToolCall, before: &str, output: &Output) -> Option<String> {
        if call.function.name != "click" || !output.view || before.is_empty() {
            return None;
        }
        let args: Value = serde_json::from_str(&call.function.arguments).ok()?;
        let name = args["name"].as_str().filter(|name| !name.is_empty())?;
        if let Some(offer) = left_out(name, before) {
            return Some(format!(
                "You left out an extra of this page, because the user did not ask for it: \"{offer}\". When you answer the user, say what it was and its price, and ask if they want it. "
            ));
        }
        let new = self.0.insert((plain(before), name.to_owned()));
        // When the click changed nothing, the model hears that already.
        (!new && plain(before) != plain(&output.text)).then(|| CIRCLE.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sarvam::chat::Function;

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
        // Two packets: the cart is another one after the first.
        let cart = |all: &str| format!("Page: Shop\n\nIn cart: {all}\n[1] button \"Add tea\"");
        assert_eq!(detours.after(&click("Add tea"), &cart(""), &Output::view(cart("tea"))), None);
        assert_eq!(detours.after(&click("Add tea"), &cart("tea"), &Output::view(cart("tea, tea"))), None);
        assert!(left_out("Skip", "Get Premium for ₹129 a month").is_none() && left_out("Add insurance", offer).is_none());
    }
}
