//! Elder mode is one switch in the settings of the phone. It gives more time to speak and shows less at once.
//! Everything in this file is a fixed rule, so it works at once and without a model.
use super::session::words;

/// The next part of a sentence that sounds complete.
const NEXT_PART_MS: u64 = 900;
/// The next part after "Ravi ko" or "aur". The user still looks for the word.
const OPEN_MS: u64 = 3500;

/// Words that never end a request: "to", "and", "of". Languages that join such a word to the one before it have only a few here.
const OPEN: &str = "ko ka ke ki se mein par pe aur ya lekin magar kyunki jo jab agar matlab umm um uh hmm arre \
     को का के की से में पर और या लेकिन मगर क्योंकि कि जो जब अगर मतलब \
     and or but the a an for with of my from because if \
     আর এবং কিন্তু যদি মানে জন্য आणि पण मग म्हणजे மற்றும் ஆனா ஆனால் அப்புறம் మరియు కానీ అంటే \
     અને પણ માટે એટલે ಮತ್ತು ಆದರೆ ಅಂದರೆ പിന്നെ പക്ഷേ അതായത് ਨੂੰ ਅਤੇ ਤੇ ਪਰ ਦਾ ਦੇ ਦੀ ਨਾਲ ଏବଂ କିନ୍ତୁ ଆଉ ମାନେ";

fn has(list: &str, word: &str) -> bool {
    list.split_whitespace().any(|w| w == word)
}

/// How long Dost waits for the next part after Sarvam says that a sentence is over, in ms. `asked`: a question of Dost is open, and a short
/// answer to it needs no more time.
pub fn wait_for_more(text: &str, asked: bool) -> u64 {
    let end = text.trim_end();
    let open = end.ends_with([',', '…', '-']) || end.ends_with("...") || words(end).last().is_some_and(|last| has(OPEN, last));
    match (open, asked) {
        (true, _) => OPEN_MS,
        (false, true) => 0,
        (false, false) => NEXT_PART_MS,
    }
}

/// What the user wants to hear again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Again {
    Same,
    Slower,
    /// The normal pace again.
    Faster,
}

/// Small words around a wish. They change nothing in it.
const SMALL: &str = "dost please karo karna kar do kijiye aapne tumne zara ek baar thoda thodi sa na ji haan arey are acha accha beta mujhe mujhko phir fir \
     aap tum isko isse ise ye yeh wo woh \
     दोस्त ज़रा जरा एक बार थोड़ा थोड़ी सा ना जी हाँ अच्छा बेटा मुझे फिर आप तुम इसे यह वह \
     hey ok okay it that me to a bit little more can you could will";
const SPEAK: &str = "bolo boliye boliyega bolna bol batao bataiye batana kaho kahiye kehna sunao sunaiye बोलो बोलिए बोलिये बोलना बताओ बताइए कहो कहिए सुनाओ सुनाइए \
     say speak talk tell বলো বলুন বল சொல்லு சொல்லுங்க பேசு பேசுங்க చెప్పు చెప్పండి మాట్లాడు మాట్లాడండి सांग सांगा बोला બોલો કહો બોલજો \
     ಹೇಳಿ ಹೇಳು ಮಾತಾಡಿ പറയൂ പറയു പറ സംസാരിക്കൂ ਬੋਲੋ ਦੱਸੋ ਕਹੋ କୁହ କୁହନ୍ତୁ";
const REPEAT: &str = "phir fir dobara dubara wapas फिर फ़िर दोबारा दुबारा वापस again আবার மறுபடி மறுபடியும் திரும்ப மீண்டும் మళ్ళీ మళ్లీ पुन्हा परत ફરી ફરીથી \
     ಮತ್ತೆ ഒന്നുകൂടി വീണ്ടും ਫਿਰ ਦੁਬਾਰਾ ପୁଣି";
const SLOW: &str = "dheere dhire ahista aahista slowly slower slow धीरे आहिस्ता আস্তে ধীরে மெதுவா மெதுவாக నెమ్మదిగా మెల్లగా हळू हळूहळू ધીમે ધીમેથી ನಿಧಾನವಾಗಿ ನಿಧಾನ \
     പതുക്കെ മെല്ലെ ਹੌਲੀ ଧୀରେ";
const FAST: &str = "tez jaldi normal faster तेज़ तेज जल्दी নরমাল জোরে வேகமா వేగంగా लवकर ઝડપથી ಬೇಗ വേഗം ਤੇਜ਼ ଶୀଘ୍ର";
/// The same wish as a question.
const WHAT: [&str; 12] = [
    "kya kaha",
    "kya bola",
    "kya boli",
    "kya bole",
    "suna nahi",
    "nahi suna",
    "sunai nahi diya",
    "क्या कहा",
    "क्या बोला",
    "सुनाई नहीं दिया",
    "what did you say",
    "say that again",
];

