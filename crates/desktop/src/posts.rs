//! One LinkedIn draft at a time. The user writes it by voice or in the window of Dost, sees exactly what would go out, and says yes to exactly that.
//!
//! The rules that keep it safe:
//! - A yes belongs to one account, one audience, one text and one file. When any of them changes, it counts no more.
//! - A yes is used up before the first request goes out, and that is on the disk before the post goes to LinkedIn.
//!   So neither a crash nor a lost answer can make two posts of one yes.
//! - Dost says "posted" only with the number that LinkedIn gave. Without a clear answer it says that nobody knows, and the user looks.
use std::{
    cell::RefCell,
    collections::hash_map::DefaultHasher,
    fs,
    hash::Hasher,
    path::{Path, PathBuf},
    rc::Rc,
};

use dost_core::{
    Error, Result, Signal,
    agent::tool::{Args, Facts, Output, Tool, text, yes},
    rt::{now_ms, sleep},
    sarvam::posts::{MOST_LETTERS, links},
    until,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::{sync::oneshot, task::spawn_local};

use crate::linkedin::{Audience, Exact, Kind, LinkedIn, Media, Outcome, link};

/// How many old posts the list keeps.
const KEEP: usize = 20;
/// How many earlier texts the user can go back to.
const EARLIER: usize = 10;
const LARGEST_PICTURE: usize = 20 * 1024 * 1024;
const LARGEST_VIDEO: usize = 200 * 1024 * 1024;
/// How often Dost looks for a post that got no answer.
const SEARCHES: u32 = 3;
/// How long the words "make it shorter" still mean the draft.
const FRESH: i64 = 30 * 60 * 1000;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Stage {
    #[default]
    Draft,
    /// The file goes to LinkedIn. Nothing is public yet.
    Sending,
    /// The post itself is on its way.
    Sent,
    Posted,
    /// The post went out, and nobody knows if LinkedIn has it.
    Unsure,
    /// LinkedIn did not take it. Nothing is public.
    Failed,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Post {
    text: String,
    audience: Audience,
    media: Option<Media>,
    /// Texts from before a change, the newest last.
    earlier: Vec<String>,
    stage: Stage,
    /// What went out, for the time in which nobody knows.
    sent: Option<Exact>,
    /// When it went out.
    at: i64,
    problem: String,
    link: String,
}

/// A post that is over. Its file is gone from the folder of Dost.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Past {
    at: i64,
    account: String,
    text: String,
    /// Empty when the user found the post themselves.
    link: String,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    now: Post,
    past: Vec<Past>,
}

pub struct Posts {
    folder: PathBuf,
    tell: Box<dyn Fn(Value)>,
    linkedin: RefCell<Option<Rc<LinkedIn>>>,
    all: RefCell<Saved>,
    /// Stops the upload of the file. After that nothing can stop the post.
    stop: RefCell<Signal>,
    /// When the user or the agent worked on the draft in this run of Dost.
    touched: RefCell<i64>,
}

fn problem(error: std::io::Error) -> Error {
    Error::new(format!("Dost cannot save the draft on this computer: {error}"))
}

fn mark(bytes: &[u8]) -> String {
    let mut hasher = DefaultHasher::new();
    hasher.write(bytes);
    format!("{:016x}-{}", hasher.finish(), bytes.len())
}

/// The first bytes say what a file is. Its name can be wrong.
fn kind(bytes: &[u8]) -> Result<Kind> {
    let kind = match bytes {
        [0xFF, 0xD8, 0xFF, ..] | [0x89, b'P', b'N', b'G', ..] => Kind::Picture,
        _ if bytes.starts_with(b"GIF8") => Kind::Picture,
        _ if bytes.get(4..8) == Some(b"ftyp") => Kind::Video,
        _ => return Err(Error::new("LinkedIn takes a JPEG, PNG or GIF picture, or an MP4 video.")),
    };
    let (most, name) = if kind == Kind::Video { (LARGEST_VIDEO, "video") } else { (LARGEST_PICTURE, "picture") };
    if bytes.len() > most { Err(Error::new(format!("This {name} is larger than {} MB.", most / 1024 / 1024))) } else { Ok(kind) }
}

fn size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 { format!("{:.1} MB", bytes as f64 / 1024.0 / 1024.0) } else { format!("{} KB", bytes.div_ceil(1024)) }
}

impl Exact {
    /// The whole post in words, for the question before it goes out.
    pub fn words(&self) -> String {
        let who = if self.audience == Audience::Everyone { "for everyone" } else { "only for the connections" };
        let file = self
            .media
            .as_ref()
            .map_or_else(String::new, |m| format!(", with the {} \"{}\" ({})", if m.kind == Kind::Video { "video" } else { "picture" }, m.name, size(m.size)));
        format!("As {}, {who}{file}:\n\n{}", self.account.name, self.text)
    }
}

