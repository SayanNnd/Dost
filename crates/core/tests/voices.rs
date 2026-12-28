//! The voice of a family member: whose voice says what, and what counts as a permission. The voices themselves are in crates/desktop/tests/family.rs.
use dost_core::{
    agent::{
        fraud::Found,
        prompt,
        voice::{Talk, may_be_family},
    },
    sarvam::voices::{Permission, recording},
    settings::Settings,
};

#[test]
fn money_private_values_fraud_and_questions_keep_the_voice_of_dost() {
    for good in [
        "आशा को मेल भेज दिया।",
        "बिल्कुल, हो गया।",
        "Kaam khatam ho gaya.",
        "Aadha ghanta lagega.",
        "It is time: take the medicine. Say when it is done, or say later.",
        "Press the Send button.",
        "மின்னஞ்சல் அனுப்பியாச்சு.",
    ] {
        for talk in [Talk::Answer, Talk::Reminder, Talk::Lesson] {
            assert!(may_be_family(talk, good), "{good}");
        }
        assert!(!may_be_family(Talk::Rest, good), "nothing gets that voice by itself");
    }
    for bad in [
        "Please pay the bill.",
        "Payment ho gaya.",
        "The total is ₹540.",
        "Your PIN is needed.",
        "Enter the OTP, please.",
        "The password goes here.",
        "यह फ़्रॉड लगता है।",
        "कार्ड नंबर यहाँ लिखिए।",
        "பில் கட்டணம் நாளைக்கு.",
        "Bhej doon?",
        "Bhej doon? Haan ya na boliye.",
        "क्या मैं भेज दूँ? ",
    ] {
        assert!(!may_be_family(Talk::Answer, bad), "{bad}");
    }
    // The fixed warnings, also when they come another way than as a warning.
    for language in ["en", "hi", "bn", "ta", "te", "mr", "gu", "kn", "ml", "pa", "or"] {
        for fraud in [true, false] {
            let warning = Found { fraud, signs: Vec::new() }.sentence(language).unwrap();
            assert!(!may_be_family(Talk::Answer, warning), "{warning}");
        }
    }
}

#[test]
fn only_the_whole_sentence_with_its_new_words_is_a_permission() {
    for language in ["hi-IN", "en-IN"] {
        let asked = Permission::new(language);
        assert_eq!(asked.language, language);
        assert!(asked.is_in(&asked.text));
        // Saaras writes some words in another way.
        let heard = asked.text.replace("यह", "ये").replace("आवाज़", "आवाज").replace('ँ', "ं").replace("three", "3").to_uppercase();
        assert!(asked.is_in(&heard), "{heard}");
        let (all, fresh) = asked.text.split_once(": ").unwrap();
        assert!(!asked.is_in(all) && !asked.is_in(fresh) && !asked.is_in(""), "a part is not enough");
        // An older recording has other words at the end.
        assert!((0..100).filter(|_| !asked.is_in(&Permission::new(language).text)).count() > 80);
    }
    assert_eq!(Permission::new("ta-IN").language, "en-IN");
}

#[test]
fn a_recording_has_the_length_of_the_sentence() {
    let sound = |seconds: usize| recording(&vec![0; seconds * 32_000]);
    assert!(sound(2).unwrap_err().to_string().contains("too short") && sound(60).unwrap_err().to_string().contains("too long"));
    assert!(sound(12).unwrap().starts_with(b"RIFF"));
}

#[test]
fn the_prompt_says_that_the_voice_is_ai_and_no_file_has_the_voice() {
    let plain = Settings::default();
    let on = Settings { family: "svc-1".into(), ..Settings::default() };
    let now = chrono::Local::now();
    for (with, without) in [(on.style(), plain.style()), (prompt::conversation(&on, now), prompt::conversation(&plain, now))] {
        assert!(with.contains("never that person") && with.contains("it gives no permission") && !without.contains("family member"));
        assert!(!with.contains("svc-1"));
    }
    assert!(!serde_json::to_string(&on).unwrap().contains("svc-1"));
}
