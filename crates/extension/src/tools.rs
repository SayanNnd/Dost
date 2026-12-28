//! Tools for the browser.
use std::rc::Rc;

use dost_core::{
    Result,
    agent::{
        links::link_acts,
        tool::{Facts, Output, Tool, same_item, text, yes},
    },
};
use serde_json::json;

use crate::browser::{Browser, Item};

async fn with_view(browser: &Browser, text: String) -> Result<Output> {
    browser.settle().await?;
    Ok(Output::view(format!("{text}\n\n{}", browser.view().await?)))
}

fn facts(item: Item, action: String) -> Option<Facts> {
    Some(Facts { action, app: format!("Chrome, page \"{}\"", item.title), place: item.host })
}

/// Exists only after the user turned it on in the settings and read the warning.
pub fn fill_private_field(browser: &Rc<Browser>) -> Tool {
    let browser = browser.clone();
    Tool::new(
        "fill_private_field",
        "Fill a field that is marked as private: a password, an OTP, a PIN or a card field. The user types the value in Dost's own panel. You never see it.",
        json!({ "ref": { "type": "integer", "description": "The number in [brackets] from the page view." } }),
        &["ref"],
        move |mut args| {
            let browser = browser.clone();
            async move {
                let done = browser.fill_private(args["ref"].take()).await?;
                with_view(&browser, done).await
            }
        },
    )
}

pub fn page_tools(browser: &Rc<Browser>) -> Vec<Tool> {
    let item_number = json!({ "type": "integer", "description": "The number in [brackets] from the page view." });
    // Every tool keeps its own handle on the browser.
    macro_rules! with {
        (|$browser:ident, $args:pat_param| $body:expr) => {{
            let browser = browser.clone();
            move |$args| {
                let $browser = browser.clone();
                async move { $body }
            }
        }};
    }
    macro_rules! act {
        ($name:literal) => {
            with!(|b, args| {
                let done = b.act($name, args).await?;
                with_view(&b, done).await
            })
        };
    }
    vec![
        Tool::new(
            "read_page",
            "Read the page that is open now. Use this first when the request is about what is on the screen.",
            json!({}),
            &[],
            with!(|b, _| Ok(Output::view(b.view().await?))),
        ),
        Tool::new(
            "open_url",
            "Open a website in front of the user. To show a search, open https://www.google.com/search?gl=in&q=your+words. To search inside a known site, open its search address directly when you know it.",
            json!({ "url": { "type": "string" }, "new_tab": { "type": "boolean", "description": "True keeps the present page open." } }),
            &["url"],
            with!(|b, args| {
                let done = b.open(&text(&args, "url"), yes(&args, "new_tab")).await?;
                with_view(&b, done).await
            }),
        ),
        Tool::new(
            "click",
            "Click an item on the page.",
            json!({ "ref": item_number, "name": { "type": "string", "description": "The name of that item, copied from the view." } }),
            &["ref"],
            act!("click"),
        )
        .wants("name")
        .risky(with!(|b, args| {
            let Some(item) = b.describe(args["ref"].clone()).await? else { return Ok(None) };
            same_item(&args, &item.name)?;
            // An ordinary link only opens a page. A link such as "Delete" or "Log out" goes to the gate.
            let acts = if item.role == "link" { link_acts(&item.name, &item.href) } else { Some(String::new()) };
            let Some(goes) = acts else { return Ok(None) };
            let action = format!("click the {} \"{}\"{goes}", item.role, item.name);
            Ok(facts(item, action))
        })),
        Tool::new(
            "type",
            "Replace the text in a field, only when the user wants text there. Never type your own answer to the user. Set submit to true to press Enter after it, for example in a search box. In a chat this sends the text, so do it only when the user asked to send.",
            json!({ "ref": item_number, "text": { "type": "string" }, "submit": { "type": "boolean" } }),
            &["ref", "text"],
            act!("type"),
        )
        .risky(with!(|b, mut args| {
            if !yes(&args, "submit") {
                return Ok(None);
            }
            let Some(item) = b.describe(args["ref"].take()).await? else { return Ok(None) };
            let action = format!("type \"{}\" in the {} \"{}\" and press Enter", text(&args, "text"), item.role, item.name);
            Ok(facts(item, action))
        })),
        Tool::new(
            "choose",
            "Choose an option in a dropdown.",
            json!({ "ref": item_number, "option": { "type": "string" } }),
            &["ref", "option"],
            act!("choose"),
        ),
        Tool::new(
            "scroll",
            "Scroll the page to see more of it.",
            json!({ "direction": { "type": "string", "enum": ["down", "up"] } }),
            &["direction"],
            act!("scroll"),
        ),
        Tool::new(
            "go_back",
            "Go back to the previous page.",
            json!({}),
            &[],
            with!(|b, _| {
                let done = b.back().await?;
                with_view(&b, done).await
            }),
        ),
        Tool::new("list_tabs", "List the open tabs with their numbers.", json!({}), &[], with!(|b, _| Ok(Output::text(b.tabs().await?)))),
        Tool::new(
            "switch_tab",
            "Go to an open tab.",
            json!({ "tab_id": { "type": "integer" } }),
            &["tab_id"],
            with!(|b, args| {
                let done = b.switch_to(&text(&args, "tab_id")).await?;
                with_view(&b, done).await
            }),
        ),
    ]
}
