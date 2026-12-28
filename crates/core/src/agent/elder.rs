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
