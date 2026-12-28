//! Turns the items that the accessibility service sees into short text for the model, and says which of them are private.
use dost_driver::rules::{as_name, as_text, cut, is_secret_name, squash};
use serde::Deserialize;

const LIMIT: usize = 9000;
/// A box around many texts is a part of the page and not a button with a long name.
const TEXTS_OF_ONE_ITEM: usize = 8;

/// Text plus Enter in a terminal is a command, so Dost never types here.
const TERMINALS: [&str; 6] =
    ["com.termux", "jackpal.androidterm", "yarolegovich.materialterminal", "org.connectbot", "com.sonelli.juicessh", "com.server.auditor.ssh.client"];

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Node {
    #[serde(rename = "ref")]
    pub number: i64,
    /// The place of the parent in the list. Parents come before their children.
    pub parent: Option<usize>,
    pub class: String,
    pub text: String,
    pub description: String,
    pub hint: String,
    /// The text of the item that is the label of this one.
    pub label: String,
    pub id: String,
    /// What a web page says about its items.
    pub role: String,
    pub url: String,
    pub password: bool,
    pub editable: bool,
    pub clickable: bool,
    pub checkable: bool,
    pub checked: bool,
    pub selected: bool,
    pub disabled: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Screen {
    pub app: String,
    pub package: String,
    pub title: String,
    pub items: Vec<Node>,
}

/// "emailOtp_box" as "email Otp box".
fn id_words(id: &str) -> String {
    let id = id.rsplit('/').next().unwrap_or_default();
    let mut out = String::new();
    let mut small = false;
    for c in id.chars() {
        if small && c.is_uppercase() {
            out.push(' ');
        }
        small = c.is_lowercase() || c.is_ascii_digit();
        out.push(if matches!(c, '_' | '-' | '.') { ' ' } else { c });
    }
    squash(&out)
}

impl Node {
    fn is_item(&self) -> bool {
        self.editable || self.clickable || self.checkable
    }

    fn own_words(&self) -> String {
        [&self.text, &self.description, &self.label, &self.hint].into_iter().map(|t| squash(t)).find(|t| !t.is_empty()).unwrap_or_default()
    }

    /// Only the user may fill these.
    pub fn is_private(&self) -> bool {
        let id = id_words(&self.id);
        self.editable && (self.password || [&self.label, &self.hint, &self.description].into_iter().any(|name| is_secret_name(name, &id)))
    }

    pub fn role(&self) -> &'static str {
        let class = self.class.rsplit('.').next().unwrap_or_default();
        match self.role.as_str() {
            "link" => return "link",
            "tab" => return "tab",
            _ => {}
        }
        if self.editable {
            "textbox"
        } else if class.contains("Radio") {
            "radio"
        } else if self.checkable {
            "checkbox"
        } else if class.contains("Spinner") {
            "dropdown"
        } else if class.contains("Tab") {
            "tab"
        } else {
            "button"
        }
    }
}

impl Screen {
    pub fn is_terminal(&self) -> bool {
        TERMINALS.iter().any(|t| self.package.starts_with(t))
    }

    /// The item to which each text belongs: a row of a list contains its texts, and the user clicks the row.
    fn owners(&self) -> Vec<Option<usize>> {
        let mut owners: Vec<Option<usize>> = Vec::with_capacity(self.items.len());
        for (i, node) in self.items.iter().enumerate() {
            let above = node.parent.filter(|p| *p < i).and_then(|p| owners[p]);
            owners.push(if node.is_item() { Some(i) } else { above });
        }
        owners
    }

    fn texts_in(&self, owners: &[Option<usize>], item: usize) -> Vec<String> {
        let inside = self.items.iter().enumerate().skip(item + 1).filter(|(i, _)| owners[*i] == Some(item));
        inside.map(|(_, node)| node.own_words()).filter(|t| !t.is_empty()).collect()
    }

    fn name_with(&self, owners: &[Option<usize>], item: usize) -> String {
        let node = &self.items[item];
        let words = if node.editable {
            // What is in the field is its value and not its name.
            [&node.label, &node.hint, &node.description].into_iter().map(|t| squash(t)).find(|t| !t.is_empty()).unwrap_or_default()
        } else {
            node.own_words()
        };
        if !words.is_empty() {
            return as_name(&words, 160);
        }
        if node.editable {
            return id_words(&node.id); // What is inside can be the secret that the user typed.
        }
        let inside = self.texts_in(owners, item);
        if inside.is_empty() {
            return id_words(&node.id);
        }
        if inside.len() > TEXTS_OF_ONE_ITEM { String::new() } else { as_name(&inside.join(", "), 160) }
    }

    pub fn name(&self, item: usize) -> String {
        self.name_with(&self.owners(), item)
    }

    /// Everything that is written there, for the question "Is this a fraud?". Never what is in a text field.
    pub fn texts(&self) -> Vec<String> {
        let owners = self.owners();
        let mut texts: Vec<String> = Vec::new();
        for (node, owner) in self.items.iter().zip(owners) {
            let words = if owner.is_some_and(|o| self.items[o].editable) { String::new() } else { node.own_words() };
            if !words.is_empty() && !texts.contains(&words) {
                texts.push(words);
            }
        }
        texts
    }

