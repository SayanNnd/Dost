//! What new words mean while a task is open: another language for Dost, a correction, a question in between, or another task,
//! now or after this one. The clear cases need no model. None of these words is ever a yes to something that Dost asked.
use serde_json::json;

use super::{guide::asks_to_do, own_settings::about_setting, safety::Decide, session::words};
use crate::{Error, Result};

/// Prism must be this sure. Below that, only the words themselves say what they mean: see `guess_follow`.
const SURE: f64 = 0.7;
/// For a setting of Dost this is enough, when the words also name one.
const MAYBE: f64 = 0.3;
/// The answers of Prism that mean another task, now or later.
const ANOTHER: [&str; 4] = ["new", "after", "interrupt", "setting"];

/// The language, its English name, and how people call it. A word in an Indian script can have an ending, such as "in".
pub(super) const NAMES: [(&str, &str, &str); 23] = [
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
/// They end the task before, when they are a part of the sentence of their own. Without the dot below a letter, as `bare_words` gives them.
const LEAVE: [&str; 30] = [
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
    "chhod do",
    "chod do",
    "chor do",
    "chhor do",
    "rehne do",
    "ise chhodo",
    "ise chhod do",
    "usko chhodo",
    "bas karo",
    "naya kaam",
    "छोडो",
    "छोड दो",
    "इसे छोडो",
    "इसे छोड दो",
    "बस करो",
    "रहने दो",
    "नया काम",
];
/// The same, alone: the task is over and no other one comes with it. What waits in the list goes on. "Chhodo" ends that too, see `ends_all`.
const DROP: [&str; 13] = [
    "forget it",
    "forget that",
    "forget this",
    "forget about it",
    "forget about that",
    "forget about this",
    "never mind",
    "nevermind",
    "leave it",
    "leave that",
    "rehne do",
    "jaane do",
    "रहने दो",
];
const DROP_SMALL: &str = "please okay ok accha achha dost hey now ab yaar task one the अब अच्छा दोस्त";
/// "After this" in the languages of the users, as `words` gives it. The longest ones come first, so that "iske baad mein" leaves no "mein".
const AFTER: [&str; 77] = [
    "after you finish this",
    "after you finish that",
    "after you are done",
    "after you re done",
    "after this is done",
    "after that is done",
    "after this task",
    "after this one",
    "after that one",
    "after you finish",
    "after this",
    "after that",
    "after it",
    "afterwards",
    "when you are finished",
    "when you re finished",
    "when you have finished",
    "when you are done with this",
    "when you re done with this",
    "when you are done",
    "when you re done",
    "when you finish",
    "when this is done",
    "when that is done",
    "when this is finished",
    "when it is done",
    "when it s done",
    "when that s done",
    "once you are done",
    "once you re done",
    "once you finish",
    "once this is done",
    "once that is done",
    "once this is finished",
    "once it is done",
    "once it s done",
    "once that s done",
    "iske baad mein",
    "uske baad mein",
    "iske baad",
    "uske baad",
    "is ke baad",
    "us ke baad",
    "ye hone ke baad",
    "yeh hone ke baad",
    "jab ye ho jaye",
    "jab yeh ho jaye",
    "ye ho jaye to",
    "yeh ho jaye to",
    "इसके बाद में",
    "उसके बाद में",
    "इसके बाद",
    "उसके बाद",
    "इस के बाद",
    "ये होने के बाद",
    "यह होने के बाद",
    "जब ये हो जाए",
    "जब यह हो जाए",
    "এর পরে",
    "এর পর",
    "এরপরে",
    "এরপর",
    "यानंतर",
    "त्यानंतर",
    "આ પછી",
    "તે પછી",
    "ਇਸ ਤੋਂ ਬਾਅਦ",
    "இதற்கு பிறகு",
    "இதுக்கு அப்புறம்",
    "దీని తర్వాత",
    "ఇది అయ్యాక",
    "ಇದರ ನಂತರ",
    "ಇದಾದ ಮೇಲೆ",
    "ഇതിനു ശേഷം",
    "ഇതിന് ശേഷം",
    "ଏହା ପରେ",
    "yanantar",
];
/// The same for the first place in the list.
const RIGHT_AFTER: [&str; 9] = [
    "right after this",
    "directly after this",
    "immediately after this",
    "iske turant baad",
    "uske turant baad",
    "इसके तुरंत बाद",
    "agla kaam",
    "अगला काम",
    "next",
];
/// They point to a task in the list and name nothing: "do this next", "do it now, then resume".
const POINT_DO: &str = "do this that it one the task please make start first next now right away immediately urgent urgently abhi pehle isko ise ye yeh karo kar do \
     अभी पहले इसको इसे ये यह करो कर दो quickly jaldi se जल्दी से turant तुरंत";
const URGENT: &str = "now first immediately urgent urgently quickly pause abhi pehle jaldi turant rok roko अभी पहले जल्दी तुरंत रोक रोको";
/// The end of "do this now, then go on with that".
const RESUME: &str = "resume continue return back jaari wapas vapas जारी वापस carry";
const RESUME_SMALL: &str = "then after go on come with to this that it the old one task work what you were doing before first and finish phir fir se isko ise is us usko use \
     ye yeh woh wo kaam purana par pe karo karna kar do rakho rakhna aana aao aa jao jana chalu again फिर से इसको इसे इस उस उसको ये यह वो वह काम पुराना पर करो करना कर दो रखो \
     रखना आना आओ आ जाओ जाना please i was";
/// "Pause this and open Calculator, then resume": the words before the wish itself.
const PAUSE_FIRST: [&str; 14] = [
    "pause this and",
    "pause that and",
    "pause it and",
    "pause this",
    "pause that",
    "isko rok kar",
    "ise rok kar",
    "isko rok ke",
    "ise rok ke",
    "do this now",
    "do this first",
    "first",
    "pehle",
    "पहले",
];
/// What people want done. Alone, such a word names no task: "mat bhejo" is about any mail.
const VERB: &str = "open play send write start make show find search read go set put turn add close book order buy pay post reply type check tell remind take give create \
     draft download save copy move look watch bhejo bhej bhejna bhejiye kholo khol kholna kholiye chalao chala chalana likho likh likhna banao bana banana dikhao dikha \
     dikhana batao bata batana dhundo dhoondo kharido khareedo dalo daalo भेजो भेज भेजना भेजिए खोलो खोल खोलना चलाओ चला चलाना लिखो लिख लिखना बनाओ बना बनाना दिखाओ दिखा बताओ बता \
     ढूंढो खरीदो डालो";
/// Such a word at the start answers a question of Dost, or it only opens the sentence.
const YES: &str = "yes yeah yep ya ok okay sure haan ha han haa ji theek thik accha achha हाँ हां हा जी ठीक अच्छा हो হ্যাঁ ஆமா ஆம் అవును ಹೌದು അതെ હા ਹਾਂ ହଁ";
const NO: &str = "no nope nahi nahin nai na mat नहीं नही ना मत नको না இல்லை வேண்டாம் వద్దు కాదు ಬೇಡ ಇಲ್ಲ വേണ്ട ഇല്ല ના ਨਹੀਂ ਨਾ ନା nako";
/// Requests can be questions too: "can you open it?", "will you send it?". These words ask only for a fact.
const ASK_FIRST: &str = "what when who whom whose which where why how was were did does";
/// These are Hindi words too: "is ko bhej do", "are bhej do".
const ASK_FIRST_WITH: (&str, &str) = ("is are have has am", "it this that the my there he she they you we i any");
const ASK: &str = "kitna kitne kitni kab kaun kaunsa kaunsi kahan kahaan kidhar kyun kyon kyu kaise kitno कितना कितने कितनी कब कौन कौनसा कौनसी कहाँ कहां किधर क्यों कैसे কত কখন কে কোথায় কেন \
     কোনটা किती कधी कोण कुठे எவ்வளவு எப்போது யார் எங்கே ஏன் எந்த ఎంత ఎప్పుడు ఎవరు ఎక్కడ ఎందుకు ಎಷ್ಟು ಯಾವಾಗ ಯಾರು ಎಲ್ಲಿ ಯಾಕೆ എത്ര എപ്പോൾ ആര് എവിടെ \
     કેટલું કેટલા કેટલી ક્યારે કોણ ક્યાં ਕਿੰਨਾ ਕਿੰਨੇ ਕਦੋਂ ਕੌਣ ਕਿੱਥੇ କେତେ କେବେ କିଏ କେଉଁଠି";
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

/// Where another task goes when the open one is not finished.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    /// "After this, open Calendar": at the end of the list.
    After,
    /// "Do this next": before all others in the list.
    Next,
    /// "Do this now, then go on": the open task waits.
    Now,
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
    /// Another task, and the open one stays.
    Queue(When),
    /// A question in between. The task stays as it is, and Dost answers beside it.
    Ask,
    /// "Forget it": the task is over.
    Drop,
    /// The newest wish goes away: this task, or one in the list.
    Last,
    /// Everything ends, also the list.
    Stop,
    /// Nobody can say, and Dost does not ask. The model goes on from what was said, and Dost asks before every risky action.
    Unclear,
}

