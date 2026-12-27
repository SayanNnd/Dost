//! The trained reader with its real file, and with the answers that Prism gave. It needs the model and the data, so it does not run by itself:
//! RAYON_NUM_THREADS=1 REPLY_READER=reply-reader.gguf REPLY_DATA=path/to/training cargo test --release -p dost-desktop --test reply -- --ignored --nocapture
use std::{collections::HashMap, fs::read_to_string, path::PathBuf, time::Instant};

use dost_core::{
    LocalBoxFuture, Result,
    agent::safety::{Answer, Decide, read_reply},
};
use dost_desktop::reply::ReplyReader;
use serde_json::{Value, json};

fn path(name: &str) -> PathBuf {
    PathBuf::from(std::env::var(name).unwrap_or_else(|_| panic!("set {name}")))
}

fn lines(file: PathBuf) -> Vec<Value> {
    read_to_string(file).expect("the file").lines().map(|l| serde_json::from_str(l).expect("JSON")).collect()
}

/// What Prism answered in the measurement, and what the model says now.
struct Both<'a>(&'a Value, Answer);

impl Decide for Both<'_> {
    fn decide(&self, _: Value, _: Value) -> LocalBoxFuture<'_, Result<Value>> {
        Box::pin(async { Ok(json!({ "answer": self.0 })) })
    }

    fn read_here<'a>(&'a self, _: &'a str, _: &'a str) -> LocalBoxFuture<'a, Option<Answer>> {
        Box::pin(async { Some(self.1) })
    }
}

#[test]
#[ignore = "needs the model"]
fn reads_haan_and_nahi() {
    let start = Instant::now();
    let reader = ReplyReader::open(&path("REPLY_READER")).expect("the model");
    println!("opened in {} ms", start.elapsed().as_millis());
    let question = "मैं जीमेल में \"सेंड\" बटन पर क्लिक करने वाली हूँ। क्या मैं आगे बढ़ सकती हूँ?";
    for (reply, answer) in
        [("haan", Answer::Yes), ("हाँ", Answer::Yes), ("nahi", Answer::No), ("नहीं", Answer::No), ("haan, lekin pehle subject badlo", Answer::Change)]
    {
        let start = Instant::now();
        assert_eq!(reader.read(question, reply).expect("an answer"), answer, "{reply}");
        println!("{reply}: {} ms", start.elapsed().as_millis());
    }
}

#[tokio::test]
#[ignore = "needs the model"]
async fn the_benchmark() {
    let reader = ReplyReader::open(&path("REPLY_READER")).expect("the model");
    let data = path("REPLY_DATA");
    for set in ["bench", "bench-spoken"] {
        let all = lines(data.join(format!("data/{set}.jsonl")));
        let word = |line: &Value, key: &str| line[key].as_str().unwrap_or_default().to_owned();
        let (mut own, mut times) = (Vec::new(), Vec::new());
        for line in &all {
            let start = Instant::now();
            own.push(reader.read(&word(line, "question"), &word(line, "reply")).expect("an answer"));
            times.push(start.elapsed().as_millis());
        }
        times.sort_unstable();
        println!("{set}: median {} ms, slowest {} ms", times[times.len() / 2], times[times.len() - 1]);
        for question in ["prism", "prism-strict"] {
            let prism: HashMap<_, _> = lines(data.join(format!("results/{question}.{set}.jsonl"))).into_iter().map(|r| (r["reply"].to_string(), r)).collect();
            let (mut right, mut false_yes) = (0, 0);
            for (line, own) in all.iter().zip(&own) {
                let answer = read_reply(&Both(&prism[&line["reply"].to_string()], *own), "", &word(line, "reply")).await.expect("an answer");
                let meant = Answer::parse(&word(line, "answer"));
                right += usize::from(answer == meant);
                false_yes += usize::from(answer == Answer::Yes && meant != Answer::Yes);
            }
            println!("  with {question}: {right} of {} right, false yes {false_yes}", all.len());
            assert!(false_yes * 50 <= all.len(), "more than 2 of 100 wrong yes");
        }
    }
}
