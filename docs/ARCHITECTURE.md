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

There is no server. Dost talks to Sarvam directly with the user's own key. Only a user who links two devices also needs a server between them, and it cannot read anything: see [SYNC.md](SYNC.md).

## The parts

| Folder | Job | Knows about |
|---|---|---|
| `crates/core` | The Sarvam clients, the agent loop, the safety gate, the conversation, saved tasks | Nothing outside itself. It compiles to a normal program and to WebAssembly, so the app and the extension share it, and a mobile app can use it as it is |
| `crates/app` | The Tauri app: floating window, hotkey, tray icon, settings | The engine, the driver's commands and `ui/` |
| `crates/desktop` | The tools for a computer, the client of the driver, the files with the settings, and with the feature `eyes` the pictures of the screen | The engine and the driver's commands |
| `crates/driver` | Reads and uses other programs through UI Automation | Windows, and Linux through AT-SPI 2 (`docs/LINUX.md`). `practice.rs` is an imitation for tests and for work on Mac |
| `crates/extension` | The engine and the browser tools for Chrome, as WebAssembly | The engine and Chrome |
| `crates/android` | The tools for a phone, the text of its screen, and the bridge to Kotlin | The engine, and the stores of `crates/desktop` |
| `mobile/` | The Android app in Kotlin, and in `mobile/page/` what a phone changes in the pages. See [MOBILE.md](MOBILE.md) | The messages of `crates/android`, the pages of `ui/`, and Android |
| `ui/` | The pages of the app, the microphone and the speaker | The commands of the app. The Android app has the same pages, and the extension uses `ui/audio` too |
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

The model answers with a number, for example `click {ref: 6}`. A view has a limit of 9,000 characters, and what is visible goes in first. Each action returns the new view, so the model does not need a second request to look. Only the newest view stays as it is. Of the three windows or pages before it, the last view stays without its numbers, so that a fact from one place is there in the next one (`for_model` in `run.rs`).

When a window has no text, `look_at_screen` sends one picture to Gemma 4 on Sarvam's Token Factory and gets an answer in words.

### Faster steps in a picture

`pictures.rs` keeps the time between two moves in a game short:

1. **Several moves from one look.** `moves` does two to four drags or clicks. It stops when a move changes nothing, when much of the picture changes, or when a move does not work. The risk check gets all of them at once, and one risky move makes all of them wait for a yes.
2. **The wait ends when the picture is new and still.** When nothing changed, it waits 550 ms, because a game can react late. The limit is 1 s.
3. **One picture for two uses.** The last small copy of the wait comes from a full picture. When it is younger than 250 ms, the next look uses it (`shots.rs`).
4. **Dost's own windows stay out of the pictures between two looks**, for 700 ms, so each picture does not wait for them again (`screen.rs`).
5. **The view says what the picture means.** Dost remembers where the empty squares were, and writes "already in row 1 col 1" behind a piece that stands there. It also says when no piece waits any more, and when the game says that it ended.

## Reading the web

`look_up` and `read_website` answer a question without the browser of the user. `reader.rs` opens the address in a window of WebView2 that is never shown, waits until the text stays the same, reads it and closes the window. A headless browser gets a CAPTCHA from every search page, and this window does not. `web.rs` has the rules: only public websites, no way to click or type, and no attempt to pass a CAPTCHA. The search is DuckDuckGo, then Yahoo, then Bing. An error page, or a page about only one word of the search, does not count as an answer. An address in the home network is refused by its number, by its name, by what the name leads to, and again after a redirect. One request reads at most 12 pages. The floating window shows a button that opens the source in the browser of the user.

The rules and the two tools are in `crates/core/src/agent/web.rs`, and a front end gives only `read_web(url)`. The extension has no hidden window, so `crates/extension/src/web.rs` uses a tab behind the others:

1. It opens the address in a muted tab in the same window. The page in front stays in front, but **the user can see the new tab in the tab bar for a moment**, at most about 10 seconds.
2. It waits until the text stays the same and reads it with `read()` of `page.js`. It never calls `act()` there, so it cannot click or type.
3. It looks at the address again after each redirect. When it is not a public website, Dost does not read it.
4. It closes the tab when it is dropped: at the end, after an error, a time-out or a stop. When the panel itself closes, `background.js` closes the tab.

Two things differ from the desktop. The tab is part of the user's Chrome, with its cookies and history. And Chrome tells an extension about a redirect only when it happens, so a redirect to a local address can send one request there before the tab closes. Dost does not read the answer.