impl Posts {
    pub fn open(folder: &Path, tell: impl Fn(Value) + 'static) -> Rc<Self> {
        let folder = folder.join("post");
        let mut all: Saved = fs::read(folder.join("post.json")).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
        match all.now.stage {
            // Dost ended before the post went out, so that yes is gone and nothing is public.
            Stage::Sending => (all.now.stage, all.now.problem) = (Stage::Failed, "Dost closed before the post went out. Nothing was posted.".into()),
            Stage::Sent => (all.now.stage, all.now.problem) = (Stage::Unsure, "Dost closed before LinkedIn answered.".into()),
            _ => {}
        }
        let posts =
            Self { folder, tell: Box::new(tell), linkedin: RefCell::default(), all: RefCell::new(all), stop: RefCell::default(), touched: RefCell::default() };
        posts.sweep();
        Rc::new(posts)
    }

    /// The account that the user connected, or none. The draft stays, and a yes for the old account counts no more.
    pub fn connect(&self, linkedin: Option<LinkedIn>) {
        self.linkedin.replace(linkedin.map(Rc::new));
        self.show();
    }

    fn show(&self) {
        (self.tell)(self.state());
    }

    pub fn state(&self) -> Value {
        let all = self.all.borrow();
        let now = &all.now;
        let account = self.linkedin.borrow().as_ref().map(|linkedin| linkedin.account.clone());
        json!({
            "stage": now.stage,
            "text": now.text,
            "audience": now.audience,
            "media": now.media,
            "account": account,
            "links": links(&now.text),
            "letters": now.text.chars().count(),
            "most": MOST_LETTERS,
            "canUndo": !now.earlier.is_empty(),
            "problem": now.problem,
            "link": now.link,
            "sent": now.sent.as_ref().map(|sent| json!({ "account": sent.account.name, "at": now.at })),
            "past": all.past.iter().rev().collect::<Vec<_>>(),
        })
    }

    fn save(&self) -> Result<()> {
        fs::create_dir_all(&self.folder).map_err(problem)?;
        let (new, file) = (self.folder.join("post.json.new"), self.folder.join("post.json"));
        let bytes = serde_json::to_vec_pretty(&*self.all.borrow())?;
        let mut options = fs::File::options();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut out = options.open(&new).map_err(problem)?;
        std::io::Write::write_all(&mut out, &bytes).and_then(|()| out.sync_all()).map_err(problem)?;
        drop(out);
        fs::rename(new, file).map_err(problem)
    }

    /// Deletes the files that no draft uses.
    fn sweep(&self) {
        let used = self.all.borrow().now.media.as_ref().map(|media| media.id.clone());
        for file in fs::read_dir(&self.folder).into_iter().flatten().flatten() {
            let name = file.file_name().to_string_lossy().into_owned();
            if name.starts_with("file-") && Some(&name) != used.as_ref() {
                let _ = fs::remove_file(file.path());
            }
        }
    }

    fn changed(&self) -> Result<()> {
        self.touched.replace(now_ms());
        let saved = self.save();
        self.sweep();
        self.show();
        saved
    }

    /// Makes a change possible: after a post there is a new draft, and while one is on its way there is none.
    fn edit(&self) -> Result<()> {
        let mut all = self.all.borrow_mut();
        match all.now.stage {
            Stage::Sending | Stage::Sent => return Err(Error::new("Dost posts this now, so nobody can change it.")),
            Stage::Unsure => {
                return Err(Error::new(
                    "Nobody knows yet if the last post is on LinkedIn. Look at your profile, and then say in the window of Dost if it is there.",
                ));
            }
            Stage::Posted => all.now = Post { audience: all.now.audience, ..Post::default() },
            Stage::Failed | Stage::Draft => (all.now.stage, all.now.problem) = (Stage::Draft, String::new()),
        }
        Ok(())
    }

    pub fn write(&self, text: &str) -> Result<()> {
        self.edit()?;
        {
            let now = &mut self.all.borrow_mut().now;
            let old = std::mem::replace(&mut now.text, text.replace("\r\n", "\n"));
            if !old.trim().is_empty() && old != now.text {
                now.earlier.push(old);
                let extra = now.earlier.len().saturating_sub(EARLIER);
                now.earlier.drain(..extra);
            }
        }
        self.changed()
    }

