//! One meeting at a time: the sound comes in numbered pieces, goes to one file, and the file goes to Sarvam when the user stops.
//! The sound is plain (16 kHz, 16 bits), so the part that is here is complete after a crash too.
//! The file lives only until the transcript is here. The user can delete it at each point, and a file that nobody wants goes away by itself.
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, SystemTime},
};

use dost_core::{
    Error, Result, Signal,
    rt::now_ms,
    sarvam::{
        documents::Pace,
        meetings::{HEAD, MOST_SECONDS, PACE, RATE, Transcript, check_sound, head, transcribe},
    },
    settings::{Model, Settings},
};
use serde_json::{Value, json};
use tokio::task::spawn_local;

const SOUND: &str = "sound";
const WORDS: &str = "json";
/// A recording that nobody came back for.
const KEEP_FOR: Duration = Duration::from_secs(3 * 24 * 60 * 60);
/// How long the last pieces of sound can take after a stop.
const LAST_PIECES: Duration = Duration::from_secs(8);

/// What the app shows, and what it has to do.
pub enum Tell {
    /// The recorder in the floating window starts (true) or stops.
    Recorder(bool),
    /// The state for the app window.
    State(Value),
}

#[derive(Default)]
enum Stage {
    #[default]
    Idle,
    /// The microphone still opens.
    Opening,
    Recording,
    /// The user stopped. The last pieces are on their way, and this is how many there are, when the recorder said it.
    Ending(Option<u32>),
    /// Sarvam works.
    Writing(Signal),
    /// The recording is here and the transcript is not. The user tries again or deletes it.
    Failed,
    /// The transcript waits for the app window.
    Ready(Transcript),
}

#[derive(Default)]
struct Now {
    stage: Stage,
    id: String,
    begun: i64,
    seconds: f64,
    file: Option<File>,
    next: u32,
    /// Pieces that came before their turn.
    early: BTreeMap<u32, Vec<u8>>,
    /// What went wrong, for the user.
    problem: String,
}

pub struct Meetings {
    folder: PathBuf,
    settings: Box<dyn Fn() -> Settings>,
    tell: Box<dyn Fn(Tell)>,
    pace: Cell<Pace>,
    now: RefCell<Now>,
}

fn problem(error: std::io::Error) -> Error {
    Error::new(format!("Dost cannot save the recording on this computer: {error}"))
}

fn too_old(changed: SystemTime) -> bool {
    SystemTime::now().duration_since(changed).is_ok_and(|age| age > KEEP_FOR)
}

impl Meetings {
    pub fn open(folder: &Path, settings: impl Fn() -> Settings + 'static, tell: impl Fn(Tell) + 'static) -> Rc<Self> {
        let meetings =
            Self { folder: folder.join("meetings"), settings: Box::new(settings), tell: Box::new(tell), pace: Cell::new(PACE), now: RefCell::default() };
        meetings.look();
        Rc::new(meetings)
    }

    /// For tests: how often Dost asks if the transcript is ready.
    pub fn set_pace(&self, pace: Pace) {
        self.pace.set(pace);
    }

