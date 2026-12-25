//! Work on more than one display, when the user allows it. Each look sends one display and never all of them.
use std::{cell::RefCell, rc::Rc};

use dost_core::{
    Error, Result,
    agent::{
        computer_tools::Computer,
        tool::{Output, Tool, text},
    },
};
use serde_json::{Value, json};

use crate::{Desktop, World, pictures::differs};

/// The displays from left to right, and the number of the one with the window in front.
struct Displays {
    all: Vec<Value>,
    front: usize,
}

impl Displays {
    /// Such as "2 (right, main)".
    fn name(&self, number: usize) -> String {
        let count = self.all.len();
        let side = match number {
            1 if count > 1 => "left",
            n if n == count && count > 1 => "right",
            _ if count > 1 => "middle",
            _ => "the only one",
        };
        let main = if number.checked_sub(1).is_some_and(|i| self.all.get(i).is_some_and(|d| d["main"] == true)) { ", main" } else { "" };
        format!("{number} ({side}{main})")
    }

    fn names(&self) -> String {
        (1..=self.all.len()).map(|n| self.name(n)).collect::<Vec<_>>().join(", ")
    }
}

/// The last look: the display, the question, the small picture and the answer.
type Last = (usize, String, Vec<u8>, String);

impl<W: World> Desktop<W> {
    async fn displays(&self) -> Result<Displays> {
        let answer = self.driver.call("displays", json!({})).await?;
        Ok(Displays { all: answer["all"].as_array().cloned().unwrap_or_default(), front: answer["front"].as_u64().unwrap_or(0) as usize })
    }

    /// One line for the view, when there is more than one display.
    pub(crate) async fn display_line(&self) -> String {
        match self.displays().await {
            Ok(displays) if self.screens.get() && displays.all.len() > 1 && displays.front > 0 => {
                format!("Display: {} of {}\n", displays.name(displays.front), displays.all.len())
            }
            _ => String::new(),
        }
    }

    async fn look_at_display(&self, question: String, wanted: Option<usize>, last: &RefCell<Option<Last>>) -> Result<String> {
        self.may_take_picture().await?;
        let displays = self.displays().await?;
        let number = wanted.unwrap_or(displays.front);
        let display = number.checked_sub(1).and_then(|i| displays.all.get(i));
        let area = display
            .ok_or_else(|| Error::new(format!("There is no display {number}. The displays are: {}. Ask the user which one.", displays.names())))?["box"]
            .clone();
        let small = self.world.glance(area.clone()).await?;
        if let Some((_, _, _, answer)) = last.borrow().as_ref().filter(|(n, q, old, _)| *n == number && *q == question && !differs(old, &small)) {
            return Ok(format!("Display {number} did not change since you asked this. The answer was: {answer}"));
        }
        let answer = self.world.look_at(area, question.clone()).await?;
        last.replace(Some((number, question, small, answer.clone())));
        Ok(format!("Display {}: {answer}", displays.name(number)))
    }
}

/// These take the place of the tools with the same names.
pub fn display_tools<W: World + 'static>(desk: &Rc<Desktop<W>>) -> Vec<Tool> {
    let (lister, looker, last) = (desk.clone(), desk.clone(), Rc::<RefCell<Option<Last>>>::default());
    vec![
        Tool::new("list_windows", "List the open windows with their numbers, and the display that shows each of them.", json!({}), &[], move |_| {
            let desk = lister.clone();
            async move {
                let displays = desk.displays().await?;
                let lines: Vec<_> =
                    desk.windows().await?.iter().map(|w| format!("{}: {} ({}), display {}", w.window, w.title, w.app, displays.name(w.display))).collect();
                Ok(Output::text(if lines.is_empty() {
                    "No window is open.".into()
                } else {
                    format!("{}\nWhen more than one window fits the request, ask the user which one before you switch.", lines.join("\n"))
                }))
            }
        }),
        Tool::new(
            "look_at_screen",
            "Answer a question about what one display looks like, for example about a photo, a chart or the state of a game. Without a number it is the display of the window in front. Look at another display only when the user asked about something there.",
            json!({ "question": { "type": "string" }, "display": { "type": "integer", "description": "The number of the display, from list_windows." } }),
            &["question"],
            move |args| {
                let (desk, last) = (looker.clone(), last.clone());
                async move {
                    let wanted = text(&args, "display").trim().parse().ok();
                    Ok(Output::text(desk.look_at_display(text(&args, "question"), wanted, &last).await?))
                }
            },
        ),
    ]
}
