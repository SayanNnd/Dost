//! Is it the user who talks into a sentence of Dost, or does the microphone hear Dost? The first words from Saaras come in Latin letters in every
//! language ("Main Ravi" for मैं रवि), so equal letters are not enough: here the sounds count.
use super::session::words;

/// The blocks of Unicode with the scripts of India. All of them have the same sound at the same place.
const BLOCKS: [u32; 9] = [0x900, 0x980, 0xA00, 0xA80, 0xB00, 0xB80, 0xC00, 0xC80, 0xD00];
/// The letters from क to ह, and the ones with a dot below. Sounds that people write in more than one way are one: k and g, t and d, p and b, s and j.
const LETTERS: &str = "kkkknssssnttttnttttnnppppmyrrlllvsssh";
const DOTTED: &str = "kkksrrpy";

/// The consonants of a word, in Latin letters: "main" and मैं are both "mn". Two people write one word with different vowels.
fn sound(word: &str) -> String {
    let all: Vec<char> = word.chars().collect();
    let is_vowel = |at: Option<&char>| at.is_some_and(|c| "aeiou".contains(*c));
    let mut out = String::new();
    for (i, &c) in all.iter().enumerate() {
        let before = i.checked_sub(1).and_then(|i| all.get(i));
        let sounds = if let Some(at) = BLOCKS.iter().find_map(|block| u32::from(c).checked_sub(*block).filter(|at| *at < 0x80)) {
            let letter = |list: &str, from: u32| at.checked_sub(from).and_then(|at| list.chars().nth(at as usize));
            if at == 1 || at == 2 { Some('n') } else { letter(LETTERS, 0x15).or_else(|| letter(DOTTED, 0x58)) }
        } else {
            match c {
                'y' if is_vowel(all.get(i + 1)) => Some('y'),
                'h' if before.is_none() || is_vowel(before) => Some('h'),
                'c' if all.get(i + 1) == Some(&'h') => Some('s'),
                'k' | 'g' | 'q' | 'c' => Some('k'),
                's' | 'j' | 'z' => Some('s'),
                't' | 'd' => Some('t'),
                'p' | 'b' | 'f' => Some('p'),
                'v' | 'w' => Some('v'),
                'l' | 'r' | 'm' | 'n' => Some(c),
                _ if c.is_ascii_digit() => Some(c),
                _ => None,
            }
        };
        if let Some(sounds) = sounds.filter(|c| !out.ends_with(*c)) {
            out.push(sounds);
        }
    }
    out
}

/// The first words of a sentence sound like words that stand together in what Dost says. The last one can be cut: "Kal pa" is कल पाँच.
pub fn sounds_like(heard: &str, spoken: &str) -> bool {
    let sounds = |text: &str| words(text).iter().map(|word| sound(word)).collect::<Vec<_>>();
    let (got, said) = (sounds(heard), sounds(spoken));
    if got.len() < 2 {
        return false;
    }
    // "Kalpach puj" is कल पाँच बजे: when a sentence begins in the middle, two words can become one. Four sounds are enough to be sure.
    let joined = |all: &[String]| all.concat().replace('n', "");
    let run = joined(&got);
    if run.len() >= 4 && (0..said.len()).any(|from| joined(&said[from..]).starts_with(&run)) {
        return true;
    }
    // "Nahi" and नहीं: many people do not write the last n.
    let bare = |word: &str| word.strip_suffix('n').unwrap_or(word).to_owned();
    let same = |i: usize, word: &str, said: &str| {
        let equal = word == said || !bare(word).is_empty() && bare(word) == bare(said);
        !word.is_empty() && !said.is_empty() && (equal || i + 1 == got.len() && said.starts_with(word))
    };
    (0..said.len()).any(|from| {
        let count = got.iter().enumerate().filter(|(i, word)| said.get(from + i).is_some_and(|said| same(*i, word, said))).count();
        count as f64 / got.len() as f64 >= 0.7
    })
}
