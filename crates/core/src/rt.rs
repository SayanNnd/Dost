//! What differs between a computer and a browser: timers and background tasks.
use std::time::Duration;

pub use imp::{sleep, spawn};

/// Milliseconds since 1970.
pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// A name that nothing else has.
pub fn unique() -> String {
    uuid::Uuid::new_v4().to_string()
}

pub fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// Runs `work` until it ends. None when the time is over first, and then the work is dropped.
pub async fn within<T>(limit: Duration, work: impl Future<Output = T>) -> Option<T> {
    tokio::select! {
        biased;
        out = work => Some(out),
        () = sleep(limit) => None,
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod imp {
    pub use tokio::time::sleep;

    /// Runs a task on this thread. Needs a tokio `LocalSet`.
    pub fn spawn(task: impl Future<Output = ()> + 'static) {
        tokio::task::spawn_local(task);
    }

    /// Milliseconds on a clock that never jumps.
    pub fn clock() -> f64 {
        use std::{sync::OnceLock, time::Instant};
        static START: OnceLock<Instant> = OnceLock::new();
        START.get_or_init(Instant::now).elapsed().as_secs_f64() * 1000.0
    }
}

#[cfg(target_arch = "wasm32")]
mod imp {
    pub use gloo_timers::future::sleep;
    pub use wasm_bindgen_futures::spawn_local as spawn;

    pub fn clock() -> f64 {
        js_sys::Date::now()
    }
}

pub use imp::clock;
