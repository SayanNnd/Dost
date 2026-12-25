# The Android app

**Status:** in work. The code will be in `mobile/`. The desktop app is the product that we submit. The phone app is a preview until it passes the three gates below.

## What we can reuse

Everything in `crates/core`: the Sarvam clients, the agent loop, the safety gate, the conversation and saved tasks. The desktop app and the browser extension share it. It is Rust that also compiles to WebAssembly for a web view. A test keeps it that way (`crates/core/tests/core.rs`). The microphone and the speaker are in `ui/audio`.

The phone needs its own version of two things:

| Part | Desktop | Android |
|---|---|---|
| `hands` | The driver with UI Automation | An Accessibility Service in Kotlin. It gives the same kind of tree: buttons, fields, text |
| Window | Tauri overlay | First a normal screen. Later a bubble over other apps |

## Three gates

Each gate is useful alone. We start the next one only when the present one works on a real phone.

| Gate | The phone can | Proof | If it fails |
|---|---|---|---|
| 1. Talk | Hear, think and speak. `crates/core` runs in a Capacitor app | One spoken question and one spoken answer | Stop, and keep only this plan |
| 2. Read | Read the app in front as numbered text | The text of a chat screen, without private fields | Release gate 1 as a preview |
| 3. Act | Click, type and scroll, after the same safety gate | One message sent after a spoken yes | Release gate 2 as a preview |

The rules of the desktop driver are the same here: no typing in password, OTP or card fields, and one button that stops everything.

## Why Android first

Android lets an accessibility service read and use other apps. Google Play has strict rules for such services, so the first version is a direct download.

iOS does not let an app use other apps. Dost on an iPhone could talk, save tasks, and open links, but it could not click for you. We do not promise more.

## After that

- A bubble over other apps.
- Say it on the phone, and the computer does it.
