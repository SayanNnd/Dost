pub mod app;
pub mod browser;
pub mod github;
pub mod http;
pub mod linkedin;
pub mod managed;
pub mod pages;
pub mod sarvam;
pub mod sync;

use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

use serde_json::Value;

pub type Result<T, E = String> = std::result::Result<T, E>;

/// The folder of the repository.
pub fn root() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../..")).canonicalize().expect("the repository")
}

pub async fn sleep(ms: u64) {
    tokio::time::sleep(Duration::from_millis(ms)).await;
}

/// Asks until the answer is yes. Panics with the last answer when the time is over.
pub async fn wait_for<T: std::fmt::Debug>(what: &str, limit_ms: u64, mut ask: impl AsyncFnMut() -> Result<Option<T>>) -> T {
    let end = Instant::now() + Duration::from_millis(limit_ms);
    loop {
        let last = ask().await;
        if let Ok(Some(found)) = last {
            return found;
        }
        assert!(Instant::now() < end, "{what} did not happen in {limit_ms} ms. The last answer was {last:?}");
        sleep(50).await;
    }
}

/// A page that a test can look at: a window of the app, or a tab of Chromium. `eval` runs JavaScript and waits for promises.
pub trait Page {
    fn eval(&self, script: &str) -> impl Future<Output = Result<Value>>;

    /// Waits until a visible element fits, optionally one with this text. Returns its text.
    fn see(&self, selector: &str, text: &str) -> impl Future<Output = String> {
        self.see_within(selector, text, 20_000)
    }

    fn see_within(&self, selector: &str, text: &str, limit_ms: u64) -> impl Future<Output = String> {
        async move {
            // When it does not come, the failure says what the page showed instead.
            let script = format!(
                "[[...document.querySelectorAll({})].filter((e) => e.getClientRects().length && e.textContent.includes({})).map((e) => e.textContent)[0] ?? null, \
                 `${{document.body.dataset.state ?? ''}}: ${{document.body.textContent.replace(/\\s+/g, ' ').slice(0, 1500)}}`]",
                Value::from(selector),
                Value::from(text)
            );
            wait_for(&format!("{selector} {text:?}"), limit_ms, async || {
                let answer = self.eval(&script).await?;
                answer[0].as_str().map(|found| Some(found.to_owned())).ok_or_else(|| format!("the page shows {}", answer[1]))
            })
            .await
        }
    }

    fn click(&self, selector: &str) -> impl Future<Output = ()> {
        async move {
            self.see(selector, "").await;
            self.eval(&format!("document.querySelector({}).click()", Value::from(selector))).await.unwrap();
        }
    }

    /// Fills the field for typed requests and sends it.
    fn ask(&self, text: &str) -> impl Future<Output = ()> {
        async move {
            self.see("#typed input", "").await;
            let script =
                format!("(() => {{ const f = document.getElementById('typed'); f.elements.text.value = {}; f.requestSubmit(); }})()", Value::from(text));
            self.eval(&script).await.unwrap();
        }
    }
}
