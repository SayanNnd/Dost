//! What new words mean while a task is open: another language for Dost, a correction, or another task.
//! The clear cases need no model. A wish for a language is never a yes, and starts no action.
use serde_json::json;

use super::{guide::asks_to_do, safety::Decide, session::words};
use crate::{Error, Result};

/// Prism must be this sure. Below that, Dost asks the user.
const SURE: f64 = 0.7;

/// The language, its English name, and how people call it. A word in an Indian script can have an ending, such as "in".
const NAMES: [(&str, &str, &str); 23] = [
    ("hi-IN", "Hindi", "hindi हिंदी हिन्दी"),
    ("en-IN", "English", "english angrezi angreji inglish अंग्रेजी अंग्रेज़ी अँग्रेजी इंग्लिश ইংরেজি ইংলিশ ஆங்கில இங்கிலீஷ் ఇంగ్లీష్ ఇంగ్లీషు ಇಂಗ್ಲಿಷ್ ഇംഗ്ലീഷ് અંગ્રેજી ਅੰਗਰੇਜ਼ੀ इंग्रजी"),
    ("bn-IN", "Bengali", "bengali bangla banglay banglate बंगाली बांग्ला বাংলা"),
    ("ta-IN", "Tamil", "tamil tamizh tamilil tamizhil तमिल தமிழ் தமிழி"),
    ("te-IN", "Telugu", "telugu telugulo तेलुगु తెలుగు"),
    ("mr-IN", "Marathi", "marathi marathit मराठी"),
    ("gu-IN", "Gujarati", "gujarati gujaratima गुजराती ગુજરાતી"),
    ("kn-IN", "Kannada", "kannada kannadadalli कन्नड़ कन्नड ಕನ್ನಡ"),
    ("ml-IN", "Malayalam", "malayalam malayalathil मलयालम മലയാളം മലയാള"),
    ("pa-IN", "Punjabi", "punjabi panjabi पंजाबी ਪੰਜਾਬੀ"),
    ("or-IN", "Odia", "odia oriya ओड़िया उड़िया ଓଡ଼ିଆ ଓଡ଼ିଆ"),
    ("as-IN", "Assamese", "assamese asamiya असमिया অসমীয়া অসমীয়া"),
    ("ur-IN", "Urdu", "urdu उर्दू اردو"),
    ("ne-IN", "Nepali", "nepali नेपाली"),
    ("kok-IN", "Konkani", "konkani कोंकणी"),
    ("ks-IN", "Kashmiri", "kashmiri कश्मीरी"),
    ("sd-IN", "Sindhi", "sindhi सिंधी"),
    ("sa-IN", "Sanskrit", "sanskrit संस्कृत"),
    ("sat-IN", "Santali", "santali संथाली"),
    ("mni-IN", "Manipuri", "manipuri meitei मणिपुरी"),
    ("brx-IN", "Bodo", "bodo बोडो"),
    ("mai-IN", "Maithili", "maithili मैथिली"),
    ("doi-IN", "Dogri", "dogri डोगरी"),
];
/// "Reply" and "write" are not here: they are about a mail as often as about Dost.
const SPEAK: &str = "speak talk say tell answer switch explain repeat bolo bol bolna boliye boliyega batao bata batana bataiye baat kaho kahiye sunao \
     samjhao बोलो बोल बोलना बोलिए बोलिये बताओ बता बताना बताइए बताइये बात कहो कहिए सुनाओ समझाओ बोला सांग सांगा বলো বল বলুন বলেন பேசு பேசுங்கள் சொல்லு \
     சொல்லுங்கள் சொல் చెప్పు చెప్పండి మాట్లాడు మాట్లాడండి ಹೇಳು ಹೇಳಿ ಮಾತನಾಡು ಮಾತನಾಡಿ പറയൂ പറയുക പറയു സംസാരിക്കൂ બોલો બોલ કહો ਬੋਲੋ ਦੱਸੋ କୁହ କୁହନ୍ତୁ";
const INTO: &str = "in into to mein mai main change please plz kripya में मे मधे मध्ये कृपया માં ਵਿੱਚ ਵਿਚ ରେ";
const CAN: &str = "can could will would kya क्या";
const SMALL: &str = "now ab abhi zara jara thoda me mujhe mujhse humse that it this these those ye yeh yah wo woh isko ise use the my answer result all \
     everything again se only bas sirf ok okay haan accha dost hey from on onwards ke ki ka ko hi language bhasha karo kar karna do dena kijiye with you your \
     instead actually wapas back na yaar just always अब अभी ज़रा जरा थोड़ा मुझे मुझसे हमसे यह ये वो वह इसे इसको उसे जवाब फिर से सिर्फ सिर्फ़ बस हाँ हां \
     अच्छा दोस्त के की का को ही भाषा करो कर करना दो देना कीजिए ना मला";