    /// The user types. Each letter is no version of its own.
    pub fn typed(&self, text: &str) -> Result<()> {
        self.edit()?;
        self.all.borrow_mut().now.text = text.replace("\r\n", "\n");
        self.changed()
    }

    pub fn undo(&self) -> Result<()> {
        self.edit()?;
        {
            let now = &mut self.all.borrow_mut().now;
            if let Some(text) = now.earlier.pop() {
                now.text = text;
            }
        }
        self.changed()
    }

    pub fn choose_audience(&self, audience: Audience) -> Result<()> {
        self.edit()?;
        self.all.borrow_mut().now.audience = audience;
        self.changed()
    }

    /// A file that the user chose. Dost keeps its own copy, so that the approved bytes are the ones that go out.
    pub fn attach(&self, name: &str, bytes: &[u8]) -> Result<()> {
        let kind = kind(bytes)?;
        self.edit()?;
        fs::create_dir_all(&self.folder).map_err(problem)?;
        let id = format!("file-{}", now_ms());
        fs::write(self.folder.join(&id), bytes).map_err(problem)?;
        let name: String = name.chars().filter(|c| !c.is_control()).take(80).collect();
        let name = if name.trim().is_empty() { "File".into() } else { name };
        self.all.borrow_mut().now.media = Some(Media { id, name, kind, size: bytes.len() as u64, mark: mark(bytes) });
        self.changed()
    }

    pub fn detach(&self) -> Result<()> {
        self.edit()?;
        self.all.borrow_mut().now.media = None;
        self.changed()
    }

    /// The bytes of the file, for the preview.
    pub fn file(&self) -> Result<Vec<u8>> {
        let media = self.all.borrow().now.media.clone().ok_or_else(|| Error::new("There is no file."))?;
        let bytes = fs::read(self.folder.join(&media.id)).map_err(|_| Error::new("The file of this draft is gone. Choose it again."))?;
        if mark(&bytes) == media.mark { Ok(bytes) } else { Err(Error::new("The file of this draft changed. Choose it again.")) }
    }

    /// Throws the draft away.
    pub fn clear(&self) -> Result<()> {
        self.edit()?;
        self.all.borrow_mut().now = Post::default();
        self.changed()
    }

    /// The user looked at their profile after a post without an answer.
    pub fn found(&self, there: bool) -> Result<()> {
        if self.all.borrow().now.stage != Stage::Unsure {
            return Ok(());
        }
        if there {
            self.over(String::new());
        } else {
            let now = &mut self.all.borrow_mut().now;
            (now.stage, now.sent, now.problem) = (Stage::Draft, None, String::new());
        }
        self.changed()
    }

    /// Exactly what a post would be now. An error says why nothing can go out.
    pub fn exact(&self) -> Result<Exact> {
        let account = self.linkedin.borrow().as_ref().map(|linkedin| linkedin.account.clone());
        let now = &self.all.borrow().now;
        match now.stage {
            Stage::Draft | Stage::Failed => {}
            Stage::Posted => return Err(Error::new("This draft is on LinkedIn already.")),
            Stage::Sending | Stage::Sent => return Err(Error::new("Dost posts this now.")),
            Stage::Unsure => {
                return Err(Error::new(
                    "Nobody knows if this post is on LinkedIn, so Dost does not send it again. Look at your profile, and then say in the window of Dost if it is there.",
                ));
            }
        }
        let text = now.text.trim().to_owned();
        if text.is_empty() {
            return Err(Error::new("The draft is empty."));
        }
        let letters = text.chars().count();
        if letters > MOST_LETTERS {
            return Err(Error::new(format!("The post has {letters} letters, and LinkedIn takes {MOST_LETTERS}.")));
        }
        let account = account.ok_or_else(|| {
            Error::new("No LinkedIn account is connected, so Dost cannot post. The user can copy the text, or connect the account in Settings under \"What Dost can do\".")
        })?;
        Ok(Exact { account, audience: now.audience, text, media: now.media.clone() })
    }

    /// Stops a post whose file still goes up.
    pub fn cancel(&self) {
        self.stop.borrow().cancel();
    }

