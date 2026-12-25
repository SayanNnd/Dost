# The Android app

**Status:** preview: builds and passes its tests, not yet tried on a phone here. The code is in `mobile/` (Kotlin) and `crates/android` (Rust). The desktop app is the product that we submit.

## What we can reuse

Everything in `crates/core`: the Sarvam clients, the agent loop, the safety gate, the conversation and saved tasks. The desktop app and the browser extension share it. It is Rust that also compiles to WebAssembly for a web view. A test keeps it that way (`crates/core/tests/core.rs`). The microphone and the speaker of the desktop are in `ui/audio`.

The phone needs its own version of these things:

| Part | Desktop | Android |
|---|---|---|
| `hands` | The driver with UI Automation | An Accessibility Service in Kotlin. It gives the same kind of tree: buttons, fields, text |
| Window | Tauri overlay | A normal screen, and a small panel over the other app while Dost works |
| Sound | The web view | Kotlin, because Android pauses a web view when another app opens |
| Look | `ui/look.css` and `ui/bird.js` | The same colours, edges and font in `mobile/app/src/main/res`, and `BirdView.kt`. The birds come from `ui/birds.js` |

## Three gates

Each gate is useful alone. We start the next one only when the present one works on a real phone.

| Gate | The phone can | Proof | If it fails |
|---|---|---|---|
| 1. Talk | Hear, think and speak. `crates/core` runs in a native app | One spoken question and one spoken answer | Stop, and keep only this plan |
| 2. Read | Read the app in front as numbered text | The text of a chat screen, without private fields | Release gate 1 as a preview |
| 3. Act | Click, type and scroll, after the same safety gate | One message sent after a spoken yes | Release gate 2 as a preview |

The rules of the desktop driver are the same here: no typing in password, OTP or card fields, and one button that stops everything.

## The gates now

No gate has passed on a real phone. Before the merge with `main`, the team ran `crates/android/tests/emulator.rs`, and the three gates passed on an emulator with Android 17 and an imitation of Sarvam. Nobody ran that test after the merge.

| Gate | What passes now, without a phone |
|---|---|
| 1. Talk | The app builds. The engine hears, thinks and speaks with an imitation of Sarvam (`crates/android/tests/phone.rs`) |
| 2. Read | A private field never goes into the text for the model (`screen.rs`, `phone.rs`). The service never gives the engine what is in a password field (`HandsServiceTest`) |
| 3. Act | A send, a payment and a deletion ask first, also when the risk check fails. A tap needs the name of the item. One stop ends the task and the microphone. The service never types into a password field (`HandsServiceTest`) |

## Build it

You need the Android SDK with an NDK (Android Studio, SDK Manager, SDK Tools), `ANDROID_HOME`, Java 17 or 21, and Rust.

| Command | What it does |
|---|---|
| `cargo xtask android` | Makes `dist/Dost-android-debug.apk` (about 20 MB), for phones (arm64-v8a) and for the emulator (x86_64) |
| `cargo xtask android --release` | Makes the small one, for phones only |
| `cargo test -p dost-android` | Tests the engine and the rules with an imitation of a phone. No phone needed |
| `./gradlew :app:testDebugUnitTest :app:lintDebug` in `mobile/` | Tests the Kotlin side on the computer, and runs Android lint. The tests also draw the screens into `mobile/app/build/screens`. Look at them after a change of the look |
| `cargo test -p dost-android --test emulator -- --ignored --test-threads=1` | Tests the real app. Start an emulator and make the debug app first. It refuses real phones, because it deletes the settings of Dost |

The tests workflow makes the debug app, and runs the tests and the lint, but not the emulator test. A tag also puts `dost-android-preview.apk` on the GitHub release. That job has not run yet.

## Install it

You need Android 11 or later.

1. Copy the APK to the phone and open it. Android asks if the browser or the file app may install apps ("Install unknown apps"). Allow it for that app. You can turn it off again after the install.
2. Android can warn that it does not know the app. It warns because this preview is not from a store and is signed with a test key. Install it only from a file that you got from the team.
3. Open Dost, choose a bird, paste your Sarvam key, and tap Save.
4. Tap the card "Dost can talk, but it cannot use your apps yet". In the Accessibility settings, choose Dost and turn it on. Android then warns that the app can see the screen and act for you. Dost needs this for tasks. It reads the screen only while it works on a task that you gave it.
5. Android 13 and later can say that this setting is restricted, because the app came from a file. Then open App info of Dost, tap the three dots, tap "Allow restricted settings", and turn on Dost again.
6. Tap the bird and talk. Allow the microphone and the notifications.

The preview is signed with the debug key of the computer that made it. An APK from another computer has another key, so Android does not install it over the old one. Uninstall Dost first. This deletes the saved key and the saved tasks.

## What it sends and what it never reads

Dost sends to Sarvam, over HTTPS:

- Your voice, while Dost listens. The square behind the bird is then orange, and the text next to it says "Listening".
- Your request, and the text of the app in front while it works on a task that you gave it.
- A picture of the screen, only when the task needs to see something that has no text. The steps then show "Looking at a picture of the screen".
- The sentences that Dost says, and the questions about risky steps for the risk check and the translation.

Dost never reads or sends:

- What is in a password field. The service leaves it out before the engine sees the screen.
- What is in a field that the engine knows is private, such as an OTP, a PIN or a card number. The model sees only "private field, only the user can fill it".
- The screen while no task runs. Dost does not follow what you do.

Dost never types in password, OTP or card fields, or in terminals. It asks before it sends, buys or deletes, and an error in the risk check also makes it ask.

The phone keeps the key, encrypted with a key in the secure hardware of the phone, and your language, your bird and your saved tasks in the private folder of the app. Dost is not in the backups of the phone.

## For the first person with a real phone

Write down the phone, the Android version, and each step that fails.

1. Install: which warnings came, and did the Accessibility setting need "Allow restricted settings"?
2. Gate 1: ask a question by voice in Hindi and hear the answer. Tap "Hear the voice" for two birds and two languages.
3. Gate 2: open a chat app and ask what is on the screen. Open a sign-in screen: Dost must never say what is in the password or OTP field.
4. Gate 3: ask Dost to send a message to yourself, and say yes. Ask for a payment or a deletion: Dost must ask first.
5. Stop: the Stop button in the notification and the cross on the panel must end the task, the voice and the microphone.
6. Look: the bird, its branch and the titles must look as in the pictures of `mobile/app/build/screens`.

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
- A key of the team to sign the app, so that an update installs over the old version.
- Say it on the phone, and the computer does it.
