//! A meeting from the first piece of sound to the notes, with an imitation of Sarvam. No sound may stay on the disk when nobody wants it.
use std::{
    cell::RefCell,
    fs::{self, File},
    path::Path,
    rc::Rc,
    time::{Duration, SystemTime},
};

use dost_core::{
    Signal,
    sarvam::{
        documents::Pace,
        meetings::{Transcript, head, write_notes},
    },
    settings::Settings,
};
use dost_desktop::meeting::{Meetings, Tell};
use dost_testkit::sarvam::Mock;
use serde_json::{Value, json};
use tokio::{task::LocalSet, time::sleep};

/// A recording as Sarvam gets it.
fn wav(sound: &[u8]) -> Vec<u8> {
    [&head(sound.len()), sound].concat()
}

struct Desk {
    meetings: Rc<Meetings>,
    folder: tempfile::TempDir,
    recorder: Rc<RefCell<Vec<bool>>>,
    settings: Rc<RefCell<Settings>>,
}

impl Desk {
    fn new(mock: &Mock) -> Self {
        Self::at(mock, tempfile::tempdir().unwrap())
    }

    fn at(mock: &Mock, folder: tempfile::TempDir) -> Self {
        let settings = Rc::new(RefCell::new(Settings { api_base: mock.url.clone(), api_key: "test-key".into(), ..Settings::default() }));
        let recorder: Rc<RefCell<Vec<bool>>> = Rc::default();
        let (now, told) = (settings.clone(), recorder.clone());
        let tell = move |what| {
            if let Tell::Recorder(on) = what {
                told.borrow_mut().push(on);
            }
        };
        let meetings = Meetings::open(folder.path(), move || now.borrow().clone(), tell);
        meetings.set_pace(Pace { every: Duration::from_millis(10), most: Duration::from_secs(10) });
        Self { meetings, folder, recorder, settings }
    }

    fn state(&self) -> String {
        self.meetings.state()["state"].as_str().unwrap().to_owned()
    }

    fn problem(&self) -> String {
        self.meetings.state()["problem"].as_str().unwrap().to_owned()
    }

    async fn until(&self, state: &str) {
        for _ in 0..500 {
            if self.state() == state {
                return;
            }
            sleep(Duration::from_millis(10)).await;
        }
        panic!("{state} does not come: {}", self.meetings.state());
    }

    fn files(&self) -> usize {
        fs::read_dir(self.folder.path().join("meetings")).map_or(0, Iterator::count)
    }

    fn piece(&self, number: u32, bytes: &[u8]) {
        self.meetings.sound(&[&number.to_le_bytes(), bytes].concat());
    }

    /// A recording of three pieces that the user stopped.
    fn record(&self) {
        self.meetings.start().unwrap();
        self.meetings.began();
        self.piece(0, b"zero");
        self.piece(1, b"one!");
        self.piece(2, b"two!");
        self.meetings.stop();
        self.meetings.ended(3, "");
    }
}

fn age(file: &Path, days: u64) {
    File::options().write(true).open(file).unwrap().set_modified(SystemTime::now() - Duration::from_secs(days * 24 * 60 * 60)).unwrap();
}

async fn run(test: impl AsyncFnOnce()) {
    LocalSet::new().run_until(test()).await;
}

#[tokio::test]
async fn a_recording_becomes_a_transcript_with_voices_and_the_sound_goes_away() {
    run(async || {
        let mock = Mock::start().await;
        mock.state().job_waits = 2;
        let desk = Desk::new(&mock);
        let id = desk.meetings.start().unwrap();
        assert!(desk.meetings.recording() && desk.state() == "opening" && desk.meetings.id() == id);
        assert!(desk.meetings.start().is_err(), "one at a time");
        desk.meetings.began();
        // The pieces can overtake each other on their way.
        desk.piece(1, b"one!");
        desk.piece(0, b"zero");
        desk.piece(2, b"two!");
        desk.meetings.stop();
        assert!(desk.meetings.recording(), "the last piece is still on its way");
        desk.meetings.ended(4, "");
        desk.piece(3, b"end!");
        assert_eq!(desk.state(), "writing");
        desk.until("ready").await;
        assert_eq!(mock.state().recordings, [wav(b"zeroone!two!end!")]);
        assert_eq!(*desk.recorder.borrow(), [true, false]);
        let state = desk.meetings.state();
        let lines = state["transcript"]["entries"].as_array().unwrap();
        assert_eq!(lines.iter().map(|line| line["speaker"].as_u64().unwrap()).collect::<Vec<_>>(), [1, 2, 1]);
        assert_eq!((lines[1]["from"].as_f64(), lines[1]["text"].as_str()), (Some(4.0), Some("I will record it by Monday.")));
        // The user asked for two voices, codemix and nothing from another place.
        let asked: Value = serde_json::from_str(mock.state().bodies.iter().find(|body| body.contains("job_parameters")).unwrap()).unwrap();
        assert_eq!((&asked["job_parameters"]["with_diarization"], &asked["job_parameters"]["model"]), (&json!(true), &json!("saaras:v4")));
        assert_eq!(desk.files(), 1, "only the words, until the window has them");
        desk.meetings.taken("another");
        assert_eq!(desk.state(), "ready");
        desk.meetings.taken(&id);
        assert_eq!((desk.state().as_str(), desk.files()), ("idle", 0));
    })
    .await;
}

