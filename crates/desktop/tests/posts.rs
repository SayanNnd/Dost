//! LinkedIn drafts with an imitation of LinkedIn. No test talks to the real one.
use std::{path::Path, rc::Rc, time::Duration};

use dost_core::{
    Signal,
    agent::{
        safety::{Answer as Said, Confirm, Decide, Reply, SafetyGate},
        tool::{Args, Tool},
    },
};
use dost_desktop::{
    linkedin::{Account, LinkedIn},
    posts::{Posts, post_tools},
    store::ConnectionStore,
};
use dost_testkit::linkedin::{Answer, Mock, TOKEN};
use serde_json::{Value, json};
use tokio::task::LocalSet;

const TEXT: &str = "Aaj humne Dost ka demo diya. (v1) https://dost.example/demo #Dost";

fn asha() -> Account {
    Account { id: "asha1".into(), name: "Asha Rao".into() }
}

fn connect(posts: &Posts, mock: &Mock) {
    let linkedin = LinkedIn::new(&mock.url, TOKEN.into(), asha());
    linkedin.hurry(Duration::from_secs(5), Duration::from_millis(10));
    posts.connect(Some(linkedin));
}

fn open(folder: &Path, mock: &Mock) -> Rc<Posts> {
    let posts = Posts::open(folder, |_| {});
    connect(&posts, mock);
    posts
}

fn png(length: usize) -> Vec<u8> {
    [&[0x89, b'P', b'N', b'G'][..], &vec![7; length]].concat()
}

fn mp4(length: usize) -> Vec<u8> {
    [&[0, 0, 0, 24][..], b"ftypisom", &vec![9; length]].concat()
}

#[tokio::test]
async fn a_draft_goes_nowhere_until_the_user_says_yes_to_exactly_it() {
    let (folder, mock) = (tempfile::tempdir().unwrap(), Mock::start().await);
    let work = async {
        let posts = open(folder.path(), &mock);
        posts.write(TEXT).unwrap();
        posts.attach("demo.png", &png(100)).unwrap();
        assert_eq!(posts.state()["links"], json!(["https://dost.example/demo"]));
        assert!(mock.state().calls.is_empty(), "a draft needs no request");
        let seen = posts.exact().unwrap();
        assert!(seen.words().starts_with("As Asha Rao, for everyone, with the picture \"demo.png\" (1 KB):\n\nAaj humne"), "{}", seen.words());

        // Every change after the look makes the yes worthless.
        for change in 0..4 {
            match change {
                0 => posts.typed(&format!("{TEXT}!")).unwrap(),
                1 => posts.choose_audience(dost_desktop::linkedin::Audience::Connections).unwrap(),
                2 => posts.attach("demo.png", &png(101)).unwrap(),
                _ => posts.detach().unwrap(),
            }
            let error = posts.publish(&seen, &Signal::new()).await.unwrap_err();
            assert!(error.to_string().contains("changed after you saw it"), "{error}");
        }
        assert_eq!(mock.attempts(), 0);

        posts.write(TEXT).unwrap();
        let link = posts.publish(&posts.exact().unwrap(), &Signal::new()).await.unwrap();
        assert_eq!(link, "https://www.linkedin.com/feed/update/urn:li:share:7000/");
        let post = mock.state().posts[0].clone();
        assert_eq!(post["commentary"], "Aaj humne Dost ka demo diya. \\(v1\\) https://dost.example/demo #Dost");
        assert_eq!((post["visibility"].as_str(), post["author"].as_str()), (Some("CONNECTIONS"), Some("urn:li:person:asha1")));
        let state = posts.state();
        assert_eq!((state["stage"].as_str(), state["link"].as_str(), state["past"][0]["text"].as_str()), (Some("posted"), Some(link.as_str()), Some(TEXT)));
        // The same yes cannot make a second post.
        assert!(posts.publish(&seen, &Signal::new()).await.is_err());
        assert_eq!(mock.attempts(), 1);
    };
    LocalSet::new().run_until(work).await;
}