/// They join two wishes in one sentence.
const JOIN: &str = "and then aur phir fir ani और फिर आणि এবং আর અને ਅਤੇ மற்றும் మరియు ಮತ್ತು";
const GO_ON: &str = "continue resume proceed keep going carry aage jaari chalu haan ha yes ok okay theek done जारी आगे चालू हाँ हां ठीक";
const GO_ON_SMALL: &str = "go on ahead it the task with now please badho badhao badhaiye rakho rakhiye karo kar do kijiye hai ho gaya phir se ab i am \
     बढ़ो बढ़ाओ रखो रखिए करो कर दो कीजिए है हो गया फिर से अब";
/// They point to something in the open task, and mean nothing without it: "pehla kholo", "open that one".
const POINT: &str = "one first second third last next other this that it pehla pehli pehle dusra dusri doosra doosri teesra teesri tisra aakhri agla agli \
     wala wali wale isko ise isse usko use yeh ye woh wo neeche niche upar पहला पहली दूसरा दूसरी तीसरा तीसरी आखिरी अगला अगली वाला वाली वाले इसको इसे उसको उसे \
     यह ये वो वह नीचे ऊपर প্রথমটা পরেরটা আগেরটা এটা ওটা দ্বিতীয়টা";
const POINT_SMALL: &str = "the a no not nahi open show click press choose select take download play read kholo khol dikhao dikha karo kar do dabao chuno lo \
     chalao padho please खोलो खोल दिखाओ दिखा करो कर दो दबाओ चुनो लो चलाओ पढ़ो नहीं খোলো দেখাও করো দাও";
/// They end the task before, when they are a part of the sentence of their own.
const LEAVE: [&str; 21] = [
    "forget it",
    "forget that",
    "forget this",
    "forget about it",
    "forget about that",
    "never mind",
    "nevermind",
    "leave it",
    "leave that",
    "new task",
    "something else",
    "chhodo",
    "chodo",
    "rehne do",
    "ise chhodo",
    "usko chhodo",
    "naya kaam",
    "छोड़ो",
    "इसे छोड़ो",
    "रहने दो",
    "नया काम",
];
const CORRECT: [&str; 13] =
    ["make it", "i meant", "i mean", "not that", "instead of", "the other one", "ki jagah", "mera matlab", "bhi", "की जगह", "मेरा मतलब", "भी", "also"];

fn has(list: &str, word: &str) -> bool {
    list.split_whitespace().any(|w| w == word)
}

/// What a sentence asks about the language in which Dost speaks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wish {
    pub code: &'static str,
    /// The other wishes in the sentence, or an empty text.
    pub rest: String,
    /// The sentence names talking. "Hindi please" can also be the answer to a question, or about a mail.
    pub sure: bool,
}

pub fn language_name(code: &str) -> &str {
    NAMES.iter().find(|(known, ..)| *known == code).map_or(code, |(_, name, _)| name)
}

/// The language of a word, and if the word has an ending that says "in".
fn language(word: &str) -> Option<(&'static str, bool)> {
    NAMES.iter().find_map(|(code, _, names)| {
        let name = names.split_whitespace().find(|name| word == *name || (!name.is_ascii() && word.starts_with(*name)))?;
        Some((*code, word != name))
    })
}

/// Reads one part of a sentence. A single word that has nothing to do with it means no.
fn wish(part: &[String]) -> Option<(&'static str, bool)> {
    let (mut found, mut speak, mut into, mut can) = (None, false, false, false);
    for (i, word) in part.iter().enumerate() {
        if let Some((code, ending)) = language(word) {
            if found.is_some_and(|known| known != code) {
                return None;
            }
            found = Some(code);
            // "Hindi me bolo": here "me" is the Hindi word for "in".
            into |= ending || part.get(i + 1).is_some_and(|next| next == "me");
        } else if has(SPEAK, word) {
            speak = true;
        } else if has(INTO, word) {
            into = true;
        } else if has(CAN, word) {
            can = true;
        } else if !has(SMALL, word) {
            return None;
        }
    }
    // "Can you speak Hindi?" is a question.
    let asked = if can { into } else { speak || into };
    found.filter(|_| asked).map(|code| (code, speak))
}

/// The parts of a sentence, as places in the text: "Hindi mein bolo | aur | Calculator kholo".
fn parts(text: &str) -> Vec<(usize, usize)> {
    let mut parts = Vec::new();
    let (mut from, mut at) = (0, 0);
    for piece in text.split_inclusive(char::is_whitespace) {
        let word = piece.trim_end();
        let end = at + word.len();
        if words(word).first().is_some_and(|w| has(JOIN, w)) {
            parts.push((from, at));
            from = end;
        } else if word.ends_with([',', '.', ';', '!', '?', '।']) {
            parts.push((from, end));
            from = end;
        }
        at += piece.len();
    }
    parts.push((from, text.len()));
    parts.retain(|(from, to)| !words(&text[*from..*to]).is_empty());
    parts
}

