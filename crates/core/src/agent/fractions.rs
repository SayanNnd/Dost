//! "dhai baje" is 2:30. The chat model read it as 2:00 also with a rule in its prompt, so Dost does this sum itself.
//! shortcut: only Hindi, in both scripts. Marathi, Gujarati, Punjabi and Bengali have their own words: add them when a speaker can check them.

/// The number words after which "saadhe", "sawa" and "paune" can stand, one line for each number from 1.
const NUMBERS: [&[&str]; 12] = [
    &["1", "ek", "एक"],
    &["2", "do", "दो"],
    &["3", "teen", "tin", "तीन"],
    &["4", "char", "chaar", "चार"],
    &["5", "paanch", "panch", "पांच", "पाँच"],
    &["6", "chhe", "chhah", "chah", "che", "छह", "छः", "छे"],
    &["7", "saat", "sat", "सात"],
    &["8", "aath", "ath", "आठ"],
    &["9", "nau", "no", "नौ"],
    &["10", "das", "dus", "दस"],
    &["11", "gyarah", "gyara", "ग्यारह"],
    &["12", "barah", "bara", "baarah", "बारह"],
];

fn number(word: &str) -> Option<u32> {
    NUMBERS.iter().position(|words| words.contains(&word)).map(|at| at as u32 + 1)
}

/// The value in quarters, and how many words it took.
fn quarters(words: &[String]) -> Option<(u32, usize)> {
    let next = words.get(1).and_then(|w| number(w));
    match (words.first()?.as_str(), next) {
        ("dhai" | "dhaai" | "adhai" | "ढाई" | "अढाई", _) => Some((10, 1)),
        ("dedh" | "derh" | "ded" | "डेढ", _) => Some((6, 1)),
        ("sade" | "saade" | "sadhe" | "saadhe" | "saadhey" | "साढे", Some(n)) => Some((n * 4 + 2, 2)),
        ("sawa" | "sava" | "savva" | "सवा", Some(n)) => Some((n * 4 + 1, 2)),
        ("sawa" | "sava" | "savva" | "सवा", None) => Some((5, 1)),
        ("paune" | "pone" | "pauney" | "पौने", Some(n)) => Some((n * 4 - 1, 2)),
        ("paun" | "pauna" | "पौन" | "पौना" | "पौने", None) => Some((3, 1)),
        _ => None,
    }
}

/// What the number means with the word after it. Without a known word it says nothing, because the word can mean something else.
fn meaning(quarters: u32, unit: &str) -> Option<String> {
    let (whole, minutes) = (quarters / 4, quarters % 4 * 15);
    let times = |n: u32| Some((quarters * n / 4).to_string());
    match unit {
        "baje" | "bje" | "bajey" | "बजे" => {
            let hour = if whole == 0 { 12 } else { whole };
            // The minute has its own word: with only "2:30", the model sometimes left the field for the minute as it was.
            (hour <= 12).then(|| format!("{hour}:{minutes:02} (hour {hour}, minute {minutes})"))
        }
        "ghante" | "ghanta" | "ghanton" | "hour" | "hours" | "घंटे" | "घंटा" | "घण्टे" | "घण्टा" | "घंटों" => {
            Some(format!("{} minutes", quarters * 15))
        }
        "sau" | "सौ" => times(100),
        "hazaar" | "hazar" | "hajar" | "thousand" | "हजार" => times(1_000),
        "lakh" | "lac" | "लाख" => times(100_000),
        "crore" | "karod" | "करोड" => times(10_000_000),
        "kilo" | "kg" | "किलो" | "litre" | "liter" | "लीटर" => Some(format!("{} {unit}", f64::from(quarters) / 4.0)),
        _ => None,
    }
}

/// "dhai baje = 2:30 (hour 2, minute 30), dedh ghanta = 90 minutes": the sums for each such number in the request, or an empty text.
pub fn spelled_out(request: &str) -> String {
    // The dot under a letter can be a sign of its own, a part of the letter, or missing: साढ़े, साढ़े, साढे.
    let clean = request.to_lowercase().replace('\u{093c}', "").replace('\u{095d}', "ढ").replace('\u{095c}', "ड").replace('\u{095b}', "ज");
    let words: Vec<String> = clean
        .split(|c: char| c.is_whitespace() || matches!(c, ',' | '.' | '!' | '?' | '।' | '"' | '(' | ')' | '-'))
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect();
    let mut found = Vec::new();
    let mut at = 0;
    while at < words.len() {
        let sum = quarters(&words[at..]).and_then(|(value, took)| Some((meaning(value, words.get(at + took)?)?, took + 1)));
        if let Some((sum, took)) = sum {
            found.push(format!("{} = {sum}", words[at..at + took].join(" ")));
            at += took;
        } else {
            at += 1;
        }
    }
    found.join(", ")
}

#[cfg(test)]
mod tests {
    use super::spelled_out;

    #[test]
    fn hindi_fractions_become_numbers() {
        for (said, sum) in [
            // The request that failed in the real evaluation.
            ("15 January ko dopahar dhai baje aadhe ghante ki Vendor call rakh do, Room B me", "dhai baje = 2:30 (hour 2, minute 30)"),
            ("kal subah Saadhe 10 baje", "saadhe 10 baje = 10:30 (hour 10, minute 30)"),
            ("शाम को साढ़े पाँच बजे।", "साढे पाँच बजे = 5:30 (hour 5, minute 30)"),
            ("शाम को सा\u{0922}\u{093c}े पाँच बजे", "साढे पाँच बजे = 5:30 (hour 5, minute 30)"),
            ("sawa do baje se paune teen baje tak", "sawa do baje = 2:15 (hour 2, minute 15), paune teen baje = 2:45 (hour 2, minute 45)"),
            ("paune ek baje", "paune ek baje = 12:45 (hour 12, minute 45)"),
            ("डेढ़ घंटा कर दो", "डेढ घंटा = 90 minutes"),
            ("sawa ghante ka timer", "sawa ghante = 75 minutes"),
            ("पौन घंटे बाद", "पौन घंटे = 45 minutes"),
            ("Ravi ko saadhe teen hazaar bhejo", "saadhe teen hazaar = 3500"),
            ("ढाई सौ रुपये", "ढाई सौ = 250"),
            ("dhai kilo aloo", "dhai kilo = 2.5 kilo"),
        ] {
            assert_eq!(spelled_out(said), sum, "{said}");
        }
    }

    #[test]
    fn other_words_stay_alone() {
        for said in
            ["", "do baje", "aadhe ghante ki call", "Sade se baat karo", "pone 3 call", "sava ko mail karo", "Dhai", "paune baje", "send it at half past two"]
        {
            assert_eq!(spelled_out(said), "", "{said}");
        }
    }
}
