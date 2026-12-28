//! A small client for AT-SPI 2, the D-Bus interface that screen readers use on Linux. Each program that shows its
//! contents to screen readers is on the accessibility bus, with one object for each control.
use std::{collections::HashMap, time::Duration};

use zbus::{
    blocking::{Connection, connection::Builder},
    export::serde::Serialize,
    zvariant::{DynamicDeserialize, DynamicType, OwnedObjectPath, OwnedValue, Value},
};

use crate::Result;

// Roles and states, as AT-SPI 2 numbers them.
pub const ALERT: u32 = 2;
pub const CANVAS: u32 = 6;
pub const CAPTION: u32 = 81;
pub const CHECK_BOX: u32 = 7;
pub const CHECK_MENU_ITEM: u32 = 8;
pub const COMBO_BOX: u32 = 11;
pub const DOCUMENT_TEXT: u32 = 94;
pub const DOCUMENT_WEB: u32 = 95;
pub const DIALOG: u32 = 16;
pub const DRAWING_AREA: u32 = 18;
pub const ENTRY: u32 = 79;
pub const FRAME: u32 = 23;
pub const HEADING: u32 = 83;
pub const LABEL: u32 = 29;
pub const LINK: u32 = 88;
pub const LIST_ITEM: u32 = 32;
pub const MENU: u32 = 33;
pub const MENU_ITEM: u32 = 35;
pub const PAGE_TAB: u32 = 37;
pub const PARAGRAPH: u32 = 73;
pub const PASSWORD_TEXT: u32 = 40;
pub const POPUP_MENU: u32 = 41;
pub const PUSH_BUTTON: u32 = 43;
pub const PUSH_BUTTON_MENU: u32 = 129;
pub const RADIO_BUTTON: u32 = 44;
pub const RADIO_MENU_ITEM: u32 = 45;
pub const SCROLL_BAR: u32 = 48;
pub const SECTION: u32 = 85;
pub const SLIDER: u32 = 51;
pub const SPIN_BUTTON: u32 = 52;
pub const STATIC: u32 = 116;
pub const TABLE_CELL: u32 = 56;
pub const TERMINAL: u32 = 60;
pub const TEXT: u32 = 61;
pub const TOGGLE_BUTTON: u32 = 62;
pub const TREE_ITEM: u32 = 91;
pub const WINDOW: u32 = 69;

pub const ACTIVE: u32 = 1;
pub const CHECKED: u32 = 4;
pub const EDITABLE: u32 = 7;
pub const ENABLED: u32 = 8;
pub const FOCUSED: u32 = 12;
pub const MULTI_LINE: u32 = 17;
pub const PRESSED: u32 = 20;
pub const SELECTED: u32 = 23;
pub const SHOWING: u32 = 25;
pub const VISIBLE: u32 = 30;

const LABELLED_BY: u32 = 2;
const EMBEDS: u32 = 13;

const ACCESSIBLE: &str = "org.a11y.atspi.Accessible";
const ACTION: &str = "org.a11y.atspi.Action";
const COMPONENT: &str = "org.a11y.atspi.Component";
const EDITABLE_TEXT: &str = "org.a11y.atspi.EditableText";
const TEXT_IFACE: &str = "org.a11y.atspi.Text";

/// An object: the name of its program on the bus, and its path there.
pub type Node = (String, OwnedObjectPath);

#[derive(Clone, Copy, Default)]
pub struct States(u64);

impl States {
    pub fn has(self, state: u32) -> bool {
        self.0 >> state & 1 == 1
    }
}

#[derive(Clone)]
pub struct Bus(Connection);

