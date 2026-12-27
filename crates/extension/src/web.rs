//! Reads a website in a tab behind the others. The page that the user looks at stays in front, and the tab closes again.
use std::{cell::Cell, time::Duration};

use dost_core::{
    Error, LocalBoxFuture, Result,
    agent::web::{Url, Web, is_public},
    rt::{ms, sleep, spawn, within},
};
use js_sys::Promise;
use serde_json::{Value, json};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

use crate::{
    browser::{Browser, Tab, from_js, problem, update_tab},
    to_js,
};

const LIMIT: Duration = Duration::from_secs(10);
/// How often a page that finished loading may refuse to be read. Chrome does not let extensions read an error page or a PDF.
const REFUSALS: u32 = 4;

#[wasm_bindgen]
extern "C" {
    /// One end of a line to the service worker. Chrome cuts it when the panel closes.
    type Port;
    #[wasm_bindgen(method, catch)]
    fn disconnect(this: &Port) -> Result<(), JsValue>;
    #[wasm_bindgen(js_namespace = ["chrome", "runtime"], js_name = connect, catch)]
    fn connect(options: &JsValue) -> Result<Port, JsValue>;
    #[wasm_bindgen(js_namespace = ["chrome", "tabs"], js_name = create, catch)]
    fn make_tab(options: &JsValue) -> Result<Promise, JsValue>;
    #[wasm_bindgen(js_namespace = ["chrome", "tabs"], js_name = get, catch)]
    async fn get_tab(id: i32) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_namespace = ["chrome", "tabs"], js_name = remove, catch)]
    async fn remove_tab(id: i32) -> Result<JsValue, JsValue>;
}

/// A tab that the user does not look at. It closes when this is dropped: at the end, after an error, a time-out or a stop.
struct Behind {
    /// Chrome's answer, and not the tab, because a stop can come before Chrome made the tab.
    made: Promise,
    /// When the panel itself closes, nothing here runs any more. Then background.js closes the tab.
    line: Option<Port>,
}

impl Behind {
    fn open(window: i32, url: &Url) -> Result<Self> {
        let options = json!({ "url": url.as_str(), "active": false, "windowId": window });
        Ok(Self { made: make_tab(&to_js(&options)).map_err(problem)?, line: None })
    }

    async fn id(&mut self) -> Result<i32> {
        let tab: Tab = from_js(JsFuture::from(self.made.clone()).await.map_err(problem)?)?;
        self.line = connect(&to_js(&json!({ "name": format!("reader {}", tab.id) }))).ok();
        let _ = update_tab(tab.id, &to_js(&json!({ "muted": true }))).await;
        Ok(tab.id)
    }
}

impl Drop for Behind {
    fn drop(&mut self) {
        let (made, line) = (self.made.clone(), self.line.take());
        spawn(async move {
            if let Ok(tab) = JsFuture::from(made).await
                && let Ok(tab) = from_js::<Tab>(tab)
            {
                let _ = remove_tab(tab.id).await;
            }
            if let Some(line) = line {
                let _ = line.disconnect();
            }
        });
    }
}

/// True when a tab left the public web, for example after a redirect.
fn left_the_web(address: &str) -> bool {
    !address.is_empty() && address != "about:blank" && !Url::parse(address).is_ok_and(|url| is_public(&url))
}

/// Looks at the page until its text stays the same. `page` keeps the newest look, also when the time is over.
async fn watch(browser: &Browser, window: i32, url: &Url, page: &mut Value) -> Result<()> {
    let mut behind = Behind::open(window, url)?;
    let id = behind.id().await?;
    let (mut same, mut refused) = (0, 0_u32);
    loop {
        sleep(ms(250)).await;
        let tab: Tab = from_js(get_tab(id).await.map_err(problem)?)?;
        if left_the_web(&tab.url) || left_the_web(&tab.pending_url) {
            return Err(Error::new("Dost reads only public websites in the background."));
        }
        // The website did not answer yet.
        if tab.url.is_empty() || tab.url == "about:blank" {
            continue;
        }
        let Ok(now) = browser.in_tab(id, "read", json!([])).await else {
            refused += u32::from(tab.status == "complete");
            if refused >= REFUSALS {
                return Ok(());
            }
            continue;
        };
        let now: Value = from_js(now)?;
        // The page can go somewhere else after the look at the tab, so its own address counts too.
        if left_the_web(now["url"].as_str().unwrap_or_default()) {
            return Err(Error::new("Dost reads only public websites in the background."));
        }
        // Many pages write their text after they load, so wait until it stays the same.
        same = if now["length"] == page["length"] { same + 1 } else { 0 };
        let long = now["length"].as_u64().is_some_and(|n| n > 300);
        let ready = now["done"] == true && same >= if long { 2 } else { 8 };
        *page = now;
        if ready {
            return Ok(());
        }
    }
}

impl Web for Browser {
    const SHOW: Option<&'static str> = Some("open_url");

    fn pages(&self) -> &Cell<u32> {
        &self.pages
    }

    fn read_web(&self, url: Url) -> LocalBoxFuture<'_, Result<Value>> {
        Box::pin(async move {
            let window = self.tab().await?.window_id;
            let mut page = Value::Null;
            if let Some(Err(error)) = within(LIMIT, watch(self, window, &url, &mut page)).await {
                return Err(error);
            }
            if page["length"].as_u64().unwrap_or_default() == 0 {
                return Err(Error::new("The website did not open or has no text."));
            }
            Ok(page)
        })
    }
}