/// The words of a text with their places in it.
fn places(text: &str) -> Vec<(String, usize, usize)> {
    let mut found = Vec::new();
    let mut at = 0;
    for piece in text.split_inclusive(char::is_whitespace) {
        found.extend(words(piece).into_iter().map(|word| (word, at, at + piece.trim_end().len())));
        at += piece.len();
    }
    found
}

/// "After this meeting, send Ravi the notes": here the phrase goes on, so the wish waits for the meeting and not for the open task.
fn names_an_event(text: &str, goal: &str) -> bool {
    const EVENT: &str = "meeting class lecture song movie film video episode game match exam lunch dinner break week weekend month year semester chapter";
    let before = text.rfind(goal).map_or("", |at| text[..at].trim_end());
    let points = words(before).last().is_some_and(|w| w == "this" || w == "that");
    let Some(first) = words(goal).into_iter().next().filter(|_| points && !before.ends_with([',', '.', ':'])) else { return false };
    let named = goal.split_once(',').is_some_and(|(name, wish)| words(name).len() <= 3 && words(wish).len() >= 2);
    has(EVENT, &first) || named && !has(VERB, &first)
}

fn is_phrase(all: &[(String, usize, usize)], phrase: &str) -> bool {
    all.iter().map(|(word, ..)| word.as_str()).eq(phrase.split(' '))
}

