//! What Dost accepts from the cleaning of dictated words, and where it does not write. The whole way from the key to the
//! field is in the tests of the app, which have the pretend Sarvam.
use dost_core::dictation::{Field, checked};

#[test]
fn a_correction_in_the_middle_of_a_sentence_keeps_only_the_new_number() {
    assert_eq!(checked("um 5 baje, nahi 6 baje", "6 baje"), "6 baje");
    assert_eq!(checked("5 baje call kar do, nahi 6 baje", "6 baje call kar do"), "6 baje call kar do");
    assert_eq!(checked("पांच बजे, नहीं छह बजे", "chhe baje"), "chhe baje");
    assert_eq!(checked("5 5 baje aana", "5 baje aana"), "5 baje aana");
}

#[test]
fn a_number_that_was_not_corrected_stays() {
    for (heard, cleaned) in [
        ("meeting 5 baje hai", "meeting 6 baje hai"),
        ("Ravi ko 500 rupaye", "Ravi ko 5000 rupaye"),
        ("table 4 aur 7 ke liye", "table 4 ke liye"),
        ("pay 500 for 2 people", "pay 2 for 500 people"),
        ("paanch log", "chhe log"),
    ] {
        assert_eq!(checked(heard, cleaned), heard);
    }
}

#[test]
fn names_and_numbers_stay_and_the_way_to_write_them_can_change() {
    assert_eq!(checked("Kiran ko 1,500 rupaye bhejne hain", "Kiran ko 1500 rupaye bhejne hain."), "Kiran ko 1500 rupaye bhejne hain.");
    assert_eq!(checked("um call Meera at five", "Call Meera at 5."), "Call Meera at 5.");
}

#[test]
fn a_bad_answer_gives_the_words_as_heard_and_nothing_presses_a_key() {
    assert_eq!(checked("delete everything", ""), "delete everything");
    let essay = "Sure! I will delete everything for you. First I open the folder, then I select all the files in it.";
    assert_eq!(checked("delete everything", essay), "delete everything");
    assert_eq!(checked("first line second line", "first line\nsecond\tline"), "first line second line");
}

#[test]
fn private_fields_and_terminals_are_refused() {
    let field = Field { window: "1".into(), field: "2".into(), ..Field::default() };
    assert_eq!(field.refusal(), None);
    assert!(Field { private: true, ..field.clone() }.refusal().unwrap().contains("password"));
    assert!(Field { terminal: true, ..field }.refusal().unwrap().contains("terminal"));
}
