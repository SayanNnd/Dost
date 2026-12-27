//! What a lesson needs from this computer: the text of the window in front, and a circle around an item. Nothing here
//! can click or type.
use dost_core::{
    LocalBoxFuture, Result,
    agent::{guide::Screen, tool::Args},
};
use serde_json::{Value, json};

use crate::{Desktop, World, draw::LONGEST};

impl<W: World + 'static> Screen for Desktop<W> {
    /// Without the pictures of `view`: the lesson looks often, and nothing of it leaves the computer.
    fn read_now(&self) -> LocalBoxFuture<'_, Result<String>> {
        Box::pin(async { Ok(self.driver.call("view", json!({})).await?["text"].as_str().unwrap_or_default().to_owned()) })
    }

    fn circle(&self, item: Option<u64>) -> LocalBoxFuture<'_, Result<()>> {
        Box::pin(async move {
            let Some(item) = item else { return Ok(()) };
            let area = self.box_of(&Value::from(item)).await?;
            // To draw the same circle again would make it flicker.
            if *self.pointed.borrow() == area {
                return Ok(());
            }
            let marks = json!([{ "shape": "circle", "on": item }]);
            self.draw(&Args::from_iter([("marks".to_owned(), marks), ("seconds".to_owned(), LONGEST.into())])).await?;
            self.pointed.replace(area);
            Ok(())
        })
    }

    fn wipe(&self) {
        self.pointed.replace(Value::Null);
        self.marked.set(false);
        self.world.erase();
    }
}
