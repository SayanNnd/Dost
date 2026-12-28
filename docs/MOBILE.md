# The Android app

**Status:** a preview. The code is in `mobile/` (Kotlin) and `crates/android` (Rust). It has the same pages as the desktop app. All three gates below pass on an emulator with Android 17 and an imitation of Sarvam. **On one real phone we also tried typed tasks with the real models: see "Tried on a real phone". That was not done with a real voice.** The desktop app is the product that we submit.

## What we can reuse

Everything in `crates/core`: the Sarvam clients, the agent loop, the safety gate, the conversation and saved tasks. The desktop app and the browser extension share it. The stores, GitHub and the report come from `crates/desktop`, and the pages from `ui/`. It is Rust that also compiles to WebAssembly for a web view. A test keeps it that way (`crates/core/tests/core.rs`). The microphone and the speaker of the desktop are in `ui/audio`.

The phone needs its own version of two things:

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

## Build it and try it

You need Android Studio with an SDK and an NDK (SDK Manager, SDK Tools), `ANDROID_HOME`, and Rust.

| Command | What it does |
|---|---|
| `node preview/serve.mjs` | Shows the pages in a browser. The page "Android app" has the size of a phone |
| `cargo xtask phone` | Puts the app on the connected phone and follows your changes. See below |
| `cargo xtask android` | Makes `dist/Dost-android-debug.apk`, for phones and for the emulator |
| `cargo xtask android --release` | Makes the small one, for phones |
| `cargo test -p dost-android` | Tests the engine and the rules with an imitation of a phone. No phone needed |
| `cargo test -p dost-android --test emulator -- --ignored --test-threads=1` | Tests the real app. Start an emulator and make the debug app first. It refuses real phones, because it deletes the settings of Dost |

On the phone (Android 11 or later):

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

- A call has its own place for the panel, above the red button. Pull the bird to change it.

### Check a call for fraud

Settings, What Dost can do, "Check calls for fraud". It is off at first. When it is on:

1. A call begins, and the panel asks. No answer in 20 seconds is a no. Nothing leaves the phone before the yes.
2. After the yes, the microphone stays open until the call ends. Android gives no app the sound of a call, so the call must be on the loudspeaker. The echo canceller is off then, because it would take the other person out.
3. The sound goes to Saaras on a connection of its own (`crates/android/src/guard.rs`), and Sarvam 105B checks the text after new sentences, every four seconds at most.
4. A warning stays on the screen until the user takes it away, and the phone vibrates. Dost never speaks into the call and never ends it.

When Dost cannot hear or loses Sarvam three times, it says that it does not listen any more. The microphone button ends the check too.

## Everyday things

`Daily.kt` uses the functions of Android, so these need one step and no tapping through apps: alarms and timers, calls, SMS, dates in the calendar, torch, brightness, volume, ringer and Do Not Disturb.

- A call always needs a yes, with the name and the last four digits. When several contacts fit, Dost asks. An emergency number only goes into the phone app, because Android wants the user to press the button.
- An SMS and a date are filled in, and not sent or saved. The next tap goes through the usual check.
- Wi-Fi, Bluetooth, mobile data, airplane mode, hotspot and location: Android lets only a tap change them. Dost opens the page and taps the switch there.
- Android asks one time for contacts, calls, brightness and Do Not Disturb, when the user first wants them.

## Shops and food apps

- Dost uses the search of the app itself, and presses Enter when it only sees suggestions. An address bar looks like a search bar, so a name with commas, digits or more than four words counts as no search.
- When a shop does not deliver to the address, `brings_nothing` in `crates/android/src/screen.rs` finds that sentence, and Dost tells the user at once. It does not search on, and it does not change the address.
- Dost asks before it turns on the location, or chooses, confirms or changes an address. The rule is `is_about_the_place` in `crates/core/src/agent/safety.rs`, and it works also when the model forgets it.
- Dost stops before it pays. The gate in `safety.rs` asks first.

## Several actions in one answer

The model can send more than one action in one answer, for example "size L" and then "Add to cart". This saves a question to the model, which takes 2 to 5 seconds. Each action still goes through the gate alone. When one fails, the page changes, or an item has no name, Dost does not do the rest, and the model looks again.

## Tried on a real phone

On 28 December 2026, one time each, with typed words. Nothing was bought.

| Task | Result |
|---|---|
| Flipkart: open a black Metallica T-shirt; put a T-shirt in the cart | Done |
| Meesho: a black T-shirt under 300 rupees. Amazon: a USB-C cable under 300 rupees | Done, with needless steps in the search. The fix for those is tested only without the real model |
| Blinkit, bigbasket, Instamart: milk | They do not deliver there, and Dost said so in 8 to 10 seconds |
| Flipkart Minutes | It has no address, and Dost asked for one |
| Swiggy: the cheapest veg biryani | Not finished: it wants an address, and Dost asks first |
| Zomato: the same | Not finished in 45 seconds. Dost chose the saved address without a question, which is fixed now |
| Alarm, timer, torch | Done, also to delete and cancel them |
| Call customer care | No call: Dost found that the company has no phone line, and said that the numbers on the web can be a fraud |
| YouTube: lofi music | The video opened, but Dost then tapped the player again and again |
| Read a portfolio website and find internships | Done in 33 seconds. Some links went to a list and not to the job |
| Maps: the way to the station | The way was on the screen, and then the Sarvam account had no credits left |

## The model that sees

On a phone, GLM 5.3 Flash does the tasks. After each step it gets the text of the screen and a picture of it, so it can see a result, an icon without a name, or a game. "Model for tasks" in the settings changes it to Sarvam 105B, which costs less and gets only text. A phone that already has settings keeps its model.

- The picture has at most 1024 pixels on its long side, and only the newest one goes with a request. A grey box covers the panel of Dost.
- No picture goes when a password, OTP or card field is on the screen, when the app is protected, or when "Seeing the screen" is off. Then the model works with the text.
- We did not compare the two models on the same phone tasks.

## Games

`crates/android/src/play.rs` takes a picture, Gemma names what is in it, and Dost taps, drags, swipes or shoots a slingshot. Then it looks again and corrects itself. Chess has its own eyes on the phone (`chess.rs`): it finds the board, follows the moves from the first one, and never makes a move that the rules do not have. The moves come from the engine [chess-rs](https://github.com/harrowm/chess-rs) (MIT or Apache 2.0), which is inside the app and needs no internet.

- One look and one move take some seconds. So games with turns or with time to think work: chess, Angry Birds, 2048, puzzles, cards. Dost cannot play games that need fast fingers, such as runners, shooters and racing.
- A tap that can cost money needs a yes, also in a picture.
- Chess against a person who does not know it is refused.
- Tested on an emulator with a chess board and a slingshot of our own, and with an imitation of Gemma. How well it plays in real games depends on what the real Gemma sees.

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
- A key of the team to sign the app. Now each computer signs with its own test key, so an update from another computer needs a new install.
- Say it on the phone, and the computer does it.
