//! One table for the places where Sarvam's APIs name or support languages differently.
//! Realtime speech to text uses or-IN for Odia. Text to speech and translation use od-IN.

pub const LANGUAGES: &[(&str, &str)] = &[
    ("auto", "Detect automatically"),
    ("hi-IN", "हिन्दी"),
    ("en-IN", "English"),
    ("bn-IN", "বাংলা"),
    ("ta-IN", "தமிழ்"),
    ("te-IN", "తెలుగు"),
    ("mr-IN", "मराठी"),
    ("gu-IN", "ગુજરાતી"),
    ("kn-IN", "ಕನ್ನಡ"),
    ("ml-IN", "മലയാളം"),
    ("pa-IN", "ਪੰਜਾਬੀ"),
    ("or-IN", "ଓଡ଼ିଆ"),
    ("as-IN", "অসমীয়া"),
    ("ur-IN", "اردو"),
    ("ne-IN", "नेपाली"),
    ("kok-IN", "कोंकणी"),
    ("ks-IN", "کٲشُر"),
    ("sd-IN", "سنڌي"),
    ("sa-IN", "संस्कृतम्"),
    ("sat-IN", "ᱥᱟᱱᱛᱟᱲᱤ"),
    ("mni-IN", "ꯃꯤꯇꯩꯂꯣꯟ"),
    ("brx-IN", "बड़ो"),
    ("mai-IN", "मैथिली"),
    ("doi-IN", "डोगरी"),
];

/// The voices of Bulbul v4 Flash that Dost uses: the name for the API, and true for the voice of a woman.
/// Sarvam does not publish that, so we measured the pitch of each voice. The middle part of a name is the language.
pub const VOICES: &[(&str, bool)] = &[
    ("simran_enhi_customer", true),
    ("simran_enhi_companion", true),
    ("ishita_enhi_companion", true),
    ("ishita_enhi_customer_expressive", true),
    ("shalini_enhi_companion", true),
    ("sanchita_enhi_companion", true),
    ("shubh_enhi_companion", false),
    ("shubh_enhi_banking", false),
    ("sunny_enhi_customer", false),
    ("aparna_hi_customer", true),
    ("ratan_hi_latenight_warm", false),
    ("roopa_bn_conversational", true),
    ("arnab_bn_conversation", false),
    ("bimal_bn_suspense", false),
    ("nila_ta_customer", true),
    ("arun_ta_customer", false),
    ("meenakshi_ta_narration", true),
    ("thenmozhi_ta_customer", true),
    ("senthil_ta_documentary", false),
    ("ilango_ta_customer", false),
    ("kavitha_te_conversation", true),
    ("pooja_te_conversation", true),
    ("sravani_te_companion", true),
    ("charan_te_companion", false),
    ("venkat_te_narration", false),
    ("srinath_te_customer", false),
    ("chaitra_kn_conversation", true),
    ("spoorthi_kn_customer", true),
    ("sahana_kn_customer", true),
    ("darshan_kn_customer", false),
    ("chetan_kn_conversation", false),
    ("prajwal_kn_narration", false),
    ("nimisha_ml_companion", true),
    ("anagha_ml_companion", true),
    ("midhun_ml_companion", false),
    ("sreejith_ml_customer", false),
    ("ishita_mr_conversational", true),
    ("nilesh_mr_conversation", false),
    ("rupali_mr_stories", true),
    ("neha_mr_narration", true),
    ("soham_mr_narration", false),
    ("pooja_gu_conversational", true),
    ("pooja_gu_customer", true),
    ("bhavik_gu_conversation", false),
    ("anand_pa_conversation", false),
    ("harpreet_pa_narration", false),
    ("jaspal_pa_banking", false),
    ("anand_pa_customer", false),
    ("rashmita_or_companion", true),
    ("niranjan_or_companion", false),
    ("snigdha_or_customer", true),
    ("prasanta_or_documentary", false),
    ("barsha_or_stories", true),
    ("manas_or_customer", false),
];

/// How a voice speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    Clear,
    Warm,
    Lively,
    Story,
}

/// The last part of a name says for which work Sarvam made the voice.
pub fn style(voice: &str) -> Style {
    let made_for = |uses: &[&str]| uses.iter().any(|made| voice.contains(made));
    if made_for(&["companion", "warm"]) {
        Style::Warm
    } else if made_for(&["expressive", "stories"]) {
        Style::Lively
    } else if made_for(&["narration", "documentary", "suspense"]) {
        Style::Story
    } else {
        Style::Clear
    }
}

/// "nila_ta_customer" is "Nila" for the user.
pub fn voice_name(voice: &str) -> String {
    let name = voice.split('_').next().unwrap_or_default();
    name[..1].to_uppercase() + &name[1..]
}

/// The list for the settings page: the name for the API and the words for the user.
pub fn voices() -> Vec<(&'static str, String)> {
    let label = |voice: &str| {
        let tag = voice.split('_').nth(1).unwrap_or_default();
        let language = match tag {
            "enhi" => "हिन्दी and English",
            tag => LANGUAGES.iter().find(|(code, _)| code.split('-').next() == Some(tag)).map_or(tag, |(_, name)| name),
        };
        let style = format!("{:?}", style(voice)).to_lowercase();
        format!("{}, {language}, {style}", voice_name(voice))
    };
    VOICES.iter().map(|(id, _)| (*id, label(id))).collect()
}

