//! Links that do something. An ordinary link only opens a page, and a question before each one would be a burden. But a link can also delete, pay,
//! unsubscribe or log out. The words on the link and in its address show it, and then the click goes to the gate as a button does.
use std::sync::LazyLock;

use regex_lite::Regex;
use url::Url;

use super::tool::cut;

/// What a link does that is not only a way to a page. The gate decides if the user hears a question, so a word too many costs one request.
const NAMES: &str = concat!(
    "(^|[^a-z])(delete|remove|erase|unsubscribe|subscribe|opt ?out|log ?(out|off)|sign ?(out|off)|deactivate|disable|close (my |your |this )?account|cancel",
    "|confirm|approve|accept|agree|reject|decline|revoke|pay|buy|purchase|place (my |your |the )?order|order now|check ?out|book now|submit|send|publish",
    "|withdraw|transfer|donate|uninstall|reset|disconnect|unlink|hatao|hataye|hatayein|mitao|mitaye|bhejo|bhejein|bhugtan|kharido|kharide|kharidein)([^a-z]|$)",
    // The answer to an invitation in a mail is a link too.
    "|^(yes|no|maybe|haan|nahi|हाँ|हां|नहीं)$",
);

/// The same in the other scripts. A word can have an ending, so a part of it is enough.
#[rustfmt::skip]
const PARTS: &[&str] = &[
    "हटा", "हटवा", "मिटा", "डिलीट", "रद्द", "भुगतान", "पे करें", "खरीद", "ख़रीद", "खरेदी", "ऑर्डर करें", "लॉग आउट", "लॉगआउट", "साइन आउट", "पुष्टि", "पुष्टी", "कन्फर्म",
    "अनसब्सक्राइब", "सदस्यता", "भेजें", "पाठवा", "स्वीकार", "काढून टाका",
    "মুছ", "বাতিল", "লগ আউট", "লগআউট", "সাইন আউট", "নিশ্চিত কর", "পেমেন্ট", "কিনুন", "আনসাবস্ক্রাইব",
    "நீக்கு", "ரத்து", "வெளியேறு", "உறுதிப்படுத்து", "உறுதிசெய்", "பணம் செலுத்து", "வாங்கு",
    "తొలగించ", "రద్దు", "లాగ్ అవుట్", "లాగౌట్", "నిర్ధారించ", "చెల్లించ", "కొనండి",
    "ಅಳಿಸಿ", "ತೆಗೆದುಹಾಕ", "ರದ್ದು", "ಲಾಗ್ ಔಟ್", "ಲಾಗ್ಔಟ್", "ದೃಢೀಕರಿಸ", "ಪಾವತಿಸ", "ಖರೀದಿಸ",
    "ഇല്ലാതാക്ക", "നീക്കം ചെയ്യ", "റദ്ദാക്ക", "ലോഗ് ഔട്ട്", "സ്ഥിരീകരിക്ക", "പണമടയ്ക്ക", "വാങ്ങുക",
    "કાઢી નાખ", "દૂર કર", "રદ કર", "લૉગ આઉટ", "લોગ આઉટ", "પુષ્ટિ", "ચુકવણી", "ખરીદો",
    "ਮਿਟਾ", "ਹਟਾ", "ਰੱਦ", "ਲੌਗ ਆਉਟ", "ਪੁਸ਼ਟੀ", "ਭੁਗਤਾਨ", "ਖਰੀਦੋ",
    "ବିଲୋପ", "ହଟା", "ବାତିଲ", "ଲଗ୍ ଆଉଟ୍", "ଲଗଆଉଟ୍", "ନିଶ୍ଚିତ କର", "କିଣନ୍ତୁ",
];

/// The first word of a part of an address, such as "/account/delete" or "/cart/remove-item".
#[rustfmt::skip]
const STEPS: [&str; 24] = [
    "delete", "remove", "erase", "destroy", "unsubscribe", "optout", "logout", "logoff", "signout", "signoff", "deactivate", "disable", "terminate", "cancel", "confirm", "approve",
    "accept", "reject", "decline", "revoke", "pay", "purchase", "withdraw", "uninstall",
];

/// A part of an address with more words is the title of a page, such as "delete-your-old-photos-in-one-minute".
const STEP_WORDS: usize = 3;

/// None for an ordinary link: it needs no question. Otherwise what the gate and the user must know besides the name of the link, and often that is nothing.
pub fn link_acts(name: &str, address: &str) -> Option<String> {
    let web = address.starts_with("http:") || address.starts_with("https:");
    // A link to "#" goes nowhere: a script of the page does the work, such as Delete or Pay.
    if !web || address.ends_with('#') || says_act(name) {
        return Some(String::new());
    }
    let step = step_that_acts(&Url::parse(address).ok()?)?;
    Some(format!(", which goes to \"{}\"", cut(&step, 60)))
}