fn tidy(text: &str) -> String {
    let text = text.trim_matches(|c: char| c.is_whitespace() || ",.;:!।-".contains(c));
    let first = text.split_whitespace().next().unwrap_or_default();
    // "After this and then open Calendar".
    if words(first).first().is_some_and(|w| has(JOIN, w)) && first != text { tidy(&text[first.len()..]) } else { text.to_owned() }
}

/// The text without one of the phrases at its start, or at its end.
fn without<'a>(text: &str, phrases: impl IntoIterator<Item = &'a str>) -> Option<(String, bool)> {
    let all = places(text);
    phrases.into_iter().find_map(|phrase| {
        let n = phrase.split(' ').count();
        if n > all.len() {
            None
        } else if is_phrase(&all[..n], phrase) {
            Some((tidy(&text[all[n - 1].2..]), true))
        } else if is_phrase(&all[all.len() - n..], phrase) {
            Some((tidy(&text[..all[all.len() - n].1]), false))
        } else {
            None
        }
    })
}

/// Another task for the list, and its words. The words are empty when they only point to a task that is there already.
pub fn asks_to_queue(text: &str) -> Option<(When, String)> {
    let all = words(text);
    let points = |words: &[String]| words.iter().all(|w| has(POINT_DO, w));
    // "Open Calculator now, then go on with this". Without the "now", it can be a step of the open task.
    let parts = parts(text);
    if let [before @ .., (from, to)] = &parts[..] {
        let end = words(&text[*from..*to]);
        let goes_on = end.iter().any(|w| has(RESUME, w)) || end.join(" ").starts_with("go on");
        let resumes = goes_on && end.iter().all(|w| has(RESUME, w) || has(RESUME_SMALL, w));
        if let Some((_, last)) = before.last().filter(|_| resumes) {
            let wish = &text[..*last];
            let said = words(wish);
            if said.iter().any(|w| has(URGENT, w)) && !["stop", "cancel", "ruko", "रुको"].contains(&said[0].as_str()) {
                let goal = without(wish, PAUSE_FIRST).filter(|(_, start)| *start).map_or_else(|| tidy(wish), |(goal, _)| goal);
                let named = words(&goal);
                if points(&named) {
                    return Some((When::Now, String::new()));
                }
                // "Yes, send it now, then continue" names no other task.
                let other = named.iter().any(|w| ![VERB, POINT_DO, URGENT, YES, NO].iter().any(|list| has(list, w)));
                return other.then_some((When::Now, goal));
            }
        }
    }
    // "Do this next", "do it next please". "Open the next one" is about the open task.
    if all.len() <= 6 && all.iter().any(|w| w == "next") && all.iter().any(|w| w == "do" || w == "make" || w == "start") && points(&all) {
        return Some((When::Next, String::new()));
    }
    if all.last().is_some_and(|w| w == "next") && all.first().is_some_and(|w| w == "do") {
        let at = places(text);
        return text.get(at[0].2..at[all.len() - 1].1).map(|task| (When::Next, tidy(task)));
    }
    // "Open Calculator next". "Open the next one" and "play it next" are about the open task.
    if all.last().is_some_and(|w| w == "next") && has(VERB, &all[0]) {
        let named = all.iter().any(|w| ![VERB, POINT, POINT_SMALL, POINT_DO].iter().any(|list| has(list, w)));
        return without(text, ["next"]).filter(|_| named).map(|(goal, _)| (When::Next, goal));
    }
    if let Some((goal, true)) = without(text, RIGHT_AFTER) {
        // "Next one" and "next page" are about the open task.
        let long = words(&goal).len() >= if all[0] == "next" { 2 } else { 1 } && !words(&goal).iter().all(|w| has(POINT, w) || has(POINT_SMALL, w));
        let comma = text.trim_start().get(4..5) == Some(",") || all[0] != "next";
        return (long && comma).then_some((When::Next, goal));
    }
    let (goal, start) = without(text, AFTER)?;
    // "What happens after this?" is a question about the open task, and "click Save after that" can be a step of it.
    let vague = start && names_an_event(text, &goal)
        || !start && (asks_about(&goal) || ["that", "it", "afterwards", "uske baad", "उसके बाद"].iter().any(|end| all.join(" ").ends_with(end)));
    (!goal.is_empty() && !vague).then_some((When::After, goal))
}

