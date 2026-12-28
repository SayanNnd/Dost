# Sync between devices

**Status:** it works between two copies of the desktop app, and between the desktop app and the Android app, with a small server for tests. The Android app ran in an emulator, not on a real phone. The Chrome extension shares reminders, saved tasks and the state of tasks. Its code and its test are written, and nobody ran them yet. No server of ours is on the internet, and nobody has an account. This page says how it works, what we propose for the real service, and what the team must decide first.

## What the user gets

1. On the first device: Settings, General, "Your devices". The user gives the address of the server and a name, and Dost shows a code of 16 letters.
2. On the second device: the same page, the same address, the code.
3. After that both devices have the same chats and reminders. The home page shows how a task goes on the other device: it works, it asks, it waits, it ended.

A reminder that the user closes on one device goes away on the other one, also when its question is open there.

| Goes to the other devices | Stays on its device |
|---|---|
| The words of the chats | Pictures and meetings, with their transcripts. The other device says that something is there |
| Reminders and saved tasks | The API key, tokens of GitHub and LinkedIn, all settings, the memory |
| The words of a task and its state | What Dost read, typed, asked or answered in a task, and private fields |
| The state of a job in the background | Its PDF |

## Rules that code keeps

- **Sync never acts.** It changes lists. No code in it starts a task, sends something or gives an answer (`crates/core/src/sync/`).
- **A task belongs to the device where the user saved or started it.** The other devices show "You can start it here: Asha laptop". They can skip it, and they have no way to start it.
- **A yes counts only on the device that asks.** A question of a task never goes to another device, and an answer does not either.
- **An unknown end is not "done".** The other device sees "ended". Only a job whose PDF code has checked is "ready".

## How two copies become one

Each thing (a chat, a reminder, the state of a task) has a number that never changes, the device that made it, and a clock. The clock of a change is higher than everything that the device knew then.

| Case | Result |
|---|---|
| Both devices write in one chat without the internet | All messages of both, in the order of their time |
| "Try again" in a chat | The old answer goes away on both |
| One deletes a thing, the other changes it | It is deleted |
| Both answer the same weekly reminder | It moves on by one week, not two |
| A letter comes twice, late, or its answer gets lost | No difference: a letter that a device knows changes nothing |

The server helps with one rule only: it takes a new version from a device that knows the last one. A device that does not gets the last one first, makes one version from both, and tries again.

## What the server knows

A device closes everything with AES-256-GCM before it goes out. The key comes from a secret of 32 random bytes that only the devices of the user have. The server sees how many things there are, how large they are and when they change. It cannot read them, also not the names of the devices. It could lose things, but it cannot change them: a letter that no device wrote does not open, and the devices send the good one again.

The code for a new device carries the secret. The server keeps a closed copy of it for ten minutes and gives it out one time. The code itself never goes to the server.

With this copy the server gives a pass that also works one time. A new device needs both, the secret and the pass. So a device that the user unlinked cannot come in again with the secret that it still knows: a linked device must make a new code for it.

On Windows the secret is encrypted for the account of the user, like the API key. On Android a key in the secure hardware of the phone encrypts it. The shared chats and reminders are plain text in `%APPDATA%\Dost\sync.json`, like the chats in the app window.

## The end of a link

The user can unlink the device in front of them, or another one that is away. The server refuses its key at once. The next time that device is online it learns this, and deletes what came from the other devices. It keeps what began on it, also what it wrote in the meantime. A device that never goes online again keeps its copy: nobody can delete something on a computer that is off.

The app window has its own copy of the chats. When it is closed at that moment, it hears about the end as soon as it opens.

A device that the user links again to the same account keeps its number. So the tasks that it had saved can start on it again.

When the last device leaves, the server deletes the account and all its letters.

**Limit:** the secret stays the same after an unlink. Someone with a copy of the secret and with the data of the server could read the letters. The real service needs a new secret for the devices that stay, after each unlink.

There is no way back into an account without one of its devices. That is the price of a server that cannot read.

