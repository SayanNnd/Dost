//! Dost for Android. Kotlin has the microphone, the speaker, the windows and the hands (mobile/). Everything that decides is here.
pub mod bridge;
mod dost;
#[cfg(target_os = "android")]
mod jni;
pub mod screen;
mod tools;