/// A question that wants only a fact, such as "what was the amount?". A guess: "can you open it?" is a wish, and "kya" is in many wishes too.
pub fn asks_about(text: &str) -> bool {
    const BEFORE: &str = "and so but okay ok wait hey dost aur phir accha achha arey haan yes no well और फिर अच्छा हाँ हां दोस्त";
    let all: Vec<_> = words(text).into_iter().skip_while(|w| has(BEFORE, w)).collect();
    let starts = match &all[..] {
        [why, not, ..] if why == "why" && not == "not" => false,
        [first, second, ..] if has(ASK_FIRST_WITH.0, first) => has(ASK_FIRST_WITH.1, second),
        [first, ..] => has(ASK_FIRST, first),
        [] => false,
    };
    starts || all.iter().any(|w| has(ASK, w))
}

/// Which task in the list do these words cancel? "Cancel the calendar", "calendar wala mat karo". None when they can mean something else.
/// `asked`: a question of Dost is open. Then "mail mat bhejo" answers it, and only clear words are about the list.
pub fn cancels<'a>(text: &str, waiting: impl IntoIterator<Item = &'a str>, asked: bool) -> Option<usize> {
    const CANCEL: &str = "cancel remove forget drop skip delete hatao hata chhodo हटाओ हटा छोड़ो";
    const REFUSE: &str = "mat nahi nahin मत नहीं";
    const LIST: &str = "list queue wala wali वाला वाली";
    const SMALL: &str = "the that task one please don do not t from to ko karo kar do dena rehne के को से करो कर दो देना रहने about any more";
    let all = words(text);
    let some = |list: &str| all.iter().any(|w| has(list, w));
    if !(some(CANCEL) || some(REFUSE) && (!asked || some(LIST))) {
        return None;
    }
    // A word such as "bhejo" is in many tasks, so it names none.
    let named: Vec<_> = all.iter().filter(|w| ![CANCEL, REFUSE, LIST, SMALL, VERB].iter().any(|list| has(list, w))).collect();
    if named.is_empty() {
        return None;
    }
    let mut found = waiting.into_iter().enumerate().filter(|(_, task)| {
        let task = words(task);
        named.iter().all(|w| task.contains(w))
    });
    let first = found.next()?.0;
    found.next().is_none().then_some(first)
}

