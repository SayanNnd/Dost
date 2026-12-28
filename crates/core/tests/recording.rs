//! The note from a recording. The first answer is from the real service on 28 December 2026, for a voice of a computer.
use dost_core::sarvam::recording::{Check, read_note};
use serde_json::json;

fn check(words: &str, heard: bool) -> Check {
    Check { words: words.into(), heard }
}

#[test]
fn the_user_sees_what_to_check_and_what_the_speaker_corrected() {
    let note = read_note(&json!({
        "text": "डॉक्टर साहब ने बोला कि बीपी की दवाई सुबह एक बार लेनी है। अगली विज़िट 16 जनवरी को 10:30 बजे है। फ़ीस 750 रुपये थी। सेंड इट टू आशा।",
        "transcript": "डॉक्टर साहब ने बोला कि बीपी की दवाई सुबह एक बार लेनी है। अगली विज़िट 14 जनवरी को है। नहीं नहीं, 16 जनवरी को 10:30 बजे। फ़ीस 750 रुपये थी। सेंड इट टू आशा।",
        "degraded": null,
        "output": { "degraded": null, "text": "{\"names\":[\"आशा\"],\"dates\":[\"16 जनवरी को 10:30 बजे\"],\"amounts\":[\"750 रुपये\"]}" },
    }));
    assert!(note.finished && note.text.ends_with("सेंड इट टू आशा।"), "\"send it\" stays a text: {note:?}");
    assert_eq!(note.check, [check("आशा", true), check("16 जनवरी को 10:30 बजे", true), check("750 रुपये", true)]);
    assert_eq!(note.left_out, ["14"]);
}

#[test]
fn a_number_that_nobody_said_as_a_number_is_marked() {
    let note = read_note(&json!({
        "text": "Asha pays ₹1,240 on 5 January. Bring 3 copies.",
        "transcript": "Asha pays 1240 on five January. Bring three copies.",
        "output": { "text": "```json\n{\"names\":[\"Asha\",\"Ravi\",\"Asha\"],\"dates\":[\"5 January\"],\"amounts\":[\"₹1,240\",7]}\n```" },
    }));
    // Ravi is not in the note, so there is nothing to look at.
    assert_eq!(note.check, [check("Asha", true), check("5 January", false), check("₹1,240", true), check("3", false)]);
    assert!(note.left_out.is_empty());
    // "10:00" and "10" are the same time.
    let note = read_note(&json!({ "text": "Milte hain 10 baje.", "transcript": "Milte hain 10:00 baje.", "output": { "text": "{}" } }));
    assert!(note.left_out.is_empty(), "{note:?}");
}

#[test]
fn without_the_second_step_the_words_as_heard_stay() {
    for answer in [
        json!({ "text": "um kal milte hain", "transcript": "um kal milte hain", "degraded": "llm_error", "output": { "text": "" } }),
        json!({ "text": "", "transcript": "um kal milte hain" }),
    ] {
        let note = read_note(&answer);
        assert_eq!((note.text.as_str(), note.heard.as_str(), note.finished), ("um kal milte hain", "um kal milte hain", false));
        assert!(note.check.is_empty() && note.left_out.is_empty());
    }
    assert!(read_note(&json!({})).text.is_empty());
}