    /// Posts exactly what the user saw. This is the only way out, and it uses up the yes.
    /// The work goes on when the caller goes away, because a post without its answer is the worst case. `stop` counts until the post itself goes out.
    pub async fn publish(self: &Rc<Self>, seen: &Exact, stop: &Signal) -> Result<String> {
        if self.exact()? != *seen {
            return Err(Error::new("The post changed after you saw it, so nothing was posted. Look at it again."));
        }
        let linkedin = self.linkedin.borrow().clone().ok_or_else(|| Error::new("No LinkedIn account is connected."))?;
        self.stage(Stage::Sending, "");
        self.all.borrow_mut().now.sent = Some(seen.clone());
        if let Err(error) = self.save() {
            self.stage(Stage::Failed, "Dost cannot save on this computer. Nothing was posted.");
            return Err(error);
        }
        self.show();
        let stop = stop.child_token();
        self.stop.replace(stop.clone());
        let (done, answer) = oneshot::channel();
        let (posts, seen) = (self.clone(), seen.clone());
        spawn_local(async move {
            let _ = done.send(posts.send(&linkedin, &seen, &stop).await);
        });
        answer.await.map_err(|_| Error::Aborted)?
    }

    fn stage(&self, stage: Stage, problem: &str) {
        let now = &mut self.all.borrow_mut().now;
        now.stage = stage;
        problem.clone_into(&mut now.problem);
    }

    /// Nothing is public.
    fn failed(&self, why: &Error) -> Error {
        let why = if *why == Error::Aborted { "You stopped it".into() } else { why.to_string() };
        let why = format!("{} Nothing was posted.", if why.ends_with('.') { why } else { why + "." });
        self.stage(Stage::Failed, &why);
        let _ = self.changed();
        Error::new(why)
    }

    /// The post is on LinkedIn. `link` is empty when the user found it.
    fn over(&self, link: String) {
        let all = &mut *self.all.borrow_mut();
        let sent = all.now.sent.take();
        all.past.push(Past {
            at: if all.now.at == 0 { now_ms() } else { all.now.at },
            account: sent.as_ref().map(|sent| sent.account.name.clone()).unwrap_or_default(),
            text: sent.map_or_else(|| all.now.text.clone(), |sent| sent.text),
            link: link.clone(),
        });
        let extra = all.past.len().saturating_sub(KEEP);
        all.past.drain(..extra);
        all.now = Post { audience: all.now.audience, stage: Stage::Posted, link, ..Post::default() };
    }

    async fn send(&self, linkedin: &LinkedIn, exact: &Exact, stop: &Signal) -> Result<String> {
        let prepare = async {
            // The token can belong to somebody else now.
            let who = linkedin.who().await?;
            if who.id != exact.account.id {
                return Err(Error::new(format!("This token belongs to {} and not to {}. Connect LinkedIn again in Settings.", who.name, exact.account.name)));
            }
            match &exact.media {
                Some(media) => Ok(Some(linkedin.upload(media.kind, self.file()?).await?)),
                None => Ok(None),
            }
        };
        let media = match until(stop, prepare).await {
            Ok(media) => media,
            Err(error) => return Err(self.failed(&error)),
        };
        let since = now_ms();
        self.all.borrow_mut().now.at = since;
        self.stage(Stage::Sent, "");
        // Without this on the disk, a crash could make a second post of the same yes.
        if let Err(error) = self.save() {
            return Err(self.failed(&error));
        }
        self.show();
        let mut outcome = linkedin.publish(exact, media.as_deref()).await;
        if let Outcome::Unsure(_) = outcome {
            for n in 1..=SEARCHES {
                sleep(linkedin.pause() * n).await;
                match linkedin.find(exact, since).await {
                    Ok(Some(urn)) => {
                        outcome = Outcome::Posted(urn);
                        break;
                    }
                    Ok(None) => {}
                    Err(_) => break, // This token may not look.
                }
            }
        }
        match outcome {
            Outcome::Posted(urn) => {
                let link = link(&urn).unwrap_or_default();
                self.over(link.clone());
                let _ = self.changed();
                Ok(link)
            }
            Outcome::Refused(why) => Err(self.failed(&Error::new(why))),
            Outcome::Unsure(why) => {
                let why = format!("{why} Nobody knows if the post is on LinkedIn. Look at your profile before you post it again.");
                self.stage(Stage::Unsure, &why);
                let _ = self.changed();
                Err(Error::new(why))
            }
        }
    }

    /// The draft in words, for the model.
    fn about(&self) -> String {
        let account = self.linkedin.borrow().as_ref().map(|linkedin| linkedin.account.name.clone());
        let all = self.all.borrow();
        let now = &all.now;
        let mut lines = vec![match &account {
            Some(name) => format!("Account: {name}."),
            None => {
                "No LinkedIn account is connected, so Dost cannot post. The user can copy the text from the window, or connect the account in the settings."
                    .into()
            }
        }];
        lines.push(format!("Audience: {}.", if now.audience == Audience::Everyone { "everyone" } else { "only the connections" }));
        if let Some(media) = &now.media {
            lines.push(format!("File: {} ({}).", media.name, size(media.size)));
        }
        if !now.problem.is_empty() {
            lines.push(format!("State: {}", now.problem));
        }
        lines.push(if now.text.is_empty() { "The draft is empty.".into() } else { format!("Text of the draft:\n{}", now.text) });
        lines.join("\n")
    }