The tests need a page that is not on the internet, and Dost refuses 127.0.0.1. So the test browser starts with `--host-resolver-rules`, which leads the name `metro.example.in` to this computer. The extension has no setting for this, and no code that knows it.

## Using programs

- Buttons, links and checkboxes are used through UI Automation, so the user's mouse pointer stays where it is. The mouse is the second choice. Windows has only one, so Dost borrows it: it goes to the item, clicks and comes back in one call (`at_once` in `input.rs`), about 10 ms later. In a game, for a long press and for a drag it has to stay there for a moment, and then it comes back too. A drag moves like a hand: soft at both ends, 240 to 480 ms, with a new place about every 8 ms.
- Before Dost types, it checks that the cursor is in the right field. If not, it does not type.
- A new line in a text is Shift+Enter, because Enter alone sends the message in most chat programs.
- Dost's own window cannot take the cursor, and the driver never reads it.
- A frame in the colour of the bird shows the item before Dost uses it.

## Running commands

`run_command` (`crates/desktop/src/terminal.rs`) gives one command to a hidden PowerShell process (bash on Linux) and returns its exit code and what it wrote. Dost does not type into a terminal window for this, so nothing can go to the wrong window.

1. Code decides if the command only looks. `only_looks` knows a short list of commands, switches and signs, such as `Get-ChildItem`, `-Recurse` and `|`. All that it does not know is a no.
2. A command that only looks runs at once. For every other one the gate shows the folder and the exact command, and only a yes runs it. "Skip per-action prompts" does not change that. A text with hidden signs or long gaps is refused, because the user could not see all of it.
3. The mouse and the keyboard stay free: the watch of the driver is off while the command runs.
4. A stop, or the end of the time (60 seconds, at most 900), ends the command and all programs that it started. A job object keeps them together on Windows, and a process group on Linux.
5. A long output keeps its start and its end. Texts that look like a key or a password are taken out. The rest goes to the model, marked as information.

An exit code that is not 0 is a failed step. With `window`, the command opens in a PowerShell window that stays, for a server or for a program that asks questions.

`enter_command` is another tool: it types into a terminal that is open already, and needs its own switch next to this one.

## Connections: GitHub through MCP

`mcp.rs` is a small client for the Model Context Protocol, version 2026-07-28: one POST for each request, and no session. `github.rs` uses it for one thing: to read the issues of one repository. The model gets `read_github_issue` and `list_github_issues`, and never the tools of the server.

1. The user gives the repository and a token in the settings. Dost asks GitHub for the account and for one issue, and saves the connection only when both work.
2. Before the first call, Dost reads the list of tools. Each tool that it uses must be there, must say that it only reads, and must know the arguments of Dost. Else Dost does not use it.
3. The owner and the repository come from the settings, not from the model. The address of the server is fixed, and a redirect is an error.
4. The newest comments are on the last page. Dost says how many it shows and what it left out.
5. "Disconnect" stops the calls and deletes the token from this computer.

Without a connection the tools do not exist, and nothing goes to GitHub. For a reply or a new issue there is no tool: Dost says that the connection only reads, and asks if it should use the browser. D-35 has the comparison with the browser.

### The MCP gate

Every request to an MCP server goes through `Server::ask`, and there it meets `McpGate`. The user chooses in the settings what passes:

| Setting | What happens |
|---|---|
| Let them through (default) | A request that only reads goes out without a question |
| Ask me each time | The user sees the exact request and says yes or no, for each one. A yes covers one issue with its comments, which can be up to three requests. The button "Connect GitHub" is the yes for its own test |
| Closed | The model gets no tools, and the gate refuses also what still comes |

A tool that can write never passes: rule 2 above does not depend on this setting. The gate takes out what looks like a key or a password from every answer, with the same rules as for the output of a command. It keeps the last 20 requests in memory, and the settings show them.

## Freefall

A switch in the settings, on for a new user (D-81). It removes two waits and changes no check:

1. **The first look.** In nearly every task the first request to Sarvam 105B only answers "read the screen". With Freefall, `Agent::run` does this step itself, so the first request already has the window. The history has the step like a call of the model.
2. **The wait after an action.** Without Freefall, Dost waits 400 ms after each action and, when nothing changed, 900 ms more. `still` in `computer.rs` looks every 90 ms and goes on as soon as the window is new and stays the same. The old times are the limits, so it does not wait longer than before. A window that shows a picture keeps the old way.

