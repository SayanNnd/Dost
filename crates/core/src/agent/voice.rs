//! Whose voice says a sentence. The voice of a family member is for nice words only, so somebody can never take it for that person who asks for money,
//! for a permission or for a code. A sentence that is on no list here has the standard voice of Dost.
use std::sync::LazyLock;

use regex_lite::Regex;

/// What Dost is about to say.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Talk {
    /// The answer to a request, when nothing went wrong.
    Answer,
    Reminder,
    /// A step of a lesson.
    Lesson,
    /// Everything else: a permission, a warning about fraud, an error, a word about the state of Dost.
    #[default]
    Rest,
}

/// Money, private values and fraud, in the languages of Dost. A word that begins like this is enough. Too many here do no harm: Bulbul says the sentence.
const BEGINNINGS: &str = "pay paid money rupee rupay rupiy pais bank bill loan account aadhaar aadhar kyc passw passc bhugtan fraud scam \
    dhokh thag wallet credit debit paytm phonepe gpay bhim cvv otp \
    पैस रुप रूप भुगतान पेमेंट बैंक बँक ओटीपी पासवर्ड पासकोड कोड खात कार्ड यूपीआई आधार धोख फ्रॉड ठग फसव लोन कर्ज एटीएम \
    টাকা টকা ৰুপ রুপি ব্যাংক ব্যাঙ্ক বেংক পেমেন্ট ওটিপি পাসওয়ার্ড কোড কার্ড আধার প্রতার প্ৰতাৰ বিলে \
    பணம பணத்த ரூபா வங்கி பேங்க் ஓடிபி ஓடீபி பாஸ்வேர்ட் கோடு கார்டு ஆதார் மோசடி பேமெண்ட் கட்டணம் \
    డబ్బ రూపా బ్యాంక ఓటీపీ ఓటిపి పాస్వర్డ్ కోడ కార్డ ఆధార్ మోస బిల్లు చెల్లిం పేమెంట్ \
    પૈસ રૂપિ બેંક બેન્ક ઓટીપી પાસવર્ડ કોડ કાર્ડ આધાર છેતર ચુકવ પેમેન્ટ \
    ಹಣವ ಹಣದ ಹಣಕ ದುಡ್ಡ ರೂಪಾ ಬ್ಯಾಂಕ ಒಟಿಪಿ ಪಾಸ್ವರ್ಡ್ ಕೋಡ ಕಾರ್ಡ ಆಧಾರ್ ಮೋಸ ವಂಚನೆ ಪಾವತಿ ಬಿಲ್ಲ \
    പണം പണത്ത രൂപ ബാങ്ക ഒടിപി പാസ്വേഡ് കോഡ കാർഡ ആധാർ തട്ടിപ്പ ചതി പേയ്മെന്റ് ബില്ല \
    ਪੈਸ ਰੁਪ ਬੈਂਕ ਓਟੀਪੀ ਪਾਸਵਰਡ ਕੋਡ ਕਾਰਡ ਆਧਾਰ ਧੋਖ ਠੱਗ ਭੁਗਤਾਨ ਬਿੱਲ \
    ଟଙ୍କା ବ୍ୟାଙ୍କ ଓଟିପି ପାସୱାର୍ଡ କୋଡ କାର୍ଡ ଆଧାର ଠକ ଠକେଇ ପେମେଣ୍ଟ";
/// The same for short words that are also the beginning of harmless ones, such as "बिल" in "बिल्कुल".
const WHOLE: &str = "rs inr upi atm khata khate khaata khaate pin pins pan emi card cards code codes \
    बिल पिन पैन বিল পিন பில் பின் பான் బిల్ పిన్ બિલ પિન ಬಿಲ್ ಪಿನ್ ಹಣ ബിൽ പിൻ ਬਿਲ ਪਿੰਨ ବିଲ ପିନ";

/// The one place that decides if a sentence may have the voice of a family member. `text` is what the user will hear, in any language.
pub fn may_be_family(talk: Talk, text: &str) -> bool {
    static BREAK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"[\s!-/:-@\[-`{-~।॥…“”‘’–—]+"#).unwrap());
    // A question could be one for a permission, whoever wrote it.
    if talk == Talk::Rest || text.trim_end().ends_with(['?', '？', '؟']) || text.contains('₹') {
        return false;
    }
    // "फ़्रॉड" and "फ्रॉड" are the same word.
    let text = text.to_lowercase().replace('\u{93C}', "");
    let private = |word: &str| WHOLE.split_whitespace().any(|w| w == word) || BEGINNINGS.split_whitespace().any(|start| word.starts_with(start));
    !BREAK.split(&text).any(private)
}