#[tokio::test]
async fn a_picture_and_a_long_video_arrive_whole() {
    let (folder, mock) = (tempfile::tempdir().unwrap(), Mock::start().await);
    let work = async {
        let posts = open(folder.path(), &mock);
        posts.write(TEXT).unwrap();
        posts.attach("a.png", &png(5000)).unwrap();
        posts.publish(&posts.exact().unwrap(), &Signal::new()).await.unwrap();
        assert_eq!(mock.state().posts[0]["content"]["media"]["id"], "urn:li:image:C1");
        assert_eq!(mock.state().files.concat(), png(5000));

        {
            let mut state = mock.state();
            state.files.clear();
            state.processing = 2;
        }
        let video = mp4(9_000_000);
        posts.write("The clip").unwrap();
        posts.attach("clip.mp4", &video).unwrap();
        posts.publish(&posts.exact().unwrap(), &Signal::new()).await.unwrap();
        let files = std::mem::take(&mut mock.state().files);
        assert_eq!((files.len(), files.concat() == video), (3, true));
        assert_eq!(mock.state().posts[1]["content"]["media"]["id"], "urn:li:video:V1");
        // Its own copy is gone after the post.
        assert_eq!(std::fs::read_dir(folder.path().join("post")).unwrap().count(), 1);

        posts.write("Next").unwrap();
        for (wrong, why) in [(&b"%PDF-1.7 a paper"[..], "JPEG"), (b"", "JPEG"), (&png(21 * 1024 * 1024), "20 MB")] {
            assert!(posts.attach("x", wrong).unwrap_err().to_string().contains(why));
        }
    };
    LocalSet::new().run_until(work).await;
}

#[tokio::test]
async fn a_file_that_does_not_arrive_and_a_token_of_somebody_else_post_nothing() {
    let (folder, mock) = (tempfile::tempdir().unwrap(), Mock::start().await);
    let work = async {
        let posts = open(folder.path(), &mock);
        posts.write(TEXT).unwrap();
        posts.attach("a.png", &png(10)).unwrap();
        mock.state().refuse_file = true;
        let error = posts.publish(&posts.exact().unwrap(), &Signal::new()).await.unwrap_err().to_string();
        assert!(error.contains("did not take the file") && error.ends_with("Nothing was posted."), "{error}");
        assert_eq!(posts.state()["stage"], "failed");

        // Somebody changes the file behind the back of Dost.
        mock.state().refuse_file = false;
        let file = posts.exact().unwrap().media.unwrap().id;
        std::fs::write(folder.path().join("post").join(file), png(11)).unwrap();
        let error = posts.publish(&posts.exact().unwrap(), &Signal::new()).await.unwrap_err().to_string();
        assert!(error.contains("file of this draft changed"), "{error}");
        posts.detach().unwrap();

        mock.state().member = ("ravi2".into(), "Ravi".into());
        let error = posts.publish(&posts.exact().unwrap(), &Signal::new()).await.unwrap_err().to_string();
        assert!(error.contains("belongs to Ravi and not to Asha Rao"), "{error}");
        assert_eq!((mock.attempts(), mock.state().posts.len()), (0, 0));
        // The text is still there for the next try.
        assert_eq!(posts.state()["text"], TEXT);
    };
    LocalSet::new().run_until(work).await;
}

#[tokio::test]
async fn without_an_answer_nobody_says_done_and_nobody_posts_two_times() {
    let work = async {
        for (answer, may_look, public) in
            [(Answer::LostAfterPost, false, 1), (Answer::LostBeforePost, false, 0), (Answer::WithoutNumber, false, 1), (Answer::ServerError, true, 0)]
        {
            let (folder, mock) = (tempfile::tempdir().unwrap(), Mock::start().await);
            let posts = open(folder.path(), &mock);
            posts.write(TEXT).unwrap();
            let seen = posts.exact().unwrap();
            {
                let mut state = mock.state();
                (state.answer, state.may_look) = (answer, may_look);
            }
            let error = posts.publish(&seen, &Signal::new()).await.unwrap_err().to_string();
            assert!(error.contains("Nobody knows if the post is on LinkedIn"), "{answer:?}: {error}");
            assert_eq!((posts.state()["stage"].as_str(), mock.attempts(), mock.state().posts.len()), (Some("unsure"), 1, public), "{answer:?}");

            // The network works again, and Dost still does not post, change or forget it. Also not after a new start.
            mock.state().answer = Answer::Good;
            drop(posts);
            let posts = open(folder.path(), &mock);
            assert!(posts.publish(&seen, &Signal::new()).await.is_err());
            assert!(posts.exact().unwrap_err().to_string().contains("Look at your profile"));
            assert!(posts.write("Another one").is_err() && posts.clear().is_err());
            assert_eq!(mock.attempts(), 1);

            // The user looked. Only when it is not there, the draft can go out, with a new yes.
            posts.found(public == 1).unwrap();
            let state = posts.state();
            if public == 1 {
                assert_eq!((state["stage"].as_str(), state["link"].as_str(), state["past"][0]["text"].as_str()), (Some("posted"), Some(""), Some(TEXT)));
                assert!(posts.exact().is_err());
            } else {
                assert_eq!((state["stage"].as_str(), state["text"].as_str()), (Some("draft"), Some(TEXT)));
                posts.publish(&posts.exact().unwrap(), &Signal::new()).await.unwrap();
                assert_eq!((mock.attempts(), mock.state().posts.len()), (2, 1));
            }
        }
    };
    LocalSet::new().run_until(work).await;
}