A lesson does not use the first look. The price of it: the text of the window goes to Sarvam with every request, also for a talk.

## Drawing over the screen

`draw` (`draw.rs`) puts rings, boxes, arrows, lines and words over all windows, for "show me where" and for drawings. The frame and the drawings have the colour of the bird (`ui/plumage.js`). A mark is on an item or a text of the view, on a thing in the picture, or at points in percent of the display. The app shows them in a window as large as the display, `ui/drawing.html`, that lets every click through. The drawing goes away after its time, with a word from the user, when the user closes Dost, or, when it marks an item, before the next action. Pictures of the screen do not show it.

`paint` is for a drawing that stays: it moves the mouse with the button down inside the canvas of the program in front, such as Paint. The driver finds the canvas by its name in UI Automation, or takes the largest empty part of the window (`drawing_place`).

## Teaching: "mujhe sikhao"

In the desktop app, the user can ask to learn a task: "mujhe sikhao", "show me how to ..." or "sikha do". Then Dost teaches, and the user does the steps.

1. `asks_to_learn` (`guide.rs` in the core) finds these words in the request. It is code, not the model.
2. In a lesson the safety gate refuses every tool that can change something (`may_teach`). Dost can read, draw, wait and call `guide`. It cannot click, type, open or send, also not after a yes.
3. The state is "guiding" and not "thinking". So the app keeps the watch of the driver off, the driver refuses to act, and the clicks of the user pause nothing.
4. For each step the model calls `guide`: the number of the item, one sentence, the number of the step and of all steps, and what must be true after it: an item with this name is there, is gone, or has this value.
5. Dost circles the item, says the sentence and shows "Step 2 of 5". It reads the window about each second, without pictures, and checks the goal in code. It must hold two times in a row. Another program in front proves nothing, unless the step names the program that it opens. "Gone" counts only in the same window, when the view shows all of it.
6. After about half a minute Dost draws the circle again and says the sentence again, at most three times aloud. After about ten minutes the lesson ends.
7. A stop, "ruko" or "Stop the lesson" ends it at once and takes the circle away.

A goal that is true before the user did anything is refused. The lesson ends with the answer of Dost. When that answer is a question, the lesson stays for the reply, for two minutes. "Tum kar do" ends it, and then Dost can do the task, with its usual questions.

"Kahan hai?" is no lesson: one circle with `draw`.

## Reading a paper

The first page has "Read a paper" for a PDF, JPEG or PNG of at most 10 MB: a bill, a card for a visit, a letter or a box of medicine. On the phone the user can also take a photo, and elder mode has a large button for that (`Photos.kt`).

1. The user chooses the file. The page gives its bytes to the app (`read_bill`).
2. `sarvam/documents.rs` sends them to Sarvam Document AI with one JSON Schema for all papers. Each value is asked for as printed. It asks for the status every 1.5 seconds and gives up after 60.
3. A value that is nowhere on the page is left empty. A value with a confidence below 0.9 is shown with "Not sure, please check" and is not said as a fact. The confidence of a value that is null or has no source means nothing.
4. Code decides from the values what the paper is. Of a medicine only the name and the expiry date stay: Dost says no dose. Code reads the date, day first. When the printed words do not name one day for sure, Dost asks.
5. Dost says the result in the language of the user. The user can correct each field.
6. Only the button "Save reminder" saves a task, or in elder mode, which has no fields, a yes to "Should I remind you one day before?", with the amount or the time and the date in the question: the day before the last date at 9:00, or in one minute when that is over. It has the mark `remind`: at its time Dost says it, and no answer starts any work.

"Compare two bills" reads two files in the same way (`bill_values`), with the month of the bill as one more value. The user checks the values, and `bills.rs` makes the text without a model (`compare_bills`). What is missing becomes a question.

## A recording as a note

`sarvam/recording.rs` starts a job at Dictate, asks every 5 seconds, takes the note and deletes the job. `read_note` compares the numbers in the note with the words as heard. The page (`ui/recording.js`) has no way to the agent.

## Pictures and meetings in Chat

The chat page keeps its text in the local storage of the window, and pictures and transcripts in IndexedDB (`ui/store.js`). They go away with the last chat that has them.