/// "Phir se bolo", "dheere bolo", "kya kaha?": the whole sentence is this wish and nothing else.
pub fn asks_again(text: &str) -> Option<Again> {
    let all: Vec<_> = words(text).into_iter().filter(|w| !["se", "से", "aur", "और"].contains(&w.as_str())).collect();
    let bare: Vec<_> = all.iter().map(String::as_str).filter(|w| !has(SMALL, w) || has(REPEAT, w)).collect();
    if WHAT.contains(&bare.join(" ").as_str()) || WHAT.contains(&all.join(" ").as_str()) || bare == ["repeat"] {
        return Some(Again::Same);
    }
    let known = |w: &str| [SPEAK, REPEAT, SLOW, FAST, SMALL].iter().any(|list| has(list, w));
    let any = |list: &str| all.iter().any(|w| has(list, w));
    if all.len() > 7 || !any(SPEAK) || !all.iter().all(|w| known(w)) {
        return None;
    }
    if any(SLOW) {
        Some(Again::Slower)
    } else if any(FAST) {
        Some(Again::Faster)
    } else {
        any(REPEAT).then_some(Again::Same)
    }
}

/// "Awaaz nahi aa rahi": the user cannot hear Dost well. The whole sentence is about that. "Awaaz kam karo" wants the opposite, and "Ravi ko awaaz
/// nahi aa rahi" is about somebody else, so the model reads them.
pub fn cannot_hear(text: &str) -> bool {
    const QUIET: &str = "awaaz nahi aa|awaz nahi aa|aawaz nahi aa|awaaz nahin aa|awaaz kam|awaaz bahut kam|awaz kam|aawaz kam|awaaz dheemi|awaaz badhao|awaaz badha do|sunai nahi de|sunayi nahi de|\
        zor se bolo|zor se boliye|आवाज़ नहीं आ|आवाज नहीं आ|आवाज़ कम|आवाज़ बहुत कम|आवाज कम|आवाज़ बढ़ाओ|आवाज बढ़ाओ|सुनाई नहीं दे|ज़ोर से बोलो|जोर से बोलो|ज़ोर से बोलिए|जोर से बोलिए|\
        i can t hear|i cannot hear|can not hear|no sound|speak louder|louder|শোনা যাচ্ছে না|শুনতে পাচ্ছি না|জোরে বলুন|கேட்கல|கேக்கல|சத்தமா பேசுங்க|\
        వినపడటం లేదు|వినిపించడం లేదు|గట్టిగా మాట్లాడండి|ऐकू येत नाही|आवाज येत नाही|मोठ्याने बोला|સંભળાતું નથી|અવાજ નથી આવતો|ಕೇಳಿಸ್ತಿಲ್ಲ|ಕೇಳಿಸುತ್ತಿಲ್ಲ|കേൾക്കുന്നില്ല|\
        ਸੁਣਾਈ ਨਹੀਂ ਦੇ|ਆਵਾਜ਼ ਨਹੀਂ ਆ|ଶୁଣାଯାଉନାହିଁ|ଶୁଭୁନାହିଁ";
    const BESIDE: &str = "mujhe mujhko aapki tumhari teri phone ki abhi kuch bhi haan arre beta beti you anything your voice is the please thoda zara aur bahut rahi raha rahe hai na ji \
        मुझे आपकी तुम्हारी फ़ोन फोन की अभी कुछ भी बहुत थोड़ा ज़रा और रही रहा रहे है जी बेटा बेटी";
    let all = format!(" {} ", words(text).join(" "));
    QUIET.split('|').filter_map(|one| all.split_once(&format!(" {one} "))).any(|(before, after)| {
        let mut rest = before.split_whitespace().chain(after.split_whitespace());
        rest.all(|word| has(BESIDE, word))
    })
}

/// "Ghar wapas": stop, and show the first screen of the phone. The button has these words in each language. "Ghar jaana hai" is a wish for a
/// taxi or a map, so it is not here.
pub fn asks_for_home(text: &str) -> bool {
    const HOME: [&str; 15] = [
        "ghar wapas",
        "ghar vapas",
        "wapas ghar",
        "home screen",
        "होम स्क्रीन",
        "घर वापस",
        "শুরুতে ফিরুন",
        "முதல் திரைக்கு",
        "మొదటికి వెళ్ళండి",
        "सुरुवातीला परत",
        "શરૂઆતમાં પાછા",
        "ಮೊದಲಿಗೆ ಹೋಗಿ",
        "തുടക്കത്തിലേക്ക്",
        "ਘਰ ਵਾਪਸ",
        "ଆରମ୍ଭକୁ ଫେରନ୍ତୁ",
    ];
    const MOVE: &str = "chalo jao jaao le par pe चलो जाओ ले पर go to the";
    let bare: Vec<_> = words(text).into_iter().filter(|w| !has(MOVE, w) && (!has(SMALL, w) || has(REPEAT, w))).collect();
    HOME.contains(&bare.join(" ").as_str())
}