fn says_act(name: &str) -> bool {
    static NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(NAMES).unwrap());
    // Some scripts write a word with a mark that nobody sees.
    let name: String = name.to_lowercase().chars().filter(|c| !matches!(c, '\u{200c}' | '\u{200d}')).map(|c| if c == '-' { ' ' } else { c }).collect();
    NAME.is_match(name.trim()) || PARTS.iter().any(|part| name.contains(part))
}

fn step_that_acts(url: &Url) -> Option<String> {
    let in_path = url.path_segments().into_iter().flatten().find(|part| is_step(part)).map(str::to_owned);
    in_path.or_else(|| {
        url.query_pairs().find_map(|(key, value)| {
            let key = key.to_lowercase();
            // "?action=delete" and "?logout=1". A search for "delete" is no action.
            let named = ["action", "act", "do", "cmd", "command", "op", "operation", "task", "method", "_method", "mode", "event"].contains(&key.as_str());
            if named && is_step(&value) {
                Some(value.into_owned())
            } else {
                STEPS.contains(&key.as_str()).then_some(key)
            }
        })
    })
}

fn is_step(part: &str) -> bool {
    let words = words(part);
    let joined = words.concat();
    words.len() <= STEP_WORDS
        && (words.first().is_some_and(|word| STEPS.contains(&word.as_str()))
            || ["logout", "logoff", "signout", "signoff", "unsubscribe", "optout"].iter().any(|step| joined.contains(step)))
}

/// The words of "deleteItem", "remove_item" and "logout.php".
fn words(part: &str) -> Vec<String> {
    let mut words = vec![String::new()];
    let mut last = ' ';
    for c in part.chars() {
        if !c.is_alphanumeric() || c.is_uppercase() && last.is_lowercase() {
            words.push(String::new());
        }
        if let Some(word) = words.last_mut().filter(|_| c.is_alphanumeric()) {
            word.extend(c.to_lowercase());
        }
        last = c;
    }
    words.retain(|word| !word.is_empty());
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_that_acts_goes_to_the_gate() {
        for name in [
            "Delete",
            "Delete account",
            "Log out",
            "Logout",
            "Sign-out",
            "Unsubscribe",
            "Click here to confirm your order",
            "Pay now",
            "Pay ₹499",
            "Buy now",
            "Remove item",
            "Cancel order",
            "Yes",
            "खाता हटाएँ",
            "लॉग आउट करें",
            "अभी भुगतान करें",
            "हाँ",
            "லாக் அவுட்: வெளியேறு",
            "లాగ్ అవుట్",
            "ಲಾಗ್\u{200c}ಔಟ್",
            "মুছে ফেলুন",
            "કાઢી નાખો",
            "Order hatao",
        ] {
            assert_eq!(link_acts(name, "https://shop.example/a").as_deref(), Some(""), "{name}");
        }
    }

    #[test]
    fn the_address_shows_it_when_the_name_does_not() {
        for (address, step) in [
            ("https://news.example/unsubscribe?id=9", "unsubscribe"),
            ("https://shop.example/account/logout.php", "logout.php"),
            ("https://shop.example/account/signOut", "signOut"),
            ("https://shop.example/user/doLogout", "doLogout"),
            ("https://shop.example/cart/remove-item/12", "remove-item"),
            ("https://shop.example/index.php?id=4&action=delete", "delete"),
            ("https://shop.example/index.php?logout=1", "logout"),
            ("https://bank.example/confirm_payment", "confirm_payment"),
        ] {
            assert_eq!(link_acts("Click here", address), Some(format!(", which goes to \"{step}\"")), "{address}");
        }
        assert_eq!(link_acts("Save", "javascript:save()").as_deref(), Some(""));
        assert_eq!(link_acts("Save", "https://shop.example/a#").as_deref(), Some(""));
    }

    #[test]
    fn an_ordinary_link_needs_no_question() {
        for (name, address) in [
            ("Home", "https://shop.example/"),
            ("Orders", "https://shop.example/orders"),
            ("Payments", "https://bank.example/payments/history"),
            ("Accessories", "https://shop.example/accessories?sort=price"),
            ("iPhone 16 (128 GB)", "https://www.example.in/iphone-16/dp/B0DGJ7"),
            ("Weather in Pune", "https://www.google.com/search?q=delete&gl=in"),
            ("Old photos", "https://help.example/how-to-delete-old-photos-on-your-phone"),
            ("Sender list", "https://mail.example/list"),
            ("होम", "https://news.example/hi"),
            ("मौसम", "https://news.example/hi/mausam"),
        ] {
            assert_eq!(link_acts(name, address), None, "{name} {address}");
        }
    }
}
