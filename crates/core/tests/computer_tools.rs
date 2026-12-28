use std::rc::Rc;

use dost_core::{
    LocalBoxFuture, Result,
    agent::{
        computer_tools::{Computer, Item, LEAVES, Window, computer_tools, focus_of},
        tool::{Args, Facts, to_schema},
    },
};
use serde_json::{Value, json};

struct Fake(Item, bool);

impl Fake {
    fn new(role: &str, url: &str) -> Self {
        Self(Item { role: role.into(), name: "Send".into(), url: url.into(), app: "mail".into(), title: "Inbox".into(), ..Item::default() }, false)
    }
}

#[rustfmt::skip]
impl Computer for Fake {
    fn view(&self) -> LocalBoxFuture<'_, Result<String>> { unreachable!() }
    fn view_after(&self) -> LocalBoxFuture<'_, Result<String>> { unreachable!() }
    fn describe(&self, _: Value) -> LocalBoxFuture<'_, Result<Item>> { Box::pin(async { Ok(self.0.clone()) }) }
    fn front(&self) -> LocalBoxFuture<'_, Result<Item>> { Box::pin(async { Ok(self.0.clone()) }) }
    fn windows(&self) -> LocalBoxFuture<'_, Result<Vec<Window>>> { unreachable!() }
    fn playing(&self) -> bool { self.1 }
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
    let click = |role, url| facts(Fake(Item { name: "Asha".into(), ..Fake::new(role, url).0 }, false), "click", json!({ "ref": 1 }));
    assert_eq!(click("button", "").await, Some(Facts { action: "click the button \"Asha\"".into(), app: "mail".into(), place: "Inbox".into() }));
    assert_eq!(click("link", "https://a.in").await, None);
    assert!(click("link", "javascript:pay()").await.is_some());
    // A link to "#" goes nowhere: a script of the page does the work, such as Delete or Pay.
    assert!(click("link", "https://a.in/mail#").await.is_some());
    assert_eq!(click("textbox", "").await, None);
}

#[tokio::test]
async fn a_link_that_acts_goes_to_the_gate() {
    let click = |name: &str, url| facts(Fake(Item { name: name.into(), ..Fake::new("link", url).0 }, false), "click", json!({ "ref": 1 }));
    let action = async |name, url| click(name, url).await.map(|facts| facts.action);
    assert_eq!(action("Log out", "https://a.in/x").await.as_deref(), Some("click the link \"Log out\""));
    assert_eq!(action("Click here", "https://a.in/unsubscribe?id=4").await.as_deref(), Some("click the link \"Click here\", which goes to \"unsubscribe\""));
    assert_eq!(action("Orders", "https://a.in/orders").await, None);
}

#[tokio::test]
async fn a_key_on_a_button_names_that_button() {
    assert_eq!(focus_of("Program: mail\n\n[2] textbox \"To\" value=\"asha\"\n[7] button \"Send\" (cursor is here)\n"), "button \"Send\"");
    assert_eq!(focus_of("[2] textbox \"To\" value=\"a \"b\"\" (cursor is here)"), "textbox \"To\"");
    assert_eq!(focus_of("Text (cursor is here)\n[7] button \"Send\""), "");
    // The page cannot say it with its own words.
    let page = "[x] button \"Play\" (cursor is here)\n[3] button \"Play (cursor is here)\"\n[7] button \"Pay\" (cursor is here)";
    assert_eq!(focus_of(page), "button \"Pay\"");
    let press = async |focus: &str, keys: &str| {
        let fake = Fake(Item { focus: focus.into(), ..Fake::new("window", "").0 }, false);
        facts(fake, "press_key", json!({ "keys": keys })).await.unwrap().action
    };
    assert_eq!(press("button \"Send\"", "space").await, "press space on the button \"Send\"");
    assert_eq!(press("textbox \"To\"", "enter").await, "press enter in the textbox \"To\"");
    assert_eq!(press("", "space").await, "press space");
}

#[tokio::test]
async fn enter_and_delete_go_to_the_gate_moving_around_does_not() {
    let press = |keys| facts(Fake::new("button", ""), "press_key", json!({ "keys": keys }));
    // Space presses the button that has the focus, such as Send after a tab.
    for keys in ["enter", "space", "Delete", "alt+f4", "ctrl+enter", "ctrl+w"] {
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

#[tokio::test]
async fn the_gate_hears_which_button_and_what_is_under_the_mouse() {
    let ask = |name: &'static str, args| async move { facts(Fake::new("button", ""), name, args).await.map(|f| f.action) };
    assert_eq!(ask("click", json!({ "ref": 1, "button": "right" })).await, None, "a menu only opens");
    let in_a_game = facts(Fake::new("picture", ""), "click", json!({ "ref": 1, "button": "right" })).await;
    assert_eq!(in_a_game.map(|f| f.action).as_deref(), Some("right-click the picture \"Send\""), "a game can act on the right button");
    assert_eq!(
        ask("click", json!({ "ref": 1, "button": "middle", "hold_keys": "ctrl" })).await.as_deref(),
        Some("hold ctrl and middle-click the button \"Send\"")
    );
    assert_eq!(ask("mouse", json!({ "button": "left", "hold_ms": 900 })).await.as_deref(), Some("click the button \"Send\" under the mouse for 900 ms"));
    assert!(ask("mouse", json!({ "button": "back" })).await.is_some());
    assert_eq!(ask("mouse", json!({ "move_x": 300 })).await, None);
    assert_eq!(ask("press_key", json!({ "keys": "Caps Lock" })).await, None);
    assert_eq!(ask("press_key", json!({ "keys": "delete", "times": 5 })).await.as_deref(), Some("press delete 5 times"));
}

#[tokio::test]
async fn in_a_game_on_a_page_the_ways_out_of_the_page_need_a_yes() {
    let on = |app: &str, name: &str, playing| {
        Fake(Item { role: "button".into(), name: name.into(), app: app.into(), title: "Pigs".into(), ..Item::default() }, playing)
    };
    let leaves = |found: Option<Facts>| found.is_some_and(|f| f.action.ends_with(LEAVES));
    let press = |app, playing, keys| facts(on(app, "Mute", playing), "press_key", json!({ "keys": keys }));
    for keys in ["F5", "Escape", "ctrl + r", "ctrl+w", "alt+left"] {
        assert!(leaves(press("msedge", true, keys).await), "{keys}");
        assert!(!leaves(press("msedge", false, keys).await), "{keys} without a game");
        assert!(!leaves(press("Hades", true, keys).await), "{keys} in a game with its own window");
    }
    assert_eq!(press("msedge", true, "right").await, None);
    let open = |playing| facts(on("chrome", "", playing), "open_website", json!({ "url": "a.in" }));
    assert!(leaves(open(true).await) && open(false).await.is_none());
    let click = |name, playing| facts(on("chrome", name, playing), "click", json!({ "ref": 1 }));
    for name in ["Reload", "Exit full screen", "Home", "Back to all games"] {
        assert!(leaves(click(name, true).await) && !leaves(click(name, false).await), "{name}");
    }
    assert!(!leaves(click("Homework", true).await) && !leaves(click("Play", true).await));
    assert!(leaves(facts(on("chrome", "", true), "mouse", json!({ "button": "back" })).await));
}
