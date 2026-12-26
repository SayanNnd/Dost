//! Reads the web in a window that the user does not see. The rules and the tools are in the core, and the extension has the same ones.
use std::cell::Cell;

pub use dost_core::agent::web::{PAGES, is_public, is_public_ip, web_tools};
use dost_core::{LocalBoxFuture, Result, agent::web::Web};
use serde_json::Value;
use url::Url;

use crate::{Desktop, World};

impl<W: World> Web for Desktop<W> {
    fn read_web(&self, url: Url) -> LocalBoxFuture<'_, Result<Value>> {
        self.world.read_web(url)
    }

    fn pages(&self) -> &Cell<u32> {
        &self.pages
    }
}
