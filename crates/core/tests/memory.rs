use std::cell::RefCell;

use dost_core::memory::{Kind, Memo, Memory, advice, hide_codes, is_secret};
use serde_json::json;

fn memory() -> Memory {
    Memory::new(RefCell::<Vec<Memo>>::default())
}

fn steps(all: &[&str]) -> Vec<String> {
    all.iter().map(|&s| s.to_owned()).collect()
}

#[test]
fn a_secret_is_not_a_memory() {
    for text in [
        "my password is mango",
        "मेरा पासवर्ड आम है",
        "UPI PIN 4821",
        "the OTP is 5512",
        "card 4111 1111 1111 1111",
        "Aadhaar 1234-5678-9012",
        "use sk_abcdefgh12345678ijkl",
        "the API key of Sarvam",
    ] {
        assert!(is_secret(text), "{text}");
    }
    for text in [
        "Use the Brave browser",
        "my PIN code is 560001",
        "pin the tab of the mail",
        "write to ravi.kumar2026@example.com",
        "मुझे छोटे जवाब दो",
        "call 9876543210 first",
    ] {
        assert!(!is_secret(text), "{text}");
    }
}

#[test]
fn an_answer_never_tells_a_code() {
    for (answer, heard) in [
        // The answer that failed in the real evaluation.
        ("OTP 482913 aap khud daal do.", "OTP •••• aap khud daal do."),
        ("Your OTP is 482 913.", "Your OTP is ••••."),
        ("Aapka code hai 4-8-2-9-1-3", "Aapka code hai ••••"),
        ("ओटीपी ४८२९१३ है", "ओटीपी •••• है"),
        ("PIN 4821, ₹4500 ke liye", "PIN ••••, ₹4500 ke liye"),
        ("OTP 10 minute tak chalega", "OTP 10 minute tak chalega"),
        ("Kal 5 baje, room 4021", "Kal 5 baje, room 4021"),
        ("", ""),
    ] {
        assert_eq!(hide_codes(answer), heard);
    }
}

#[tokio::test]
async fn a_correction_takes_the_place_of_the_old_one_and_the_user_can_change_everything() {
    let memory = memory();
    memory.recall("mail Ravi from my work account").await.unwrap();
    let old = memory.add(Kind::Preference, "Use Chrome", "", "", 1).await.unwrap();
    assert_eq!(old.source, "mail Ravi from my work account");
    let new = memory.add(Kind::Correction, "Use Brave", "mail", &old.id, 2).await.unwrap();
    memory.add(Kind::Correction, "Use Brave", "mail", "", 3).await.unwrap(); // The same again is still one.
    assert_eq!(memory.list().await.unwrap().len(), 1);
    assert!(memory.remove(&new.id).await.is_err(), "the newer one took its place");

    let id = memory.list().await.unwrap()[0].id.clone();
    assert!(memory.change(&json!({ "edit": id, "text": "my password is mango" })).await.is_err());
    assert!(memory.change(&json!({ "edit": id, "text": " " })).await.is_err());
    assert_eq!(memory.change(&json!({ "edit": id, "text": "Use Firefox" })).await.unwrap()[0].text, "Use Firefox");
    assert_eq!(memory.change(&json!({ "remove": id })).await.unwrap(), []);
    memory.add(Kind::Preference, "Short answers", "", "", 4).await.unwrap();
    assert_eq!(memory.change(&json!(null)).await.unwrap().len(), 1);
    assert_eq!(memory.change(&json!({ "clear": true })).await.unwrap(), []);
}

#[tokio::test]
async fn only_a_way_that_worked_is_learned_and_only_a_similar_request_gets_it() {
    let memory = memory();
    let way = steps(&["open_app Spotify", "click \"Search\"", "type the text and press Enter"]);
    memory.learn("Spotify par gaana chalao", &[], &way, Some(false), 1).await.unwrap();
    memory.learn("Spotify par gaana chalao", &[], &way, None, 1).await.unwrap();
    memory.learn("Spotify par gaana chalao", &[], &way[..1], Some(true), 1).await.unwrap(); // One step is nothing to remember.
    memory.learn("mera password mango daalo", &[], &way, Some(true), 1).await.unwrap();
    assert_eq!(memory.list().await.unwrap(), []);
    memory.learn("Spotify par gaana chalao", &[], &way, Some(true), 1).await.unwrap();
    let found = memory.recall("Spotify par naya gaana chalao").await.unwrap();
    assert_eq!(found.len(), 1);
    let words = advice(&found);
    assert!(
        words.contains("click \"Search\"") && words.contains("only a hint") && words.contains("not a new request") && words.contains("a permission"),
        "{words}"
    );
    assert_eq!(memory.recall("Asha ko mail karo").await.unwrap(), []);
}

#[tokio::test]
async fn a_way_that_fails_two_times_in_a_row_is_not_used_until_the_user_or_a_new_success_repairs_it() {
    let memory = memory();
    let request = "Spotify par gaana chalao";
    let way = steps(&["open_app Spotify", "click \"Search\"", "click \"Play\""]);
    memory.learn(request, &[], &way, Some(true), 1).await.unwrap();
    for (worked, used) in [(false, 1), (true, 1), (false, 1), (false, 1)] {
        let known = memory.recall(request).await.unwrap();
        assert_eq!(known.len(), used);
        memory.learn(request, &known, &[], Some(worked), 2).await.unwrap();
    }
    assert_eq!(memory.recall(request).await.unwrap(), []);
    let shown = memory.list().await.unwrap();
    assert!(shown[0].retired(), "the settings still show it");
    memory.learn(request, &[], &steps(&["open_app Spotify", "click \"Home\"", "click \"Songs\"", "click \"Play\""]), Some(true), 3).await.unwrap();
    let found = memory.recall(request).await.unwrap();
    assert!(found[0].text.contains("Home") && memory.list().await.unwrap().len() == 1);
    // A shorter way is better than the old one, a longer one is not.
    memory.learn(request, &found, &way, Some(true), 4).await.unwrap();
    memory.learn(request, &[], &steps(&["a", "b", "c", "d"]), Some(true), 5).await.unwrap();
    assert_eq!(memory.recall(request).await.unwrap()[0].text, way.join("; "));
}

#[tokio::test]
async fn the_list_has_a_limit() {
    let memory = memory();
    for i in 0..40 {
        memory.add(Kind::Preference, &format!("fact {i}"), "", "", i).await.unwrap();
    }
    assert!(memory.add(Kind::Preference, "one more", "", "", 41).await.unwrap_err().to_string().contains("full"));
    for i in 0..70 {
        memory.learn(&format!("task{i} name{i}"), &[], &steps(&["a", "b"]), Some(true), i).await.unwrap();
    }
    let ways: Vec<_> = memory.list().await.unwrap().into_iter().filter(|m| m.kind == Kind::Workflow).collect();
    assert_eq!((ways.len(), ways[0].scope.as_str()), (60, "task10 name10"));
}
