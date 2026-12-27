use std::rc::Rc;

use serde_json::json;

use super::tool::{Output, Tool, text};
use crate::later::{Later, Repeat, Task, local};

fn show(task: &Task) -> String {
    let when = local(task.at).format("%-d/%-m/%Y, %-I:%M:%S %P");
    let repeat = if task.repeat == Repeat::None { String::new() } else { format!(", {}", task.repeat) };
    format!("{}: {} at {when}{repeat}", task.id, task.task)
}

pub fn later_tools(later: &Rc<Later>) -> Vec<Tool> {
    let (add, list, remove) = (later.clone(), later.clone(), later.clone());
    vec![
        Tool::new(
            "do_later",
            "Save a task that Dost must do at a later time, or a reminder. Use it when the user says \"later\", \"tomorrow\", \"at 6\" or \"every morning\". Do not do the task now. \
             It is not a calendar: put a meeting, an event or a booking with a date in the calendar or the form that is open, now.",
            json!({
                "task": { "type": "string", "description": "The full task in the words of the user, with every detail needed to do it." },
                "at": { "type": "string", "description": "Local date and time, for example 2026-12-26T18:30." },
                "repeat": { "type": "string", "enum": ["none", "daily", "weekly"] },
            }),
            &["task", "at"],
            move |args| {
                let later = add.clone();
                async move {
                    let repeat = args.get("repeat").map(|_| text(&args, "repeat"));
                    let task = later.add(&text(&args, "task"), &text(&args, "at"), repeat.as_deref(), crate::rt::now_ms()).await?;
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