impl Bus {
    pub fn open() -> Result<Self> {
        let failed = |e: zbus::Error| format!("Dost cannot reach the accessibility bus of the desktop: {e}");
        let session = Connection::session().map_err(failed)?;
        let reply = session.call_method(Some("org.a11y.Bus"), "/org/a11y/bus", Some("org.a11y.Bus"), "GetAddress", &()).map_err(failed)?;
        let address: String = reply.body().deserialize().map_err(failed)?;
        // Browsers, Electron and Qt programs show their contents to screen readers only when this is on, and only when
        // they start after it. Screen readers such as Orca turn it on too.
        let on = ("org.a11y.Status", "IsEnabled", Value::from(true));
        let _ = session.call_method(Some("org.a11y.Bus"), "/org/a11y/bus", Some("org.freedesktop.DBus.Properties"), "Set", &on);
        // A program that hangs must not hang Dost.
        let bus = Builder::address(address.as_str()).and_then(|b| b.method_timeout(Duration::from_secs(3)).build()).map_err(failed)?;
        Ok(Self(bus))
    }

    fn call<R>(&self, (app, path): &Node, iface: &str, method: &str, body: &(impl Serialize + DynamicType)) -> zbus::Result<R>
    where
        R: for<'d> DynamicDeserialize<'d>,
    {
        self.0.call_method(Some(app.as_str()), path.as_str(), Some(iface), method, body)?.body().deserialize()
    }

    fn get<T: TryFrom<OwnedValue>>(&self, node: &Node, iface: &str, name: &str) -> Option<T> {
        let value: OwnedValue = self.call(node, "org.freedesktop.DBus.Properties", "Get", &(iface, name)).ok()?;
        T::try_from(value).ok()
    }

    /// The programs on the bus.
    pub fn apps(&self) -> Vec<Node> {
        let root = OwnedObjectPath::try_from("/org/a11y/atspi/accessible/root").expect("a path");
        self.children(&("org.a11y.atspi.Registry".into(), root))
    }

    pub fn pid_of(&self, app: &str) -> Option<u32> {
        let ask = "GetConnectionUnixProcessID";
        let reply = self.0.call_method(Some("org.freedesktop.DBus"), "/org/freedesktop/DBus", Some("org.freedesktop.DBus"), ask, &(app,)).ok()?;
        reply.body().deserialize().ok()
    }

    pub fn children(&self, node: &Node) -> Vec<Node> {
        let all: Vec<Node> = self.call(node, ACCESSIBLE, "GetChildren", &()).unwrap_or_default();
        all.into_iter().filter(|(_, path)| !path.as_str().ends_with("/null")).collect()
    }

    pub fn role(&self, node: &Node) -> zbus::Result<u32> {
        self.call(node, ACCESSIBLE, "GetRole", &())
    }

    pub fn states(&self, node: &Node) -> States {
        let bits: Vec<u32> = self.call(node, ACCESSIBLE, "GetState", &()).unwrap_or_default();
        States(bits.iter().take(2).enumerate().fold(0, |all, (i, part)| all | u64::from(*part) << (32 * i)))
    }

    pub fn name(&self, node: &Node) -> String {
        self.get(node, ACCESSIBLE, "Name").unwrap_or_default()
    }

    pub fn parent(&self, node: &Node) -> Option<Node> {
        self.get::<Node>(node, ACCESSIBLE, "Parent").filter(|(_, path)| !path.as_str().ends_with("/null"))
    }

    fn related(&self, node: &Node, relation: u32) -> Vec<Node> {
        let relations: Vec<(u32, Vec<Node>)> = self.call(node, ACCESSIBLE, "GetRelationSet", &()).unwrap_or_default();
        relations.into_iter().filter(|(kind, _)| *kind == relation).flat_map(|(_, targets)| targets).collect()
    }

    /// The names of the labels of a field. GTK names a field only through its label.
    pub fn labels(&self, node: &Node) -> String {
        self.related(node, LABELLED_BY).iter().map(|label| self.name(label)).collect::<Vec<_>>().join(" ")
    }

    /// What a window shows from another tree: Chromium names its page so.
    pub fn embedded(&self, node: &Node) -> Vec<Node> {
        self.related(node, EMBEDS)
    }

    /// The facts that a program adds, such as "id" in a web page.
    pub fn attributes(&self, node: &Node) -> HashMap<String, String> {
        self.call(node, ACCESSIBLE, "GetAttributes", &()).unwrap_or_default()
    }

