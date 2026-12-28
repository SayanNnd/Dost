//! Turns the items that the accessibility service sees into short text for the model, and says which of them are private.
use dost_driver::rules::{as_name, as_text, cut, is_secret_name, squash};
use serde::Deserialize;

const FEW: usize = 80;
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
    /// Left, top, right and bottom on the screen, for what can be tapped.
    pub r#box: [i32; 4],
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Screen {
    pub app: String,
    pub package: String,
    pub title: String,
    pub items: Vec<Node>,
    pub width: i32,
    pub height: i32,
}

/// "emailOtp_box" as "email Otp box".
/// Small words without signs. A vowel sign of Hindi is a part of its word.
fn words(text: &str) -> Vec<String> {
    let sign = |c: char| c.is_whitespace() || c.is_ascii_punctuation() || "।…·•–—“”‘’".contains(c);
    text.to_lowercase().split(sign).filter(|w| !w.is_empty()).map(str::to_owned).collect()
}

/// Where to bring something, and not what to look for.
fn about_a_place(text: &str) -> bool {
    const PLACE: [&str; 12] = ["address", "area", "street", "locality", "landmark", "pincode", "location", "deliver", "delivery", "delivering", "पता", "पते"];
    words(text).iter().any(|w| PLACE.contains(&w.as_str()))
}

