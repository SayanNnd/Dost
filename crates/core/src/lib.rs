//! The whole of Dost without a window. The desktop app and the browser extension share it: they give the engine
//! their own tools and show what it emits. It runs natively and as WebAssembly, on one thread.
pub mod agent;
pub mod dictation;
pub mod engine;
pub mod error;
pub mod jobs;
pub mod languages;
pub mod later;
pub mod mascots;
pub mod memory;
pub mod rt;
pub mod sarvam;
pub mod settings;
#[cfg(not(target_arch = "wasm32"))]
pub mod sync;
pub mod timing;
pub mod usage;

pub use error::{Error, Result};
pub use futures_util::future::LocalBoxFuture;

/// Stops work that is in progress.
pub type Signal = tokio_util::sync::CancellationToken;

/// Runs `work` until it ends or the signal stops it.
pub async fn until<T>(signal: &Signal, work: impl Future<Output = Result<T>>) -> Result<T> {
    tokio::select! {
        biased;
        () = signal.cancelled() => Err(Error::Aborted),
        out = work => out,
    }
}