/// A yes or a no at the start of a reply, and the words after it: "Nahi, iske baad gaana chalao". True is a yes.
pub fn opening(text: &str) -> (Option<bool>, &str) {
    let mut found = None;
    let mut at = 0;
    for piece in text.split_inclusive(char::is_whitespace) {
        let said = words(piece);
        if said.iter().any(|w| !has(YES, w) && !has(NO, w)) {
            break;
        }
        // "Haan nahi" is no yes.
        if !said.is_empty() {
            found = Some(found != Some(false) && !said.iter().any(|w| has(NO, w)));
        }
        at += piece.len();
    }
    (found, &text[at..])
}

/// The words without the dot below a letter: छोड़ comes with it in two ways, and many people leave it out.
fn bare_words(text: &str) -> Vec<String> {
    let letter = |c: char| match c {
        '\u{93c}' | '\u{9bc}' | '\u{a3c}' | '\u{abc}' | '\u{b3c}' => None,
        '\u{95c}' => Some('ड'),
        '\u{95d}' => Some('ढ'),
        '\u{9dc}' => Some('ড'),
        '\u{9dd}' => Some('ঢ'),
        '\u{9df}' => Some('য'),
        '\u{b5c}' => Some('ଡ'),
        c => Some(c),
    };
    words(text).iter().map(|word| word.chars().filter_map(letter).collect()).collect()
}

/// Words for a text and not for Dost: the user typed them in quotes.
fn is_quoted(text: &str) -> bool {
    let text = text.trim();
    text.chars().count() > 2 && text.starts_with(['"', '“', '\'', '‘', '«']) && text.trim_end_matches(['.', '!']).ends_with(['"', '”', '\'', '’', '»'])
}