/// The two buttons of a reminder in elder mode.
pub const REMINDER: (&str, &str) = ("It is done", "Later");
/// The buttons of the offer after a reminder that nobody answered.
pub const OFFER: (&str, &str) = ("Call my family", "Close");

/// How often a reminder of elder mode speaks, and how long it waits between.
#[derive(Debug, Clone, Copy)]
pub struct Nag {
    pub every_ms: u64,
    pub times: u32,
    /// How long the offer to call somebody stays after that.
    pub offer_ms: u64,
}

impl Default for Nag {
    fn default() -> Self {
        Self { every_ms: 180_000, times: 5, offer_ms: 1_800_000 }
    }
}

/// The end of a reminder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reminded {
    Done,
    Later,
    /// Nobody answered.
    Missed,
    /// The user answered on another device, or took it out of the list.
    Gone,
}

/// "Ho gaya" is true and "baad mein" is false. None: a model must read it. When both are there, it is not done. `reminder` is what Dost said.
pub fn is_done(text: &str, reminder: &str) -> Option<bool> {
    // The user says what they did. "Khana kha liya" and "Ravi ne le li" say nothing about the medicine, so only the words of the reminder, a
    // medicine and small words may stand beside them.
    const DID: &str = "le li|le liya|kha li|kha liya|kha chuka|kha chuki|le chuka|le chuki|pi li|pi liya|laga li|laga liya|kar diya|kar liya|bhar diya|de diya|bhej diya|taken|i took|\
        पी ली|पी लिया|भर दिया|दे दिया|भेज दिया|ले ली|ले लिया|खा ली|खा लिया|खा चुका|खा चुकी|ले चुका|ले चुकी|लगा ली|लगा लिया|कर दिया|कर लिया|খেয়েছি|খেয়ে নিয়েছি|சாப்பிட்டேன்|சாப்பிட்டாச்சு|\
        వేసుకున్నాను|घेतली|घेतलं|લઈ લીધી|ತಗೊಂಡೆ|കഴിച്ചു|ਲੈ ਲਈ|ଖାଇଲି";
    // "It is done". The same words can also say that the medicine ran out, is lost, or that it got late. So nothing else may stand beside them.
    const OVER: &str = "ho gaya|ho gayi|ho gya|it is done|its done|it s done|all done|done|finished|हो गया|हो गई|হয়ে গেছে|முடிஞ்சது|முடிந்தது|అయిపోయింది|झालं|झाले|થઈ ગયું|\
        ಆಯ್ತು|ಆಯಿತು|കഴിഞ്ഞു|ਹੋ ਗਿਆ|ହୋଇଗଲା";
    const BESIDE: &str = "haan han haa ha ji yes yeah ok okay ab abhi sab kaam dawai dawa dava goli medicine beta beti bas toh to theek hai it is all already i am m हाँ हां जी अब अभी सब \
        काम दवाई दवा गोली बेटा बेटी बस तो ठीक है হ্যাঁ ஆமா ஆமாம் అవును हो હા ಹೌದು അതെ ਹਾਂ ਜੀ ହଁ";
    const MINE: &str = "i have ve had my the just now them pill pills tablets both maine mene mai main meri mera apni apna ki ka ke wali wala dono saari sari bhi मैंने मैने मैं मेरी \
        मेरा अपनी अपना की का के वाली वाला दोनों सारी भी আমি நான் నేను मी મેં ನಾನು ഞാൻ ਮੈਂ ମୁଁ";
    const LATER: &str = "not|never|haven|hasn|didn|don|half|forgot|aadha|aadhi|bhool|bhul|आधा|आधी|भूल|baad mein|baad me|thodi der|der baad|later|not yet|not now|nahi|nahin|abhi khati|abhi khata|abhi leti|abhi leta|बाद में|थोड़ी देर|नहीं|পরে|না|\
        அப்புறம்|பிறகு|இல்லை|இன்னும்|తర్వాత|లేదు|ఇంకా|नंतर|नाही|પછી|નથી|ನಂತರ|ಆಮೇಲೆ|ಇಲ್ಲ|പിന്നീട്|പിന്നെ|ഇല്ല|ਬਾਅਦ ਵਿੱਚ|ਨਹੀਂ|ପରେ|ନାହିଁ";
    // "Kya ho gaya?" is a question, and "Ravi ko bolo ho gaya" is a task.
    const OTHER: &str = "kya kab bolo bata batao likho bhejo call phone क्या कब बोलो बताओ लिखो भेजो what when tell call কী কি என்ன ఏమి काय શું ಏನು എന്ത് ਕੀ କଣ";
    let all = words(text);
    if all.is_empty() || all.len() > 7 || text.contains(['?', '？']) || all.iter().any(|w| has(OTHER, w)) {
        return None;
    }
    let all = format!(" {} ", all.join(" "));
    if LATER.split('|').any(|one| all.contains(&format!(" {one} "))) {
        return Some(false);
    }
    // The words that are left when one of the phrases is gone.
    let alone = |list: &str, beside: &dyn Fn(&str) -> bool| {
        let mut rests = list.split('|').filter_map(|one| all.split_once(&format!(" {one} ")));
        rests.any(|(before, after)| before.split_whitespace().chain(after.split_whitespace()).all(beside))
    };
    let small = |word: &str| has(BESIDE, word);
    let about = words(reminder);
    let own = |word: &str| small(word) || has(MINE, word) || about_medicine(word) || about.iter().any(|w| w == word);
    (alone(OVER, &small) || alone(DID, &own)).then_some(true)
}