    /// Do these words need the tools for posts? "Make it shorter" does, when the draft is from a moment ago.
    pub fn fits(&self, said: &str) -> bool {
        // "LinkedIn" as Saaras writes it in the scripts of India.
        const NAMES: [&str; 12] = ["linkedin", "linked in", "linked-in", "लिंक्ड", "लिंकड", "লিঙ্কড", "লিংকড", "லிங்க்ட்", "లింక్డ్", "ಲಿಂಕ್ಡ್", "ലിങ്ക്ഡ്", "લિંક્ડ"];
        NAMES.iter().any(|name| said.contains(name)) || now_ms() - *self.touched.borrow() < FRESH
    }
}

/// The tools for the agent. `open` shows the draft in the window of Dost.
pub fn post_tools(posts: &Rc<Posts>, open: impl Fn() + 'static) -> [Tool; 2] {
    let (draft, publish, facts, fits, fits_too) = (posts.clone(), posts.clone(), posts.clone(), posts.clone(), posts.clone());
    let shown: Rc<RefCell<Option<Exact>>> = Rc::default();
    let asked = shown.clone();
    let open = Rc::new(open);
    [
        Tool::new(
            "linkedin_draft",
            "Write the draft of a LinkedIn post, or change it. It opens in the window of Dost, and nothing goes to LinkedIn. Use this for a LinkedIn post, and not the website. \
             Without text it gives you the draft that is there: do that first for a change, and then send the whole new text. \
             Write only what the user told you or what a tool showed you: no number, name, result or quote of your own. Plain text, no markdown.",
            json!({
                "text": { "type": "string", "description": "The whole post, in the words of the user's language." },
                "audience": { "type": "string", "enum": ["everyone", "connections"], "description": "Only when the user said who may see it." },
                "file": { "type": "boolean", "description": "true when the user wants a picture or a video in the post. The user chooses it in the window." },
            }),
            &[],
            move |args: Args| {
                let (posts, open) = (draft.clone(), open.clone());
                async move {
                    let words = text(&args, "text");
                    let audience = match text(&args, "audience").as_str() {
                        "everyone" => Some(Audience::Everyone),
                        "connections" => Some(Audience::Connections),
                        _ => None,
                    };
                    let writes = !words.trim().is_empty();
                    if !writes && audience.is_none() {
                        return Ok(Output::text(posts.about()));
                    }
                    if writes {
                        posts.write(words.trim())?;
                    }
                    if let Some(audience) = audience {
                        posts.choose_audience(audience)?;
                    }
                    open();
                    let file = if yes(&args, "file") && posts.all.borrow().now.media.is_none() {
                        "\nThe file is not there yet: ask the user to choose it in the window, with \"Add a picture or video\"."
                    } else {
                        ""
                    };
                    Ok(Output::text(format!(
                        "The draft is in the window of Dost, and the user can read and change it there. NOTHING is on LinkedIn.\n{}{file}\n\
                         Say in one or two short sentences that the draft is ready and that nothing is posted. Do not read the whole draft aloud.",
                        posts.about()
                    )))
                }
            },
        )
        .about(move |said| fits.fits(said)),
        Tool::new(
            "linkedin_post",
            "Post the draft on LinkedIn, exactly as it is. Only when the user asks to post or publish it now, and never when they want only a draft. Dost shows them the whole post and asks.",
            json!({}),
            &[],
            move |_| {
                let (posts, shown) = (publish.clone(), shown.clone());
                async move {
                    let Some(exact) = shown.take() else { return Err(Error::new("The user has not seen this post yet. Nothing was posted.")) };
                    // A stop drops this work. The upload ends then, and a post that is already on its way still gets its answer.
                    let stop = Signal::new();
                    let _drop = stop.clone().drop_guard();
                    let link = posts.publish(&exact, &stop).await?;
                    Ok(Output::text(format!("LinkedIn took the post and gave this address: {link}. It is in the window of Dost too. Say in one short sentence that it is posted, without the address.")))
                }
            },
        )
        .always_ask(move |_| {
            let now = facts.exact();
            asked.replace(now.as_ref().ok().cloned());
            std::future::ready(now.map(|exact| Some(Facts { action: exact.words(), app: "LinkedIn".into(), place: "LinkedIn".into() })))
        })
        .asks("post this on")
        .about(move |said| fits_too.fits(said)),
    ]
}