/// One sentence in each language, to try a voice.
pub const SAMPLES: &[(&str, &str)] = &[
    ("en", "Hi, I am Dost. What shall we do?"),
    ("hi", "नमस्ते, मैं दोस्त हूँ। बताइए, क्या करना है?"),
    ("ta", "வணக்கம், நான் தோஸ்த். என்ன செய்ய வேண்டும்?"),
    ("te", "నమస్తే, నేను దోస్త్. ఏం చేయాలి?"),
    ("bn", "নমস্কার, আমি দোস্ত। কী করতে হবে?"),
    ("kn", "ನಮಸ್ತೆ, ನಾನು ದೋಸ್ತ್. ಏನು ಮಾಡಬೇಕು?"),
    ("ml", "നമസ്തേ, ഞാൻ ദോസ്ത്. എന്താണ് ചെയ്യേണ്ടത്?"),
    ("mr", "नमस्कार, मी दोस्त. काय करायचं आहे?"),
    ("gu", "નમસ્તે, હું દોસ્ત છું. શું કરવાનું છે?"),
    ("pa", "ਸਤ ਸ੍ਰੀ ਅਕਾਲ, ਮੈਂ ਦੋਸਤ ਹਾਂ। ਕੀ ਕਰਨਾ ਹੈ?"),
    ("or", "ନମସ୍କାର, ମୁଁ ଦୋସ୍ତ। କଣ କରିବାକୁ ହେବ?"),
];

const SPOKEN: [&str; 11] = ["bn-IN", "en-IN", "gu-IN", "hi-IN", "kn-IN", "ml-IN", "mr-IN", "od-IN", "pa-IN", "ta-IN", "te-IN"];

/// Each Indian script has its own block of 128 characters, from U+0900 on.
const SCRIPTS: [&str; 9] = ["hi-IN", "bn-IN", "pa-IN", "gu-IN", "od-IN", "ta-IN", "te-IN", "kn-IN", "ml-IN"];

pub fn to_text_code(code: &str) -> &str {
    if code == "or-IN" { "od-IN" } else { code }
}

/// The language Bulbul should use for `text`, or None when Bulbul has no voice for its script (Urdu, Santali...).
/// The script decides; `hint` settles Hindi or Marathi.
pub fn speech_language(text: &str, hint: &str) -> Option<&'static str> {
    let mut counts = [0usize; SCRIPTS.len()];
    let mut latin = false;
    for c in text.chars() {
        latin |= c.is_ascii_alphanumeric();
        if let Some(count) = (c as usize).checked_sub(0x900).and_then(|n| counts.get_mut(n / 0x80)) {
            *count += 1;
        }
    }
    // Hindi comes last, so it loses a tie.
    let (script, most) = (1..SCRIPTS.len()).chain([0]).fold((0, 0), |best, i| if counts[i] > best.1 { (i, counts[i]) } else { best });
    match SCRIPTS[script] {
        _ if most == 0 => latin.then_some("en-IN"),
        "hi-IN" if to_text_code(hint) == "mr-IN" => Some("mr-IN"),
        code => Some(code),
    }
}

/// False when the letters of a text cannot be the ones of this language, such as an English sentence for a user who wants Bengali.
/// Languages with the same letters, such as Hindi and Marathi, look the same here.
pub fn can_be_in(text: &str, code: &str) -> bool {
    let latin = text.chars().filter(char::is_ascii_alphabetic).count();
    let other = text.chars().filter(|c| c.is_alphabetic() && !c.is_ascii()).count();
    if latin + other == 0 {
        return true; // Only numbers.
    }
    match read_as(code) {
        Some("en-IN") => latin >= other,
        Some(spoken) => speech_language(text, spoken) == Some(spoken),
        None => other > 0,
    }
}

pub fn can_speak(code: &str) -> bool {
    SPOKEN.contains(&to_text_code(code))
}

/// The language in which Bulbul reads what the user's language is written in, or None when it cannot.
/// Bulbul has no voice for Nepali, for example, but it reads the same letters as Hindi.
pub fn read_as(code: &str) -> Option<&'static str> {
    match code {
        "auto" | "" | "ne-IN" | "kok-IN" | "sa-IN" | "brx-IN" | "mai-IN" | "doi-IN" => Some("hi-IN"),
        "as-IN" => Some("bn-IN"),
        code => SPOKEN.into_iter().find(|spoken| *spoken == to_text_code(code)),
    }
}

/// The sentence that lets the user hear a voice, and its language.
pub fn sample(language: &str) -> Option<(&'static str, &'static str)> {
    let code = read_as(language)?;
    let tag = if code == "od-IN" { "or" } else { &code[..2] };
    let (_, text) = SAMPLES.iter().find(|(language, _)| *language == tag)?;
    Some((text, code))
}
