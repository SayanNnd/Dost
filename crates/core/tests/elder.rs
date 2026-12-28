//! Elder mode: the fixed rules, and a conversation with them. No network.
use dost_core::agent::elder::wait_for_more;

#[test]
fn a_sentence_with_an_open_end_gets_more_time_and_a_plain_answer_gets_none() {
    for open in ["Ravi ko", "रवि को", "Asha ko likho ki main aur", "I want the", "Bijli ka bill,", "রবি আর", "ਰਵੀ ਨੂੰ"] {
        assert!(wait_for_more(open, false) > 3000 && wait_for_more(open, true) > 3000, "{open}");
    }
    for whole in ["Ravi ko call karo", "रवि को फ़ोन करो", "Turn it on", "haan", "ரவிக்கு போன் பண்ணு"] {
        let (calm, asked) = (wait_for_more(whole, false), wait_for_more(whole, true));
        assert!((1..1500).contains(&calm) && asked == 0, "{whole}");
    }
    // "Yes, but ..." is no yes, so Dost waits for the rest of it.
    assert!(wait_for_more("haan lekin", true) > 3000);
}