/// "Stop", "chhod do", "bas karo": all of it ends, at once and without a question. "Stop the music" is a wish, and so is "bas kar do", just do it.
pub fn ends_all(text: &str) -> bool {
    const END: &str = "stop abort halt ruko rukiye ruk roko rokiye rokna band bandh रुको रुकिए रुकिये रुक रोको रोकिए बंद chhodo chodo chhoro choro chhodiye chodiye छोडो \
         छोडिए छोडिये";
    /// "Chor" alone is a thief.
    const LEAVE: &str = "chhod chod chhor chor छोड";
    const GIVE: &str = "do de dena dijiye dijie dijiyega दो दे देना दीजिए दीजिये";
    const MAKE: &str = "karo kar kariye kijiye kijie karna करो कर करिए कीजिए कीजिये करना";
    const ALL: &str = "everything all sab सब";
    const SMALL: &str = "it this that now please dost hey ok okay no nahi bas everything all of doing sab kuch ye yeh isko ise usko use karo kar kara karna do dijiye dena de ja \
         jao jaao ab abhi yaar kaam the task tasks work जाओ जा करो कर करा दो दे सब कुछ ये यह इसे इसको उसे उसको बस नहीं नही अब अभी यार काम";
    /// The whole sentence, in the other languages of India and in their Latin letters.
    const WHOLE: &[&str] = &[
        "that s enough",
        "enough",
        "cut it out",
        "நிறுத்து",
        "நிறுத்துங்கள்",
        "நிறுத்துங்க",
        "எல்லாத்தையும் நிறுத்து",
        "எல்லாவற்றையும் நிறுத்து",
        "விடு",
        "விட்டுடு",
        "விட்டுவிடு",
        "போதும்",
        "niruthu",
        "niruththu",
        "niruthunga",
        "podhum",
        "ఆపు",
        "ఆపండి",
        "ఆపెయ్",
        "ఆపేయ్",
        "అన్నీ ఆపు",
        "అన్నీ ఆపండి",
        "వదిలెయ్",
        "వదిలేయ్",
        "వదిలేయండి",
        "చాలు",
        "aapu",
        "aapandi",
        "aapey",
        "vadiley",
        "থামো",
        "থামুন",
        "থামাও",
        "বন্ধ করো",
        "বন্ধ কর",
        "বন্ধ করুন",
        "সব বন্ধ করো",
        "সব থামাও",
        "ছেডে দাও",
        "ছেডে দিন",
        "ছাডো",
        "বাদ দাও",
        "thamo",
        "thamun",
        "bondho koro",
        "chhere dao",
        "chere dao",
        "baad dao",
        "थांब",
        "थांबा",
        "थांबव",
        "थांबवा",
        "सोड",
        "सोडून दे",
        "सोडून द्या",
        "पुरे",
        "thamb",
        "thamba",
        "sodun de",
        "રોકો",
        "થોભો",
        "બંધ કરો",
        "બંધ કર",
        "બધું બંધ કરો",
        "છોડો",
        "છોડી દો",
        "છોડી દે",
        "બસ કરો",
        "chhodi do",
        "ನಿಲ್ಲಿಸು",
        "ನಿಲ್ಲಿಸಿ",
        "ನಿಲ್ಲು",
        "ಎಲ್ಲಾ ನಿಲ್ಲಿಸಿ",
        "ಬಿಡು",
        "ಬಿಟ್ಟುಬಿಡು",
        "ಸಾಕು",
        "nillisu",
        "nillisi",
        "നിർത്തൂ",
        "നിർത്തു",
        "നിർത്തുക",
        "എല്ലാം നിർത്തൂ",
        "വിടൂ",
        "മതി",
        "nirthu",
        "ਰੁਕੋ",
        "ਬੰਦ ਕਰੋ",
        "ਛੱਡੋ",
        "ਛੱਡ ਦਿਓ",
        "ବନ୍ଦ କର",
        "ବନ୍ଦ କରନ୍ତୁ",
        "ଛାଡିଦିଅ",
        "چھوڑ دو",
        "بس کرو",
        "بند کرو",
        "رکو",
        "رک جاؤ",
    ];
    if is_quoted(text) {
        return false;
    }
    let all = bare_words(text);
    let some = |list: &str| all.iter().any(|w| has(list, w));
    let small = |more: &str| all.iter().all(|w| has(END, w) || has(LEAVE, w) || has(SMALL, w) || has(more, w));
    // "Bas karo" is enough, and "bas kar do" asks to do it.
    let enough = all.windows(2).any(|two| (two[0] == "bas" || two[0] == "बस") && has(MAKE, &two[1])) && !some("do दो de दे dena देना dijiye दीजिए");
    let ends = some(END) || some(LEAVE) && some(GIVE) || enough;
    let whole = all.iter().filter(|w| *w != "please" && *w != "dost").map(String::as_str).collect::<Vec<_>>().join(" ");
    ends && small("") || some("cancel leave drop end") && some(ALL) && small("cancel leave drop end") || WHOLE.contains(&whole.as_str())
}

/// "Band karo" is a stop, and it also closes a window or turns the music off.
pub fn can_mean_close(text: &str) -> bool {
    bare_words(text).iter().any(|w| has("band bandh bondho बंद বন্ধ બંધ ਬੰਦ ବନ୍ଦ بند", w))
}

