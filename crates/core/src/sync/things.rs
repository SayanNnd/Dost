//! What the devices of one user share, and what happens when two of them change it at the same time.
use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// `{ title, lines: [{ id, at, role, content, ... }], dropped: [id] }`. No picture, no recording and no transcript.
    Chat,
    /// `{ task, at, repeat, remind }`. A task starts only on its home. The others show it, and can take it away.
    Reminder,
    /// How a task goes on its home: `{ text, state, over, at }`. Only that device changes it.
    Task,
}

/// One thing. Its number never changes, and a number is never used again.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Thing {
    pub id: String,
    pub kind: Kind,
    /// The device that made it.
    pub home: String,
    /// Each change of anything has a higher number than everything that the device knew then.
    pub clock: u64,
    /// The device that changed it last.
    pub by: String,
    /// Deleted stays deleted.
    #[serde(default)]
    pub gone: bool,
    pub body: Value,
}

/// One thing from two versions of it. The order of the two does not matter, and doing it again changes nothing.
pub fn merge(a: &Thing, b: &Thing) -> Thing {
    let (new, old) = if (a.clock, &a.by) >= (b.clock, &b.by) { (a, b) } else { (b, a) };
    let mut one = new.clone();
    if a.gone || b.gone {
        // Also when the other device wrote more in the meantime: the user deleted it.
        (one.gone, one.body) = (true, Value::Null);
        return one;
    }
    match new.kind {
        Kind::Chat => one.body = both(&new.body, &old.body),
        // Two devices can close the same occurrence. The time of a repeating one never goes back.
        Kind::Reminder => {
            if let Some(at) = new.body["at"].as_i64().max(old.body["at"].as_i64()) {
                one.body["at"] = at.into();
            }
        }
        Kind::Task => {}
    }
    one
}

/// All messages of both, in the order of their time. A message that one device took away stays away.
fn both(new: &Value, old: &Value) -> Value {
    let list = |body: &Value, key: &str| body[key].as_array().cloned().unwrap_or_default();
    let dropped: BTreeSet<String> = [new, old].iter().flat_map(|body| list(body, "dropped")).filter_map(|id| id.as_str().map(str::to_owned)).collect();
    let lines: BTreeMap<(i64, String), Value> = [old, new]
        .iter()
        .flat_map(|body| list(body, "lines"))
        .map(|line| ((line["at"].as_i64().unwrap_or_default(), line["id"].as_str().unwrap_or_default().to_owned()), line))
        .filter(|((_, id), _)| !dropped.contains(id))
        .collect();
    json!({ "title": new["title"], "lines": lines.into_values().collect::<Vec<_>>(), "dropped": dropped })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chat(by: &str, clock: u64, lines: &[(&str, i64)], dropped: &[&str]) -> Thing {
        let lines: Vec<_> = lines.iter().map(|(id, at)| json!({ "id": id, "at": at, "content": id })).collect();
        Thing {
            id: "c".into(),
            kind: Kind::Chat,
            home: "pc".into(),
            clock,
            by: by.into(),
            gone: false,
            body: json!({ "title": by, "lines": lines, "dropped": dropped }),
        }
    }

    fn ids(thing: &Thing) -> Vec<&str> {
        thing.body["lines"].as_array().unwrap().iter().map(|line| line["id"].as_str().unwrap()).collect()
    }

    #[test]
    fn two_devices_write_in_one_chat_and_nothing_is_lost() {
        let pc = chat("pc", 7, &[("a", 1), ("b", 2), ("d", 4)], &[]);
        let phone = chat("phone", 5, &[("a", 1), ("b", 2), ("c", 3)], &["b"]);
        let one = merge(&pc, &phone);
        assert_eq!((ids(&one), one.body["title"].as_str(), one.clock), (vec!["a", "c", "d"], Some("pc"), 7));
        // In any order, and as often as it comes.
        assert_eq!(merge(&phone, &pc), one);
        assert_eq!(merge(&one, &phone), one);
        assert_eq!(merge(&merge(&pc, &one), &phone), one);
    }

    #[test]
    fn deleted_stays_deleted_and_a_time_never_goes_back() {
        let old = chat("pc", 3, &[("a", 1)], &[]);
        let gone = Thing { gone: true, clock: 4, by: "phone".into(), body: Value::Null, ..old.clone() };
        let later = chat("pc", 9, &[("a", 1), ("b", 2)], &[]);
        assert!(merge(&later, &gone).gone && merge(&gone, &later).gone && merge(&later, &gone).body.is_null());

        let at = |by: &str, clock, at: i64| Thing { kind: Kind::Reminder, by: by.into(), clock, body: json!({ "task": "bill", "at": at }), ..old.clone() };
        for (a, b) in [(at("pc", 5, 700), at("phone", 6, 100)), (at("pc", 6, 700), at("phone", 5, 100))] {
            assert_eq!(merge(&a, &b).body["at"], 700);
            assert_eq!(merge(&a, &b), merge(&b, &a));
        }
    }
}