    /// What an older run of Dost left behind: the newest one stays for the user, and the others go away.
    fn look(&self) {
        let mut all: Vec<_> =
            fs::read_dir(&self.folder).into_iter().flatten().flatten().filter_map(|file| Some((file.metadata().ok()?.modified().ok()?, file.path()))).collect();
        all.sort();
        let Some((changed, path)) = all.pop() else { return };
        for (_, old) in all {
            // The sound and the words of the same meeting: only the words are of use.
            let _ = fs::remove_file(old);
        }
        let id = path.file_stem().and_then(|name| name.to_str()).unwrap_or_default().to_owned();
        let saved: Option<Value> = path.extension().filter(|end| *end == WORDS).and_then(|_| serde_json::from_slice(&fs::read(&path).ok()?).ok());
        let words: Option<Transcript> = saved.as_ref().and_then(|saved| serde_json::from_value(saved["transcript"].clone()).ok());
        let length = fs::metadata(&path).map_or(0, |file| file.len());
        let empty = if path.extension().is_some_and(|end| end == SOUND) { length <= HEAD as u64 } else { length == 0 };
        let begun = id.strip_prefix("m-").and_then(|at| at.parse().ok());
        let mut now = self.now.borrow_mut();
        now.stage = match (words, begun) {
            _ if too_old(changed) || empty => Stage::Idle,
            (Some(words), Some(_)) => Stage::Ready(words),
            (None, Some(_)) if path.extension().is_some_and(|end| end == SOUND) => Stage::Failed,
            _ => Stage::Idle,
        };
        match now.stage {
            Stage::Idle => drop(fs::remove_file(path)),
            Stage::Failed => {
                now.problem = "Dost closed before the transcript was ready.".into();
                now.seconds = (length - HEAD as u64) as f64 / f64::from(RATE * 2);
            }
            _ => now.seconds = saved.as_ref().and_then(|saved| saved["seconds"].as_f64()).unwrap_or_default(),
        }
        now.id = id;
        now.begun = begun.unwrap_or_default();
    }

    fn file(&self, end: &str) -> PathBuf {
        self.folder.join(&self.now.borrow().id).with_extension(end)
    }

    /// The meeting of now. Empty when there is none.
    pub fn id(&self) -> String {
        self.now.borrow().id.clone()
    }

    pub fn state(&self) -> Value {
        let now = self.now.borrow();
        let name = match &now.stage {
            Stage::Idle => "idle",
            Stage::Opening => "opening",
            Stage::Recording => "recording",
            Stage::Ending(_) | Stage::Writing(_) => "writing",
            Stage::Failed => "failed",
            Stage::Ready(_) => "ready",
        };
        let mut state = json!({ "state": name, "id": now.id, "at": now.begun, "seconds": now.seconds, "problem": now.problem });
        if let Stage::Ready(transcript) = &now.stage {
            state["transcript"] = json!(transcript);
        }
        state
    }

    fn show(&self) {
        (self.tell)(Tell::State(self.state()));
    }

    /// The microphone is open for a meeting, so the user must see that all the time.
    pub fn recording(&self) -> bool {
        matches!(self.now.borrow().stage, Stage::Opening | Stage::Recording | Stage::Ending(_))
    }

    /// A new meeting with its own file. Only the user starts one, with a button.
    fn begin(&self, stage: Stage) -> Result<String> {
        if !matches!(self.now.borrow().stage, Stage::Idle) {
            return Err(Error::new("There is a recording already. Finish or delete it first."));
        }
        if !(self.settings)().allows(Model::Saaras) {
            return Err(Error::new("Speech input is off in Dost settings, so Dost cannot write down a meeting. Turn it on first."));
        }
        fs::create_dir_all(&self.folder).map_err(problem)?;
        let begun = now_ms();
        let id = format!("m-{begun}");
        self.now.replace(Now { id: id.clone(), begun, ..Now::default() });
        let mut options = File::options();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(self.file(SOUND)).map_err(problem)?;
        file.write_all(&head(0)).map_err(problem)?;
        let mut now = self.now.borrow_mut();
        (now.file, now.stage) = (Some(file), stage);
        Ok(id)
    }

    pub fn start(&self) -> Result<String> {
        let id = self.begin(Stage::Opening)?;
        (self.tell)(Tell::Recorder(true));
        self.show();
        Ok(id)
    }

    /// The microphone is open now, so the time starts here.
    pub fn began(&self) {
        {
            let mut now = self.now.borrow_mut();
            if !matches!(now.stage, Stage::Opening) {
                return;
            }
            (now.stage, now.begun) = (Stage::Recording, now_ms());
        }
        self.show();
    }

