//! What Dost makes of the values of a bill. The calls to Sarvam are in the tests of the app, which have the pretend Sarvam.
use chrono::NaiveDate;
use dost_core::{
    later::day_before,
    sarvam::documents::{Field, read_date, read_result, reminder},
};
use serde_json::{Value, json};

fn day(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).unwrap()
}

fn answer(due: Value, confidence: f64, sources: Value) -> Value {
    let found = |confidence: f64| json!({ "confidence": confidence, "sources": [{ "page": 1 }] });
    json!({
        "result": { "issuer": "Bijli Board", "amount_payable": "₹1,550.00", "amount_after_due_date": "₹1,595.00", "due_date": due },
        "annotations": {
            "issuer": found(0.97),
            "amount_payable": found(0.9884),
            "amount_after_due_date": found(0.95),
            "due_date": { "confidence": confidence, "sources": sources },
        },
        "files": { "url": "https://files.example/bill.pdf?signature=abc" },
    })
}

fn at(time: &str) -> i64 {
    chrono::NaiveDateTime::parse_from_str(time, "%Y-%m-%dT%H:%M").unwrap().and_local_timezone(chrono::Local).unwrap().timestamp_millis()
}

fn sure(value: &str) -> Field {
    Field { value: value.into(), sure: true }
}

#[test]
fn a_clear_bill_keeps_the_two_amounts_apart() {
    let bill = read_result(&answer(json!("05/01/2027"), 0.96, json!([{ "page": 1 }])), false);
    assert_eq!(bill.issuer, sure("Bijli Board"));
    assert_eq!((bill.amount.clone(), bill.amount_after.clone()), (sure("₹1,550.00"), sure("₹1,595.00")));
    assert_eq!(bill.date.as_deref(), Some("2027-01-05"), "the day comes first");
    let said = bill.sentence(day(2026, 12, 27));
    assert!(said.contains("You have to pay ₹1,550.00.") && said.contains("The last date is 5 January 2027."), "{said}");
    assert!(said.contains("After the last date it is ₹1,595.00."), "{said}");
    assert!(bill.sentence(day(2027, 1, 6)).contains("That date is over."));
    assert!(!serde_json::to_string(&bill).unwrap().contains("signature"), "the links to the file stay out");
}

#[test]
fn a_date_that_is_null_is_not_sure_even_when_the_confidence_says_so() {
    let bill = read_result(&answer(Value::Null, 1.0, json!([])), false);
    assert_eq!((bill.due_date.clone(), bill.date.clone()), (Field::default(), None));
    assert!(bill.sentence(day(2026, 12, 27)).contains("I am not sure of the last date."));
}

#[test]
fn a_value_without_a_source_is_not_filled_in_and_a_weak_one_is_not_said() {
    let guess = read_result(&answer(json!("05/01/2027"), 1.0, json!([])), false);
    assert_eq!((guess.due_date, guess.date), (Field::default(), None));
    let weak = read_result(&answer(json!("05/01/2027"), 0.6, json!([{ "page": 1 }])), false);
    assert!(!weak.due_date.sure);
    let said = weak.sentence(day(2026, 12, 27));
    assert!(said.contains("not sure of the last date") && !said.contains("5 January"), "{said}");
}

#[test]
fn dates_are_day_first_and_an_unclear_one_is_asked() {
    for printed in ["05/01/2027", "5-1-27", "05.01.2027", "2027-01-05", "5 Jan 2027", "5th January, 2027", "January 5, 2027", "०५/०१/२०२७"] {
        assert_eq!(read_date(printed), Some(day(2027, 1, 5)), "{printed}");
    }
    for printed in ["01/25/2027", "31/02/2027", "5 January", "Jan 2027", "05/01/027", "within 15 days", ""] {
        assert_eq!(read_date(printed), None, "{printed}");
    }
    let bill = read_result(&answer(json!("01/25/2027"), 0.99, json!([{ "page": 1 }])), false);
    assert!(bill.sentence(day(2026, 12, 27)).contains("Which date is that?"));
}

#[test]
fn a_reminder_is_for_the_day_before_at_nine_or_at_once_when_that_is_over() {
    assert_eq!(day_before(day(2027, 1, 5), at("2026-12-27T10:00")), at("2027-01-04T09:00"));
    let late = at("2027-01-04T10:00");
    assert_eq!(day_before(day(2027, 1, 5), late), late + 60_000);
    assert_eq!(reminder("Bijli Board", "₹1,550.00", day(2027, 1, 5)), "Pay ₹1,550.00 to Bijli Board by 5 January 2027");
    assert_eq!(reminder("", " ", day(2027, 1, 5)), "Pay the bill by 5 January 2027");
}