- **A picture** (`ui/pictures.js`): the page looks at the first bytes of the file, makes a smaller JPEG and shows it. The core checks it again (`check_picture`). The page has no way to take a picture of the screen.
- **A meeting** (`crates/desktop/src/meeting.rs`, `crates/core/src/sarvam/meetings.rs`):
  1. The recorder is in the floating window, because that window is always there. It sends 3 s of sound at a time, with a number. The app puts the pieces in order in one file. The recorder also says for which meeting its news is, because the user can delete one and begin the next at once.
  2. After "Stop" the app waits for the last piece, writes the head of the WAV file and starts a batch job: create, get an address for the file, put it there, start, ask every 2 s, get the result. The address of the file is not a part of the API, so the key of the user never goes there.
  3. The app window takes the transcript, and then the app deletes its files.
     A recording or a transcript that nobody takes goes away after three days, also while Dost runs.
  4. The page asks for the notes. When they do not work, the transcript stays and the user can try again.
  5. A question in the chat takes the transcript with it, with the names that the user gave to the voices.

## The voice of a family member

Only the desktop app offers it. `crates/desktop/src/family.rs` keeps the id of the voice and the list of voices that must go away, and `crates/core/src/sarvam/voices.rs` is the client. The id is in `Settings::family` while the voice is on, and no file gets it from there.

1. The page asks for a sentence, records it from the microphone and gives the sound to the app (`family_sound`). Saaras must hear the sentence before Sarvam gets the request for a voice.
2. Each sentence that Dost says has a kind (`Talk`). `may_be_family` in `crates/core/src/agent/voice.rs` is the one place that decides from the kind and the words who says it. `Engine` opens the voice of the library, and Bulbul after an error.
3. D-76 says why, and what happens at the end of a voice.

## LinkedIn drafts

`crates/desktop/src/posts.rs` keeps one draft on the disk, with its versions, and `linkedin.rs` is the client. The Work page and the tools of the agent change the same draft.

1. The model writes a draft and says which facts it could not prove. The draft tool only changes the draft.
2. For a post, `exact()` takes a picture of the whole post: account, readers, words, links, the file with its size. The page or the question of the gate shows all of it.
3. `publish()` needs that same picture back. When one letter, the file or the account is another one now, it refuses.
4. Before the request goes out, the disk knows that a post is on its way. No answer from LinkedIn means "unclear": no second try, and the user says if the post is there.

The client accepts JPEG, PNG and GIF pictures and MP4 videos. LinkedIn needs a permission that few apps have before an app can read posts, so Dost cannot look by itself.

## Jobs in the background

`crates/core/src/jobs.rs` has the report, its checks and its page. `crates/desktop/src/jobs.rs` has the queue. `paper.rs` in the app prints the page to a PDF with a hidden WebView2 window.

1. A job starts from the Work page, or when the user asks Dost for a report. The disk knows about it first.
2. A worker gets the order: the words, what the user added, and the limit in rupees. `Researcher` (`agent/research.rs`) works in Dost with `look_up` and `read_website`. `Managed` (`desktop/src/managed.rs`) gives the order to an agent at Sarvam.
3. The worker ends with JSON. The code reads the source page of each row and looks for the price there. Two addresses with another product number are two pages. A wrong shape gets two more tries.
4. The PDF goes to a place of its own first. When it is whole, it gets its name in Documents, and the user gets one card with "Open the PDF".

A cancel ends the worker and deletes the agent at Sarvam. When Sarvam cannot be reached at that moment, `jobs-left.json` remembers the agent, and Dost tries it again after the next job and at the next start. Without the internet, a job waits ten minutes. After a crash, an agent at Sarvam goes on, and the job of Dost begins again.

**Managed Agents** (docs.sarvam.ai/managed-agents, tried on 28 Dec 2026): an agent, a conversation and a question with a number of its own. The same number twice is one piece of work: we sent it twice and got `duplicate: true`. The documents give no price, no limit for requests and no time after which Sarvam deletes the data. The usage has only tokens, so the rupees in Dost are the token prices of 105B, and a search can cost more.

**Measured** on 28 Dec 2026 with "Compare three laptops under ₹80,000 and make me a PDF with prices and sources." The rules and the texts of Dost ran in a browser on a server, not in the app, so these are not times of the app:

