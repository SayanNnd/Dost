//! What the agent may do with this computer. The driver handles other programs, the app handles addresses, folders and pictures.
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use dost_core::{
    Error, LocalBoxFuture, Result,
    agent::{
        computer_tools::{Computer, Item, Window, computer_tools},
        prompt::DESKTOP,
        run::UNCHANGED,
        tool::{Args, web_address, yes},
    },
    engine::Hands,
    rt::{ms, sleep},
    settings::Settings,
};
use serde_json::{Value, json};
use url::Url;

use crate::{
    Driver,
    displays::display_tools,
    guarded::{enter_command, fill_private_field},
    pictures::{Known, Seen, Sight, picture_tools},
    web::web_tools,
};

const FOLDERS: [&str; 7] = ["home", "desktop", "documents", "downloads", "pictures", "music", "videos"];

/// What the app does for the agent.
pub trait World {
    fn open_external(&self, url: Url) -> LocalBoxFuture<'_, Result<()>>;
    fn open_folder(&self, name: String) -> LocalBoxFuture<'_, Result<()>>;
    /// Answers a question about a picture of the screen.
    fn look(&self, question: String) -> LocalBoxFuture<'_, Result<String>>;
    /// Answers a question about a picture of this part of the screen.
    fn look_at(&self, _area: Value, question: String) -> LocalBoxFuture<'_, Result<String>> {
        self.look(question)
    }
    /// Lists everything that can be used in this part of the screen. `known` is the small copy of the last look.
    fn scene(&self, _area: Value, _known: Vec<u8>) -> LocalBoxFuture<'_, Result<Seen>> {
        Box::pin(async { Ok(Seen::Plain) })
    }
    /// Finds things in a picture of the window with this area.
    fn find(&self, _area: Value, _targets: Vec<String>) -> LocalBoxFuture<'_, Result<Sight>> {
        Box::pin(async { Err(Error::new("Dost cannot take pictures here.")) })
    }
    /// A very small copy of the picture of a window, to see if it changed.
    fn glance(&self, _area: Value) -> LocalBoxFuture<'_, Result<Vec<u8>>> {
        Box::pin(async { Err(Error::new("Dost cannot take pictures here.")) })
    }
    /// Dost's own window lets clicks go to the program behind it.
    fn let_through(&self, _on: bool) {}
    /// Asks the user for a private value in Dost's own window. None means no. The value goes only to the driver.
    fn ask_secret(&self, _place: String) -> LocalBoxFuture<'_, Result<Option<String>>> {
        Box::pin(async { Ok(None) })
    }
    /// True when `read_web` works here.
    fn reads_web(&self) -> bool {
        false
    }
    /// Opens a public website where the user does not see it, and gives its url, title, text and links.
    fn read_web(&self, _: Url) -> LocalBoxFuture<'_, Result<Value>> {
        Box::pin(async { Err(Error::new("Dost cannot read the web in the background here.")) })
    }
    /// Shows the item that Dost is about to use. The box has x, y, width and height.
    fn ring(&self, area: Value) -> LocalBoxFuture<'_, ()>;
    /// Shows where an item is, long enough for the user to read the label.
    fn point(&self, area: Value, _label: String) -> LocalBoxFuture<'_, ()> {
        self.ring(area)
    }
}

pub struct Desktop<W> {
    pub(crate) driver: Rc<Driver>,
    pub(crate) world: W,
    /// The user filled a private field, so a picture could show it.
    pub(crate) filled: Cell<bool>,
    /// The user lets Dost send pictures.
    pub(crate) pictures: Cell<bool>,
    pub(crate) scene: RefCell<Option<Known>>,
    /// The user lets Dost work on all displays.
    pub(crate) screens: Cell<bool>,
    last: RefCell<String>,
}

impl<W: World + 'static> Desktop<W> {
    pub fn new(driver: Rc<Driver>, world: W) -> Rc<Self> {
        Rc::new(Self {
            driver,
            world,
            filled: Cell::new(false),
            pictures: Cell::new(false),
            scene: RefCell::default(),
            screens: Cell::new(false),
            last: RefCell::default(),
        })
    }

    /// What the engine needs to work with this computer.
    pub fn hands(self: &Rc<Self>, settings: &Settings) -> Hands {
        let computer = self.clone();
        let mut tools = computer_tools(self.clone());
        if self.world.reads_web() {
            tools.extend(web_tools(self));
        }
        self.pictures.set(settings.pictures);
        if settings.pictures {
            tools.extend(picture_tools(self));
        }
        self.screens.set(settings.screens);
        if settings.screens {
            let own = display_tools(self);
            tools.retain(|tool| own.iter().all(|o| o.name != tool.name));
            tools.extend(own);
        }
        if settings.fill_private {
            tools.push(fill_private_field(self));
        }
        if settings.use_terminals && cfg!(windows) {
            tools.push(enter_command(self));
        }
        Hands {
            system: DESKTOP,
            tools,
            place: Box::new(move || {
                let computer = computer.clone();
                Box::pin(async move { Ok(computer.front().await?.title) })
            }),
        }
    }
}

