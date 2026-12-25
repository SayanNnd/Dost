use std::rc::Rc;

use dost_core::{
    LocalBoxFuture, Result,
    agent::{
        computer_tools::{Computer, Item, Window, computer_tools},
        tool::{Args, Facts, to_schema},
    },
};
use serde_json::{Value, json};

struct Fake(Item);

impl Fake {
    fn new(role: &str, url: &str) -> Self {
        Self(Item { role: role.into(), name: "Send".into(), url: url.into(), app: "mail".into(), title: "Inbox".into(), ..Item::default() })
    }
}

#[rustfmt::skip]
impl Computer for Fake {
    fn view(&self) -> LocalBoxFuture<'_, Result<String>> { unreachable!() }
    fn view_after(&self) -> LocalBoxFuture<'_, Result<String>> { unreachable!() }
    fn describe(&self, _: Value) -> LocalBoxFuture<'_, Result<Item>> { Box::pin(async { Ok(self.0.clone()) }) }
    fn front(&self) -> LocalBoxFuture<'_, Result<Item>> { Box::pin(async { Ok(self.0.clone()) }) }
    fn windows(&self) -> LocalBoxFuture<'_, Result<Vec<Window>>> { unreachable!() }
    fn act(&self, _: &'static str, _: Args) -> LocalBoxFuture<'_, Result<String>> { unreachable!() }
    fn website(&self, _: String) -> LocalBoxFuture<'_, Result<String>> { unreachable!() }
    fn folder(&self, _: String) -> LocalBoxFuture<'_, Result<String>> { unreachable!() }
    fn look(&self, _: String) -> LocalBoxFuture<'_, Result<String>> { unreachable!() }
}

async fn facts(fake: Fake, name: &str, args: Value) -> Option<Facts> {
    let tools = computer_tools(Rc::new(fake));
    let tool = tools.iter().find(|t| t.name == name).unwrap();
    tool.facts(args.as_object().unwrap()).await.unwrap()
}

#[tokio::test]
async fn buttons_go_to_the_gate_ordinary_links_and_fields_do_not() {
    let click = |role, url| facts(Fake::new(role, url), "click", json!({ "ref": 1 }));
    assert_eq!(click("button", "").await, Some(Facts { action: "click the button \"Send\"".into(), app: "mail".into(), place: "Inbox".into() }));
    assert_eq!(click("link", "https://a.in").await, None);
    assert!(click("link", "javascript:pay()").await.is_some());
    assert_eq!(click("textbox", "").await, None);
}

#[tokio::test]
async fn enter_and_delete_go_to_the_gate_moving_around_does_not() {
    let press = |keys| facts(Fake::new("button", ""), "press_key", json!({ "keys": keys }));
    for keys in ["enter", "Delete", "alt+f4", "ctrl+enter", "ctrl+w"] {
        assert!(press(keys).await.is_some(), "{keys}");
    }
    for keys in ["tab", "Escape", "ctrl + s", "down"] {
        assert_eq!(press(keys).await, None, "{keys}");
    }
    let kind = |args| facts(Fake::new("textbox", ""), "type", args);
    assert!(kind(json!({ "ref": 1, "text": "hi", "submit": true })).await.is_some());
    assert_eq!(kind(json!({ "ref": 1, "text": "hi" })).await, None);
}

#[tokio::test]
async fn the_gate_learns_which_words_an_enter_sends_and_where() {
    let tools = computer_tools(Rc::new(Fake::new("textbox", "")));
    let ask = async |name: &str, args: Value| {
        let found = tools.iter().find(|t| t.name == name).unwrap().facts(args.as_object().unwrap()).await.unwrap();
        found.map(|f| f.action)
    };
    let sent = ask("type", json!({ "ref": 1, "text": "hello", "submit": true })).await;
    assert_eq!(sent.as_deref(), Some("type \"hello\" in the textbox \"Send\" and press Enter"));
    assert_eq!(ask("type", json!({ "ref": 1, "text": "hello" })).await, None);
    assert_eq!(ask("press_key", json!({ "keys": "enter" })).await.as_deref(), Some("press enter, after typing \"hello\" in the textbox \"Send\""));
    ask("click", json!({ "ref": 1 })).await;
    assert_eq!(ask("press_key", json!({ "keys": "enter" })).await.as_deref(), Some("press enter"));
}

#[tokio::test]
async fn a_number_that_belongs_to_another_item_is_not_clicked() {
    let tools = computer_tools(Rc::new(Fake::new("button", "")));
    let click = tools.iter().find(|t| t.name == "click").unwrap();
    let schema = to_schema(&tools);
    let shown = schema.as_array().unwrap().iter().find(|t| t["function"]["name"] == "click").unwrap();
    assert_eq!(shown["function"]["parameters"]["required"], json!(["ref", "name"]));
    let with = |name: &str| json!({ "ref": 12, "name": name }).as_object().unwrap().clone();
    for right in ["Send", "send", "button \"Send\"", ""] {
        assert!(click.facts(&with(right)).await.is_ok(), "{right}");
    }
    let error = click.facts(&with("Discard")).await.unwrap_err().to_string();
    assert!(error.contains("Nothing was clicked") && error.contains("12 is \"Send\""), "{error}");
}