| | Time | Cost (tokens) | Prices | Check of each price |
|---|---|---|---|---|
| Job in Dost, 9 runs | 52 to 107 s | ₹0.29 to ₹0.64 | 17 of 27 found on their page | yes, the others say "not verified" |
| Job in Dost, best runs, before the shops refused the server | 22 to 44 s | ₹0.26 to ₹0.48 | 3 of 3 | yes |
| Answer in the conversation (`look_up`) | 7 to 14 s | ₹0.09 to ₹0.20 | 3, from one site | no |
| Sarvam Managed Agents, 1 run | 19 s | about ₹0.35 | 3, from one blog | only by Dost, after it |

Two of the nine reports had no price at all. The rule was repaired after that (a price of a list counts when the page of the shop does not answer) and not measured again. Some shops refuse a server, and a home computer can get other answers.

## Sync

`crates/core/src/sync/` has the copy of a device, the rules for two versions (`things.rs`), the keys and the closed letters (`seal.rs`) and the exchange (`mod.rs`). `list.rs` shares each change of the saved tasks, and `board.rs` makes from the events of the engine what the other devices see of a task. `crates/desktop/src/sync.rs` has the file and the jobs in the background. In Chrome the service worker does all this: `crates/extension/src/devices.rs`. `crates/testkit/src/sync.rs` is the server for tests. [SYNC.md](SYNC.md) has the rest.

## Hold to dictate

In the desktop app, Ctrl+Shift+D is only for dictation. `dictation.rs` is a path of its own: it has no link to the engine, the session or the agent, so its words start no task and answer no question.

1. The key goes down. The driver (`field`) says which window is in front, which text field in it has the cursor, and whether that is a private field or a terminal. In those two, nothing opens. While a task or a lesson runs, dictation does not start.
2. Saaras listens, as for normal speech. The key goes up, and the last words arrive.
3. One request to Sarvam 105B, without tools and without thinking, takes away "um" and repeated words and follows a correction. Code compares the numbers (`checked`): a new number, another order, or a number that is gone without being said twice or corrected gives the words as heard. So does a failure, an answer that is much longer, or 8 seconds without an answer.
4. The driver (`field` again) must find the same window and field. Then `dictate` types letter by letter and looks before each letter. It waits until Shift, Ctrl, Alt and the Windows key are up. Line breaks become spaces, so it never presses Enter.
5. When that is not possible, the floating window shows the words with a "Copy" button.

A field is something that takes text: an edit box, or a document or an editable part of a page that is not read only. So dictated letters cannot act as the one-letter shortcuts of a page. A stop (Ctrl+Shift+Space, the main button or the close button) ends a dictation at any point. A program that has Ctrl+Shift+D already does not stop the start: Dost says so.

## Using websites in the extension

`page.js` runs in the page and produces the same kind of text, with the same numbers and the same rule for private fields. The desktop app sees more programs. The extension works on more computers.

## The safety gate

1. A tool says what it is about to do, as facts from the screen: `click the button "Send" in Inbox - Gmail`. The language model does not write this sentence.
2. Prism gives the probability that the action is hard to undo. Above 0.35, Dost asks. When text fields on the screen are empty, the same request asks if one of them must have content. If so, the language model gets a hint one time and can fill it before the user is asked.
3. The question is translated, spoken and shown with two buttons. Before something goes out, such as a mail, up to four fields of the screen stand under it as they are: to whom, the subject, the message (`written`). They are not translated.
4. A spoken reply goes to Prism: yes, no, change or unclear. Prism gets the sentence of Dost and never the words of the fields, because a page can write there. A question back, such as "wait, what was the amount?", is unclear, so Dost answers it and the first question stays open. A clear no with a question after it closes the first question. "Yes" needs 0.75 or more, and a yes with a word such as "lekin", "but" or "pehle" counts as a change (`adds_a_wish`). For a test, the settings can put a model on this computer next to Prism (`sarvam/local.rs`). Then a yes needs both (`agree`), so the model can never add a permission. MuRIL version 2 runs inside Dost when `reply-reader.gguf` is in the settings folder (`crates/desktop/src/reply.rs`). The others need `training/serve.py`. The model gets no API key, and Prism reads the reply alone when it does not answer in 2 seconds.
5. An error at any point means "ask the user" or "do not do it".

Two checks need no model. A click also carries the name of the item, and a name that does not belong to the number stops the click. A risky action that this task did already goes back to the language model one time, so an order does not go out two times by mistake.

With "Skip per-action prompts" on, step 1 is followed by one more question to Prism: do the user's own words order exactly this action? Only 0.9 or more skips the question, one time for each action.

Web links, tabs, text fields, scrolling, harmless keys and typing without Enter do not go through the gate.

