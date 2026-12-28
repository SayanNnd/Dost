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

1. Install the file, open Dost, and paste your Sarvam key.
2. The tour shows how to let Dost use your apps: choose Dost in the list and turn it on. Later, the card "One more step" on Home opens the same list. For an app from a file, Android 13 and later first want: App info of Dost, three dots, "Allow restricted settings".
3. Tap the microphone one time and talk. It stays open for a talk back and forth, until you tap it again. The bird stays with you in a small panel when another app opens. You can also type a task in Chat, under "Do it".

## How the phone app works

- The engine runs in Rust on its own thread. Kotlin moves sound and messages, reads the screen, and taps. `crates/android/src/bridge.rs` describes the messages.
- What the model sees, which fields are private, and what a tap needs permission for are in Rust, with tests that need no phone.
- Android allows the microphone in another app only to a service that started while the user saw Dost, or to the assistant of the phone. A notification with a stop button shows that it is on.
- A picture of the screen (`HandsService.picture`) waits until no window moves, hides the panel, and looks again when Android refuses, when another app comes or when the phone turns. A black screen means a protected app, and Dost says so.
- Dost looks at the screen only when the engine asks. It does not follow what you do.
- An alarm of the phone rings for saved tasks, also when Dost is closed. Android can delay it by some minutes.

## Elder mode

One switch in Settings, "Bird and voice". It is off by default, and without it nothing of this is there. It makes Dost simple for a person who does not see, hear or type well.

- **Time to speak.** Dost waits longer for the end of a sentence, and joins its parts (`crates/core/src/agent/elder.rs`, D-60).
- **Show a paper** (`Photos.kt`, D-68): the large button with the camera opens the camera app. Dost says what is on a bill, a letter, an appointment card or a box of medicine, and asks before it saves a reminder. The photo is only in the cache of the app, for one minute.
- **The panel** (`ElderView.kt`): one large button to talk, words from 22sp and buttons from 72dp. Yes is round, green and above. No has corners and a frame, and is below. The words of the answer stay for a minute, also when Dost speaks. Yes and No can never leave the screen: long words scroll, and at the largest letters of Android the whole panel scrolls.
- **The labels** are in Hindi, Bengali, Tamil, Telugu, Marathi, Gujarati, Kannada, Malayalam, Punjabi and Odia. The panel and the page read one table, `mobile/page/words.js`. In other languages they are in English. An error of Dost is still in English too.
- **"Phir se bolo" and "dheere bolo"**, or the buttons "Say it again" and "Slower", repeat the open question or the last answer at once, without a model. "Thoda tez bolo" brings the normal pace back.
- **"Awaaz nahi aa rahi"** makes the phone louder and says the last words again, also without a model. "Awaaz kam karo" is not this: the model reads it.
- **"Is this a fraud?"** A button under the panel, or "yeh sach hai kya?". Dost reads the app in front one time and says one of two fixed sentences: it looks like fraud, or Dost cannot be sure. It never says that something is safe. The rules and the sentences are in `crates/core/src/agent/fraud.rs`, and D-62 has the numbers. After the answer there are two buttons: call the trusted person, and call 1930. They only open the dialler.
- **"Go home"**, or "ghar wapas" by voice, stops everything and shows the home screen. Then Dost says what it did. It says "nothing was sent" only when the list of its actions proves that (`Inner::left` in `crates/core/src/agent/session.rs`, D-63). The button next to it is "Stop" while Dost works, and "Close" after that.
- **The trusted person** has a name and a number in the settings, under the switch. `Dost.trusted` gives both to the panel. The button "Ask Asha first" is under each question for permission, and "Pehle beti se pooch loon" does the same (D-64). Then the dialler opens, the panel goes away for its green button, and the question waits. No request to Sarvam has the name or the number.
- **Reminders** speak every three minutes, five times at most, until "ho gaya" or "baad mein" (`Session::remind_until`, D-65). "Baad mein" is ten minutes. Dost keeps the phone awake for this time (`Dost.stayAwake`). If the user agreed in the settings, Dost offers to call the trusted person after a missed reminder. It is not a medical device, and Dost says so for each medicine.
- **A message in another language** is read back in the language of the user before it goes out (`read_back.rs`, D-69). A grandmother speaks Bengali, Dost writes to her grandson in English, and says it in Bengali with the question. Code checks that the numbers, dates, times and links are the same. When a reply comes in another language, the model reads it to the user in their own one.
- **"Set up for Maa or Papa"** (`mobile/page/family.js`, D-66) is for the family, one time: the key, the language, the letters and the trusted person in one save, and then the accessibility service. The button is on the first page of the tour and at the top of the elder mode settings. While the settings of Android are open, the voice says the steps (`HANDS_GUIDE`). "Very large letters" makes the panel and the first page a quarter larger, on top of the letter size of Android.
- **The first page** has one large button and a link to the settings, for the family.

