# Dost

**Say it in your language. Dost does it on your computer.**

Dost is a voice agent built on Sarvam AI. It is a desktop app for Windows, and a browser extension for every other computer. Press a key in any program and say "Asha ko mail karo ki kal 5 baje milte hain". Dost opens the mail, writes it, asks you before it sends, and tells you when it is done.

Made for the Sarvam Year-End Hackathon 2026, track **Stop Procrastinating**.

> [Dost v0.1](https://github.com/SayanNnd/Dost/releases/tag/v0.1) is the first release, an early one. Its files and the app say 1.0.0. The final version for the hackathon is planned for 29 December.

## Try it

You need a [Sarvam API key](https://indus.sarvam.ai/key-management).

### Windows 10 or 11: the desktop app

1. Download **Dost-Setup** from [Releases](https://github.com/SayanNnd/Dost/releases) and open it. The file is not signed yet, so Windows shows a warning. Click **More info**, then **Run anyway**.
2. Paste your key, choose your language and click **Save**.
3. Press **Ctrl+Shift+Space** in any program and talk. Press it again to stop Dost at once.

Open **Dost** from the Start menu for the dashboard, the chat and the settings.

### Mac, Linux, Chromebook: the browser extension

It does the same work, but only on websites.

1. Download **Dost-extension.zip** from [Releases](https://github.com/SayanNnd/Dost/releases) and unzip it.
2. In Chrome, open `chrome://extensions`, turn on **Developer mode**, click **Load unpacked** and choose the folder.
3. Paste your key, allow the microphone and click **Save**.
4. Press **Ctrl+Shift+9** and talk.

Things to say:

- "YouTube पे लो-फाई गाने चला दो"
- "Notepad kholo aur kal ki shopping list likho: doodh, atta, chai"
- "Fill this form. My name is Ravi and I live in Guwahati."
- "நாளைக்கு காலை 9 மணிக்கு மின் கட்டணம் கட்ட நினைவூட்டு"

## What it can do

- **Listens in 23 languages**, and in a mix of them. Speaks 11.
- **Works in your programs**, not only in the browser (desktop app). It reads the window in front, clicks, types and opens apps.
- **Leaves your cursor alone.** The desktop app floats over your work and does not take the focus.
- **Asks before it matters.** Before it sends, buys, deletes or submits, it waits for your yes, by voice or by button.
- **Leaves secrets to you.** Passwords, OTPs and card numbers are yours to type.
- **Does it later.** "Kal subah 9 baje bijli ka bill" becomes a task that Dost offers to do at 9.

## Built with Sarvam

| Product | Job |
|---|---|
| Saaras v4 | Live speech to text |
| Sarvam 105B | Plans the task and picks each action |
| Sarvam Prism | Decides when to ask for permission, and understands the reply |
| Bulbul v4 Flash | Dost's voice |
| Mayura / Sarvam Translate | Asks for permission in your language |
| Token Factory (Gemma 4) | Looks at the screen when there is no text to read |

## Run it from the code

Dost is written in Rust. You need [Rust](https://rustup.rs), and nothing else on Windows. On Linux you also need the packages `webkit2gtk-4.1`, `libayatana-appindicator`, `pipewire` and `gst-plugins-good` (these are the names on Arch).

```
cargo run -p dost-app
```

| Command | What it does |
|---|---|
| `node preview/serve.mjs` | Shows every page in a browser with an imitation of the engine. Nothing is built, and a saved change shows at once |
| `cargo test` | Tests the logic |
| `cargo test -p dost-app --test app` | Tests the app with an imitation of Sarvam. No key needed |
| `cargo xtask extension` | Makes the extension in `dist/extension`, ready for **Load unpacked** |
| `cargo test -p dost-extension` | Tests that extension in Chromium. Run `npx playwright install chromium` one time first, or set `DOST_CHROMIUM` to the path of a Chromium |
| `cargo test -p dost-driver --test windows -- --ignored --test-threads=1` | Tests the real driver with Notepad, Edge and a terminal. Windows only |
| `cargo test -p dost-app --test windows` | Tests everything together with Edge. Windows only |
| `cargo run -p dost-eval`, `cargo run -p dost-eval -- --extension` | Ten everyday tasks with the real models. Needs `SARVAM_API_KEY`. On GitHub: Actions, **real-api**, **Run workflow** |
| `cargo xtask dist` | Makes the installer in `dist/`. Windows only, and needs `cargo install tauri-cli` one time |

Read more: [spec](docs/SPEC.md), [how it works](docs/ARCHITECTURE.md), [why we built it this way](docs/DECISIONS.md), [privacy](docs/PRIVACY.md).

In work: [the Android app](docs/MOBILE.md) on the branch [`mobile-port`](https://github.com/SayanNnd/Dost/tree/mobile-port), new versions of the site on [`site-versions`](https://github.com/SayanNnd/Dost/tree/site-versions), and [a small fine-tuned model](docs/MODEL.md).

MIT license.