#[tokio::test]
async fn dost_finds_a_post_without_an_answer_when_the_token_may_look() {
    let (folder, mock) = (tempfile::tempdir().unwrap(), Mock::start().await);
    let work = async {
        let posts = open(folder.path(), &mock);
        posts.write(TEXT).unwrap();
        {
            let mut state = mock.state();
            (state.answer, state.may_look) = (Answer::LostAfterPost, true);
            // An older post with the same words is another one.
            state.posts.push(
                json!({ "id": "urn:li:share:1", "commentary": "Aaj humne Dost ka demo diya. \\(v1\\) https://dost.example/demo #Dost", "createdAt": 1000 }),
            );
        }
        let link = posts.publish(&posts.exact().unwrap(), &Signal::new()).await.unwrap();
        assert!(link.contains("urn:li:share:7001"), "{link}");
        assert_eq!(mock.attempts(), 1);
    };
    LocalSet::new().run_until(work).await;
}

#[tokio::test]
async fn a_clear_refusal_needs_a_new_yes_and_a_stop_ends_the_upload() {
    let (folder, mock) = (tempfile::tempdir().unwrap(), Mock::start().await);
    let work = async {
        let posts = open(folder.path(), &mock);
        posts.write(TEXT).unwrap();
        for (status, why) in [(429, "no more requests"), (403, "w_member_social"), (401, "Connect LinkedIn again"), (422, "422: Not now")] {
            mock.state().answer = Answer::Refused(status);
            let error = posts.publish(&posts.exact().unwrap(), &Signal::new()).await.unwrap_err().to_string();
            assert!(error.contains(why) && error.ends_with("Nothing was posted."), "{error}");
        }
        // A server that is not there got nothing, so that is clear too.
        let away = LinkedIn::new("http://127.0.0.1:9", TOKEN.into(), asha());
        posts.connect(Some(away));
        let error = posts.publish(&posts.exact().unwrap(), &Signal::new()).await.unwrap_err().to_string();
        assert!(error.contains("cannot reach LinkedIn"), "{error}");
        connect(&posts, &mock);

        mock.state().answer = Answer::Good;
        mock.state().slow_file = 3_000;
        posts.attach("a.png", &png(10)).unwrap();
        let (stop, seen) = (Signal::new(), posts.exact().unwrap());
        let (result, ()) = tokio::join!(posts.publish(&seen, &stop), async {
            tokio::time::sleep(Duration::from_millis(300)).await;
            assert_eq!(posts.state()["stage"], "sending");
            assert!(posts.write("New words").is_err());
            stop.cancel();
        });
        assert_eq!(result.unwrap_err().to_string(), "You stopped it. Nothing was posted.");
        assert_eq!((mock.attempts(), mock.state().posts.len()), (4, 0));
    };
    LocalSet::new().run_until(work).await;
}

#[tokio::test]
async fn a_crash_never_leaves_a_post_that_can_go_out_again() {
    let (folder, mock) = (tempfile::tempdir().unwrap(), Mock::start().await);
    let work = async {
        let posts = open(folder.path(), &mock);
        posts.write(TEXT).unwrap();
        let seen = posts.exact().unwrap();
        let file = folder.path().join("post/post.json");
        let mut saved: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        for (stage, after, problem) in [("sending", "failed", "Nothing was posted"), ("sent", "unsure", "closed before LinkedIn answered")] {
            saved["now"]["stage"] = stage.into();
            saved["now"]["sent"] = json!(seen);
            std::fs::write(&file, saved.to_string()).unwrap();
            let state = open(folder.path(), &mock).state();
            assert_eq!(state["stage"], after);
            assert!(state["problem"].as_str().unwrap().contains(problem), "{state}");
        }
        assert_eq!(mock.attempts(), 0);
    };
    LocalSet::new().run_until(work).await;
}

#[tokio::test]
async fn earlier_words_come_back_and_a_draft_works_without_an_account() {
    let folder = tempfile::tempdir().unwrap();
    let posts = Posts::open(folder.path(), |_| {});
    posts.write("One").unwrap();
    posts.write("Two").unwrap();
    posts.typed("Two!").unwrap();
    posts.undo().unwrap();
    assert_eq!((posts.state()["text"].as_str(), posts.state()["canUndo"].as_bool()), (Some("One"), Some(false)));
    assert!(posts.exact().unwrap_err().to_string().contains("No LinkedIn account is connected"));
    posts.write(&"a".repeat(3001)).unwrap();
    assert!(posts.exact().unwrap_err().to_string().contains("3001 letters"));
    posts.typed(" ").unwrap();
    assert!(posts.exact().unwrap_err().to_string().contains("empty"));
}

