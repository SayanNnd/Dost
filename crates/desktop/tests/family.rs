//! The voice of a family member from the recording to the end, with an imitation of Sarvam. No voice without the sentence, and none that Dost forgets there.
use std::fs;

use dost_core::settings::Settings;
use dost_desktop::family::Family;
use dost_testkit::sarvam::Mock;
use serde_json::json;

fn settings(mock: &Mock) -> Settings {
    Settings { api_key: "test-key".into(), api_base: mock.url.clone(), ..Settings::default() }
}

/// Twelve seconds from the microphone.
fn sound() -> Vec<u8> {
    vec![1; 12 * 32_000]
}

/// Somebody reads the sentence, and Saaras hears it.
async fn enrol(family: &Family, mock: &Mock) -> dost_core::Result<()> {
    mock.state().heard = family.ask("hi-IN")?;
    family.enrol(&settings(mock), &sound()).await
}

#[tokio::test]
async fn a_voice_needs_the_spoken_sentence_and_waits_for_the_user_to_turn_it_on() {
    let (folder, mock) = (tempfile::tempdir().unwrap(), Mock::start().await);
    let family = Family::open(folder.path());
    let settings = settings(&mock);
    let refused = family.enrol(&settings, &sound()).await.unwrap_err();
    assert!(refused.to_string().contains("Show the sentence first"));
    for heard in ["", "Namaste, main theek hoon. Kal milte hain."] {
        family.ask("hi-IN").unwrap();
        mock.state().heard = heard.into();
        assert!(family.enrol(&settings, &sound()).await.unwrap_err().to_string().contains("did not hear the whole sentence"));
    }
    // One recording belongs to one sentence.
    assert!(family.enrol(&settings, &sound()).await.is_err());
    assert!(mock.state().uploads.is_empty() && mock.state().voices.is_empty(), "no voice was made");

    enrol(&family, &mock).await.unwrap();
    assert_eq!(mock.state().voices.len(), 1);
    assert_eq!(family.state(&settings), json!({ "there": true, "on": false, "otherKey": false, "leaving": 0 }));
    assert_eq!(family.in_use(&settings), "");
    family.turn(true).unwrap();
    let id = family.in_use(&settings);
    assert_eq!(id, mock.state().voices[0].0);
    assert!(enrol(&family, &mock).await.is_err(), "one voice at a time");

    // Sarvam gets a name that says nothing, and the file has no sentence and no key.
    let (kind, form) = mock.state().uploads[0].clone();
    let form = String::from_utf8_lossy(&form).into_owned();
    assert!(kind.starts_with("multipart/form-data") && form.contains("audio/wav") && form.contains("RIFF") && !form.contains("यह"));
    let name = mock.state().voices[0].1.clone();
    assert!(name.starts_with("dost-") && name.len() == 41, "{name}");
    let files: Vec<_> = fs::read_dir(folder.path()).unwrap().map(|file| file.unwrap().file_name()).collect();
    assert_eq!(files, ["family.json"], "no recording on the disk");
    assert!(!fs::read_to_string(folder.path().join("family.json")).unwrap().contains("test-key"));

    // The next start knows it. Another key does not get it.
    let family = Family::open(folder.path());
    assert_eq!(family.in_use(&settings), id);
    let other = Settings { api_key: "other".into(), ..settings };
    assert_eq!((family.in_use(&other).as_str(), &family.state(&other)["otherKey"]), ("", &json!(true)));
}

#[tokio::test]
async fn a_voice_goes_away_at_once_here_and_stays_on_the_list_until_sarvam_confirms() {
    let (folder, mock) = (tempfile::tempdir().unwrap(), Mock::start().await);
    let settings = settings(&mock);
    let family = Family::open(folder.path());
    enrol(&family, &mock).await.unwrap();
    family.turn(true).unwrap();
    mock.state().voice_stays = true;
    family.take_away().unwrap();
    assert!(family.in_use(&settings).is_empty() && family.voice(&settings).is_none(), "before Sarvam knows it");
    family.clean(&settings).await;
    assert_eq!(family.state(&settings), json!({ "there": false, "on": false, "otherKey": false, "leaving": 1 }));

    // With another key Dost does not ask, because "not found" would say nothing there.
    let family = Family::open(folder.path());
    mock.state().voice_stays = false;
    family.clean(&Settings { api_key: "other".into(), ..settings.clone() }).await;
    assert_eq!((family.state(&settings)["leaving"].as_u64(), mock.state().voices.len()), (Some(1), 1));
    family.clean(&settings).await;
    assert_eq!((family.state(&settings)["leaving"].as_u64(), mock.state().voices.len()), (Some(0), 0));

    // Somebody deleted it in the workspace of Sarvam: that is gone too.
    enrol(&family, &mock).await.unwrap();
    mock.state().voices.clear();
    family.take_away().unwrap();
    family.clean(&settings).await;
    assert_eq!(family.state(&settings)["leaving"], 0);
}

#[tokio::test]
async fn a_voice_whose_answer_got_lost_goes_away_at_the_next_start() {
    let (folder, mock) = (tempfile::tempdir().unwrap(), Mock::start().await);
    // Dost ended in the middle of the request. The name was on the disk before that.
    let family = Family::open(folder.path());
    enrol(&family, &mock).await.unwrap();
    let mut saved: serde_json::Value = serde_json::from_slice(&fs::read(folder.path().join("family.json")).unwrap()).unwrap();
    let mut lost = saved["voice"].take();
    lost["id"] = "".into();
    saved["gone"] = json!([lost]);
    fs::write(folder.path().join("family.json"), saved.to_string()).unwrap();
    mock.state().voices.push(("svc-9".into(), "somebody else".into()));

    let family = Family::open(folder.path());
    family.clean(&settings(&mock)).await;
    assert_eq!(mock.state().voices, [("svc-9".to_owned(), "somebody else".to_owned())], "only the voice of Dost");
}