## Dost as the assistant of the phone

Settings, What Dost can do, "Set Dost as default assistant" opens the page of Android for it. Android does not let an app ask for this role. Then a long press on the power button, or a swipe from a lower corner, brings Dost over the app in front, also when Dost was closed. `Assistant.kt` has it all:

- With the accessibility service, the usual panel comes up. Without it, the window of the assistant shows the same panel, and Dost can talk but not tap.
- On a locked phone Dost does not start, because it would work in the apps of the user.
- Two shortcuts on the icon ("Talk to Dost", "Type to Dost") and the button of a headset work without the role too.
- The keyboard button in the panel opens a field. Pull the bird to move the panel. Its place and side stay.

## Voice

- **The microphone stays open.** `Dost.ears()` is the only place that opens or closes it. The user opens it one time; the button closes it, and the cross stops everything. It closes for a time in a call, on a locked phone and while another app records, and then opens again by itself.
- **Silence stays on the phone.** After 20 quiet seconds the engine closes the connection to Sarvam and rests (`Engine::rest`, `crates/core/src/wake.rs`). When somebody speaks, it connects again and sends the last second too. So an open microphone costs credits only for sounds. On a computer the microphone still closes after 45 quiet seconds.
- **Its own voice.** The phone takes it out of the sound (echo canceller), and `is_echo` drops what is left. A phone without an echo canceller and without headphones does not hear the user while Dost speaks: there a tap interrupts.
- **The waves** (`Wave.kt`) are those of `ui/glow.js`, in the panel and not at the top edge, where a phone has its camera. Their height is the loudness of the microphone, or of the sound that the speaker plays at that moment. In a quiet room they stand still and draw nothing.
- **Words or voice.** When Dost speaks, the panel does not show the answer. It shows it when the voice is off in the settings, when Bulbul fails, when the phone cannot play sound or its volume is zero, and in a call. Questions, errors and buttons are always there. The rule is the same as in `ui/overlay.js`.
- After six quiet seconds the panel over other apps gets as small as the bird and its microphone. A tap on the bird makes it large again.
- The microphone ends with the cross, with "Stop" in the notification, when the user swipes the app away, and when the accessibility service goes off.

## In a call

Android tells only that there is a call, for the phone app and for WhatsApp, Discord and Meet alike (`Calls.kt`). During it:

- The microphone opens after a tap or the gesture, for one sentence, with the source `VOICE_RECOGNITION`. Android lets an accessibility service listen beside a call only with that one. If the phone gives silence, Dost notices in about a second and shows the field.
- On the loudspeaker, the microphone can also hear the other person during that sentence.
- Dost does not speak, takes no audio focus, does not press the buttons for music, and refuses to tap "End call", "Mute" and the like. A spoken yes needs a tap on the microphone first.

## The trained reader

The same file as on the computer: `reply-reader.gguf`, 250 MB, from the release `reply-reader-1` of the team. Copy it to the phone, then Settings, Sarvam, Fine-tuned, "Add the file". The page then tries it with one real answer. The other trained models need a server on a computer, so a phone does not show them.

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

Meetings, background jobs, LinkedIn, dictation, the terminal, the choice of microphone, and a start with the phone. Dost also has no field of its own for a private value there: the user types passwords and OTPs in the app itself.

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