## Try it

```
cargo run -p dost-testkit --bin sync-server -- 127.0.0.1:5200
```

Then link two copies of Dost with `http://127.0.0.1:5200`. For another device in the home network, start it with `0.0.0.0:5200 sync.json` and use the address of this computer. Dost accepts `http` only for this computer and for the home network. Everything else must be `https`.

The tests: `crates/desktop/tests/sync.rs` (two devices, two users, letters that come twice, changes without the internet, a device that was unlinked while it was away, a server that spoils letters, a copy of the secret without a code), and `two_devices_share_a_chat_a_reminder_and_the_state_of_a_task` with two real copies of the app.

## In Chrome

The extension shares the reminders, the saved tasks and how tasks go. It has no chats, so it does not keep the ones that come.

- **One place for all pages.** Only the service worker talks to the server (`crates/extension/src/devices.rs`, `extension/background.js`). The panel and the settings page ask it. So two open pages never send the same thing twice.
- **Also without an open page.** Chrome wakes the worker each minute, and at each change of the list. While the panel or the settings page is open, it looks every five seconds.
- **Two libraries, one lock.** `ring` needs a C compiler for WebAssembly, so the browser uses `aes-gcm` and `hkdf`, which are only Rust. A test compares each step of the two.
- **The keys** are in the storage of the extension, like the API key. Pages and other extensions cannot read it, but Chrome does not encrypt it.

The setting is in the settings page of the extension, "Your devices". The test: `a_linked_computer_shares_reminders_and_sees_how_a_task_goes`.

## What we propose for the real service

**Account:** none in the usual sense. No name, no mail, no password. The account is the secret, and a code links a device. This is enough for the promise of the demo, and we have no personal data to protect, to give out or to delete. A sign-in with Google or a phone number would let a user come back after they lose all devices. But then we know who they are, and we need a second secret that they can lose too.

**Storage:** one table with the account, the number of the thing, the number of its last change, and the closed letter. One table with the devices and the hash of their keys. The test server has the same rules in about 200 lines, so it can be the model for the real one.

| Limit | Proposal | Why |
|---|---|---|
| One letter | 1 MB | A chat with more than 80,000 words stays on its device |
| One account | 50 MB, 10 devices | 50 long chats need about 5 MB |
| An account that nobody uses | Deleted after 12 months | We keep nothing that nobody needs |
| New accounts | 5 in an hour for each address | There is no sign-up that stops a program |

**Hosting:** a small server with Postgres or SQLite in India (Mumbai) is enough for some thousand users. Cloudflare Workers with D1 costs less at the start, but its place for the data is only a hint. A device asks every 5 seconds while Dost runs: about 17,000 small requests a day. Before many people use it, the server must hold a request until something is new. For a phone that sleeps, it needs a message through Firebase, without any words of the user in it.

## What the team must decide

1. **Do we host this at all before the end of the hackathon?** Our proposal: no. Show it with the server on the laptop. A service needs someone who watches it.
2. **Who pays for it and owns the domain and the cloud account?** Nobody has one for Dost now.
3. **An account without a way back, or a sign-in?** Our proposal: without a sign-in, plus a page to print the secret later.
4. **Where is the data?** Our proposal: India only.
5. **Who answers a request to delete data?** With this design the user does it: unlink the last device.

## What is not there yet

- **A phone that sleeps.** The Android app gets news only while it runs: when its page is open, or when Dost is with the user in the panel. A phone that was asleep gets the news when the user opens Dost. Its own alarm can ring for a reminder that the computer closed in the meantime.
- **A real phone.** `crates/android/tests/phone.rs` tests the engine of the phone with a second device, and `crates/android/tests/emulator.rs` the real app in an emulator.
- **Chats in Chrome.** The extension has no page for old chats, so there is no place to show them.
- **Pictures and meetings** between devices. They are large, and a meeting has the voices of other people.
- **A task from the phone that runs on the computer.** It needs a rule for the approval first, so it is a decision of its own.
