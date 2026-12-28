//! What the agent may do with this computer. The driver handles other programs, the app handles addresses, folders and pictures.
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

use dost_core::{
    Error, LocalBoxFuture, Result,
    agent::{
        computer_tools::{Computer, Item, Window, computer_tools, focus_of},
        guide::guide_tool,
        prompt::DESKTOP,
        tool::{Args, web_address},
    },
    engine::Hands,
    rt::{ms, sleep},
    settings::Settings,
};
use serde_json::{Value, json};
use tokio::time::Instant;
use url::Url;

use crate::{
    Driver,
    displays::display_tools,
    draw::{Drawing, draw_tool, paint_tool},
    glide::{Point, approach},
    guarded::{enter_command, fill_private_field},
    pictures::{Known, Seen, Sight, picture_tools},
    terminal::run_command,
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
    /// Moves Dost's own cursor to the item that it is about to use, and frames it. The box has x, y, width and height.
    fn ring(&self, area: Value, tip: Point) -> LocalBoxFuture<'_, ()>;
    /// Keeps Dost's own cursor at the real mouse while Dost draws with it. It never ends by itself.
    fn follow(&self) -> LocalBoxFuture<'_, ()> {
        Box::pin(std::future::pending())
    }
    /// The action worked, so the cursor can show it.
    fn landed(&self) {}
    /// Draws over the screen. None takes the drawing away.
    fn draw(&self, drawing: Option<Drawing>) -> LocalBoxFuture<'_, Result<()>> {
        Box::pin(async move { if drawing.is_none() { Ok(()) } else { Err(Error::new("Dost cannot draw here.")) } })
    }
    /// Takes the drawing away at once, also when a stop drops the work that drew it.
    fn erase(&self) {}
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
    /// The last view as the driver gave it.
    pub(crate) raw: RefCell<Value>,
    /// Goes on as soon as the window is still, instead of after a fixed time.
    freefall: Cell<bool>,
    /// The program and title of the window in whose picture Dost worked last.
    pub(crate) played: RefCell<Value>,
    /// The last action already waited until the picture was still.
    pub(crate) settled: Cell<bool>,
    /// Actions in a row that changed nothing in the picture.
    pub(crate) useless: Cell<u32>,
    /// A drawing marks an item. The next action can move that item.
    pub(crate) marked: Cell<bool>,
    /// The box around which a lesson drew its circle.
    pub(crate) pointed: RefCell<Value>,
    /// The pages that the present request read in the background.
    pub(crate) pages: Cell<u32>,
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
            raw: RefCell::default(),
            freefall: Cell::new(false),
            played: RefCell::default(),
            settled: Cell::new(false),
            useless: Cell::new(0),
            marked: Cell::new(false),
            pointed: RefCell::default(),
            pages: Cell::new(0),
        })
    }

    /// What the engine needs to work with this computer.
    pub fn hands(self: &Rc<Self>, settings: &Settings) -> Hands {
        let computer = self.clone();
        let mut tools = computer_tools(self.clone());
        tools.push(draw_tool(self));
        tools.push(paint_tool(self));
        tools.push(guide_tool(self.clone()));
        if self.world.reads_web() && settings.background_lookup {
            tools.extend(web_tools(self));
        }
        self.pictures.set(settings.pictures);
        self.freefall.set(settings.freefall);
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
        if settings.run_commands && cfg!(any(windows, target_os = "linux")) {
            tools.push(run_command(self));
        }
        if settings.use_terminals && cfg!(any(windows, target_os = "linux")) {
            tools.push(enter_command(self));
        }
        Hands {
            system: DESKTOP,
            tools,
            // The engine asks for this once, at the start of a request.
            place: Box::new(move || {
                computer.pages.set(0);
                computer.useless.set(0);
                let computer = computer.clone();
                Box::pin(async move { Ok(computer.front().await?.title) })
            }),
        }
    }
}

impl<W: World> Desktop<W> {
    /// Makes the text for the model from a view of the driver.
    async fn shown(&self, mut view: Value) -> String {
        self.raw.replace(view.clone());
        let mut text = sentence(view["text"].take());
        if self.screens.get() {
            text.insert_str(0, &self.display_line().await);
        }
        text.push_str(&self.picture_lines(&view).await);
        self.last.replace(text.clone());
        text
    }