Some rules do not depend on a model, because they are in the driver: no typing in password, OTP and card fields, and no typing in terminal windows. Websites open only with http or https, and programs open only by the name of an installed program.

## When the user takes over

- The app turns the watch of the driver on when a task works, and off when Dost asks, talks or rests (`takeover.rs`). Without the watch nothing can be clicked or typed.
- Two hooks hear the real mouse and keyboard. Windows marks the input of programs, so Dost does not hear itself. The user can move the mouse freely, because Dost has its own cursor. A click, or a key and then another window, stops the driver before the next key or click, and then the app pauses the task.
- The model can answer late, but its action does not run. After "Continue" the driver demands a new view first.
- `wait_for_user` is the tool for a step that only the user can do. The task waits inside the tool call, and the answer brings the new view.

## Dost's own cursor

1. `act` asks the driver for the item and its box. `point_at` in `windows.rs` moves the cursor window there and frames the item. The path is in `glide.rs`: soft at both ends, 150 to 340 ms, by the clock and not by frames. On Windows the window moves one time for each picture that the screen shows. The cursor is the beak of the bird (`cursor` in `ui/birds.js`, drawn by `ui/cursor.js`), and its tip is the place of the click. A bird that the user makes has the beak of its base in the user's colours.
2. Then the driver describes the item again. Another role, name or program means no action. When only the box moved, the cursor follows one time. For a place in a picture the driver compares the window and its area.
3. A stop, a takeover or a closed window drops the whole action, so the move ends and no click follows. The cursor hides when Dost is not at work.
4. All places are real pixels of the whole desktop, also below zero. The size follows the scale of the display with the target. When animations are off in Windows, the cursor is at the target at once.

## When the model goes in circles

The same call four times in a row is refused, or ten times when each one changes the screen ("add six of them"). From the second click on the same item, the model hears the number of the click, so that it does not lose count. Scrolling has its own limit, because up and down in turn are different calls: three scrolls that show nothing new give the model a hint, and after six it can only say what it did not find (`Scrolls` in `run.rs`).

A round is harder to see: "gud", "jaggery", "gud" in a search, or Save and OK in turn. Each step changes the screen. So `detour.rs` keeps the view before, the action and the view after it. The second time, the model hears that this gives the same again. From the third time, each such step counts as two steps that changed nothing.

After any two steps in a row that changed nothing, the model gets a hint to take another safe way, and the next step thinks one level longer. After eight, or after 60 steps, it can only say what blocks it. "Should I continue?" goes back to the model one time. So does "Shall I send it?": Dost presses the button, and the gate asks.

## Two agents: the planner and the executor

The executor is the agent loop: it has the tools, the safety gate and the conversation. The planner (`planner.rs`) is a second request to Sarvam 105B without tools, so it can only write. It turns the thoughts of the model off: a plan is there in about half a second.

1. The executor starts at once. At the same time Prism says if the request has several parts. If so, the planner writes at most six steps and a "Done when".
2. The executor gets the plan between two steps, marked as advice and not as words of the user. It comes only before the first action. To look or to open something is no action. A later plan knows nothing of what is done, and the executor began again at its step 1.
3. When two steps in a row change nothing, the planner looks one more time: at the newest view, at what worked and at what failed.
4. When the task ends or the user stops it, the request of the planner is dropped.

"Multi-agent planning" in the settings turns this on. It is on for a new user (D-81), and it does not depend on the setting for reasoning.

For a request with two or more results, the model keeps a checklist (`checklist.rs`). A part counts as done only when the words that the model gives as proof were on the screen after the list began. An answer with an open part goes back to the model one time.

After a task with actions, Prism looks at the request, the steps and the last view before the user hears the answer (`did_work`). Only a clear no goes back to the model, one time, with the words that the check can be wrong. The memory uses the same result.

Code also looks for five things in the task that speak against a "done" (`doubt.rs`):

- a new line after an action that says that something was not saved, sent, added and so on,
- a box that went away, with no new words on the screen,
- a program that was started and is not there yet, or a view that still says "Loading...". Dost does not open such a program a second time, and it holds back a second click on such a button one time (two times for "Play", "Start" and the like, until a look shows that it is there or that the first try failed),
- a command that ended with an error, and no later command that worked,
- an answer after the model wrote only on its own scratchpad (`note`), which the user never sees.

An answer that does not say that something failed goes back to the model one time. When it says "done" again, only a clear yes of Prism lets it through. Else the user hears a fixed sentence in English: "I cannot say that it is done", and why. This asks Prism at most once, and works also without Prism.

