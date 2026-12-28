//! "Is this a fraud?": the fixed rules with 20 frauds and 20 real messages. No network. What Prism says about them stands in D-62.
use std::cell::RefCell;

use dost_core::{
    LocalBoxFuture, Result,
    agent::{
        fraud::{Found, Sign, asks_if_fraud, check, signs},
        safety::Decide,
    },
};
use serde_json::{Value, json};

const LANGUAGES: [&str; 11] = ["en-IN", "hi-IN", "bn-IN", "ta-IN", "te-IN", "mr-IN", "gu-IN", "kn-IN", "ml-IN", "pa-IN", "or-IN"];

fn messages(fraud: bool) -> Vec<String> {
    let all: Vec<Value> = serde_json::from_str(include_str!("fraud.json")).unwrap();
    let all: Vec<_> = all.iter().filter(|one| one["fraud"] == fraud).map(|one| one["text"].as_str().unwrap().to_owned()).collect();
    assert_eq!(all.len(), 20);
    all
}

/// Prism, which is always this sure.
struct Sure(f64, RefCell<Vec<Value>>);

impl Decide for Sure {
    fn decide(&self, state: Value, _: Value) -> LocalBoxFuture<'_, Result<Value>> {
        self.1.borrow_mut().push(state);
        Box::pin(async { Ok(json!({ "fraud": { "type": "noul", "noul": self.0 } })) })
    }
}

#[test]
fn no_real_message_has_a_clear_sign() {
    for real in messages(false) {
        assert!(signs(&real).is_empty(), "{:?} {real}", signs(&real));
    }
}

#[test]
fn most_frauds_have_a_clear_sign() {
    let missed: Vec<_> = messages(true).into_iter().filter(|fraud| signs(fraud).is_empty()).collect();
    // A false relative, a false job and a son in prison: only Prism finds these.
    assert_eq!(missed.len(), 3, "{missed:?}");
}

#[test]
fn a_code_for_the_door_and_a_warning_are_no_signs() {
    for real in [
        "OTP is 4821 for your Amazon delivery. Share it with the delivery person at the door.",
        "Never share your OTP with anyone. The bank never asks for it.",
        "अपना ओटीपी किसी को मत बताइए।",
        "Beware of digital arrest. Report it on 1930.",
        "AnyDesk mat install karna, thag log aise hi karte hain",
    ] {
        assert!(signs(real).is_empty(), "{:?} {real}", signs(real));
    }
    assert_eq!(signs("Bank se bol raha hoon, OTP batao"), [Sign::Code]);
    assert_eq!(signs("Shaadi ka card dekhiye: card.apk"), [Sign::File]);
}

#[tokio::test]
async fn without_a_sign_prism_decides_and_without_prism_nobody_is_sure() {
    let (short, long) = ("Asha".to_owned(), "Mummy, ye mera naya number hai. Turant 5000 rupaye bhejo.".to_owned());
    let texts = [short, long.clone()];
    let ask = async |sure| {
        let prism = Sure(sure, RefCell::default());
        let found = check(Some(&prism), &texts).await;
        (found, prism.1.into_inner())
    };
    let (found, asked) = ask(0.95).await;
    assert!(found.fraud && found.signs.is_empty());
    // The message alone, and the whole screen.
    assert_eq!(asked, [json!({ "messages": long }), json!({ "messages": format!("Asha\n{long}") })]);
    assert!(!ask(0.91).await.0.fraud);
    assert_eq!(check(None, &texts).await, Found::default());
    // A clear sign needs nobody else.
    let prism = Sure(0.0, RefCell::default());
    let found = check(Some(&prism), &["You are under digital arrest.".into()]).await;
    assert!(found.fraud && prism.1.borrow().is_empty());
}

#[test]
fn there_are_two_results_and_none_of_them_says_safe() {
    let (fraud, unsure) = (Found { fraud: true, signs: vec![Sign::Code, Sign::Link] }, Found::default());
    for language in LANGUAGES {
        let (bad, open) = (fraud.sentence(language).unwrap(), unsure.sentence(language).unwrap());
        assert_ne!(bad, open);
        for word in ["safe", "genuine", "सुरक्षित", "सही है"] {
            assert!(!bad.contains(word) && !open.contains(word), "{language}");
        }
    }
    assert_eq!(fraud.sentence("sat-IN"), None);
    // The session reads the result of the tool again.
    assert_eq!(Found::read(&fraud.to_text()), Some(fraud));
    assert_eq!(Found::read(&unsure.to_text()), Some(unsure));
    assert_eq!(Found::read("Error: the phone is locked"), None);
}

#[test]
fn only_the_question_itself_starts_the_check() {
    // The words of the button, in all languages.
    let labels = include_str!("../../../mobile/page/words.js");
    let labels: Value = serde_json::from_str(&labels[labels.find('{').unwrap()..=labels.rfind('}').unwrap()]).unwrap();
    let buttons = LANGUAGES[1..].iter().map(|language| labels[&language[..2]]["Is this a fraud?"].as_str().unwrap());
    for question in buttons.chain([
        "Is this a fraud?",
        "Yeh sach hai kya?",
        "kya ye fraud hai",
        "Ye message asli hai kya",
        "is this a scam",
        "Is this real?",
        "यह सच है क्या",
        "এটা কি সত্যি?",
        "ഇത് തട്ടിപ്പാണോ?",
    ]) {
        assert!(asks_if_fraud(question), "{question}");
    }
    for other in [
        "Ravi ko call karo",
        "fraud ki report likho",
        "sach batao",
        "kya ye kal aayega?",
        "asli ghee ka daam kya hai",
        "Ravi ko likho ki ye fraud hai kya nahi mujhe batao",
        "haan",
    ] {
        assert!(!asks_if_fraud(other), "{other}");
    }
}
