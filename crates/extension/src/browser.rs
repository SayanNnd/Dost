//! Dost's hands in Chrome: finds the tab the user is looking at, reads it and acts on it.
use std::{cell::Cell, rc::Rc};

use dost_core::{
    Error, Result,
    agent::{
        prompt::BROWSER,
        tool::{Args, web_address},
        web::web_tools,
    },
    engine::Hands,
    rt::{ms, now_ms, sleep, within},
    settings::Settings,
};
use js_sys::Function;
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use wasm_bindgen::{JsCast, prelude::*};
use wasm_bindgen_futures::JsFuture;

use crate::{
    to_js,
    tools::{fill_private_field, page_tools},
};

const SETTLE_MS: u64 = 350;
/// The page says when it rests. A page that goes away never answers.
const REST_LIMIT_MS: u64 = 3500;
const LOAD_LIMIT_MS: i64 = 8000;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = ["chrome", "windows"], js_name = getLastFocused, catch)]
    async fn last_window(options: &JsValue) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_namespace = ["chrome", "windows"], js_name = update, catch)]
    async fn update_window(id: i32, options: &JsValue) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_namespace = ["chrome", "tabs"], js_name = create, catch)]
    async fn create_tab(options: &JsValue) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_namespace = ["chrome", "tabs"], js_name = update, catch)]
    pub async fn update_tab(id: i32, options: &JsValue) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_namespace = ["chrome", "tabs"], js_name = goBack, catch)]
    async fn go_back(id: i32) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_namespace = ["chrome", "tabs"], js_name = query, catch)]
    async fn query_tabs(options: &JsValue) -> Result<JsValue, JsValue>;
}

/// What Chrome says when something fails.
pub fn problem(error: JsValue) -> Error {
    let message = error.dyn_ref::<js_sys::Error>().map(|e| String::from(e.message())).or_else(|| error.as_string());
    Error::Other(message.unwrap_or_else(|| "Chrome refused.".into()))
}