    /// x, y, width and height on the screen. It fails when the object is gone.
    pub fn extents(&self, node: &Node) -> zbus::Result<(i32, i32, i32, i32)> {
        self.call(node, COMPONENT, "GetExtents", &(0_u32,))
    }

    /// The child at a place of the screen.
    pub fn child_at(&self, node: &Node, (x, y): (i32, i32)) -> Option<Node> {
        let found: Node = self.call(node, COMPONENT, "GetAccessibleAtPoint", &(x, y, 0_u32)).ok()?;
        Some(found).filter(|found| found != node && !found.1.as_str().ends_with("/null"))
    }

    /// The other windows of the program of this one. An open menu can be one.
    pub fn siblings(&self, node: &Node) -> Vec<Node> {
        let root = OwnedObjectPath::try_from("/org/a11y/atspi/accessible/root").expect("a path");
        self.children(&(node.0.clone(), root)).into_iter().filter(|other| other != node).collect()
    }

    pub fn grab_focus(&self, node: &Node) -> bool {
        self.call(node, COMPONENT, "GrabFocus", &()).unwrap_or(false)
    }

    pub fn scroll_to(&self, node: &Node) {
        let _: zbus::Result<bool> = self.call(node, COMPONENT, "ScrollTo", &(6_u32,)); // Anywhere on the screen.
    }

    pub fn text(&self, node: &Node, limit: i32) -> Option<String> {
        let count: i32 = self.get(node, TEXT_IFACE, "CharacterCount")?;
        self.call(node, TEXT_IFACE, "GetText", &(0_i32, count.min(limit))).ok()
    }

    /// Writes into a field without keys. False when the program does not take it: Chromium does not.
    pub fn write(&self, node: &Node, text: &str, replace: bool) -> bool {
        let interfaces: Vec<String> = self.call(node, ACCESSIBLE, "GetInterfaces", &()).unwrap_or_default();
        if !interfaces.iter().any(|i| i == EDITABLE_TEXT) {
            return false;
        }
        if replace {
            return self.call(node, EDITABLE_TEXT, "SetTextContents", &(text,)).unwrap_or(false);
        }
        let count = self.get::<i32>(node, TEXT_IFACE, "CharacterCount").unwrap_or(0);
        let at = self.get::<i32>(node, TEXT_IFACE, "CaretOffset").filter(|at| (0..=count).contains(at)).unwrap_or(count);
        // The length is in bytes, as ATK counts it.
        self.call(node, EDITABLE_TEXT, "InsertText", &(at, text, text.len() as i32)).unwrap_or(false)
    }

    /// The names of the actions, such as "click", "press" or "jump".
    pub fn actions(&self, node: &Node) -> Vec<String> {
        let all: Vec<(String, String, String)> = self.call(node, ACTION, "GetActions", &()).unwrap_or_default();
        all.into_iter().map(|(name, _, _)| name).collect()
    }

    pub fn act(&self, node: &Node, index: usize) -> zbus::Result<bool> {
        self.call(node, ACTION, "DoAction", &(index as i32,))
    }

    pub fn value(&self, node: &Node) -> Option<f64> {
        self.get(node, "org.a11y.atspi.Value", "CurrentValue")
    }

    /// The address of a web page, as the browser knows it.
    pub fn address(&self, node: &Node) -> String {
        let mut facts: HashMap<String, String> = self.call(node, "org.a11y.atspi.Document", "GetAttributes", &()).unwrap_or_default();
        facts.remove("URI").or_else(|| facts.remove("DocURL")).unwrap_or_default()
    }

    /// The address that a link goes to.
    pub fn link(&self, node: &Node) -> String {
        self.call(node, "org.a11y.atspi.Hyperlink", "GetURI", &(0_i32,)).unwrap_or_default()
    }
}

/// The program did not answer in time.
pub fn is_slow(error: &zbus::Error) -> bool {
    matches!(error, zbus::Error::InputOutput(e) if e.kind() == std::io::ErrorKind::TimedOut)
}