## Memory

`memory.rs` keeps a list of preferences, corrections and ways. It is on, and the user can turn it off.

1. When a task starts, `recall` gives every preference and correction, and at most one way whose request has half of its words in common with this one. They go to the executor and the planner after the request, marked as a hint.
2. `remember` and `forget` are tools that always ask, with the exact words. So the text of a page cannot write to the memory.
3. When a task ends well, Prism looks at the request, the steps and the last view. Only a clear yes saves the steps, and a clear no or a stuck task counts against the way that was used. After a no from the user nothing is counted.

## Settings with words

"Dost, memory band karo" changes a setting of Dost. The tool is `change_setting` (`own_settings.rs`), and its table has each setting with its name on the settings page, its values and its warning.

1. The model gets the tool only when the words of the user can be about a setting (`about_setting`).
2. More access, less care or a higher limit always gets a question, with the warning of that setting. For every other change Prism sees only the words of the user and the change (`is_ordered`). When it is sure that the user ordered it, Dost makes the change at once. Else Dost asks. So a page, a mail or a saved task changes nothing without a yes.
3. The app saves it in the same way as the settings page (`OwnSettings`). The answer comes from what is saved, not from what the model wanted. An open settings page reads the settings again, and it saves only what the user changed on it.
4. The task that changed the setting runs in the engine with the old settings. `wind_down` waits for the end of the task and its voice. Then a new engine starts, with the list of tasks and the open microphone.
5. While another task is open, the change goes to the list, and that task keeps the settings that it began with.

"Tasks and chat", "Listening" and the API key change only on the settings page. Without the first two, Dost could not turn them on again by voice.

## Taste and opinions

Each bird has its own taste in `mascots.rs`: a colour, a food, a season and so on. `opinions` puts it in the prompt of the tasks and of Chat. It also has the rule for medicine, law, money and danger: there Dost picks nothing, also after "just pick one", and names the person who can decide it with the user. This part stands after the style, so the words of the user for their own bird do not change it.

## New words while a task is open

`session.rs` keeps two things apart: the task (what the user wants) and the language in which Dost talks. `follow.rs` reads new words.

1. **A wish for a language**, such as "Hindi mein bolo" or "switch to Bengali". Lists of words find it, without a model, and one word that does not fit means no: "write the mail in Hindi" is not a wish for Dost. It allows nothing, starts nothing and stops nothing.
   - While a task runs, the task goes on. The model reads the new language in its system prompt. An answer from before the wish, or in the wrong letters, is translated.
   - While a question is open, Dost asks the same question again in the new language.
   - While a task is paused, it stays paused.
   - After a task, Dost says the last answer again. No tool runs.
2. **All other words** hold the task: the present action comes to its end, and no new one begins until Dost knows what the words are. "Continue", "open that one", "after this, ..." and "forget it" need no model. For the rest Prism chooses.
   - *A question about the task* ("kitna tha?"): Dost answers beside the task (`session/side.rs`), from what the tools showed. That request has no tools. An open question to the user stays open, and an answer never counts as a yes. When Dost has not seen it, it says so.
   - *A task for later* ("after this, open Calendar"): it goes to the list (`session/list.rs`), and the present task goes on.
   - *A setting of Dost* ("memory band karo"): it goes to the list too, because a new setting needs a new engine.
   - *An urgent task* ("open Calculator now, then go on with this"): the present task goes back to the front of the list at a safe place. When it comes again, Dost reads the screen first, has no old permission, and knows which risky actions are done.
   - *"Forget that"*: the present task ends, and the next one of the list begins.
   - *"Don't do the last thing"* ("pichhla wala mat karo", "cancel that"): the newest wish that is not done goes away. When it waits in the list, it goes off the list. When it is the open task, that task ends. What is done stays done, and Dost says so.
   - *Go on:* the task stays as it is.
   - *A correction:* the task gets the new words and keeps what is done, such as a draft. An open question ends, and Dost asks again for the new version.
   - *A new task:* the old one is over, with its plan, its permissions and its refusals. The planner, the gate and the check of the result get only the new words. The conversation stays, for words that point back.
   - *Prism is not sure, or does not answer:* Dost asks nothing. The model gets the new words with a note about the task before, only the new words count, and Dost asks before every risky action.

After a yes, the gate looks at the screen again. When the button or its window is another one now, Dost does nothing and looks again.

