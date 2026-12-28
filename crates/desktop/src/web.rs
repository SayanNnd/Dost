//! Reads the web in a window that the user does not see. The rules and the tools are in the core, and the extension has the same ones.
use std::cell::Cell;

pub use dost_core::agent::web::{PAGES, is_public, is_public_ip, web_tools};
use dost_core::{LocalBoxFuture, Result, agent::web::Web};
use serde_json::Value;
use url::Url;

use crate::{Desktop, World};

/// Runs in the page that Dost reads: its text and its links. The Android app uses it too.
pub const LOOK: &str = r#"(() => {
    const main = document.querySelector('[data-testid=mainline], .react-results--main, #b_results, main, article, [role=main]');
    const from = main && main.innerText.length > 300 ? main : document.body;
    const links = new Map();
    for (const a of from?.querySelectorAll('a[href^=http]') ?? []) {
        const name = a.innerText.replace(/\s+/g, ' ').trim();
        if (name.length > 11 && !name.startsWith('http') && !links.has(a.href)) links.set(a.href, name);
        if (links.size > 60) break;
    }
    const text = (from?.innerText ?? '').replace(/[ \t]+/g, ' ').replace(/\s*\n\s*/g, '\n').trim();
    return { url: location.href, title: document.title, done: document.readyState === 'complete', length: text.length,
        text: text.slice(0, 8000), links: [...links].map(([url, name]) => ({ url, name })) };
})()"#;

impl<W: World> Web for Desktop<W> {
    fn read_web(&self, url: Url) -> LocalBoxFuture<'_, Result<Value>> {
        self.world.read_web(url)
    }

    fn pages(&self) -> &Cell<u32> {
        &self.pages
    }
}