#[tokio::test]
async fn the_token_is_with_the_other_connections_and_neither_loses_the_other() {
    let folder = tempfile::tempdir().unwrap();
    let store = ConnectionStore::new(folder.path(), None);
    let github = dost_desktop::store::GithubAccount { repo: "asha/shop".into(), account: "asha".into(), token: "github_pat_test".into() };
    store.connect_github(&github).await.unwrap();
    store.connect_linkedin(&asha(), TOKEN).await.unwrap();
    assert_eq!(store.linkedin().await.unwrap(), (asha(), TOKEN.to_owned()));
    store.disconnect_github().await.unwrap();
    assert!(store.github().await.is_none() && store.linkedin().await.is_some());
    store.disconnect_linkedin().await.unwrap();
    assert!(!folder.path().join("connections.json").exists());
}

/// A user with an answer for each question.
struct User {
    says: Said,
    asked: std::cell::RefCell<Vec<String>>,
    /// What happens while the user thinks.
    meanwhile: Box<dyn Fn()>,
}

impl Confirm for User {
    fn confirm(&self, _: String) -> dost_core::LocalBoxFuture<'_, dost_core::Result<Reply>> {
        panic!("a post always shows its exact words")
    }
    fn confirm_exact(&self, sentence: String, exact: String) -> dost_core::LocalBoxFuture<'_, dost_core::Result<Reply>> {
        self.asked.borrow_mut().push(format!("{sentence}\n{exact}"));
        (self.meanwhile)();
        Box::pin(async { Ok(self.says.into()) })
    }
    fn request(&self) -> String {
        "Write a LinkedIn update".into()
    }
}

struct NoPrism;
impl Decide for NoPrism {
    fn decide(&self, _: Value, _: Value) -> dost_core::LocalBoxFuture<'_, dost_core::Result<Value>> {
        panic!("no model decides about a post")
    }
}

async fn use_tool(tool: &Tool, user: &User, args: Value) -> Result<String, String> {
    use dost_core::agent::run::{Gate, Verdict};
    let args: Args = serde_json::from_value(args).unwrap();
    let gate = SafetyGate::new(&NoPrism, user);
    match gate.check(tool, &args).await.map_err(|e| e.to_string())? {
        Verdict::Go => tool.run(args).await.map(|out| out.text).map_err(|e| e.to_string()),
        Verdict::Refused(why) | Verdict::Look(why) | Verdict::Answered(why) => Err(why),
    }
}

#[tokio::test]
async fn the_agent_writes_a_draft_and_posts_only_after_a_yes_to_the_whole_text() {
    let (folder, mock) = (tempfile::tempdir().unwrap(), Mock::start().await);
    let work = async {
        let posts = open(folder.path(), &mock);
        let opened = Rc::new(std::cell::Cell::new(0));
        let count = opened.clone();
        let [draft, publish] = post_tools(&posts, move || count.set(count.get() + 1));
        let user = |says, meanwhile: Box<dyn Fn()>| User { says, asked: Default::default(), meanwhile };
        assert!(!draft.fits("open notepad") && draft.fits("write a linkedin update") && publish.fits("लिंक्डइन पर पोस्ट करो"));

        let nobody = user(Said::No, Box::new(|| {}));
        let answer = use_tool(&draft, &nobody, json!({ "text": TEXT, "file": true })).await.unwrap();
        assert!(answer.contains("NOTHING is on LinkedIn") && answer.contains("ask the user to choose it"), "{answer}");
        assert_eq!((opened.get(), nobody.asked.borrow().len(), mock.attempts()), (1, 0, 0));
        // "Make it shorter" does not say LinkedIn, and the draft is from a moment ago.
        assert!(draft.fits("make it shorter"));
        assert!(use_tool(&draft, &nobody, json!({})).await.unwrap().ends_with(TEXT));

        // "Nahi" at the last question.
        let error = use_tool(&publish, &nobody, json!({})).await.unwrap_err();
        assert!(error.contains("said no"), "{error}");
        assert!(nobody.asked.borrow()[0].starts_with("I am about to post this on LinkedIn. Should I go ahead?\nAs Asha Rao, for everyone:\n\nAaj humne"));

        // The text changes in the window while the question is open.
        let late = posts.clone();
        let quick = user(Said::Yes, Box::new(move || late.typed("Something else").unwrap()));
        let error = use_tool(&publish, &quick, json!({})).await.unwrap_err();
        assert!(error.starts_with("Not done yet."), "{error}");
        assert_eq!(mock.attempts(), 0);

        let sure = user(Said::Yes, Box::new(|| {}));
        assert!(use_tool(&publish, &sure, json!({})).await.unwrap().contains("urn:li:share:7000"));
        assert_eq!(mock.state().posts[0]["commentary"], "Something else");
        assert!(use_tool(&publish, &sure, json!({})).await.unwrap_err().contains("on LinkedIn already"));
        assert_eq!(mock.attempts(), 1);
    };
    LocalSet::new().run_until(work).await;
}
