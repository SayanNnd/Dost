//! Dost for Android. Kotlin has the microphone, the speaker, the windows and the hands (mobile/). Everything that decides is here.
pub mod bridge;
pub mod chess;
mod daily;
mod dost;
mod guard;
#[cfg(target_os = "android")]
mod jni;
mod play;
pub mod screen;
mod tools;