impl<W: World> Desktop<W> {
    pub(crate) async fn may_take_picture(&self) -> Result<()> {
        if self.filled.get() && self.driver.call("private_shown", json!({})).await? == true {
            return Err(Error::new("A private value of the user is on the screen, so Dost takes no picture now."));
        }
        Ok(())
    }
}

/// The driver answers most commands with one sentence.
fn sentence(value: Value) -> String {
    if let Value::String(text) = value { text } else { value.to_string() }
}

impl<W: World> Computer for Desktop<W> {
    fn view(&self) -> LocalBoxFuture<'_, Result<String>> {
        Box::pin(async {
            let mut view = self.driver.call("view", json!({})).await?;
            let mut text = sentence(view["text"].take());
            if self.screens.get() {
                text.insert_str(0, &self.display_line().await);
            }
            text.push_str(&self.picture_lines(&view).await);
            self.last.replace(text.clone());
            Ok(text)
        })
    }

    /// If nothing changed yet, the program may be slow, so look one more time.
    fn view_after(&self) -> LocalBoxFuture<'_, Result<String>> {
        Box::pin(async {
            let before = self.last.borrow().clone();
            sleep(ms(400)).await;
            let after = self.view().await?;
            // A picture already got its time, and it tells by itself that nothing changed.
            if after != before || self.scene.borrow().is_some() {
                return Ok(after);
            }
            sleep(ms(900)).await;
            let after = self.view().await?;
            Ok(if after == before { format!("{UNCHANGED}{after}") } else { after })
        })
    }

    fn point(&self, item: Value, label: String) -> LocalBoxFuture<'_, Result<String>> {
        Box::pin(async move {
            let area = self.driver.call("describe", json!({ "ref": item })).await?["box"].take();
            if !area.is_object() {
                return Err(Error::new("Dost does not know where that item is on the screen."));
            }
            self.world.point(area, label).await;
            Ok("The user now sees a frame and a label on the item. Nothing was clicked.".into())
        })
    }

    fn describe(&self, item: Value) -> LocalBoxFuture<'_, Result<Item>> {
        Box::pin(async move {
            if let Some(item) = self.picture_item(&item) {
                return item;
            }
            Ok(serde_json::from_value(self.driver.call("describe", json!({ "ref": item })).await?)?)
        })
    }

    fn front(&self) -> LocalBoxFuture<'_, Result<Item>> {
        Box::pin(async { Ok(serde_json::from_value(self.driver.call("view", json!({})).await?)?) })
    }

    fn windows(&self) -> LocalBoxFuture<'_, Result<Vec<Window>>> {
        Box::pin(async { Ok(serde_json::from_value(self.driver.call("windows", json!({})).await?)?) })
    }

    fn act(&self, name: &'static str, args: Args) -> LocalBoxFuture<'_, Result<String>> {
        Box::pin(async move {
            let number = args.get("ref").cloned().unwrap_or_default();
            if name == "click" && self.picture_item(&number).is_some() {
                return self.click_picture(number, yes(&args, "double")).await;
            }
            if name == "click" || name == "type" {
                let area = self.driver.call("describe", json!({ "ref": args.get("ref") })).await?["box"].take();
                if area.is_object() {
                    self.world.ring(area).await;
                }
            }
            Ok(sentence(self.driver.call(name, Value::Object(args)).await?))
        })
    }

    fn website(&self, address: String) -> LocalBoxFuture<'_, Result<String>> {
        Box::pin(async move {
            let url = web_address(&address)?;
            let host = url[url::Position::BeforeHost..url::Position::AfterPort].to_owned();
            self.world.open_external(url).await?;
            sleep(ms(1200)).await;
            Ok(format!("Opened {host}."))
        })
    }

    fn folder(&self, name: String) -> LocalBoxFuture<'_, Result<String>> {
        Box::pin(async move {
            if !FOLDERS.contains(&name.as_str()) {
                return Err(Error::new(format!("Folders: {}.", FOLDERS.join(", "))));
            }
            self.world.open_folder(name.clone()).await?;
            Ok(format!("Opened {name}."))
        })
    }

    fn look(&self, question: String) -> LocalBoxFuture<'_, Result<String>> {
        Box::pin(async move {
            self.may_take_picture().await?;
            self.world.look(question).await
        })
    }
}
