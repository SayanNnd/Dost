use std::rc::Rc;

use serde_json::json;

use super::{
    elder::about_medicine,
    tool::{Output, Tool, text, yes},
};
use crate::later::{Later, Repeat, Task, local};

const NO_DEVICE: &str = " Tell the user this too, in one sentence: it is only a reminder and not a medical device, it can come late, and somebody must also look after the medicine.";

fn show(task: &Task) -> String {
    let when = local(task.at).format("%-d/%-m/%Y, %-I:%M:%S %P");
    let repeat = if task.repeat == Repeat::None { String::new() } else { format!(", {}", task.repeat) };
    format!("{}: {} at {when}{repeat}", task.id, task.task)
}

/// `elder`: a reminder of elder mode speaks until the user answers, so the model must say what is only a reminder.
pub fn later_tools(later: &Rc<Later>, elder: bool) -> Vec<Tool> {
    let (add, list, remove) = (later.clone(), later.clone(), later.clone());
    let mut fields = json!({
        "task": { "type": "string", "description": "The full task in the words of the user, with every detail needed to do it." },
        "at": { "type": "string", "description": "Local date and time, for example 2026-12-26T18:30." },
        "repeat": { "type": "string", "enum": ["none", "daily", "weekly"] },
    });
    if elder {
        fields["remind"] = json!({
            "type": "boolean",
            "description": "true when Dost must only tell the user at that time, such as a medicine, a prayer or a birthday. Then task has only what it says, in the language of the user, for example \"BP ki dawai\". false when Dost must do something then.",
        });
    }
    vec![
        Tool::new(
            "do_later",
            "Save a task that Dost must do at a later time, or a reminder. Use it when the user says \"later\", \"tomorrow\", \"at 6\" or \"every morning\". Do not do the task now. \
             It is not a calendar: put a meeting, an event or a booking with a date in the calendar or the form that is open, now.",
            fields,
            &["task", "at"],
            move |args| {
                let later = add.clone();
                async move {
                    let repeat = args.get("repeat").map(|_| text(&args, "repeat"));
                    let (what, at, now) = (text(&args, "task"), text(&args, "at"), crate::rt::now_ms());
                    if elder && yes(&args, "remind") {
                        let task = later.add_reminder(&what, &at, repeat.as_deref(), now).await?;
                        let note = if about_medicine(&what) { NO_DEVICE } else { "" };
                        return Ok(Output::text(format!("Saved. Dost says it at that time, some times, until the user answers.{note} {}", show(&task))));
                    }
                    let task = later.add(&what, &at, repeat.as_deref(), now).await?;
                    Ok(Output::text(format!("Saved as a reminder in Dost, and in no calendar. {}", show(&task))))
                }
            },
        ),
        Tool::new("list_later", "List the tasks saved for later.", json!({}), &[], move |_| {
            let later = list.clone();
            async move {
                let all: Vec<_> = later.list().await?.iter().map(show).collect();
                Ok(Output::text(if all.is_empty() { "Nothing is saved for later.".into() } else { all.join("\n") }))
            }
        }),
        Tool::new("cancel_later", "Remove a task saved for later. Get the id from list_later.", json!({ "id": { "type": "string" } }), &["id"], move |args| {
            let later = remove.clone();
            async move {
                later.remove(&text(&args, "id")).await?;
                Ok(Output::text("Removed."))
            }
        }),
    ]
}