#[tokio::test]
async fn a_failed_transcript_keeps_the_recording_for_another_try() {
    run(async || {
        let mock = Mock::start().await;
        mock.state().job_status = "Failed".into();
        let desk = Desk::new(&mock);
        desk.record();
        desk.until("failed").await;
        assert!(desk.problem().contains("could not read this recording") && desk.files() == 1);
        assert!(desk.meetings.start().is_err(), "a new one would forget the old one");
        mock.state().job_status = String::new();
        desk.meetings.again();
        desk.until("ready").await;
        assert_eq!(mock.state().recordings.len(), 2);
        // No words at all: nobody makes up a meeting.
        desk.meetings.discard();
        mock.state().meeting = json!({ "transcript": "", "diarized_transcript": { "entries": [] } });
        desk.record();
        desk.until("failed").await;
        assert!(desk.problem().contains("heard no words"));
    })
    .await;
}

#[tokio::test]
async fn every_way_out_deletes_the_sound() {
    run(async || {
        let mock = Mock::start().await;
        let desk = Desk::new(&mock);
        // The user deletes it while the microphone is on, and what still comes goes nowhere.
        desk.meetings.start().unwrap();
        desk.meetings.began();
        desk.piece(0, b"zero");
        desk.meetings.discard();
        desk.piece(1, b"late");
        desk.meetings.ended(2, "");
        assert_eq!((desk.state().as_str(), desk.files(), desk.recorder.borrow().clone()), ("idle", 0, vec![true, false]));
        // While Sarvam works.
        mock.state().job_waits = 1000;
        desk.record();
        for _ in 0..500 {
            if !mock.state().recordings.is_empty() {
                break;
            }
            sleep(Duration::from_millis(10)).await;
        }
        assert_eq!((desk.state().as_str(), desk.files()), ("writing", 1));
        desk.meetings.discard();
        mock.state().job_waits = 0;
        sleep(Duration::from_millis(100)).await;
        assert_eq!((desk.state().as_str(), desk.files()), ("idle", 0));
        // The microphone is refused, or gives nothing.
        desk.meetings.start().unwrap();
        desk.meetings.failed("Dost may not use the microphone.");
        assert_eq!((desk.state(), desk.problem(), desk.files()), ("idle".into(), "Dost may not use the microphone.".into(), 0));
        desk.meetings.start().unwrap();
        desk.meetings.began();
        desk.meetings.ended(0, "");
        assert!(desk.state() == "idle" && desk.problem().contains("No sound") && desk.files() == 0);
        // A stop before the microphone is open.
        desk.meetings.start().unwrap();
        desk.meetings.stop();
        assert_eq!((desk.state().as_str(), desk.files(), desk.recorder.borrow().last()), ("idle", 0, Some(&false)));
        assert_eq!(mock.state().recordings.len(), 1);
    })
    .await;
}

#[tokio::test]
async fn a_microphone_that_goes_away_or_a_window_that_starts_again_keeps_the_first_part() {
    run(async || {
        let mock = Mock::start().await;
        let desk = Desk::new(&mock);
        desk.meetings.start().unwrap();
        desk.meetings.began();
        desk.piece(0, b"zero");
        desk.piece(1, b"one!");
        desk.meetings.ended(2, "The microphone went away. Dost kept the part before that.");
        desk.until("ready").await;
        assert!(desk.problem().contains("went away"));
        desk.meetings.discard();
        desk.meetings.start().unwrap();
        desk.meetings.began();
        desk.piece(0, b"zero");
        desk.piece(2, b"three!"); // The second one never comes.
        desk.meetings.lost();
        desk.until("ready").await;
        assert_eq!(mock.state().recordings[1], wav(b"zerothree!"));
    })
    .await;
}