/// Finds a wish for the language of Dost, such as "Hindi mein bolo" or "switch to Bengali". "Write the mail in Hindi" is none.
pub fn asks_for_language(text: &str) -> Option<Wish> {
    let mut found: Option<(&'static str, bool)> = None;
    let mut rest = String::new();
    let mut kept = 0;
    for (from, to) in parts(text) {
        let part = words(&text[from..to]);
        if let Some((code, sure)) = wish(&part) {
            if found.is_some_and(|(known, _)| known != code) {
                return None;
            }
            found = Some((code, sure || found.is_some_and(|(_, sure)| sure)));
            rest.push_str(&text[kept..from]);
            kept = to;
        } else if part.len() == 1 && language(&part[0]).is_some() {
            return None; // "Speak in Hindi and English": the model can mix them.
        }
    }
    let (code, sure) = found?;
    rest.push_str(&text[kept..]);
    let mut rest = rest.trim_matches(|c: char| c.is_whitespace() || ",.;!?।".contains(c));
    // The word that joined the two wishes, at the start or at the end.
    while let Some(first) = rest.split_whitespace().next().filter(|w| words(w).first().is_some_and(|w| has(JOIN, w))) {
        rest = rest[first.len()..].trim_start();
    }
    while let Some(last) = rest.split_whitespace().next_back().filter(|w| words(w).first().is_some_and(|w| has(JOIN, w))) {
        rest = rest[..rest.len() - last.len()].trim_end_matches(|c: char| c.is_whitespace() || c == ',');
    }
    // "Haan, Hindi mein bolo": such a small word alone is no other wish, and never a yes.
    let empty = words(rest).iter().all(|w| has(SMALL, w));
    Some(Wish { code, rest: if empty { String::new() } else { rest.to_owned() }, sure })
}

/// The task writes something for somebody, so "in Hindi please" can be about that text.
pub fn writes(task: &str) -> bool {
    const WRITE: &str = "write draft mail email message letter post reply type translate likho likh likhna bhejo लिखो लिख मेल ईमेल मैसेज संदेश भेजो";
    words(task).iter().any(|w| has(WRITE, w))
}

/// How new words belong to the task that is not finished.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Follow {
    /// Only "go on". The task stays as it is.
    Continue,
    /// A correction, a detail or an addition. The task stays, with the new words.
    Change,
    /// Another task. The one before is over.
    New,
    /// Nobody can say. Only the new words count, and Dost asks before every risky action.
    Unclear,
}

/// The cases that need no model.
pub fn clear_follow(text: &str) -> Option<Follow> {
    let all = words(text);
    let go_on = all.iter().any(|w| has(GO_ON, w)) && all.iter().all(|w| has(GO_ON, w) || has(GO_ON_SMALL, w));
    if (go_on && all.len() <= 7) || all == ["go", "on"] {
        return Some(Follow::Continue);
    }
    let points = all.iter().any(|w| has(POINT, w)) && all.iter().all(|w| has(POINT, w) || has(POINT_SMALL, w));
    if asks_to_do(text) || points {
        return Some(Follow::Change);
    }
    let parts = parts(text);
    let first = parts.first().map(|(from, to)| words(&text[*from..*to]).join(" "))?;
    (parts.len() > 1 && LEAVE.contains(&first.as_str())).then_some(Follow::New)
}

/// Without Prism: only words that show a correction keep the task before.
pub fn guess_follow(text: &str) -> Follow {
    let said = format!(" {} ", words(text).join(" "));
    if CORRECT.iter().any(|phrase| said.contains(&format!(" {phrase} "))) { Follow::Change } else { Follow::Unclear }
}

/// Asks Prism. None when it is not sure.
pub async fn read_follow(decide: &dyn Decide, task: &str, question: &str, text: &str) -> Result<Option<Follow>> {
    let mut state = json!({ "open_task": task, "new_words": text });
    if !question.is_empty() {
        state["assistant_question"] = question.into();
    }
    let answers = decide.decide(
        state,
        json!({ "follow": {
            "type": "choice",
            "instructions": "An assistant works on open_task on the user's computer, and it is not finished. Now the user says new_words. How do they belong to open_task? They can be in any Indian language or in English.",
            "criteria": {
                "change": "They correct open_task, add to it, give a detail or a hint for it, answer assistant_question, or point to something without its name, such as \"make it for Asha\", \"open the second one\" or \"dusra wala\".",
                "new": "They ask for another, complete task that open_task does not need, such as another program, another question or another errand. The user does not wait for open_task any more.",
                "continue": "They only say to go on, and add nothing.",
            },
        } }),
    );
    let answer = answers.await?["follow"].take();
    let choice = answer["choice"].as_str().ok_or_else(|| Error::new("Prism sent no choice."))?;
    let follow = match choice {
        "new" => Follow::New,
        "continue" => Follow::Continue,
        "change" => Follow::Change,
        _ => return Ok(None),
    };
    Ok(answer["probabilities"][choice].as_f64().is_some_and(|p| p >= SURE).then_some(follow))
}
