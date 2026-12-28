//! Two tools that exist only after the user turned them on in the settings and read the warning.
use std::{cell::RefCell, rc::Rc};

use dost_core::{
    Error, Result,
    agent::{
        computer_tools::Computer,
        tool::{Args, Facts, Output, Tool, cut, text},
    },
};
use serde_json::{Value, json};

use crate::{Desktop, World};

/// The user types the value in Dost's own window, and it goes straight to the driver. The engine, the model and the
/// history see only that the field is filled.
pub fn fill_private_field<W: World + 'static>(desk: &Rc<Desktop<W>>) -> Tool {
    let desk = desk.clone();
    Tool::new(
        "fill_private_field",
        "Fill a field that is marked as private: a password, an OTP, a PIN or a card field. The user types the value in Dost's own window. You never see it.",
        json!({ "ref": { "type": "integer", "description": "The number in [brackets] from the view." } }),
        &["ref"],
        move |args| {
            let desk = desk.clone();
            async move {
                let field = desk.driver.call("private", json!({ "ref": args["ref"] })).await?;
                let word = |key: &str| field[key].as_str().unwrap_or_default().to_owned();
                let site = if field["browser"] == true && word("site").is_empty() { "unknown address".to_owned() } else { word("site") };
                let place = [site, word("title"), word("app")].into_iter().filter(|s| !s.is_empty()).map(|s| cut(&s, 60)).collect::<Vec<_>>().join(", ");
                // The user needs the mouse and the keyboard now.
                desk.driver.watch(false);
                let value = desk.world.ask_secret(format!("{} in {place}", word("name"))).await;
                desk.driver.watch(true);
                let value = value?.ok_or_else(|| Error::new("The user did not fill this field. Do not ask for it again."))?;
                desk.filled.set(true);
                desk.driver
                    .call(
                        "fill_private",
                        json!({ "ref": args["ref"], "value": value, "window": field["window"], "title": field["title"], "site": field["site"] }),
                    )
                    .await?;
                Ok(Output::view(format!("The user filled the field.\n\n{}", desk.view_after().await?)))
            }
        },
    )
}

/// One command, in one window, after a yes to exactly this text.
pub fn enter_command<W: World + 'static>(desk: &Rc<Desktop<W>>) -> Tool {
    let approved = Rc::<RefCell<Option<(Args, Value)>>>::default();
    let (asking, allowed) = (desk.clone(), approved.clone());
    let desk = desk.clone();
    Tool::new(
        "enter_command",
        if cfg!(windows) {
            "Enter one command in the terminal in front, or one value in a field of the Registry Editor in front, and press Enter. The user sees the exact text and must agree each time. Only for what the user asked for."
        } else {
            "Enter one command in the terminal in front and press Enter. The user sees the exact text and must agree each time. Only for what the user asked for."
        },
        json!({
            "text": { "type": "string", "description": "The exact command or value, on one line." },
            "ref": { "type": "integer", "description": "Only for the Registry Editor: the number of the field." },
        }),
        &["text"],
        move |args| {
            let (desk, allowed) = (desk.clone(), allowed.take());
            async move {
                let place = allowed.filter(|(for_args, _)| *for_args == args).map(|(_, place)| place);
                let place = place.ok_or_else(|| Error::new("The user did not agree to this command."))?;
                let request = json!({ "text": text(&args, "text"), "ref": args.get("ref"), "window": place["window"], "title": place["title"] });
                desk.driver.call("enter_command", request).await?;
                Ok(Output::view(format!("Entered the command.\n\n{}", desk.view_after().await?)))
            }
        },
    )
    .always_ask(move |args| {
        let (desk, approved) = (asking.clone(), approved.clone());
        async move { facts(&desk, &approved, args).await.map(Some) }
    })
}

async fn facts<W: World + 'static>(desk: &Desktop<W>, approved: &RefCell<Option<(Args, Value)>>, args: Args) -> Result<Facts> {
    approved.take();
    let command = text(&args, "text");
    if command.trim().is_empty() || command.chars().any(char::is_control) {
        return Err(Error::new("Enter one command on one line."));
    }
    let place = desk.driver.call("command_place", json!({ "ref": args.get("ref") })).await?;
    let word = |key: &str| place[key].as_str().unwrap_or_default().to_owned();
    let field = if word("name").is_empty() { String::new() } else { format!("\"{}\" of ", word("name")) };
    let facts = Facts { action: command, app: word("app"), place: format!("{field}{} ({})", cut(&word("title"), 80), word("app")) };
    approved.replace(Some((args, place)));
    Ok(facts)
}
