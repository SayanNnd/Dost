# How Dost works

This page says how. [DECISIONS.md](DECISIONS.md) says why.

```
 you talk ─► window ─────► engine.rs ─► Saaras v4 ─► session.rs ─► run.rs ⇄ Sarvam 105B
             (microphone)                               │             │ picks a tool
                                                        │             ▼
 you hear ◄─ speaker.js ◄─ Bulbul v4 Flash ◄────────────┤         safety.rs ─► Prism: is it risky?
                                                        │             │ yes: ask first (Mayura + Bulbul)
                                                        │             ▼
                                                        └──────── computer.rs ─► driver ─► any program
```

The picture shows the desktop app. In the extension, `browser.rs` and `page.js` take the place of `computer.rs` and the driver.

There is no server. Dost talks to Sarvam directly with the user's own key.

## The parts

| Folder | Job | Knows about |
|---|---|---|
| `crates/core` | The Sarvam clients, the agent loop, the safety gate, the conversation, saved tasks | Nothing outside itself. It compiles to a normal program and to WebAssembly, so the app and the extension share it, and a mobile app can use it as it is |
| `crates/app` | The Tauri app: floating window, hotkey, tray icon, settings | The engine, the driver's commands and `ui/` |
| `crates/desktop` | The tools for a computer, the client of the driver, the files with the settings | The engine and the driver's commands |
| `crates/driver` | Reads and uses other programs through UI Automation | Windows only. `practice.rs` is an imitation for tests and for work on Mac and Linux |
| `crates/extension` | The engine and the browser tools for Chrome, as WebAssembly | The engine and Chrome |
| `crates/android` | The tools for a phone, the text of its screen, and the bridge to Kotlin | The engine |
| `mobile/` | The Android app in Kotlin. See [MOBILE.md](MOBILE.md) | The messages of `crates/android` and Android |
| `ui/` | The pages of the app, the microphone and the speaker | The commands of the app. The extension uses `ui/audio` too |
| `extension/` | The pages of the extension, its service worker, and `page.js`, which reads and uses a page | Chrome |
| `crates/testkit`, `crates/eval`, `xtask` | The imitation of Sarvam, the evaluation, the build scripts | Everything |

The app starts the driver and sends one JSON line for each command: `{"id": 1, "do": "click", "args": {"ref": 6}}`. A driver for another system only needs the same ten commands. The driver is the same program as the app, started with `--driver`, so Dost is one file.

A front end gives the engine its `hands`: a system prompt, a list of tools, and what the tools need. That is the only difference between the app and the extension.

`cargo xtask extension` compiles the engine to WebAssembly and puts it in `dist/extension` with the pages, because Chrome loads only files inside one folder.

**Why there is still some JavaScript.** A browser runs only JavaScript in a web page, in an audio worklet and as the start of a service worker, and Chrome gives a page function to a tab only as JavaScript. These files are small, and they decide nothing: they draw, play, record, and read the page.

## Reading the screen

A picture is slow to send and needs a model with vision. Dost uses UI Automation, the interface that screen readers use, and turns the window in front into short text:

```
Program: msedge
Window: Test Mail

[1] button "Compose"
[4] textbox "Subject" value="Leave"
[5] textbox "Message body" (empty)
[6] button "Send"
```

The model answers with a number, for example `click {ref: 6}`. A view has a limit of 9,000 characters, and what is visible goes in first. Each action returns the new view, so the model does not need a second request to look. Only the newest view stays in the history.

When a window has no text, `look_at_screen` sends one picture to Gemma 4 on Sarvam's Token Factory and gets an answer in words.

## Reading the web

`look_up` and `read_website` answer a question without the browser of the user. `reader.rs` opens the address in a window of WebView2 that is never shown, waits until the text stays the same, reads it and closes the window. A headless browser gets a CAPTCHA from every search page, and this window does not. `web.rs` has the rules: only public websites, no way to click or type, and no attempt to pass a CAPTCHA. The search is DuckDuckGo, then Bing.

## Using programs

