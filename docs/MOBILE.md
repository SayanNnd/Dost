# The Android app

**Status:** a preview. The code is in `mobile/` (Kotlin) and `crates/android` (Rust). It has the same pages as the desktop app. On 27 December all three gates below passed on an emulator with Android 17 and an imitation of Sarvam, before the merge with the newest `main`. **Nobody has tried it on a real phone, with a real voice or with the real models yet.** The desktop app is the product that we submit.

## What we can reuse

Everything in `crates/core`: the Sarvam clients, the agent loop, the safety gate, the conversation and saved tasks. The desktop app and the browser extension share it. The stores, GitHub and the report come from `crates/desktop`, and the pages from `ui/`. It is Rust that also compiles to WebAssembly for a web view. A test keeps it that way (`crates/core/tests/core.rs`). The microphone and the speaker of the desktop are in `ui/audio`.

The phone needs its own version of these things:

| Part | Desktop | Android |
|---|---|---|
| `hands` | The driver with UI Automation | An Accessibility Service in Kotlin. It gives the same kind of tree: buttons, fields, text |
| Window | Tauri | A web view with the same pages, and `mobile/page/` changes them for a phone |
| Overlay | A page in a clear window | A panel in Kotlin with the same bird, over the other app |
| Sound | The web view | Kotlin, because Android pauses a web view when another app opens |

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
| `node preview/serve.mjs` | Shows the pages in a browser. The page "Android app" has the size of a phone |
| `cargo xtask phone` | Puts the app on the connected phone and follows your changes. See below |
| `cargo xtask android` | Makes `dist/Dost-android-debug.apk`, for phones and for the emulator |
| `cargo xtask android --release` | Makes the small one, for phones |
| `cargo test -p dost-android` | Tests the engine and the rules with an imitation of a phone. No phone needed |
| `./gradlew :app:testDebugUnitTest :app:lintDebug` in `mobile/` | Tests the Kotlin side on the computer, and runs Android lint |
| `cargo test -p dost-android --test emulator -- --ignored --test-threads=1` | Tests the real app. Start an emulator and make the debug app first. It refuses real phones, because it deletes the settings of Dost |

The tests workflow makes the debug app, and runs the tests and the lint, but not the emulator test. A tag also puts `dost-android-preview.apk` on the GitHub release. That job has not run yet.

## Install it

You need Android 11 or later.

1. Copy the APK to the phone and open it. Android asks if the browser or the file app may install apps ("Install unknown apps"). Allow it for that app. You can turn it off again after the install.
2. Android can warn that it does not know the app. It warns because this preview is not from a store and is signed with a test key. Install it only from a file that you got from the team.
3. Open Dost, and follow the tour: paste your Sarvam key and choose a bird.
4. The tour, and later the card "One more step" on Home, opens the list of Accessibility. In the Accessibility settings, choose Dost and turn it on. Android then warns that the app can see the screen and act for you. Dost needs this for tasks. It reads the screen only while it works on a task that you gave it.
5. Android 13 and later can say that this setting is restricted, because the app came from a file. Then open App info of Dost, tap the three dots, tap "Allow restricted settings", and turn on Dost again.
6. Tap the microphone and talk. Allow the microphone and the notifications. The bird stays with you in a small panel when another app opens. You can also type a task in Chat, under "Do it".

The preview is signed with the debug key of the computer that made it. An APK from another computer has another key, so Android does not install it over the old one. Uninstall Dost first. This deletes the saved key and the saved tasks.

## What it sends and what it never reads

Dost sends to Sarvam, over HTTPS:

- Your voice, while Dost listens. The microphone in the panel is then orange.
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
2. Gate 1: ask a question by voice in Hindi and hear the answer. Hear the voice of two birds in two languages.
3. Gate 2: open a chat app and ask what is on the screen. Open a sign-in screen: Dost must never say what is in the password or OTP field.
4. Gate 3: ask Dost to send a message to yourself, and say yes. Ask for a payment or a deletion: Dost must ask first.
5. Stop: the Stop button in the notification and the cross on the panel must end the task, the voice and the microphone.
6. Look: the pages must look as on the page "Android app" of `node preview/serve.mjs`.

## How the phone app works

- The engine runs in Rust on its own thread. Kotlin moves sound and messages, reads the screen, and taps. `crates/android/src/bridge.rs` describes the messages.
- What the model sees, which fields are private, and what a tap needs permission for are in Rust, with tests that need no phone.
- Android allows the microphone in another app only to a service that started while Dost was open. So the first talk starts in Dost, and a notification with a stop button shows that it is on.
- Dost looks at the screen only when the engine asks. It does not follow what you do.
- An alarm of the phone rings for saved tasks, also when Dost is closed. Android can delay it by some minutes.

## Try changes fast

1. On the phone, turn on USB debugging: Settings, About phone, tap "Build number" 7 times, then Developer options. Connect the cable and allow it on the phone.
2. Run `cargo xtask phone`. The first build takes some minutes, the next ones some seconds. Dost opens on the phone.
3. Change something and save:

| You change | What happens | Time on an emulator |
|---|---|---|
| `ui/` or `mobile/page/` | The page loads again, with your change. No build | less than 1 s |
| Kotlin or a layout in `mobile/app` | A new app is built, installed and opened | 3 s |
| Rust in `crates/` | The same, with a new engine | 10 s |

The settings and the chats stay. A crash of an app shows in the terminal. With more than one phone, add `--device` and its name from `adb devices`. For somebody without the tools, send `dist/Dost-android-debug.apk`.

We do not use Expo. Its app for quick tests cannot run an accessibility service, a panel over other apps or an engine in Rust, so each test would need a build of our own anyway, with React Native around the same pages.

## The pages on a phone

- `cargo xtask android` copies `ui/` and `mobile/page/` into the app. `Pages.kt` serves them from the address `https://dost.invalid`, which can never be a real website, and nothing in them comes from the internet. Links open in the browser of the user.
- `mobile/page/phone.js` is the door to the engine in place of Tauri, and hides what only a computer has. `mobile/page/phone.css` puts everything in one column, with a bar at the bottom.
- Pages, lines, the chart and the panel move with the same curve as on the desktop. With "Remove animations" in the settings of the phone, they stand still.
- `Feel.kt` plays touch feedback: a light one for a button, and another for a question, an answer, an error and an open microphone. The phone's own setting for touch feedback turns it off.
- The panel draws the birds from `ui/birds.js`, so there is one place for them.

## What the phone does not have

Meetings, background jobs, LinkedIn, dictation, the terminal, the line for typing over other apps, the choice of microphone, and a start with the phone. Dost also has no field of its own for a private value there: the user types passwords and OTPs in the app itself.

## The phone and the computer

In the settings, "Your devices" links the phone with a computer. Then both have the same chats and reminders, and each one sees how a task of the other one goes. A chat that begins on the computer goes on at the phone. The phone never starts a task of the computer and never answers its question. [SYNC.md](SYNC.md) has the rules and the limits. For a test on one computer, start `sync-server`: the emulator reaches it at `http://10.0.2.2:5200`.

A picture and a meeting stay on the device where they are. The phone says that something is there.

## Why Android first

Android lets an accessibility service read and use other apps. Google Play has strict rules for such services, so the first version is a direct download.

iOS does not let an app use other apps. Dost on an iPhone could talk, save tasks, and open links, but it could not click for you. We do not promise more.

## After that

- Try it on real phones and in real apps, and write down what fails.
- A key of the team to sign the app, so that an update installs over the old version.
- Say it on the phone, and the computer does it.