#[tokio::test]
async fn what_an_older_run_left_is_for_the_user_and_not_for_ever() {
    run(async || {
        let mock = Mock::start().await;
        let make = |name: &str, text: &[u8], days: u64| {
            let folder = tempfile::tempdir().unwrap();
            fs::create_dir(folder.path().join("meetings")).unwrap();
            let file = folder.path().join("meetings").join(name);
            fs::write(&file, text).unwrap();
            age(&file, days);
            Desk::at(&mock, folder)
        };
        let desk = make("m-1798400000000.sound", &[&wav(b"")[..], &[1; 32_001]].concat(), 1); // The crash cut a sample.
        assert!(desk.state() == "failed" && desk.problem().contains("closed before") && desk.meetings.state()["at"] == 1_798_400_000_000_i64);
        assert!(mock.state().recordings.is_empty() && desk.meetings.state()["seconds"].as_f64().unwrap() > 0.99, "nothing goes out before the user says so");
        desk.meetings.again();
        desk.until("ready").await;
        assert_eq!(mock.state().recordings[0], wav(&[1; 32_000]));
        // The transcript was ready, and nobody took it.
        let words = json!({ "seconds": 12.0, "transcript": { "entries": [{ "from": 0.0, "to": 1.0, "speaker": 1, "text": "Hello." }] } }).to_string();
        let desk = make("m-1798400000000.json", words.as_bytes(), 1);
        assert!(desk.state() == "ready" && desk.meetings.state()["transcript"]["entries"][0]["text"] == "Hello." && desk.meetings.state()["seconds"] == 12.0);
        let old = wav(b"zero");
        for (name, text, days) in
            [("m-1798400000000.sound", &old[..], 4), ("m-1798400000000.sound", &wav(b""), 0), ("m-1.json", b"{", 0), ("other.sound", &old, 0)]
        {
            let desk = make(name, text, days);
            assert_eq!((desk.state().as_str(), desk.files()), ("idle", 0), "{name}");
        }
        // Dost can also run for many days without a new start.
        for (name, text, state) in [("m-1798400000000.sound", &old[..], "failed"), ("m-1798400000000.json", words.as_bytes(), "ready")] {
            let desk = make(name, text, 2);
            desk.meetings.tidy();
            assert_eq!((desk.state().as_str(), desk.files()), (state, 1), "{name}");
            age(&desk.folder.path().join("meetings").join(name), 4);
            desk.meetings.tidy();
            assert_eq!((desk.state().as_str(), desk.files()), ("idle", 0), "{name}");
        }
    })
    .await;
}

#[tokio::test]
async fn a_file_of_the_user_goes_out_without_its_name_and_only_when_it_is_a_recording() {
    run(async || {
        let mock = Mock::start().await;
        let desk = Desk::new(&mock);
        assert!(desk.meetings.import(b"%PDF-1.4").unwrap_err().to_string().contains("cannot read this recording"));
        assert_eq!((desk.state().as_str(), desk.files()), ("idle", 0));
        desk.meetings.import(&wav(&[0; 64_000])).unwrap();
        desk.until("ready").await;
        assert!(desk.recorder.borrow().is_empty(), "no microphone for a file");
        assert_eq!(desk.meetings.state()["seconds"], 2.0);
        assert!(mock.state().bodies.iter().any(|body| body.contains("meeting.wav")));
        // With "Speech input" off, nothing begins and nothing goes out.
        desk.meetings.discard();
        desk.settings.borrow_mut().speech_input = false;
        assert!(desk.meetings.start().is_err() && desk.meetings.import(&wav(&[0; 64])).is_err());
        assert_eq!((desk.state().as_str(), desk.files(), mock.state().recordings.len()), ("idle", 0, 1));
    })
    .await;
}

#[tokio::test]
async fn the_notes_have_only_what_the_transcript_can_prove() {
    run(async || {
        let mock = Mock::start().await;
        let desk = Desk::new(&mock);
        desk.record();
        desk.until("ready").await;
        let transcript: Transcript = serde_json::from_value(desk.meetings.state()["transcript"].clone()).unwrap();
        let settings = desk.settings.borrow().clone();
        let notes = write_notes(&settings, &transcript, &Signal::new()).await.unwrap();
        assert_eq!(notes.actions.iter().map(|note| (note.who.as_str(), note.lines[0])).collect::<Vec<_>>(), [("Speaker 2", 2), ("", 1)], "nobody said Priya");
        assert_eq!((notes.decisions.len(), notes.decisions[0].check), (1, false));
        assert!(mock.state().bodies.last().unwrap().contains("[2] 00:04 Speaker 2: I will record it by Monday."));
    })
    .await;
}