- Buttons, links and checkboxes are used through UI Automation, so the user's mouse pointer stays where it is. The mouse is the second choice.
- Before Dost types, it checks that the cursor is in the right field. If not, it does not type.
- A new line in a text is Shift+Enter, because Enter alone sends the message in most chat programs.
- Dost's own window cannot take the cursor, and the driver never reads it.
- An orange frame shows the item before Dost uses it.

## Using websites in the extension

`page.js` runs in the page and produces the same kind of text, with the same numbers and the same rule for private fields. The desktop app sees more programs. The extension works on more computers.

## The safety gate

1. A tool says what it is about to do, as facts from the screen: `click the button "Send" in Inbox - Gmail`. The language model does not write this sentence.
2. Prism gives the probability that the action is hard to undo. Above 0.35, Dost asks. When text fields on the screen are empty, the same request asks if one of them must have content. If so, the language model gets a hint one time and can fill it before the user is asked.
3. The question is translated, spoken and shown with two buttons.
4. A spoken reply goes to Prism: yes, no, change or unclear. "Yes" needs 0.75 or more.
5. An error at any point means "ask the user" or "do not do it".

Two checks need no model. A click also carries the name of the item, and a name that does not belong to the number stops the click. A risky action that this task did already goes back to the language model one time, so an order does not go out two times by mistake.

With "Skip per-action prompts" on, step 1 is followed by one more question to Prism: do the user's own words order exactly this action? Only 0.9 or more skips the question, one time for each action.

Web links, tabs, text fields, scrolling, harmless keys and typing without Enter do not go through the gate.

Some rules do not depend on a model, because they are in the driver: no typing in password, OTP and card fields, and no typing in terminals. Websites open only with http or https, and programs open only by the name of an installed program.

## When the user takes over

- The app turns the watch of the driver on when a task works, and off when Dost asks, talks or rests (`takeover.rs`). Without the watch nothing can be clicked or typed.
- Two hooks hear the real mouse and keyboard. Windows marks the input of programs, so Dost does not hear itself. A moved mouse, or a key and then another window, stops the driver before the next key or click, and then the app pauses the task.
- The model can answer late, but its action does not run. After "Continue" the driver demands a new view first.
- `wait_for_user` is the tool for a step that only the user can do. The task waits inside the tool call, and the answer brings the new view.

## When the model goes in circles

The same call four times in a row is refused. Scrolling has its own limit, because up and down in turn are different calls: three scrolls that show nothing new give the model a hint, and six end the task with a clear sentence (`Scrolls` in `run.rs`).

## Talking at the same time

- Two words from the user make Dost quiet at once (`heard_partial`).
- A complete sentence stops the work in progress and becomes part of the request.
- The hotkey stops everything.
- Chromium removes most echo. With "Ignore the sound of this computer" (on by default) it also removes what other programs play. `is_echo` also drops a sentence when 70% of its words are words that Dost is saying.
- With "Hold to talk", the words wait until the key goes up. Sarvam gets `end`, sends the last words, and only then does the request begin.
- The microphone closes after 45 quiet seconds, because open audio uses credits.

## Tests

| Command | What it proves | Where |
|---|---|---|
| `cargo test` | The logic: loop, gate, conversation, saved tasks, API clients, the rules of the driver | Everywhere |
| `cargo test -p dost-app --test app` | The real app with an imitation of Sarvam and of a computer | Everywhere |
| `cargo test -p dost-extension` | The real extension in Chromium, with an imitation of Sarvam | Everywhere |
| `cargo test -p dost-driver --test windows -- --ignored --test-threads=1` | The real driver with Notepad, Edge and a terminal | Windows |
| `cargo test -p dost-app --test windows` | The whole app together, with Edge | Windows |
| `cargo test -p dost-android` | The engine with an imitation of a phone. The real app needs an emulator, see [MOBILE.md](MOBILE.md) | Everywhere |
| `cargo run -p dost-eval` | How often the real models finish ten everyday tasks | Windows, needs a key |
| `cargo run -p dost-eval -- --extension` | The same ten tasks in the extension | Everywhere, needs a key |

GitHub runs the first six for every push, with the desktop app on a real Windows computer.
