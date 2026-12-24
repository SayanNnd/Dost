# The Android app

**Status:** a preview. The code is in `mobile/` (Kotlin) and `crates/android` (Rust). All three gates below pass on an emulator with Android 17 and an imitation of Sarvam. **Nobody has tried it on a real phone, with a real voice or with the real models yet.** The desktop app is the product that we submit.

## What we can reuse

Everything in `crates/core`: the Sarvam clients, the agent loop, the safety gate, the conversation and saved tasks. The desktop app and the browser extension share it. It is Rust that also compiles to WebAssembly for a web view. A test keeps it that way (`crates/core/tests/core.rs`). The microphone and the speaker of the desktop are in `ui/audio`.

The phone needs its own version of two things:

| Part | Desktop | Android |
|---|---|---|
| `hands` | The driver with UI Automation | An Accessibility Service in Kotlin. It gives the same kind of tree: buttons, fields, text |
| Window | Tauri overlay | A normal screen, and a small panel over the other app while Dost works |
| Sound | The web view | Kotlin, because Android pauses a web view when another app opens |

## Three gates

Each gate is useful alone. We start the next one only when the present one works on a real phone.

| Gate | The phone can | Proof | If it fails |
|---|---|---|---|
| 1. Talk | Hear, think and speak. `crates/core` runs in a native app | One spoken question and one spoken answer | Stop, and keep only this plan |
| 2. Read | Read the app in front as numbered text | The text of a chat screen, without private fields | Release gate 1 as a preview |
| 3. Act | Click, type and scroll, after the same safety gate | One message sent after a spoken yes | Release gate 2 as a preview |

The rules of the desktop driver are the same here: no typing in password, OTP or card fields, and one button that stops everything.

## Build it and try it

You need Android Studio with an SDK and an NDK (SDK Manager, SDK Tools), `ANDROID_HOME`, and Rust.

| Command | What it does |
|---|---|
| `cargo xtask android` | Makes `dist/Dost-android-debug.apk`, for phones and for the emulator |
| `cargo xtask android --release` | Makes the small one, for phones |
| `cargo test -p dost-android` | Tests the engine and the rules with an imitation of a phone. No phone needed |
| `cargo test -p dost-android --test emulator -- --ignored --test-threads=1` | Tests the real app. Start an emulator and make the debug app first. It refuses real phones, because it deletes the settings of Dost |

On the phone (Android 11 or later):

1. Install the file, open Dost, and paste your Sarvam key.
2. Tap the card "Dost cannot use your apps yet", choose Dost and turn it on. For an app from a file, Android 13 and later first want: App info of Dost, three dots, "Allow restricted settings".
3. Tap the face and talk. Dost stays with you in a small panel when another app opens.

## How the phone app works

- The engine runs in Rust on its own thread. Kotlin moves sound and messages, reads the screen, and taps. `crates/android/src/bridge.rs` describes the messages.
- What the model sees, which fields are private, and what a tap needs permission for are in Rust, with tests that need no phone.
- Android allows the microphone in another app only to a service that started while Dost was open. So the first talk starts in Dost, and a notification with a stop button shows that it is on.
- Dost looks at the screen only when the engine asks. It does not follow what you do.
- An alarm of the phone rings for saved tasks, also when Dost is closed. Android can delay it by some minutes.

## Why Android first

Android lets an accessibility service read and use other apps. Google Play has strict rules for such services, so the first version is a direct download.

iOS does not let an app use other apps. Dost on an iPhone could talk, save tasks, and open links, but it could not click for you. We do not promise more.

## After that

- Try it on real phones and in real apps, and write down what fails.
- A key of the team to sign the app. Now each computer signs with its own test key, so an update from another computer needs a new install.
- Say it on the phone, and the computer does it.