/// "Don't do the last thing anymore", "pichhla wala mat karo", "cancel that": the newest wish that is not done yet goes away, and nothing else.
/// True when the words name the last one. Without that, "cancel it" can also be about something on the screen.
pub fn takes_back(text: &str) -> Option<bool> {
    const LAST: &str = "last latest previous pichhla pichla pichhli pichli pichhle pichle aakhri akhri aakhiri akhiri पिछला पिछली पिछले आखिरी शेवटचं शेवटचे मागचं \
         said told bola kaha बोला कहा";
    const REFUSE: &str = "mat don dont cancel मत नको nako";
    /// "Forget the last one". Without the "last", these words are about the open task or about something on the screen.
    const LET_GO: &str = "forget drop skip leave chhod chod chhodo chodo rehne छोड छोडो रहने";
    /// "Nahi, aakhri wala" is "no, the last one". Only with one of these is it a refusal.
    const WANT: &str = "karna chahiye करना चाहिए";
    const SMALL: &str = "do it this that the thing things one ones task request command kaam cheez wala wali wale t not no nahi nahin karo kar karna karo kariye kijiye dena \
         do dijiye chahiye please any more anymore now ab abhi yaar dost hey ok okay accha i asked you want wanted what mujhe for to about ko isko ise usko use ye yeh wo woh jo tha thi hai h काम चीज वाला \
         वाली वाले नहीं नही करो कर करना कीजिए दो देना चाहिए अब अभी यार दोस्त को मुझे इसको इसे उसको उसे ये यह वो वह जो था थी है करू";
    if is_quoted(text) {
        return None;
    }
    let all = bare_words(text);
    let some = |list: &str| all.iter().any(|w| has(list, w));
    let last = some(LAST);
    let refuses =
        some(REFUSE) || last && some(LET_GO) || all.windows(2).any(|two| two[0] == "do" && two[1] == "not") || some("nahi nahin नहीं नही") && some(WANT);
    // "Mat" and "don't" alone can be the start of a longer sentence.
    let clear = last || some("cancel") || all.len() >= 2 && some("do karo karna kijiye want chahiye करो करना कीजिए चाहिए");
    (refuses && clear && all.iter().all(|w| [REFUSE, LAST, SMALL, LET_GO].iter().any(|list| has(list, w)))).then_some(last)
}

/// Which task in the list do these words name? "Do the calendar next".
pub fn names<'a>(text: &str, waiting: impl IntoIterator<Item = &'a str>) -> Option<usize> {
    let named: Vec<_> = words(text).into_iter().filter(|w| !has(POINT_DO, w)).collect();
    if named.is_empty() {
        return None;
    }
    waiting.into_iter().position(|task| {
        let task = words(task);
        named.iter().all(|w| task.contains(w))
    })
}

/// A question about what is or was, and no wish such as "can you send it?".
pub fn asks_fact(text: &str) -> bool {
    const WISH: &str = "can could will would shall may please kya क्या";
    asks_about(text) || is_question(text) && !words(text).first().is_some_and(|w| has(WISH, w))
}

/// The same, or it only sounds like a question.
pub fn is_question(text: &str) -> bool {
    asks_about(text) || text.trim_end().ends_with(['?', '？'])
}

/// The cases that need no model.
pub fn clear_follow(text: &str) -> Option<Follow> {
    if let Some((when, _)) = asks_to_queue(text) {
        return Some(Follow::Queue(when));
    }
    let all = words(text);
    let go_on = all.iter().any(|w| has(GO_ON, w)) && all.iter().all(|w| has(GO_ON, w) || has(GO_ON_SMALL, w));
    if (go_on && all.len() <= 7) || all == ["go", "on"] {
        return Some(Follow::Continue);
    }
    let points = all.iter().any(|w| has(POINT, w)) && all.iter().all(|w| has(POINT, w) || has(POINT_SMALL, w));
    if asks_to_do(text) || points {
        return Some(Follow::Change);
    }
    let all = bare_words(text);
    let bare: Vec<_> = all.iter().map(String::as_str).filter(|w| !has(DROP_SMALL, w)).collect();
    if DROP.contains(&bare.join(" ").as_str()) {
        return Some(Follow::Drop);
    }
    let parts = parts(text);
    let first = parts.first().map(|(from, to)| bare_words(&text[*from..*to]).join(" "))?;
    (parts.len() > 1 && LEAVE.contains(&first.as_str())).then_some(Follow::New)
}