pub fn from_js<T: DeserializeOwned>(value: JsValue) -> Result<T> {
    serde_wasm_bindgen::from_value(value).map_err(|e| Error::new(e.to_string()))
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Tab {
    pub id: i32,
    pub window_id: i32,
    title: String,
    pub url: String,
    /// Where the tab goes next, before the page answers.
    pub pending_url: String,
    pub status: String,
    active: bool,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Window {
    tabs: Vec<Tab>,
}

/// An item on the page.
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Item {
    pub role: String,
    pub name: String,
    pub href: String,
    pub host: String,
    pub title: String,
}

#[derive(Deserialize)]
struct Done {
    ok: bool,
    text: String,
}

pub struct Browser {
    in_page: Function,
    /// The pages that the present request read behind the page in front.
    pub pages: Cell<u32>,
    /// The tab of the last view, or 0. The numbers of the items belong to it.
    seen: Cell<i32>,
}

impl Browser {
    /// What the engine needs to work with this browser.
    pub fn hands(in_page: Function, settings: &Settings) -> Hands {
        let browser = Rc::new(Self { in_page, pages: Cell::new(0), seen: Cell::new(0) });
        let mut tools = page_tools(&browser);
        if settings.background_lookup {
            tools.extend(web_tools(&browser));
        }
        if settings.fill_private {
            tools.push(fill_private_field(&browser));
        }
        Hands {
            system: BROWSER,
            tools,
            // The engine asks for this once, at the start of a request.
            place: Box::new(move || {
                browser.pages.set(0);
                let browser = browser.clone();
                Box::pin(async move {
                    let tab = browser.tab().await?;
                    let address: String = tab.url.split('?').next().unwrap_or_default().chars().take(120).collect();
                    Ok(format!("{} ({address})", tab.title))
                })
            }),
        }
    }

    /// The tab that the user looks at.
    pub async fn tab(&self) -> Result<Tab> {
        // Dost can run in its own small window, so look only at normal browser windows.
        let window: Window = from_js(last_window(&to_js(&json!({ "populate": true, "windowTypes": ["normal"] }))).await.map_err(problem)?)?;
        window.tabs.into_iter().find(|t| t.active).ok_or_else(|| Error::new("No browser tab is open."))
    }

    /// Runs a function of page.js in this tab.
    pub async fn in_tab(&self, tab: i32, name: &str, args: Value) -> Result<JsValue, JsValue> {
        let promise = self.in_page.call3(&JsValue::NULL, &tab.into(), &name.into(), &to_js(&args))?;
        JsFuture::from(promise.dyn_into::<js_sys::Promise>()?).await
    }

    async fn in_page(&self, name: &str, args: Value) -> Result<JsValue> {
        let tab = self.tab().await?;
        match name {
            "view" => self.seen.set(tab.id),
            "settled" => {}
            // [6] is another thing in another tab.
            _ if self.seen.get() != 0 && self.seen.get() != tab.id => {
                return Err(Error::new("Nothing was done, because another tab is in front now. Read the page again."));
            }
            _ => {}
        }
        self.in_tab(tab.id, name, args).await.map_err(|error| {
            let error = problem(error);
            let text = error.to_string().to_lowercase();
            if ["cannot be scripted", "cannot access", "chrome:", "extensions gallery", "error page"].iter().any(|w| text.contains(w)) {
                Error::new("Chrome does not let extensions read this tab. Open a website first with open_url.")
            } else {
                error
            }
        })
    }

    /// Waits until the page stops loading and rests, but not for ever: some pages never do.
    pub async fn settle(&self) -> Result<()> {
        let end = now_ms() + LOAD_LIMIT_MS;
        while now_ms() < end {
            if self.tab().await?.status == "complete" {
                if !matches!(within(ms(REST_LIMIT_MS), self.in_page("settled", json!([]))).await, Some(Ok(_))) {
                    sleep(ms(SETTLE_MS)).await; // The page goes away, or Chrome lets nobody in.
                }
                // A click on a link shows in the tab only after a moment.
                if self.tab().await?.status == "complete" {
                    return Ok(());
                }
            }
            sleep(ms(50)).await;
        }
        Ok(())
    }

    pub async fn view(&self) -> Result<String> {
        self.in_page("view", json!([])).await?.as_string().ok_or_else(|| Error::new("The page gave no text. Try again."))
    }

    /// None when the item is not on the page any more.
    pub async fn describe(&self, item: Value) -> Result<Option<Item>> {
        from_js(self.in_page("describe", json!([item])).await?)
    }

    pub async fn act(&self, name: &str, args: Args) -> Result<String> {
        let done: Done = from_js(self.in_page("act", json!([name, args])).await?)?;
        if done.ok { Ok(done.text) } else { Err(Error::Other(done.text)) }
    }

    /// The panel asks the user for the value and gives it to the page. The value never comes here.
    pub async fn fill_private(&self, item: Value) -> Result<String> {
        let done: Done = from_js(self.in_page("fillPrivate", json!([item])).await?)?;
        if done.ok { Ok(done.text) } else { Err(Error::Other(done.text)) }
    }

    pub async fn open(&self, address: &str, new_tab: bool) -> Result<String> {
        let url = web_address(address)?;
        let options = to_js(&json!({ "url": url.as_str() }));
        let opened = if new_tab { create_tab(&options).await } else { update_tab(self.tab().await?.id, &options).await };
        opened.map_err(problem)?;
        let port = url.port().map(|p| format!(":{p}")).unwrap_or_default();
        Ok(format!("Opened {}{port}.", url.host_str().unwrap_or_default()))
    }

    pub async fn back(&self) -> Result<String> {
        go_back(self.tab().await?.id).await.map_err(problem)?;
        Ok("Went back.".into())
    }

    pub async fn tabs(&self) -> Result<String> {
        let all: Vec<Tab> = from_js(query_tabs(&to_js(&json!({ "windowType": "normal" }))).await.map_err(problem)?)?;
        let lines: Vec<_> = all.iter().map(|t| format!("{}: {}{}", t.id, t.title, if t.active { " (open now)" } else { "" })).collect();
        Ok(lines.join("\n"))
    }

    pub async fn switch_to(&self, id: &str) -> Result<String> {
        let id = id.trim().parse().map_err(|_| Error::new("There is no such tab. List the tabs again."))?;
        let tab: Tab = from_js(update_tab(id, &to_js(&json!({ "active": true }))).await.map_err(problem)?)?;
        update_window(tab.window_id, &to_js(&json!({ "focused": true }))).await.map_err(problem)?;
        Ok(format!("Switched to \"{}\".", tab.title))
    }
}