    /// The microphone did not open.
    pub fn failed(&self, why: &str) {
        if matches!(self.now.borrow().stage, Stage::Opening) {
            self.remove();
            self.now.borrow_mut().problem = why.to_owned();
            self.show();
        }
    }

    /// One piece of sound: four bytes for its number, and then the samples.
    pub fn sound(self: &Rc<Self>, piece: &[u8]) {
        if !self.recording() {
            return;
        }
        let Some((number, bytes)) = piece.split_first_chunk::<4>() else { return };
        let full = {
            let now = &mut *self.now.borrow_mut();
            now.early.insert(u32::from_le_bytes(*number), bytes.to_vec());
            let mut full = false;
            while let Some(piece) = now.early.remove(&now.next) {
                now.next += 1;
                if let Some(file) = &mut now.file {
                    full |= file.write_all(&piece).is_err();
                }
            }
            full
        };
        if full {
            self.now.borrow_mut().problem = "The disk is full. Dost kept the part before that.".into();
            self.stop();
        } else if matches!(self.now.borrow().stage, Stage::Recording) && now_ms() - self.now.borrow().begun > (MOST_SECONDS as i64 - 10) * 1000 {
            self.now.borrow_mut().problem = "Dost stopped after two hours. Sarvam takes no longer recording.".into();
            self.stop();
        }
        self.maybe_finish();
    }

    /// The user stops. The recorder sends its last piece, and then says how many there were.
    pub fn stop(self: &Rc<Self>) {
        if matches!(self.now.borrow().stage, Stage::Opening) {
            return self.discard(); // Nobody said anything yet.
        }
        if !matches!(self.now.borrow().stage, Stage::Recording) {
            return;
        }
        {
            let mut now = self.now.borrow_mut();
            now.stage = Stage::Ending(None);
            now.seconds = (now_ms() - now.begun) as f64 / 1000.0;
        }
        (self.tell)(Tell::Recorder(false));
        self.show();
        // The window with the recorder can be gone. What is here already is still worth something.
        let (meetings, id) = (self.clone(), self.now.borrow().id.clone());
        spawn_local(async move {
            tokio::time::sleep(LAST_PIECES).await;
            if meetings.now.borrow().id == id {
                meetings.finish();
            }
        });
    }

    /// The recorder ended after this many pieces, because of a stop or by itself, such as when the microphone goes away.
    pub fn ended(self: &Rc<Self>, pieces: u32, why: &str) {
        if !self.recording() {
            return;
        }
        if !why.is_empty() {
            self.now.borrow_mut().problem = why.to_owned();
        }
        self.stop();
        if let Stage::Ending(count) = &mut self.now.borrow_mut().stage {
            *count = Some(pieces);
        }
        self.maybe_finish();
    }

    /// The window with the recorder started again, so nothing more comes.
    pub fn lost(self: &Rc<Self>) {
        if self.recording() {
            self.stop();
            self.finish();
        }
    }

    fn maybe_finish(self: &Rc<Self>) {
        let all = matches!(&*self.now.borrow(), Now { stage: Stage::Ending(Some(count)), next, .. } if next >= count);
        if all {
            self.finish();
        }
    }

    fn finish(self: &Rc<Self>) {
        if !matches!(self.now.borrow().stage, Stage::Ending(_)) {
            return;
        }
        {
            let now = &mut *self.now.borrow_mut();
            // A piece in the middle is missing. The others still have words.
            let rest = std::mem::take(&mut now.early);
            if let Some(mut file) = now.file.take() {
                for piece in rest.values() {
                    let _ = file.write_all(piece);
                }
            }
        }
        if fs::metadata(self.file(SOUND)).map_or(true, |file| file.len() <= HEAD as u64) {
            let why = std::mem::take(&mut self.now.borrow_mut().problem);
            self.remove();
            self.now.borrow_mut().problem = if why.is_empty() { "No sound came from the microphone, so there is no recording.".into() } else { why };
            return self.show();
        }
        self.write();
    }