/// Without Prism: only words that show a correction keep the task before, and a question stops nothing.
pub fn guess_follow(text: &str) -> Follow {
    let said = format!(" {} ", words(text).join(" "));
    if CORRECT.iter().any(|phrase| said.contains(&format!(" {phrase} "))) {
        Follow::Change
    } else if asks_about(text) {
        Follow::Ask
    } else {
        Follow::Unclear
    }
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
                "change": "They keep open_task and correct it, add to it, give a detail or a hint for it, answer assistant_question, or point to something without its name, such as \"make it for Asha\", \"open the second one\" or \"dusra wala\". Also when they refuse one step and say what to do with open_task instead, such as \"don't send it, just save the draft\" or \"mat bhejo, bas draft rakho\".",
                "question": "They ask for a fact about open_task and want no action: what it found, saw, wrote, sent or did, who it is for, or how far it is, such as \"what was the amount?\", \"kitna tha?\", \"have you sent it?\" or \"kahan tak hua?\".",
                "after": "They ask for another, separate task that comes later or on top, when open_task is done, such as \"when that is done, also open Calendar\", \"also open Calculator\", \"aur haan, gaana bhi chala dena\" or \"iske baad gaana chala dena\". Not a detail that belongs in open_task, such as \"also add the date\".",
                "interrupt": "They ask for another task first, and their words also say that open_task goes on after that, such as \"open Calculator, then come back to this\" or \"pehle volume kam karo, phir isko karte raho\". Not when they say nothing about going on.",
                "new": "They ask for another, complete task or ask a question about something else, such as \"open Calculator\", \"gaana chalao\", \"volume kam karo\" or \"how is the weather?\", and the user does not wait for open_task any more. Also when they first drop open_task and then ask for the other thing, such as \"leave the mail, show me my photos instead\" or \"ye rehne do, uski jagah gaana chalao\".",
                "setting": "They tell the assistant how it should be from now on, or change a setting of the assistant itself: its memory, its planning, its limits and permissions, if it speaks aloud, the language it speaks, how it talks, its bird, or what it calls them. Such as \"memory band karo\", \"don't remember what I say\", \"turn off multi-agent planning\", \"set the limit for one job to 5 rupees\", \"stop reading your answers aloud\", \"gaali dena band karo\", \"call me Asha\", \"मुझे रवि बुलाओ\" or \"mithu ban jao\". Not a setting of the computer, the phone, an app or a page, such as the volume, the brightness, dark mode or notifications.",
                "continue": "They only say to go on, and add nothing.",
                "cancel_last": "They only take back the last thing that they asked for, and want nothing in its place, such as \"don't do the last thing I said\", \"woh jo abhi bola tha woh mat karna\". Not when they say what to do instead, such as saving a draft, and not when they refuse only one step, such as sending.",
                "stop": "They only want that all work ends now, and nothing in its place, such as \"please stop doing this\", \"bas ab kuch mat karo\" or \"I changed my mind, leave all of it\". Not when any part of their words says what to do instead, and not when they refuse only one step, such as \"don't send it\".",
            },
        } }),
    );
    let answer = answers.await?["follow"].take();
    let choice = answer["choice"].as_str().ok_or_else(|| Error::new("Prism sent no choice."))?;
    let follow = match choice {
        "new" => Follow::New,
        "question" => Follow::Ask,
        // A new setting needs a new start of the engine, so it waits for the end of this task. The task keeps the settings that it began with.
        "after" | "setting" => Follow::Queue(When::After),
        "interrupt" => Follow::Queue(When::Now),
        "continue" => Follow::Continue,
        "change" => Follow::Change,
        "cancel_last" => Follow::Last,
        "stop" => Follow::Stop,
        _ => return Ok(None),
    };
    let sure = |name: &str| answer["probabilities"][name].as_f64().unwrap_or_default();
    // "Set the research limit to ten rupees" divides itself between "new" and "setting". The words themselves then say which one it is, so the open task stays.
    if ANOTHER.contains(&choice) && sure("setting") >= MAYBE && about_setting(&text.to_lowercase()) {
        return Ok(Some(Follow::Queue(When::After)));
    }
    // "Open Calculator" divides itself between three options that all say "another task". Then more than half for one of them is enough.
    let another = ANOTHER.contains(&choice) && sure(choice) >= 0.5 && ANOTHER.iter().map(|name| sure(name)).sum::<f64>() >= 0.8;
    Ok((sure(choice) >= SURE || another).then_some(follow))
}
