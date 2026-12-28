//! Elder mode: the fixed rules, and a conversation with them. No network.
use dost_core::agent::elder::{Again, asks_again, wait_for_more};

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

#[test]
fn again_and_slower_are_the_whole_sentence_and_nothing_else() {
    for same in ["Phir se bolo", "phir se boliye na", "Dobara batao", "kya kaha?", "Kya bola aapne", "फिर से बोलिए", "Say it again", "আবার বলুন", "மறுபடி சொல்லுங்க", "పునః"] {
        let wanted = (same != "పునః").then_some(Again::Same); // Not in the list, so the model reads it.
        assert_eq!(asks_again(same), wanted, "{same}");
    }
    for slow in ["dheere bolo", "Zara dheere boliye", "thoda dheere bolo na", "धीरे बोलो", "phir se dheere bolo", "Speak slowly please", "மெதுவா பேசுங்க"] {
        assert_eq!(asks_again(slow), Some(Again::Slower), "{slow}");
    }
    assert_eq!(asks_again("thoda tez bolo"), Some(Again::Faster));
    // These are requests about something else.
    for other in ["Ravi ko phir se call karo", "phir se bhejo", "Ravi ko bolo dheere chale", "gaana dheere bajao", "bolo", "haan bolo", "phir", "phir kya hua", "Asha ko phir bolo ki main aa raha hoon", "kya"] {
        assert_eq!(asks_again(other), None, "{other}");
    }
}