    /// A recording that the user chose.
    pub fn import(self: &Rc<Self>, recording: &[u8]) -> Result<String> {
        let seconds = check_sound(recording)?;
        let id = self.begin(Stage::Ending(None))?;
        self.now.borrow_mut().seconds = seconds;
        let saved = self.now.borrow_mut().file.take().map_or(Ok(()), |mut file| file.write_all(&recording[HEAD..]));
        if let Err(error) = saved {
            self.remove();
            return Err(problem(error));
        }
        self.write();
        Ok(id)
    }

    /// Tries again with the same recording.
    pub fn again(self: &Rc<Self>) {
        if matches!(self.now.borrow().stage, Stage::Failed) {
            self.now.borrow_mut().problem.clear();
            self.write();
        }
    }

    fn write(self: &Rc<Self>) {
        let signal = Signal::new();
        self.now.borrow_mut().stage = Stage::Writing(signal.clone());
        self.show();
        let meetings = self.clone();
        spawn_local(async move {
            let (sound, words) = (meetings.file(SOUND), meetings.file(WORDS));
            let work = async {
                let mut file = tokio::fs::read(&sound).await.map_err(problem)?;
                // Only now the size is known. A part of a sample at the end is from a crash.
                file.truncate(file.len() - file.len() % 2);
                let size = file.len().saturating_sub(HEAD);
                if let Some(start) = file.get_mut(..HEAD) {
                    start.copy_from_slice(&head(size));
                }
                let settings = (meetings.settings)();
                transcribe(&settings, file, meetings.pace.get(), &signal).await
            };
            let result = work.await;
            if signal.is_cancelled() {
                return; // The user deleted it, and perhaps began a new one.
            }
            {
                let mut now = meetings.now.borrow_mut();
                match result {
                    Ok(transcript) => {
                        if now.seconds == 0.0 {
                            now.seconds = transcript.seconds();
                        }
                        // The words are safe on the disk before the sound goes away.
                        let kept =
                            serde_json::to_vec(&json!({ "seconds": now.seconds, "transcript": transcript })).is_ok_and(|text| fs::write(words, text).is_ok());
                        if kept {
                            let _ = fs::remove_file(sound);
                        }
                        now.stage = Stage::Ready(transcript);
                    }
                    Err(error) => {
                        now.stage = Stage::Failed;
                        now.problem = error.to_string();
                    }
                }
            }
            meetings.show();
        });
    }

    /// The app window has the transcript now, so nothing of this meeting stays here.
    pub fn taken(&self, id: &str) {
        let mine = matches!(&*self.now.borrow(), Now { stage: Stage::Ready(_), id: now, .. } if now == id);
        if mine {
            self.discard();
        }
    }

    /// The user does not want it, at any point. This also ends the wait for Sarvam.
    pub fn discard(&self) {
        let recording = self.recording();
        if let Stage::Writing(signal) = &self.now.borrow().stage {
            signal.cancel();
        }
        self.remove();
        if recording {
            (self.tell)(Tell::Recorder(false));
        }
        self.show();
    }

    /// A recording or a transcript that waits for too long goes away, also when Dost runs for many days.
    pub fn tidy(&self) {
        if !matches!(self.now.borrow().stage, Stage::Failed | Stage::Ready(_)) {
            return;
        }
        let changed = [SOUND, WORDS].into_iter().filter_map(|end| fs::metadata(self.file(end)).ok()?.modified().ok()).max();
        if changed.is_some_and(too_old) {
            self.remove();
            self.show();
        }
    }

    fn remove(&self) {
        let files = (!self.now.borrow().id.is_empty()).then(|| [self.file(SOUND), self.file(WORDS)]);
        self.now.replace(Now::default()); // This closes the file, and Windows deletes only a closed one.
        for file in files.into_iter().flatten() {
            let _ = fs::remove_file(file);
        }
    }
}