fn searches(text: &str) -> bool {
    const SEARCH: [&str; 9] = ["search", "find", "khoj", "khojein", "खोज", "खोजें", "ढूंढें", "ढूँढें", "सर्च"];
    words(text).iter().any(|w| SEARCH.contains(&w.as_str()))
}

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
    /// Wide, low and near the top: so looks the search bar of a shop, in which only an example such as "watches" stands. The example changes each moment.
    pub fn looks_like_search(&self, width: i32, height: i32) -> bool {
        let [left, top, right, bottom] = self.r#box;
        let (wide, high) = (right - left, bottom - top);
        // An address stands in such a bar too, and it has commas, numbers and many words.
        let name = self.own_words();
        let example = words(&name).len() <= 4 && !name.contains(|c: char| c == ',' || c.is_ascii_digit()) && !about_a_place(&name);
        let place = wide * 100 >= width * 50 && high * 200 >= height * 3 && high * 100 <= height * 8 && bottom * 100 <= height * 30;
        self.clickable && !self.editable && !self.disabled && width > 0 && place && example
    }

    fn is_item(&self) -> bool {
        self.editable || self.clickable || self.checkable
    }

    fn for_a_place(&self) -> bool {
        [&self.hint, &self.label, &self.description].into_iter().any(|t| about_a_place(t))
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
    /// The field in which this app searches.
    pub fn search_field(&self) -> Option<&Node> {
        let named = |n: &&Node| [&n.hint, &n.label, &n.description].into_iter().any(|t| searches(t)) || searches(&id_words(&n.id));
        self.items.iter().filter(|n| n.editable && !n.disabled && !n.is_private() && !n.for_a_place()).find(named)
    }

    /// The only field here. After a tap on "Search" it is the one, also when nothing on it says so.
    pub fn only_field(&self) -> Option<&Node> {
        let mut fields = self.items.iter().filter(|n| n.editable && !n.disabled);
        fields.next().filter(|n| fields.next().is_none() && !n.is_private() && !n.for_a_place() && !self.asks_for_a_place())
    }

    /// What a shop says when it does not come to this address, or None.
    pub fn brings_nothing(&self) -> Option<String> {
        const SAYS: [&str; 10] = [
            "unserviceable",
            "not serviceable",
            "dont deliver",
            "do not deliver",
            "not delivering",
            "not deliver",
            "unavailable in your",
            "services in your area",
            "not available in your",
            "not in your area",
        ];
        let says = |text: &String| text.len() <= 160 && SAYS.iter().any(|s| words(&text.replace(['\'', '’'], "")).join(" ").contains(s));
        self.items.iter().map(Node::own_words).find(says)
    }

    /// The one text field inside this item. A model often names the frame around it.
    pub fn field_inside(&self, number: i64) -> Option<i64> {
        let frame = self.items.iter().find(|n| n.number == number)?.r#box;
        let inside = |b: [i32; 4]| b[2] > b[0] && b[0] >= frame[0] && b[1] >= frame[1] && b[2] <= frame[2] && b[3] <= frame[3];
        let mut fields = self.items.iter().filter(|n| n.editable && !n.disabled && inside(n.r#box));
        fields.next().filter(|n| fields.next().is_none() && !n.is_private()).map(|n| n.number)
    }

    /// A page such as "Select delivery address". Its field looks for places.
    pub fn asks_for_a_place(&self) -> bool {
        const ASKS: [&str; 8] = ["select", "choose", "enter", "change", "add", "confirm", "your", "search"];
        let asks = |text: &str| text.len() <= 40 && about_a_place(text) && words(text).iter().any(|w| ASKS.contains(&w.as_str()));
        self.items.iter().any(|n| !n.clickable && asks(&n.own_words()))
    }

    /// What opens the search, but not what searches with the voice or a picture.
    pub fn search_button(&self, tried: &[i64]) -> Option<&Node> {
        const OTHER: [&str; 17] = [
            "voice", "image", "photo", "camera", "lens", "clear", "close", "back", "filter", "filters", "mic", "recent", "remove", "delete", "history",
            "results", "scan",
        ];
        let owners = self.owners();
        let fits = |(i, node): (usize, &'_ Node)| {
            let name = self.name_with(&owners, i);
            let all = format!("{name} {}", id_words(&node.id));
            let ok = node.is_item() && !node.editable && !node.disabled && !tried.contains(&node.number) && name.len() <= 60 && searches(&all);
            (ok && !words(&all).iter().any(|w| OTHER.contains(&w.as_str()))).then_some((name.len(), i))
        };
        self.items.iter().enumerate().filter_map(fits).min().map(|(_, i)| &self.items[i])
    }

    /// What can be a search bar without a name, the highest first.
    pub fn search_bar(&self, tried: &[i64]) -> Option<&Node> {
        let bars = self.items.iter().filter(|n| n.looks_like_search(self.width, self.height) && !tried.contains(&n.number));
        bars.max_by_key(|n| n.r#box[3] - n.r#box[1])
    }

    /// The only item with exactly this name.
    pub fn only_named(&self, name: &str) -> Option<i64> {
        let wanted = words(name);
        let owners = self.owners();
        let mut all =
            self.items.iter().enumerate().filter(|(i, n)| n.is_item() && !n.disabled && !wanted.is_empty() && words(&self.name_with(&owners, *i)) == wanted);
        all.next().filter(|_| all.next().is_none()).map(|(_, n)| n.number)
    }

    /// The items with these words in their name, first those that begin with them. The second value says how many begin with them.
    pub fn named(&self, wanted: &str) -> (Vec<String>, usize) {
        let wanted = format!(" {} ", words(wanted).join(" "));
        let owners = self.owners();
        let (mut first, mut later) = (Vec::new(), Vec::new());
        for (i, node) in self.items.iter().enumerate().filter(|(_, n)| n.is_item() && !n.editable && !n.disabled) {
            let name = self.name_with(&owners, i);
            let line = format!("[{}] {} \"{}\"", node.number, node.role(), cut(name.clone(), 80));
            match format!(" {} ", words(&name).join(" ")).find(&wanted) {
                _ if wanted.trim().is_empty() => {}
                Some(0) => first.push(line),
                Some(_) => later.push(line),
                None => {}
            }
        }
        let begin = first.len();
        first.extend(later);
        (first, begin)
    }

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
                    line.push_str(&format!(" value=\"{}\"", cut(squash(&node.text), 300)));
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
        // A game often gives only its name: a few words and nothing to tap.
        let body = &out[start..];
        if body.len() < FEW && !body.lines().any(|line| line.starts_with('[')) {
            out.push_str("This app gives no text. Use see.\n");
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
    fn knows_the_search_of_an_app_and_who_is_meant() {
        let s = screen(json!([
            { "ref": 1, "class": "android.widget.ImageButton", "clickable": true, "description": "Voice search" },
            { "ref": 2, "class": "android.view.ViewGroup", "clickable": true, "id": "com.whatsapp:id/my_search_bar" },
            { "ref": 3, "parent": 1, "text": "Ask Meta AI or Search" },
            { "ref": 4, "class": "android.view.ViewGroup", "clickable": true },
            { "ref": 5, "parent": 3, "text": "Papa" },
            { "ref": 6, "parent": 3, "text": "Mummy kahan hai?" },
            { "ref": 7, "class": "android.view.ViewGroup", "clickable": true },
            { "ref": 8, "parent": 6, "text": "Mummy ❤️" },
            { "ref": 9, "parent": 6, "text": "Khana kha liya?" },
            { "ref": 10, "class": "android.widget.EditText", "editable": true, "hint": "Message" },
        ]));
        assert_eq!(s.search_button(&[]).unwrap().number, 2);
        assert!(s.search_button(&[2]).is_none() && s.search_field().is_none());
        let (lines, begin) = s.named("mummy");
        assert_eq!((lines.len(), begin), (2, 1));
        assert!(lines[0].starts_with("[7] "), "{lines:?}");
        assert!(s.named("Mum").0.is_empty() && s.named(" ").0.is_empty());
        let s = screen(json!([
            { "ref": 1, "class": "android.widget.ImageView", "clickable": true, "description": "खोजें" },
            { "ref": 2, "class": "android.view.View", "clickable": true, "text": "मम्मी, नमस्ते" },
            { "ref": 3, "class": "android.widget.EditText", "editable": true, "id": "in.test:id/search_src_text" },
        ]));
        assert_eq!((s.search_button(&[]).unwrap().number, s.search_field().unwrap().number, s.named("मम्मी").1), (1, 3, 1));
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

    #[test]
    fn finds_a_search_bar_that_only_shows_an_example() {
        let item = |number: i64, name: &str, r#box: [i32; 4]| Node { number, description: name.into(), clickable: true, r#box, ..Node::default() };
        // As on the first page of a shop: the address, the bar, a banner.
        let items = vec![item(1, "Hostel, Main Road", [44, 277, 805, 354]), item(2, "watches", [169, 428, 834, 478]), item(3, "", [45, 750, 1035, 1230])];
        let screen = Screen { items, width: 1080, height: 2400, ..Screen::default() };
        assert!(screen.search_button(&[]).is_none());
        assert_eq!(screen.search_bar(&[]).unwrap().number, 2);
        assert!(screen.search_bar(&[2]).is_none(), "the address is no search");
        // What comes after a tap on an address.
        let field = Node { number: 4, editable: true, hint: "Search by area, street name".into(), ..Node::default() };
        let title = Node { number: 5, text: "Select delivery address".into(), ..Node::default() };
        let place = Screen { items: vec![title, Node { hint: String::new(), ..field.clone() }], ..Screen::default() };
        assert!(place.only_field().is_none());
        for (text, says) in
            [("Sorry! We don’t deliver here", true), ("We've temporarily shut down services in your area", true), ("Delivery in 10 minutes", false)]
        {
            let shop = Screen { items: vec![Node { text: text.into(), ..Node::default() }], ..Screen::default() };
            assert_eq!(shop.brings_nothing().is_some(), says, "{text}");
        }
        assert!(Screen { items: vec![field], ..Screen::default() }.search_field().is_none());
        assert_eq!((screen.only_named("Watches"), screen.only_named("shoes")), (Some(2), None));
    }

    #[test]
    fn finds_the_field_in_a_frame_and_no_other_one() {
        let item = |number, editable, place| Node { number, editable, r#box: place, ..Node::default() };
        let screen = |field| Screen { items: vec![item(1, false, [40, 100, 900, 220]), item(2, true, field)], ..Screen::default() };
        assert_eq!(screen([120, 110, 800, 210]).field_inside(1), Some(2));
        assert_eq!(screen([40, 1900, 900, 2000]).field_inside(1), None, "a message field below is not in it");
    }
}