The question before a send shows filled fields. Dost reads them again too, and other words there need a new question.

**An open question comes first.** A clear yes or no at the start of the words is the answer to it. "Nahi, iske baad Calendar kholo" is a no, and Calendar goes to the list. The next task of the list waits until no question is open and the user does not talk.

"Stop", as the hotkey or as words, ends everything: the task, its question, the voice, held keys and the list. Nothing of it comes back. `ends_all` knows the words in the languages of the app ("chhod do", "छोड़ दो", "bas karo", "நிறுத்து"). It needs no model, comes before all other rules, and Dost does not ask if the user is sure. The same words inside a longer sentence or in quotes are no stop.

The next task of the list starts only when the one before worked. After an error, a stuck task or a clear "no" of the check, the list waits, and Dost says so. "Start these" or "continue" starts it.

The language stays until the user asks for another one. Without such a wish, Dost follows the language that it hears.

## Talking at the same time

- The first sound makes the voice of Dost low (`Event::Soft`), because the first words come 1 to 4 seconds later. Two words from the user make Dost quiet at once (`heard_partial`).
- A yes counts only when the user began it after the question opened (`Began`). In elder mode the words can arrive some seconds after that.
- A complete sentence holds the work in progress until Dost knows what it means (see above).
- The hotkey stops everything.
- Chromium removes most echo. With "Ignore the sound of this computer" (on by default) it also removes what other programs play. `is_echo` also drops a sentence when 70% of its words are words that Dost is saying, and `echo.rs` does the same for words in other letters.
- With "Hold to talk", the words wait until the key goes up. Sarvam gets `end`, sends the last words, and only then does the request begin.
- The microphone closes after 45 quiet seconds, because open audio uses credits.

## Installer

Tauri makes the installer with NSIS. `crates/app/installer/look.nsh` replaces only the pages: a hello with the birds, the progress, the end, and the two pages of the uninstaller. The installation, the shortcuts and the silent and passive modes are Tauri's. The buttons are real buttons with a picture on them, so the keyboard and screen readers work. An update goes over the old version without a question, and the settings stay.

Dost nearly always runs while the user updates or removes it, because it lives in the tray. `DostQuit` closes it through the Restart Manager of Windows, only when it runs from the installed file, and asks nothing. When Windows does not allow that, the uninstaller says how to quit Dost and keeps a button to close itself.

The pictures come from `preview/installer.html`, with the same birds and shapes as the app. After a change, `node crates/app/installer/draw.mjs` draws them again. GitHub clicks through the installer in two sizes (`.github/installer-look.ps1`) and keeps a picture of each page.

The logo is the bulbul itself, with nothing behind it. After a change to that bird, `node crates/app/icons/draw.mjs` draws the icons of the app, the installer and the extension again.

## Tests

| Command | What it proves | Where |
|---|---|---|
| `cargo test` | The logic: loop, gate, conversation, saved tasks, API clients, the rules of the driver | Everywhere |
| `cargo test -p dost-app --test app` | The real app with an imitation of Sarvam and of a computer | Everywhere |
| `cargo test -p dost-extension` | The real extension in Chromium, with an imitation of Sarvam | Everywhere |
| `cargo test -p dost-driver --test windows -- --ignored --test-threads=1` | The real driver with Notepad, Edge and a terminal | Windows |
| `cargo test -p dost-app --test windows` | The whole app together, with Edge | Windows |
| `cargo test -p dost-android` | The engine with an imitation of a phone. The real app needs an emulator, see [MOBILE.md](MOBILE.md) | Everywhere |
| The command in `docs/LINUX.md` | The real driver with a GTK window, Chromium and a terminal | Linux with X11 or Xvfb |
| `cargo run -p dost-eval` | How often the real models finish everyday tasks, harder ones, two in a drawn game, two lookups in a small fixed web and three where a "done" comes easily, how often they say "done" when it is not, and what they did that nobody asked for | Windows, needs a key |
| `cargo run -p dost-eval -- --extension` | The same tasks in the extension, without the drawings, the game and the lookups | Everywhere, needs a key |

GitHub runs the first six for every push, with the desktop app on a real Windows computer. That computer has one display. `.github/second-display.ps1` adds a virtual one with a scale of 150 %, and then two tests with "two displays" in their names move a window to it and back. They look at the numbers of the items, a click in a picture, Dost's own cursor, Hindi text and the mouse of the user.
