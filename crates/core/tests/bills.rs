//! Two bills next to each other. Code makes every number of the text, so these tests need no model.
use dost_core::bills::{Bill, Compared, compare, paise};

fn bill(issuer: &str, month: &str, amount: &str, date: &str) -> Bill {
    Bill { issuer: issuer.into(), month: month.into(), amount: amount.into(), date: date.into() }
}

fn december() -> Bill {
    bill("Bijli Board Ltd.", "2026-12", "₹1,550.00", "2027-01-05")
}

#[test]
fn reads_the_amounts_that_are_printed_on_bills() {
    for (printed, wanted) in [
        ("₹1,550.00", Some(155_000)),
        ("Rs. 1,550/-", Some(155_000)),
        ("INR 12,34,567.5", Some(123_456_750)),
        ("१,५५०", Some(155_000)),
        ("₹0.50", Some(50)),
        ("₹.50", Some(50)),
        ("Rs.50", Some(5000)),
        ("₹1,550.00 CR", None),
        ("", None),
        ("₹", None),
        ("₹-200.00", None),
        ("₹1,550 or ₹1,595", None),
    ] {
        assert_eq!(paise(printed), wanted, "{printed}");
    }
}

#[test]
fn the_text_has_both_months_the_amounts_and_the_difference() {
    let november = bill("BIJLI BOARD", "2026-11", "Rs. 1,240.00", "2026-12-05");
    let text = "Bijli Board Ltd.: The bill for December 2026 is ₹1,550. For November 2026 it was ₹1,240. That is ₹310 more (25%). \
                The last date to pay is 5 January 2027.";
    let found = compare(&[december(), november.clone()], false);
    assert_eq!(found, Compared { draft: text.into(), ..Compared::default() });
    // The order of the files does not matter, and the same files give the same text.
    assert_eq!(compare(&[november, december()], false), found);

    let less = compare(&[bill("", "2027-01", "1,23,456.50", ""), bill("", "2026-12", "1,55,000", "")], false);
    assert_eq!(less.draft, "The bill for January 2027 is ₹1,23,456.50. For December 2026 it was ₹1,55,000. That is ₹31,543.50 less (20%).");
    let same = compare(&[december(), bill("Bijli Board", "2026-11", "1550", "")], false);
    assert!(same.draft.contains("That is the same amount."), "{same:?}");
}

#[test]
fn a_missing_or_strange_value_is_a_question_and_no_text() {
    let ask = |other: Bill, words: &str, may_go_on: bool| {
        let found = compare(&[december(), other], false);
        assert!(found.question.contains(words) && found.draft.is_empty(), "{found:?}");
        assert_eq!(found.may_go_on, may_go_on, "{found:?}");
    };
    ask(bill("Bijli Board", "", "₹1,240", ""), "Which month is the second bill for?", false);
    ask(bill("Bijli Board", "2026-11", "", ""), "What is the amount of the second bill?", false);
    // Two different amounts for one month: nobody can say which one is right.
    ask(bill("Bijli Board", "2026-12", "₹1,240", ""), "Both bills are for December 2026.", false);
    ask(bill("Bijli Board", "2026-10", "₹1,240", ""), "The bill for November 2026 is missing.", true);
    ask(bill("Bijli Board", "2026-07", "₹1,240", ""), "The bill for August 2026 and later months are missing.", true);
    ask(bill("Jal Nigam", "2026-11", "₹300", ""), "from Jal Nigam and the other one is from Bijli Board Ltd.", true);

    // Some companies send a bill for two months. Then the user says that these two are right.
    let found = compare(&[december(), bill("Bijli Board", "2026-10", "₹1,240", "")], true);
    assert!(found.question.is_empty() && found.draft.contains("For October 2026 it was ₹1,240."), "{found:?}");
    assert!(!compare(&[december(), bill("Bijli Board", "2026-12", "₹1,240", "")], true).question.is_empty());
}
