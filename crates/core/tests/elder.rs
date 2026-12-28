//! Elder mode: the fixed rules, and a conversation with them. No network.
use dost_core::agent::elder::{Again, about_medicine, asks_again, asks_for_home, cannot_hear, is_done, wait_for_more, wants_to_ask};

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
    for same in
        ["Phir se bolo", "phir se boliye na", "Dobara batao", "kya kaha?", "Kya bola aapne", "फिर से बोलिए", "Say it again", "আবার বলুন", "மறுபடி சொல்லுங்க", "పునః"]
    {
        let wanted = (same != "పునః").then_some(Again::Same); // Not in the list, so the model reads it.
        assert_eq!(asks_again(same), wanted, "{same}");
    }
    for slow in ["dheere bolo", "Zara dheere boliye", "thoda dheere bolo na", "धीरे बोलो", "phir se dheere bolo", "Speak slowly please", "மெதுவா பேசுங்க"]
    {
        assert_eq!(asks_again(slow), Some(Again::Slower), "{slow}");
    }
    assert_eq!(asks_again("thoda tez bolo"), Some(Again::Faster));
    // These are requests about something else.
    for other in [
        "Ravi ko phir se call karo",
        "phir se bhejo",
        "Ravi ko bolo dheere chale",
        "gaana dheere bajao",
        "bolo",
        "haan bolo",
        "phir",
        "phir kya hua",
        "Asha ko phir bolo ki main aa raha hoon",
        "kya",
    ] {
        assert_eq!(asks_again(other), None, "{other}");
    }
}

#[test]
fn a_user_who_cannot_hear_gets_more_sound_and_not_less() {
    for quiet in [
        "Awaaz nahi aa rahi",
        "mujhe sunai nahi de raha",
        "awaaz bahut kam hai",
        "Zor se boliye",
        "आवाज़ नहीं आ रही है",
        "I can't hear you",
        "Louder please",
        "கேட்கல",
    ] {
        assert!(cannot_hear(quiet), "{quiet}");
    }
    for other in ["awaaz kam karo", "Ravi ko awaaz nahi aa rahi", "gaane ki awaaz kam hai", "is video mein no sound", "mujhe sunai diya", ""] {
        assert!(!cannot_hear(other), "{other}");
    }
}

#[test]
fn ghar_wapas_is_the_button_and_not_a_wish_for_a_taxi() {
    let labels = include_str!("../../../mobile/page/words.js");
    let labels: serde_json::Value = serde_json::from_str(&labels[labels.find('{').unwrap()..=labels.rfind('}').unwrap()]).unwrap();
    for language in ["hi", "bn", "ta", "te", "mr", "gu", "kn", "ml", "pa", "or"] {
        let label = labels[language]["Go home"].as_str().unwrap();
        assert!(asks_for_home(label), "{label}");
    }
    for home in ["Ghar wapas", "ghar wapas chalo", "Home screen par jao", "Go to the home screen"] {
        assert!(asks_for_home(home), "{home}");
    }
    for other in ["ghar wapas jaana hai", "ghar jaana hai", "Asha ko bolo ghar wapas aa jao", "go home", "ghar ka rasta dikhao", "wapas"] {
        assert!(!asks_for_home(other), "{other}");
    }
}

#[test]
fn who_wants_to_ask_somebody_first_says_no_yes() {
    let labels = include_str!("../../../mobile/page/words.js");
    let labels: serde_json::Value = serde_json::from_str(&labels[labels.find('{').unwrap()..=labels.rfind('}').unwrap()]).unwrap();
    for language in ["hi", "bn", "ta", "te", "mr", "gu", "kn", "ml", "pa", "or"] {
        let label = labels[language]["Ask {name} first"].as_str().unwrap().replace("{name}", "Asha");
        assert!(wants_to_ask(&label), "{label}");
    }
    for wish in [
        "Pehle beti se pooch loon",
        "mujhe Asha se poochna hai",
        "ruko, bete se pooch ke batati hoon",
        "पहले बेटी से पूछ लूँ",
        "Let me ask my son",
        "அண்ணாகிட்ட கேட்டுட்டு சொல்றேன்",
    ] {
        assert!(wants_to_ask(wish), "{wish}");
    }
    for other in
        ["haan", "haan bhej do", "mujhse mat poocho", "kya pooch rahe ho", "dobara poocho", "don't ask me", "ask me again", "ಕೇಳಿಸ್ತಿಲ್ಲ", "கேட்கல", "beti ko bhejo"]
    {
        assert!(!wants_to_ask(other), "{other}");
    }
}

#[test]
fn a_reminder_is_done_only_when_the_user_says_so() {
    let labels = include_str!("../../../mobile/page/words.js");
    let labels: serde_json::Value = serde_json::from_str(&labels[labels.find('{').unwrap()..=labels.rfind('}').unwrap()]).unwrap();
    for language in ["hi", "bn", "ta", "te", "mr", "gu", "kn", "ml", "pa", "or"] {
        for (label, done) in [("It is done", true), ("Later", false)] {
            let words = labels[language][label].as_str().unwrap();
            assert_eq!(is_done(words, ""), Some(done), "{words}");
        }
    }
    for done in [
        "ho gaya",
        "Haan, le li",
        "dawai kha li beta",
        "हाँ हो गया",
        "Done.",
        "I'm done",
        "Dawai ho gayi",
        "I have taken it",
        "Maine BP ki dawai le li",
        "मैंने दवाई खा ली",
    ] {
        assert_eq!(is_done(done, "Reminder: BP ki dawai"), Some(true), "{done}");
    }
    // The words of the reminder can stand beside it, and no other ones.
    assert_eq!((is_done("Khana kha liya", "It is time: khana khana"), is_done("Bijli ka bill bhar diya", "Bijli ka bill")), (Some(true), Some(true)));
    for other in ["Khana kha liya", "खाना खा लिया", "Chai le li", "Ravi ne le li", "Alarm band kar diya", "Reminder cancel kar diya"] {
        assert_eq!(is_done(other, "It is time: BP ki dawai"), None, "{other}");
    }
    for later in
        ["baad mein", "abhi nahi li", "ho gaya nahi", "thodi der baad", "not yet", "नहीं ली", "not done", "I haven't taken it", "never taken", "half done"]
    {
        assert_eq!(is_done(later, ""), Some(false), "{later}");
    }
    // The medicine ran out, it got late, and it is lost.
    let gone = ["dawai khatam ho gayi", "der ho gayi", "dawai gum ho gayi", "దవా మందు అయిపోయింది"];
    for other in ["kya ho gaya", "ho gaya kya?", "Ravi ko bolo ho gaya", "haan", "kaun si dawai", ""].into_iter().chain(gone) {
        assert_eq!(is_done(other, ""), None, "{other}");
    }
    for medicine in ["BP ki dawai", "Insulin lena hai", "दवाई", "மாத்திரை சாப்பிடணும்"] {
        assert!(about_medicine(medicine), "{medicine}");
    }
    assert!(!about_medicine("Shaadi ki dawat") && !about_medicine("Asha ka janamdin"));
}