    pub(crate) async fn may_take_picture(&self) -> Result<()> {
        if self.filled.get() && self.driver.call("private_shown", json!({})).await? == true {
            return Err(Error::new("A private value of the user is on the screen, so Dost takes no picture now."));
        }
        Ok(())
    }
}

/// Looks again and again, and gives the first view that is new and still. After `FIXED` a new view is enough, and after
/// `LONGEST` any view: these are the times without Freefall, so this never waits longer.
pub async fn still(before: &Value, look: impl AsyncFn() -> Result<Value>) -> Result<Value> {
    const EVERY: Duration = Duration::from_millis(90);
    const FIXED: Duration = Duration::from_millis(400);
    const LONGEST: Duration = Duration::from_millis(1300);
    let same = |a: &Value, b: &Value| ["app", "title", "text"].iter().all(|key| a[*key] == b[*key]);
    let start = Instant::now();
    let (mut last, mut calm) = (Value::Null, 0);
    loop {
        sleep(EVERY).await;
        let waited = start.elapsed();
        let now = look().await?;
        calm = if same(&now, &last) { calm + 1 } else { 0 };
        // A new window is often empty for a moment, so it must be the same for longer.
        let wanted = if now["app"] == before["app"] && now["title"] == before["title"] { 1 } else { 2 };
        if waited >= LONGEST || (!same(&now, before) && (calm >= wanted || waited >= FIXED)) {
            return Ok(now);
        }
        last = now;
    }
}

/// The driver answers most commands with one sentence.
fn sentence(value: Value) -> String {
    if let Value::String(text) = value { text } else { value.to_string() }
}

impl<W: World> Computer for Desktop<W> {
    fn view(&self) -> LocalBoxFuture<'_, Result<String>> {
        Box::pin(async {
            let view = self.driver.call("view", json!({})).await?;
            Ok(self.shown(view).await)
        })
    }

    /// If nothing changed yet, the program may be slow, so look one more time.
    fn view_after(&self) -> LocalBoxFuture<'_, Result<String>> {
        Box::pin(async {
            if self.settled.take() {
                return self.view().await;
            }
            // A picture changes without a change in the text, so it keeps the fixed time.
            if self.freefall.get() && self.scene.borrow().is_none() {
                let before = self.raw.borrow().clone();
                let view = still(&before, async || self.driver.call("view", json!({})).await).await?;
                return Ok(self.shown(view).await);
            }
            let before = self.last.borrow().clone();
            sleep(ms(400)).await;
            let after = self.view().await?;
            // A picture already got its time, and it tells by itself that nothing changed.
            if after != before || self.scene.borrow().is_some() {
                return Ok(after);
            }
            sleep(ms(900)).await;
            self.view().await
        })
    }

    fn meant(&self, args: Args) -> Args {
        self.full_number(args)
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
        Box::pin(async {
            let view = self.driver.call("view", json!({})).await?;
            let focus = focus_of(view["text"].as_str().unwrap_or_default());
            Ok(Item { focus, ..serde_json::from_value(view)? })
        })
    }

    fn under(&self) -> LocalBoxFuture<'_, Result<Item>> {
        Box::pin(async { Ok(serde_json::from_value(self.driver.call("under", json!({})).await?)?) })
    }

    fn windows(&self) -> LocalBoxFuture<'_, Result<Vec<Window>>> {
        Box::pin(async { Ok(serde_json::from_value(self.driver.call("windows", json!({})).await?)?) })
    }

    fn playing(&self) -> bool {
        self.window_of_picture().is_some_and(|window| window == *self.played.borrow())
    }

    fn act(&self, name: &'static str, args: Args) -> LocalBoxFuture<'_, Result<String>> {
        Box::pin(async move {
            if self.marked.take() {
                let _ = self.world.draw(None).await;
            }
            if matches!(name, "press" | "mouse")
                && let Some(window) = self.window_of_picture()
            {
                self.played.replace(window);
            }
            let args = if name == "click" { self.meant(args) } else { args };
            let number = args.get("ref").cloned().unwrap_or_default();
            if name == "click" && self.picture_item(&number).is_some() {
                return self.click_picture(number, args).await;
            }
            if name == "click" || name == "type" {
                let look = async || self.driver.call("describe", json!({ "ref": number })).await;
                approach(look, async |area, tip| self.world.ring(area, tip).await).await?;
                let done = self.driver.call(name, Value::Object(args)).await?;
                self.world.landed();
                return Ok(sentence(done));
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