/// A reminder for a medicine gets a warning: Dost is no medical device.
pub fn about_medicine(text: &str) -> bool {
    const MEDICINE: &str = "dawa dava medicine tablet goli insulin injection syrup capsule bp sugar बीपी शुगर दवा दवाई गोली इंसुलिन टैबलेट ওষুধ ঔষধ மருந்து மாத்திரை మందు మాత్ర औषध गोळी દવા ಔಷಧ ಮಾತ್ರೆ \
        മരുന്ന് ഗുളിക ਦਵਾਈ ਗੋਲੀ ଔଷଧ";
    words(text).iter().any(|w| !w.starts_with("dawat") && MEDICINE.split_whitespace().any(|start| w.starts_with(start))) // "Dawat" is a feast.
}

/// The tool that opens the dialler with the number of the trusted person. It is there only when the user chose one.
pub const CALL_FAMILY: &str = "call_family";

/// "Pehle beti se pooch loon": the user wants to ask somebody before they answer a question of Dost. Each word is the beginning of one.
pub fn wants_to_ask(text: &str) -> bool {
    const ASK: &str = "pooch puch पूछ জিজ্ঞ கேட்டுட்டு கேட்கணும் கேட்கிறேன் అడగ అడిగ అడుగ विचार પૂછ ಕೇಳಬೇಕ ಕೇಳುತ್ತ ಕೇಳ್ತ ചോദിക്ക ചോദിച്ച ਪੁੱਛ ପଚାର ask";
    // In some languages the same word means "listen", so "first" must be there too.
    const HEAR: &str = "கேளு கேட்டு ಕೇಳಿ";
    const FIRST: &str = "முதல ಮೊದಲ";
    // "Mujhse mat poocho", "don't ask me", "kya pooch rahe ho".
    const NOT: &str = "mat nahi na mujhse kya phir dobara raha rahe rahi मत नहीं ना मुझसे क्या फिर दोबारा रहे रहा रही not don dont never what again why \
        না কী வேண்டாம் என்ன వద్దు ఏమి नको काय નહીં શું ಬೇಡ ಏನು വേണ്ട എന്ത് ਨਾ ਕੀ ନାହିଁ କଣ";
    let all = words(text);
    let any = |list: &str| all.iter().any(|w| list.split_whitespace().any(|start| w.starts_with(start)));
    let refused = all.iter().any(|w| has(NOT, w)) || all.windows(2).any(|two| two == ["ask", "me"]);
    all.len() <= 10 && (any(ASK) || any(HEAR) && any(FIRST)) && !refused
}

/// "Set up for Maa or Papa": the voice says these steps while the settings of Android are open, because then no page of Dost is in view.
/// The names in the settings are not the same on every phone, so the steps say both that are common.
pub const HANDS_GUIDE: &str = "Now let Dost use the apps. Go down on this page, and tap \"Installed apps\" or \"Downloaded apps\". Then tap \"Dost\". \
    Turn on the switch, and tap \"Allow\". Then go back to Dost.";

/// The end of the prompt in elder mode. It is about the words only, and gives no permission.
pub const MANNER: &str = "\n\nWho you talk to\n\
    - The user is an older person who may not see or hear well, and who may not know the words of a phone. \
    Use short sentences and everyday words. Say one thing at a time.\n\
    - Before a task with several steps, say in one short question what you understood, for example \"Aap Ravi ko call karna chahte hain, sahi?\", \
    and wait for the answer. After a yes, do the task and do not ask this again. A task with one step needs no such question.\n\
    - When you read a message in another language, say it in the language of the user. Keep every name, number, date and time as it is.\n\
    - When the user wants to write to somebody who reads another language, write the message in that language. Keep every name, number, date and time \
    as the user said it. Dost itself reads the message to the user in their own language before it goes out, so do not do that.\n\
    - Never give advice about an illness or a medicine. Say that a doctor must answer this.";