    pub fn to_text(&self) -> String {
        let mut out = format!("Program: {}\nWindow: {}\n\n", self.app, if self.title.is_empty() { &self.app } else { &self.title });
        let start = out.len();
        let owners = self.owners();
        let names: Vec<_> = (0..self.items.len()).map(|i| if self.items[i].is_item() { self.name_with(&owners, i) } else { String::new() }).collect();
        let mut last = String::new();
        for (i, node) in self.items.iter().enumerate() {
            let line = if node.is_item() {
                let name = &names[i];
                if name.is_empty() && !node.editable {
                    continue;
                }
                let mut line = format!("[{}] {} \"{name}\"", node.number, node.role());
                if node.is_private() {
                    // Whether something is in it, and never what. An app can hide even that for a password, so an empty one says nothing there.
                    line.push_str(match (node.text.is_empty(), node.password) {
                        (false, _) => " (private field, filled, only the user can fill it)",
                        (true, false) => " (private field, still empty, only the user can fill it)",
                        (true, true) => " (private field, only the user can fill it)",
                    });
                } else if node.editable && node.text.is_empty() {
                    line.push_str(" (empty)");
                } else if node.editable {
                    // The gate reads "(empty)", as in the views of the computer and of the browser.
                    let value = cut(squash(&node.text), 300);
                    line.push_str(&if value.is_empty() { " (empty)".to_owned() } else { format!(" value=\"{value}\"") });
                }
                if node.checkable {
                    line.push_str(if node.checked { " (checked)" } else { " (not checked)" });
                }
                if node.selected {
                    line.push_str(" (selected)");
                }
                if node.disabled {
                    line.push_str(" (disabled)");
                }
                line
            } else {
                // An item that shows this text already has it in its name, or is a private field.
                if owners[i].is_some_and(|o| !names[o].is_empty() || self.items[o].editable) {
                    continue;
                }
                as_text(node.own_words(), 400)
            };
            if line.is_empty() || line == last {
                continue;
            }
            if out.len() + line.len() > LIMIT {
                out.push_str("(There are more lines. Scroll to see them.)\n");
                break;
            }
            out.push_str(&line);
            out.push('\n');
            last = line;
        }
        if out.len() == start {
            out.push_str("This app gives no text. Use look_at_screen.\n");
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn screen(items: serde_json::Value) -> Screen {
        serde_json::from_value(json!({ "app": "Test", "package": "in.test", "title": "Inbox", "items": items })).unwrap()
    }

    #[test]
    fn a_row_is_one_item_with_the_texts_in_it() {
        let s = screen(json!([
            { "ref": 1, "class": "android.widget.FrameLayout" },
            { "ref": 2, "parent": 0, "class": "android.view.ViewGroup", "clickable": true },
            { "ref": 3, "parent": 1, "text": "Asha" },
            { "ref": 4, "parent": 1, "text": "Kal  milte\nhain" },
            { "ref": 5, "parent": 0, "text": "3 chats" },
            { "ref": 6, "parent": 0, "class": "android.widget.ImageButton", "clickable": true, "id": "in.test:id/btnNewChat" },
            { "ref": 7, "parent": 0, "class": "android.widget.Switch", "text": "Mute", "checkable": true, "clickable": true, "checked": true },
        ]));
        assert_eq!(
            s.to_text(),
            "Program: Test\nWindow: Inbox\n\n[2] button \"Asha, Kal milte hain\"\n3 chats\n[6] button \"btn New Chat\"\n[7] checkbox \"Mute\" (checked)\n"
        );
    }

    #[test]
    fn a_large_clickable_area_does_not_hide_its_texts() {
        let mut items = vec![json!({ "ref": 1, "clickable": true, "class": "android.view.View" })];
        items.extend((0..20).map(|i| json!({ "ref": i + 2, "parent": 0, "text": format!("Line {i}") })));
        let text = screen(items.into()).to_text();
        assert!(text.contains("\nLine 0\n") && text.contains("\nLine 19\n") && !text.contains("[1]"), "{text}");
    }

    #[test]
    fn never_shows_what_is_in_a_private_field() {
        for field in [
            json!({ "ref": 1, "editable": true, "password": true, "text": "s3cret", "hint": "Any name" }),
            json!({ "ref": 1, "editable": true, "text": "s3cret", "hint": "Enter OTP" }),
            json!({ "ref": 1, "editable": true, "text": "s3cret", "label": "Card number" }),
            json!({ "ref": 1, "editable": true, "text": "s3cret", "id": "in.test:id/loginOtp_1" }),
        ] {
            // Some apps put the text in a child of the field.
            let s = screen(json!([field, { "ref": 2, "parent": 0, "text": "s3cret" }]));
            let text = s.to_text();
            assert!(!text.contains("s3cret") && text.contains("private field, filled"), "{text}");
            assert!(s.items[0].is_private());
        }
        assert!(!screen(json!([{ "ref": 1, "editable": true, "hint": "Message" }])).items[0].is_private());
    }

    #[test]
    fn the_check_for_a_fraud_reads_whole_messages_and_no_field() {
        let long = "Your parcel waits. ".repeat(40);
        let s = screen(json!([
            { "ref": 1, "text": long },
            { "ref": 2, "clickable": true },
            { "ref": 3, "parent": 1, "text": "Asha" },
            { "ref": 4, "text": "Asha" },
            { "ref": 5, "editable": true, "text": "my own words", "hint": "Message" },
            { "ref": 6, "parent": 4, "text": "my own words" },
        ]));
        assert_eq!(s.texts(), [long.trim(), "Asha"]);
    }

    #[test]
    fn long_screens_end_with_a_hint() {
        let items: Vec<_> = (0..400).map(|i| json!({ "ref": i, "text": format!("A long line of text with the number {i}") })).collect();
        let text = screen(items.into()).to_text();
        assert!(text.len() < LIMIT + 50 && text.ends_with("Scroll to see them.)\n"));
    }

    #[test]
    fn knows_terminals() {
        assert!(Screen { package: "com.termux".into(), ..Screen::default() }.is_terminal());
        assert!(!Screen { package: "com.whatsapp".into(), ..Screen::default() }.is_terminal());
    }
}
