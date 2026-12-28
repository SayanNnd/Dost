//! What Dost makes of the values of a bill or another paper. The calls to Sarvam are in the tests of the app, which have the pretend Sarvam.
use chrono::NaiveDate;
use dost_core::{
    later::day_before,
    sarvam::documents::{Field, Kind, read_date, read_month, read_result, reminder},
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
    for printed in [
        "05/01/2027",
        "5-1-27",
        "05.01.2027",
        "2027-01-05",
        "5 Jan 2027",
        "5th January, 2027",
        "January 5, 2027",
        "०५/०१/२०२७",
        "5 जनवरी 2027",
        "०५ जनवरी, २०२७",
    ] {
        assert_eq!(read_date(printed), Some(day(2027, 1, 5)), "{printed}");
    }
    for printed in ["01/25/2027", "31/02/2027", "5 January", "Jan 2027", "05/01/027", "within 15 days", ""] {
        assert_eq!(read_date(printed), None, "{printed}");
    }
    let bill = read_result(&answer(json!("01/25/2027"), 0.99, json!([{ "page": 1 }])), false);
    assert!(bill.sentence(day(2026, 12, 27)).contains("Which date is that?"));
}

#[test]
fn the_month_of_a_bill_is_the_one_in_which_its_period_ends() {
    // As Document AI read them from papers on 28 December 2026.
    for printed in
        ["NOV-2026", "Nov 2026", "November, 2026", "11/2026", "नवंबर 2026", "नवम्बर २०२६", "01/11/2026 to 30/11/2026", "20 Oct 2026 - 19 Nov 2026", "16/11/2026"]
    {
        assert_eq!(read_month(printed), Some(day(2026, 11, 1)), "{printed}");
    }
    let hindi = ["जनवरी", "फ़रवरी", "मार्च", "अप्रैल", "मई", "जून", "जुलाई", "अगस्त", "सितम्बर", "अक्टूबर", "नवंबर", "दिसंबर"];
    for (month, name) in (1..).zip(hindi) {
        assert_eq!(read_month(&format!("{name} 2026")), Some(day(2026, month, 1)), "{name}");
    }
    // "माह" is "month", and "फ्लैट" is a flat.
    for printed in ["माह 12/2026", "मेरा 12/2026", "फ्लैट 12/2026"] {
        assert_eq!(read_date(printed), None, "{printed}");
    }
    assert_eq!(read_month("5 मे 2026"), Some(day(2026, 5, 1)));
    for printed in ["", "2026", "November", "this month", "13/2026"] {
        assert_eq!(read_month(printed), None, "{printed}");
    }
}

#[test]
fn a_reminder_is_for_the_day_before_at_nine_or_at_once_when_that_is_over() {
    assert_eq!(day_before(day(2027, 1, 5), at("2026-12-27T10:00")), at("2027-01-04T09:00"));
    let late = at("2027-01-04T10:00");
    assert_eq!(day_before(day(2027, 1, 5), late), late + 60_000);
    assert_eq!(reminder(Kind::Bill, "Bijli Board", "₹1,550.00", day(2027, 1, 5)), "Pay ₹1,550.00 to Bijli Board by 5 January 2027");
    assert_eq!(reminder(Kind::Bill, "", " ", day(2027, 1, 5)), "Pay the bill by 5 January 2027");
}

/// The answer of Sarvam for values that are clear on the paper.
fn found(values: Value) -> Value {
    let notes = values
        .as_object()
        .unwrap()
        .keys()
        .map(|name| (name.clone(), json!({ "confidence": 0.97, "sources": [{ "page": 1 }] })))
        .collect::<serde_json::Map<_, _>>();
    json!({ "result": values, "annotations": notes })
}

#[test]
fn a_card_for_a_visit_has_a_day_and_a_time() {
    let card = json!({ "issuer": "Shanti Eye Hospital", "visit_date": "14/01/2027", "visit_time": "10:30 AM", "amount_payable": "Rs 200" });
    let paper = read_result(&found(card), false);
    assert_eq!((paper.kind, paper.date.as_deref()), (Kind::Visit, Some("2027-01-14")), "the fee does not make it a bill");
    let said = paper.sentence(day(2026, 12, 28));
    assert!(said.contains("The visit is on 14 January 2027.") && said.contains("The time is 10:30 AM.") && !said.contains("pay"), "{said}");
    assert!(paper.sentence(day(2027, 1, 13)).contains("That is tomorrow.") && paper.sentence(day(2027, 1, 14)).contains("That is today."));
    assert_eq!(paper.reminder(day(2027, 1, 14)), "Visit to Shanti Eye Hospital on 14 January 2027 at 10:30 AM");
    assert_eq!((paper.day(day(2027, 1, 14)), paper.day(day(2027, 1, 15))), (Some(day(2027, 1, 14)), None), "a day that is over needs no reminder");
}

#[test]
fn of_a_medicine_dost_says_only_the_name_and_the_expiry_date() {
    let strip = |expiry: &str| json!({ "issuer": "Take 2 tablets", "medicine_name": "CALCIVIT-D3 Tablets", "expiry_date": expiry, "main_point": "Take one tablet two times a day" });
    let paper = read_result(&found(strip("02/2027")), false);
    let said = paper.sentence(day(2026, 12, 28));
    assert_eq!(paper.kind, Kind::Medicine);
    assert!(said.contains("CALCIVIT-D3 Tablets") && said.contains("02/2027") && said.contains("ask your doctor"), "{said}");
    assert!(!said.contains("tablet two times") && !said.contains("Take 2") && paper.point == Field::default() && !paper.has_form(), "no dose: {said}");
    for (printed, over) in [("02/2027", true), ("FEB 2027", true), ("02-27", true), ("03/2027", false), ("soon", false)] {
        let said = read_result(&found(strip(printed)), false).sentence(day(2027, 3, 1));
        assert_eq!(said.contains("That date is over."), over, "{printed}: {said}");
    }
}

#[test]
fn a_letter_keeps_its_own_words_and_an_empty_paper_says_so() {
    let letter = json!({ "issuer": "नगर पालिका परिषद", "subject": "जल आपूर्ति बंद", "event_date": "03/01/2027", "main_point": "वार्ड 7 में सुबह 9 बजे से शाम 5 बजे तक पानी नहीं आएगा।" });
    let paper = read_result(&found(letter), false);
    assert_eq!((paper.kind, paper.point.value.as_str()), (Kind::Letter, "वार्ड 7 में सुबह 9 बजे से शाम 5 बजे तक पानी नहीं आएगा।"));
    assert!(paper.sentence(day(2026, 12, 28)).contains("The day in it is 3 January 2027."));
    assert_eq!(paper.reminder(day(2027, 1, 3)), "Letter from नगर पालिका परिषद about जल आपूर्ति बंद: 3 January 2027");
    // The bill of a chemist has medicines on it, and it is still a bill.
    let chemist = read_result(&found(json!({ "amount_payable": "₹340", "medicine_name": "CALCIVIT" })), false);
    assert_eq!((chemist.kind, chemist.medicine), (Kind::Bill, Field::default()));
    let nothing = read_result(&json!({ "result": {} }), false);
    assert!(nothing.sentence(day(2026, 12, 28)).contains("could not read this paper") && !nothing.has_form());
}
