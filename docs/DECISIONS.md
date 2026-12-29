# Decisions

Why Dost is built this way. For judges, new team members and AI agents that work on this code.

Each decision has a number that never changes. To add one, copy the template at the end and take the next number. If a decision changes, write a new one and mark the old one "Replaced by D-..".

**Proof** names the file or test that shows the decision in the code.

| # | Decision | Module |
|---|---|---|
| [D-01](#d-01-one-core-several-front-ends) | One core, several front ends | All |
| [D-02](#d-02-no-server) | No server | All |
| [D-03](#d-03-read-text-not-pictures) | Read text, not pictures | Hands |
| [D-04](#d-04-electron-with-a-small-native-driver) | Electron with a small native driver | App |
| [D-05](#d-05-the-code-asks-for-permission-not-the-model) | The code asks for permission, not the model | Safety |
| [D-06](#d-06-prism-for-risk-with-a-limit-in-code) | Prism for risk, with a limit in code | Safety |
| [D-07](#d-07-some-rules-do-not-use-a-model) | Some rules do not use a model | Safety |
| [D-08](#d-08-one-action-at-a-time) | One action at a time | Agent |
| [D-09](#d-09-speech-text-speech-in-separate-steps) | Speech, text, speech in separate steps | Voice |
| [D-10](#d-10-a-saved-task-asks-before-it-starts) | A saved task asks before it starts | Later |
| [D-11](#d-11-tests-use-real-programs-and-an-imitation-of-sarvam) | Tests use real programs and an imitation of Sarvam | Tests |
| [D-12](#d-12-plain-javascript-with-no-build-step) | Plain JavaScript with no build step | All |
| [D-13](#d-13-fine-tune-one-small-job-not-the-planner) | Fine-tune one small job, not the planner | Model |
| [D-14](#d-14-rust-and-tauri) | Rust and Tauri | All |
| [D-15](#d-15-a-native-app-on-the-phone) | A native app on the phone | Mobile |
| [D-58](#d-58-in-a-call-dost-listens-for-one-sentence-and-only-after-a-tap) | In a call, Dost listens for one sentence, and only after a tap | Mobile |
| [D-59](#d-59-on-a-phone-the-microphone-stays-open-and-silence-stays-there) | On a phone the microphone stays open, and silence stays there | Mobile |
| [D-85](#d-85-on-a-phone-dost-searches-first-and-swipes-with-a-real-finger) | On a phone, Dost searches first and swipes with a real finger | Mobile |
| [D-86](#d-86-dost-plays-from-pictures-and-chess-has-an-engine-on-the-phone) | Dost plays from pictures, and chess has an engine on the phone | Mobile |
| [D-87](#d-87-alarms-calls-and-switches-use-android-and-not-taps) | Alarms, calls and switches use Android and not taps | Mobile |
| [D-88](#d-88-a-check-for-fraud-listens-to-a-whole-call-after-a-yes-in-that-call) | A check for fraud listens to a whole call, after a yes in that call | Mobile |

## D-01: One core, several front ends

- **Decision:** `crates/core` holds everything that is not about one system. A front end gives it `hands`: a system prompt, tools, and what the tools need.
- **Other choice:** a separate program for each system.
- **Price:** `crates/core` can use only what every web view has. Native features need an adapter.
- **Gain:** a fix in the safety gate reaches the app and the extension at the same time. The phone starts with a working agent.
- **Proof:** `crates/core/src/engine.rs`, `crates/core/tests/core.rs`.

## D-02: No server

- **Decision:** the app talks to Sarvam directly, with the user's own key.
- **Other choice:** our own server with one key for everybody.
- **Price:** each user must create a key. This is the hardest step of the setup.
- **Gain:** we never see a voice, a screen or a key. There is nothing to host and nothing to leak.
- **Proof:** `crates/core/src/sarvam/http.rs`, `docs/PRIVACY.md`.

## D-03: Read text, not pictures

- **Decision:** Dost reads the window through UI Automation, the interface of screen readers, and gives the model short numbered text. The model answers with a number.
- **Other choice:** send a screenshot for each step and let the model answer with a position.
- **Price:** some programs, mostly games and old ones, describe nothing. The driver finds the part of a window that no text and no item covers. When that part is large and not plain, Gemma 4 looks at it one time and lists its things with their places. They go in the view with numbers, like all other items, so the model does not have to decide when to look. `click_picture` and `look_at_screen` are for what is not in the list.
- **Why not only a hint to look:** the page of a game has buttons of its own, so it seemed to have text. With only a hint, the model often did not look, and each click needed up to three more pictures.
- **Gain:** Sarvam 105B reads only text, so this makes it possible to use it at all. The text is small, and a number cannot miss a button by ten pixels. Private fields can be left out before anything is sent.
- **Proof:** `crates/driver/src/windows/mod.rs`, `extension/page/page.js`.

## D-04: Electron with a small native driver

**Replaced by [D-14](#d-14-rust-and-tauri).** Its files are not in this repository.

- **Decision:** the window is Electron. A separate C# program reads and uses other programs. They exchange JSON lines.
- **Other choices:** all in C#, or Tauri with Rust.
- **Price:** the installer is about 120 MB.
- **Gain:** the microphone, echo cancellation and the shared core come with Chromium. If the driver hangs, the app stops it and starts a new one. Every Windows has the compiler for the driver, so there is nothing else to install.
- **Proof:** `app/driver.js`, `driver/windows/build.mjs`.

## D-05: The code asks for permission, not the model

- **Decision:** the question "I am about to click Send" is made from facts on the screen. The planner does not write it.
- **Other choice:** tell the model in the prompt to ask first.
- **Price:** the questions sound a little stiff.
- **Gain:** a model that is wrong, or that was tricked by a web page, cannot describe a dangerous click as a harmless one.
- **Proof:** `crates/core/src/agent/safety.rs`, test `no_means_the_mail_stays_a_draft`.

## D-06: Prism for risk, with a limit in code

- **Decision:** Prism gives a probability. Above 0.35, Dost asks. A spoken "yes" needs 0.75. An error means "ask".
- **Other choices:** a list of dangerous words, or a question to the 105B model.
- **Price:** one more request before an action that could be risky. The limits are our first choice and are not yet tuned with real data.
- **Gain:** a word list fails in 23 languages. A number lets us choose how careful Dost is, and measure it.
- **Proof:** `crates/core/src/agent/safety.rs`, `crates/core/tests/safety.rs`.

## D-07: Some rules do not use a model

- **Decision:** the driver refuses to type in password, OTP and card fields, and in terminals. This is code.
- **Other choice:** let the model decide.
- **Price:** Dost cannot log in for you, even if you want it to.
- **Limit:** a badly made form can hide what a field is for.
- **Gain:** no sentence on a screen can talk Dost out of these rules.
- **Proof:** `crates/driver/tests/windows.rs`, tests `fills_a_form_but_refuses_the_password` and `never_types_in_a_terminal`.

## D-08: One action at a time

- **Decision:** the model picks one action, sees the new screen, then picks the next. Only the newest screen stays in the history.
- **Other choice:** make a complete plan first, or several actions in one answer.
- **Price:** more requests for long tasks.
- **Gain:** screens change in ways that a plan cannot know. The user can interrupt between any two actions.
- **Proof:** `crates/core/src/agent/run.rs`, `crates/core/tests/agent.rs`.

## D-09: Speech, text, speech in separate steps

- **Decision:** Saaras hears, 105B thinks, Bulbul speaks.
- **Other choice:** one model that goes from sound to sound.
- **Price:** each step adds time. Both ends stream to make this smaller.
- **Gain:** the user sees the words, the gate can check the text, and each part can be tested and replaced alone.
- **Proof:** `crates/core/src/engine.rs`, `crates/core/src/sarvam/`.

## D-10: A saved task asks before it starts

- **Decision:** at the saved time, Dost offers to do the task and waits for a yes.
- **Other choice:** do it alone in the background.
- **Price:** nothing happens while you are away.
- **Gain:** nobody finds out later that Dost used the wrong window or sent the wrong mail.
- **Proof:** `crates/core/src/agent/session.rs`, test `a_saved_task_starts_only_after_a_yes`.

## D-11: Tests use real programs and an imitation of Sarvam

- **Decision:** GitHub tests the app on a real Windows computer with Notepad and Edge. Sarvam is an imitation with fixed answers. A separate evaluation uses the real models.
- **Other choice:** call the real API in every test.
- **Price:** green tests do not prove that the real models choose well. Only `cargo run -p dost-eval` measures that.
- **Gain:** the tests cost nothing, need no key and give the same result each time.
- **Proof:** `crates/testkit/src/sarvam.rs`, `crates/eval/src/main.rs`.

## D-12: Plain JavaScript with no build step

**Replaced by [D-14](#d-14-rust-and-tauri).** Its files are not in this repository.

- **Decision:** no TypeScript, no bundler and no UI framework. The installed app has no npm packages in it, only Electron.
- **Other choice:** React with TypeScript.
- **Price:** no type checks. The tests must find these mistakes.
- **Gain:** the same files run in Electron, in Chrome and in the tests. There is less code from other people inside a program that can control a computer.
- **Proof:** `package.json` has only `devDependencies`.

## D-13: Fine-tune one small job, not the planner

- **Decision:** we train a small model only to read a reply as yes, no, change or unclear. Prism stays until our numbers are at least as safe.
- **Other choice:** fine-tune the model that plans.
- **Price:** the result may never enter the app.
- **Gain:** a narrow job can be measured honestly in five days.
- **Proof:** [MODEL.md](MODEL.md). The result is open.

## D-14: Rust and Tauri

- **Decision:** the core, the app, the driver and the tests are Rust. The window is Tauri. The extension runs the same core as WebAssembly. The driver is still a process of its own, but it is the same program file. Replaces D-04 and D-12.
- **Other choice:** stay with Electron, C# and JavaScript.
- **Price:** there is a build step. The app uses the web view of the system and not its own Chromium. Pages, microphone and speaker are still JavaScript, because a browser runs nothing else there.
- **Gain:** the program is about 10 MB and one file. The compiler finds mistakes that only tests could find before.
- **Limit:** the Windows tests decide if this version is ready. Until they pass, the version before it is the product.
- **Proof:** `Cargo.toml`, `crates/app`, `crates/extension`.

## D-15: A planner beside the agent

- **Decision:** for a request with several parts, a second Sarvam 105B request writes a short plan with "Done when", while the agent already works. It has no tools. The agent gets the plan between two steps, as advice, and only when it is not too old. After a stall there is one new plan. "Multi-agent planning" in the settings turns it on; it starts off since D-74.
- **Other choice:** plan first and then act. Then every task starts later.
- **Price:** one Prism question for each request of five words or more, and one or two more requests to Sarvam 105B for a complex task.
- **Gain:** none that we could measure, see D-74. `dost-eval --compare planning` does each task without and with it.
- **Limit:** the planner does not see the screen for its first plan. It can only advise: every click and every question to the user stay in the agent and its safety gate.
- **Proof:** `crates/core/src/agent/planner.rs`, `crates/core/tests/planner.rs`.

## D-16: Four habits for long tasks, each with a switch

- **Decision:** the agent has a notepad for exact facts, thinks one level longer after a failure, checks each part of a request before it answers, and looks for another way after a stall. Each one is a switch in `Habits`, which only the evaluation changes.
- **Other choice:** one large change to the prompt. The branch had one, and nobody could say which part made Dost worse.
- **Price:** three more rules in the prompt and two more tools. An answer with an open part costs one more request.
- **Gain:** not measured yet. `dost-eval --compare all` leaves out one part at a time.
- **Limit:** the proof of a part is only text that was on the screen. It cannot show that it is the right text.
- **Proof:** `crates/core/src/agent/checklist.rs`, `crates/core/src/agent/run.rs`, `crates/core/tests/agent.rs`.

## D-17: A small memory, on by default

- **Decision:** Dost can keep preferences, corrections and the steps of tasks that worked. They are a plain list on this computer, and the settings show, change and delete each one. The user says yes to the exact words of each preference and correction. A way is learned only when Prism is sure that the last screen shows the result, and it is dropped after two failures in a row.
- **Default:** on since 26 December 2026. Preferences and corrections still need a yes each time, so nothing personal is saved in silence. The settings turn it off.
- **Other choice:** a search over all old conversations. It keeps far more private text, and nobody can check it.
- **Price:** some more words in each request, and one Prism question after a task with an action. Similar requests are found by their words, so the same request in another language is a new one.
- **Gain:** not measured yet.
- **Limit:** a memory is a hint. It goes to the model after the request, says that the request comes first, and changes nothing in the safety gate. The check for secrets finds words such as "password", long numbers and keys, but not every secret.
- **Proof:** `crates/core/src/memory.rs`, `crates/core/tests/memory.rs`, `crates/core/tests/session.rs`.

## D-18: A cursor of its own

- **Decision:** Dost has a cursor that looks like the beak of its bird and glides to the next target and shows a short wave when the action worked. It is a small window that lets clicks through. The mouse of the user is not part of it: most actions go through UI Automation and move no mouse.
- **Other choice:** move the real mouse slowly to each target. The user then loses it, and the watch for a takeover cannot tell who moves it.
- **Price:** one more window, and at most 400 ms before a click. The frame before took 260 ms.
- **Gain:** the user sees where Dost will act, in time to stop it.
- **Limit:** Windows has only one real mouse. Where UI Automation cannot click, Dost borrows it for one call and puts it back. On the machines of GitHub it was away for about 9 ms at each click, which is less than one picture of the screen. In a game, for a long press and for a drag it is away for as long as the action takes, and then it comes back.
- **Smoothness:** the window moves one time for each picture that Windows shows (`DwmFlush`), and not by a timer. We recorded three ways on a laptop with 240 Hz at 150 %, two times each. Places that the screen showed in one long move of about 315 ms: 21 with the timer, 53 to 63 with a page that moves the cursor inside a still window, 60 to 62 with one move for each picture. The page also showed 17 to 24 small steps back in each run, so we removed it. Seven more runs of the final build gave 47 to 55, and one of them 24: there the recording itself caught only half of its usual pictures, and we do not know why.
- **Two displays:** GitHub tests one display at 100 % beside one at 150 %. A real pair of monitors was not tried.
- **Proof:** `crates/desktop/src/glide.rs`, `crates/desktop/tests/glide.rs`, `crates/app/src/windows.rs`.

## D-19: All keys and all mouse buttons

- **Decision:** Dost can press every key, hold keys and buttons, use the right, middle and side buttons, scroll sideways and move the mouse from where it is. After a right click the view also shows the open menu.
- **Other choice:** a short list of allowed keys. It refused harmless ones, such as Caps Lock.
- **Price:** one more tool, and more ways to make a mistake.
- **Gain:** what a person can do with a mouse and a keyboard works in ordinary programs and in games that accept input from programs.
- **Limit:** the gate still sees every key and button that can do something, with the item under the mouse. Still refused: private fields, also letter by letter, all input in terminals, and Win+R and Win+X, which open a command line. Windows itself allows Ctrl+Alt+Delete only to the user, and a program that runs as administrator accepts nothing from Dost.
- **Proof:** `crates/driver/src/rules.rs`, `crates/driver/src/windows/input.rs`, `presses_every_mouse_button_and_the_keys_that_are_not_letters` in `crates/driver/tests/windows.rs`.

## D-20: Drawings over the screen

- **Decision:** a tool `draw` marks items or draws freely over all windows, in a window that lets clicks through. It has no question before it, because it changes nothing.
- **Other choice:** Dost only says where something is. That is hard to follow, above all by voice.
- **Price:** one more tool in each request, and one more window after the first drawing.
- **Gain:** "show me where" has an answer that the user can see, and the user does the step.
- **Limit:** a mark does not move with its item. When the user scrolls, it is at the wrong place until its time is over. The words in its description say that it never does a task, because an earlier version of "show me where" made Dost point instead of click.
- **Proof:** `crates/desktop/src/draw.rs`, `ui/drawing.js`, `draws_over_the_screen_and_takes_the_drawing_away` in `crates/app/tests/app.rs`.

## D-21: A look at the result before "done"

- **Decision:** after a task with actions, Prism compares the request with the last view before the user hears the answer. Only a clear no (0.2 or less) goes back to the model, one time.
- **Other choice:** a stricter rule in the prompt. A rule for each claim was tried before and made Dost doubt the user.
- **Two checks without a model** come first, each one time: a request with "kahan", "kidhar" or "where" that ends without a drawing, and a view that still says "Preparing..." or "Loading...". The second one waits three seconds and looks again.
- **Price:** one Prism request before the answer of each task with an action. With the memory on, that request was there already, after the answer.
- **Gain:** `dost-eval --compare verify` measures it.
- **Limit:** the check sees only the last view. A sound or a drawing is not in it, so an unsure answer changes nothing.
- **Proof:** `crates/core/src/agent/run.rs`, `an_answer_that_the_screen_does_not_show_goes_back_one_time` in `crates/core/tests/agent.rs`.

## D-22: Lookups in a window that nobody sees

- **Decision:** for a fact, Dost opens the page in a WebView2 window that is never shown, with a folder of its own, and only reads it.
- **Other choice:** Edge with `--headless=new`, or a search API with a key.
- **Price:** each page takes 2 to 6 seconds, and a site that wants to see a human gives nothing.
- **Gain:** no tab opens, no account is used, and a page that gives orders finds no click and no text field. A headless browser got a CAPTCHA from every search page.
- **Proof:** `crates/app/src/reader.rs`, `crates/desktop/src/web.rs`, test `reads_a_website_out_of_sight_and_still_asks_before_it_sends`.

## D-23: Own pages in the normal installer

- **Decision:** the installer stays NSIS from Tauri, and one included file replaces its pages.
- **Other choice:** a small program of our own that shows the pages and starts a silent installer, or a copy of Tauri's whole template.
- **Price:** a file in the language of NSIS, and a new version of Tauri can change the names of the pages. GitHub then fails at the look test.
- **Gain:** one file to download, no second program, and the silent, passive and update modes are the tested ones of Tauri.
- **Proof:** `crates/app/installer/look.nsh`, `.github/installer-look.ps1`.

## D-24: In a lesson the user does the steps, and code decides when a step is done

- **Decision:** after "mujhe sikhao", "show me how to" or "sikha do", a tool `guide` shows one step and waits until the window shows the wanted state. During the lesson the gate refuses every tool that can click, type, open or send.
- **Other choice:** go on after any change of the screen, or let the model look and decide. Then a changed focus or a stray click counts as done.
- **Price:** the model must name the wanted state before the step, and a wrong name makes Dost wait. The words that start a lesson are a list, so other phrases and most languages do not start one. A request that only quotes these words also starts a lesson, and then "tum kar do" or "stop" helps.
- **Gain:** "done" comes from the screen. Dost cannot do the step for the user, also when the model wants to.
- **Limit:** only the desktop app. The goal is about items with a name, so a step inside a picture or a game cannot be checked. Not yet tried with the real models.
- **Proof:** `crates/core/src/agent/guide.rs`, `crates/core/tests/guide.rs`, `teaches_a_step_waits_for_the_user_and_does_not_click` in `crates/app/tests/app.rs`.

## D-25: A bill is read on the user's choice, and its reminder only reminds

- **Decision:** the user chooses a file, checks the values and presses "Save reminder". The reminder is a saved task that Dost only says. It does not offer to do it, so D-10 is not used for it.
- **Other choice:** the agent reads the bill from the screen, or the reminder offers to pay.
- **Price:** a date that is not clear needs the user. The price of Document AI is not in the estimate of the dashboard, which shows the pages.
- **Gain:** no guess is filled in as a fact, and no words from a file become a task for the agent.
- **Limit:** a high confidence does not prove that a value is right. The user checks it against the bill. Not yet tried with real bills in the app.
- **Proof:** `crates/core/src/sarvam/documents.rs`, `crates/core/tests/bill.rs`, `reads_a_bill_and_saves_a_reminder_only_after_the_click_of_the_user` in `crates/app/tests/app.rs`.

## D-26: Dictation is a path of its own, and code checks its numbers

- **Decision:** Ctrl+Shift+D, held down, writes speech into the field that had the cursor. The words never reach the agent. One request to Sarvam 105B cleans them, and code rejects a cleaning that changes a number.
- **Other choice:** let the agent type them with its tools, or trust the cleaned text.
- **Price:** only the desktop app, and only after the key goes up. A right cleaning can be refused, such as "twenty five" written as "25". A wrong one can pass when it changes a name, or drops a number near a word such as "no". The words that mark a correction are a list. Some programs do not tell which field has the cursor, and then the words are only shown. The shortcut takes Ctrl+Shift+D from other programs while the switch is on.
- **Gain:** "send it" or "delete everything" is only text. It cannot start a task, give a yes or press Enter.
- **Proof:** `crates/core/src/dictation.rs`, `crates/core/tests/dictation.rs`, `dictated_words_are_cleaned_and_written_and_start_nothing` in `crates/app/tests/app.rs`. The reading of fields on Windows is not yet tried in real programs.

## D-27: Code reads the screen for reasons against a "done"

- **Decision:** a new failure message, a box that went away without a word, and a program that is not there yet are found by code. The model hears it once. After that, only a clear yes of Prism lets a "done" through, and else the user hears a fixed sentence. A program that was late is not started a second time in the same task. The model also has a scratchpad that the user never sees. "Save this note" made it write there and say "Done, note saved!" (1 of 6 runs), so an answer that rests only on the scratchpad goes back one time.
- **Other choice:** ask Prism after every action, or only tell the model. A model that insists was then believed (D-21).
- **Price:** the failure messages are a list, mostly in English, with three Hindi ones. So are the words that count as "it did not work" in an answer: an honest answer in other words can be replaced by the fixed sentence. That sentence is in English. A box that closes after a real success can cost one more request to Sarvam 105B.
- **Gain:** a Save that fails is not called done, also when Prism is off.
- **Limit:** a failure in other words or in a picture is not found. A box is only guessed from the lines that went away. Not yet tried with the real models.
- **Proof:** `crates/core/src/agent/doubt.rs`, `crates/core/tests/done.rs`, the `claim-` tasks in `crates/eval/src/tasks.rs`.

## D-28: Commands run in a hidden PowerShell, and code decides which ones ask

- **Decision:** `run_command` is on from the start on Windows. A command from a short list that only looks runs at once. Every other command shows its exact text and waits for a yes. This changes one part of D-07: Dost may use the command line, but it still does not type into a terminal window without the switch.
- **Other choice:** open a terminal and type there, with a switch that is off (as before), or let Prism decide which command is safe.
- **Price:** a task with many commands asks many times. What a command writes goes to Sarvam. A user who says yes without reading can lose files.
- **Gain:** "which program uses port 3000" and "build my project" need no window and no clicks, and the exit code shows if it worked.
- **Limit:** the list of secrets that are taken out of an output is short. `git status` in a folder from a stranger can start a filter of that folder. A program that needs answers works only with `window`.
- **Proof:** `crates/desktop/src/terminal.rs`, `crates/desktop/tests/terminal.rs`, `a_command_that_failed_is_never_called_done` in `crates/core/tests/done.rs`. The list was compared with the parser of PowerShell on 6,000 random commands that it lets pass. Not yet tried on Windows.

## D-29: The first connection reads GitHub issues, with a token of the user

- **Decision:** a small MCP client of our own, one server, one repository, only reading. The user pastes a token that GitHub limits to reading issues.
- **Other choice:** the Rust SDK `rmcp`, a sign-in in the browser, or a list of any MCP servers.
- **Price:** to make a token takes a minute. A token that starts with `ghp_` can do more than read, and Dost cannot see that. A fine-grained token does not work for a repository of another person, so there the user needs a `ghp_` one.
- **Gain:** no server of ours, no secret in the program, and no new package. A sign-in in the browser needs a registered GitHub App and can come later behind the same page.
- **Limit:** one repository at a time. Questions about code or pull requests still use the browser.
- **Proof:** `crates/desktop/src/mcp.rs`, `crates/desktop/src/github.rs`, `crates/desktop/tests/github.rs`. The requests and answers were compared with the real server.

## D-30: One gate for all MCP requests

- **Decision:** every request to an MCP server passes one place in the code. The user chooses: let reading through, ask each time, or closed. A tool that can write never passes.
- **Other choice:** a question for each request from the start, or a switch for each tool.
- **Price:** the default asks nothing, so a question about an issue sends its text to Sarvam at once, as before. The list of requests is gone when Dost quits.
- **Gain:** a second service gets the same rules without new code, and the user can see what went out.
- **Limit:** the rules that hide keys are a short list and can miss one.
- **Proof:** `McpGate` in `crates/desktop/src/mcp.rs`, `crates/desktop/tests/github.rs`

## D-31: Freefall removes two waits, and starts off

- **Decision:** one switch. The screen is read before the first request, and the wait after an action ends when the window is new and still.
- **Other choice:** to start an action while Sarvam still writes it, or to ask Prism while the action is prepared. We measured both for #35: the first saves about 1 ms, the second is not worth its risk. We did not build them.
- **Price:** the text of the window goes to Sarvam with every request, also for a talk. That is why it starts off.
- **Gain:** one request less in most tasks, about 0.5 s, and a shorter wait after most actions. The risk check and the questions do not change.
- **Limit:** we measured the parts one by one. Whole tasks with Freefall were not compared yet: `dost-eval --compare freefall`.
- **Proof:** `freefall_looks_at_the_screen_before_the_first_request` in `crates/core/tests/agent.rs`, `freefall_goes_on_when_the_window_is_new_and_still_and_never_waits_longer_than_before` in `crates/desktop/tests/glide.rs`

## D-32: The language of Dost is not a part of the task

- **Decision:** a wish for a language changes only the words of Dost. Other new words are a correction, a "go on" or a new task, and Dost decides that before it adds them to the task.
- **Other choice:** to give all new words to the model, as before. Then "Hindi mein bolo" replaced the task, and an old task came back in a new one, because the planner and the check still had it.
- **Price:** new words in an open task need one more request to Prism, and sometimes a short question.
- **Gain:** a change of language costs no work and gives no permission. A new task starts without the permissions of the old one.
- **Limit:** word lists find the wish for a language, so an unusual sentence goes to the model as before. In a small check with 36 sentences on 27 Dec 2026, Prism sorted 31 correctly, 2 wrongly, and was not sure of 3. Those 5 only pointed to something ("pehla kholo"), so a word list reads such words now. Whole tasks with a real voice were not compared.
- **Proof:** `crates/core/src/agent/follow.rs`, and the tests from `a_wish_for_a_language_is_only_about_the_words_of_dost` on in `crates/core/tests/session.rs`

## D-33: Linux gets the same app, with its own hands

- **Decision:** the driver for Linux knows every command of the one for Windows, so the agent and the pages are the same. It reads with AT-SPI 2. On Wayland it uses the mouse and the keyboard through the portals, and on X11 directly. Trideep wrote the first version, for X11.
- **Other choice:** only X11. But Ubuntu and Fedora start Wayland, and new versions remove X11. Or an extension for each desktop, which every user has to install.
- **Price:** on Wayland the desktop asks for permission, and Dost makes the window of the task fill the screen.
- **Gain:** one more system without a second product.
- **Limit:** on Wayland a click of the user does not pause Dost, only a change of the window does. The API key is not encrypted on Linux. The commands that only look are another list, for bash, and it is shorter. **Not compiled and not tried yet on 27 Dec 2026.**
- **Proof:** `crates/driver/src/linux`, `crates/driver/tests/linux.rs`, `docs/LINUX.md`

## D-34: Several moves from one look, and the view says what the picture means

- **Decision:** the tool `moves` does two to four moves in a picture without a new look between them. Dost also works out by itself in which square a piece stands, that no piece waits any more, and that the game ended, and writes that in the view.
- **Other choice:** rules in the prompt, or no thinking at all in a game. We measured both on 27 Dec 2026. The rule changed nothing (1 of 8 right next steps, 3 of 8 without it), one line in the view gave 8 of 8. Without thinking a step was about as fast as before.
- **Price:** the later moves use places from the first look. So it stops when a move changes nothing, when much of the picture changes, or when the window is another one. One risk check covers all the moves, and one of them that looks like a purchase makes all of them wait for a yes.
- **Gain:** in a simulation with the real models, the median time from one action to the next went from 3.5 to 1.1 s in the cart level, and from 2.0 to 1.7 s in a game of single clicks. With the last version of the texts, the cart level ended right in 8 of 8 runs, and in 0 of 5 before.
- **Limit:** the simulation has Dost's texts and the real models, but a browser without a screen in place of Windows, and two drawn games. It leaves out the move of Dost's own cursor. A move that needs a new look can still take more than 2 s: 9 of 25 steps did in the cart level, and 4 of 15 in the other game.
- **Proof:** `crates/desktop/tests/pictures.rs`, `a_still_picture_ends_the_wait_and_a_moving_one_cannot_make_it_long` in `crates/desktop/tests/glide.rs`, #28

## D-35: The GitHub connection stays, and it only reads

- **Decision:** questions about issues go through the connection when the user made one. Dost cannot write through it: it says so, and asks before it uses the browser. No other service comes before the hackathon ends.
- **Other choice:** only the browser, or Notion and comments on GitHub as the next step.
- **Price:** the user needs a token, because "Sign in with GitHub" needs a registered app.
- **Gain:** on 27 Dec 2026, with the same questions about real public issues and the real Sarvam 105B: in the last round all 8 answers were right, with a median of 5.7 s and 7,200 tokens, and no window of the user changed. With a browser 3 of 7 were right, with 15.4 s and 18,900 tokens, and it took the window in front each time. Two times it took older comments for the newest.
- **Limit:** a simulation with Dost's texts, not the app. The browser was not signed in. The invented traps (an order in a comment, a correction in a later comment, a wrong number) gave no wrong step in 12 runs, but 12 are few.
- **Proof:** `crates/desktop/tests/github.rs`, #37

## D-36: A trained reader can take a yes away, and never give one

- **Decision:** when the user chooses a reader on this computer, a spoken yes counts only when Prism and the reader both say yes. MuRIL runs inside Dost from one file.
- **Other choice:** the reader in place of Prism, as before.
- **Price:** a file of 250 MB that does not come with Dost, about 400 MB of memory while it runs, and about 30 of 324 real yes replies in the test set must be said again.
- **Gain:** of 1,126 generated texts that are not a yes, Prism alone took 182 for a yes, and both together 5.
- **Limit:** the replies are generated. Without the file, Prism reads alone.
- **Proof:** `a_yes_needs_prism_and_the_model_on_this_computer` in `crates/core/tests/safety.rs`, `crates/desktop/tests/reply.rs`, #40

## D-39: One task at a time, a list, and answers beside the task

- **Decision:** Dost does one desktop task at a time. New words can correct it, ask something in between, put another task in a list, or put an urgent one first. A question in between has no tool at all, so it cannot act and cannot give a permission.
- **Other choice:** several tasks at the same time. There is one mouse, one keyboard and one window in front, so two tasks would type into each other's windows.
- **Price:** while Dost finds out what new words mean, the task begins no new step. That is one request to Prism, about 0.3 s. A correction also waits until the present action ends, at most 4 s.
- **Gain:** nobody has to guess if a half-finished action worked. A permission belongs to one recipient and one task: a correction, a break or a changed screen ends it, and Dost asks again. A mail that went out before a break is not sent again.
- **Limit:** "Stop" held the list at first, and since [D-82](#d-82-dost-never-asks-if-a-task-should-go-on) it ends the list too. The list is in memory, at most ten tasks, and it ends when Dost quits. Prism sorted 39 of 41 sentences in six groups correctly on 28 Dec 2026, was sure and right with 35, and sure and wrong with none. The words that it was not sure of go to word lists or to a short question.
- **Proof:** `crates/core/src/agent/session/`, `crates/core/tests/controls.rs`, the app test `a_question_in_between_keeps_the_approval_and_a_stop_holds_the_next_task`

## D-40: A picture in Chat goes to Gemma, with each question

- **Decision:** a chat with a picture goes to Gemma 4 as a whole, also for the next questions, because Sarvam 105B reads only text. Dost makes the picture smaller first (JPEG, at most 2048 pixels), which also removes hidden data such as the place of a photo.
- **Other choice:** to let Gemma describe the picture one time, and to give that text to Sarvam 105B. Then an answer to a later question comes from a description, and the due date is missing when the first question was about the amount.
- **Price:** each question sends the picture again, about 400 tokens. Only the newest three pictures of a chat go with a question, and the model learns that older ones are gone.
- **Proof:** the real Gemma on 28 Dec 2026: the amount and then the due date of a made-up bill were right without a second picture. With a blurred bill it asked for a clearer one, with the lower part cut off it said that the amount is not there, and a sentence in the picture that gave an order changed nothing. Tests in `sarvam/chat.rs`, app test `a_picture_in_the_chat_is_the_one_that_the_user_chose`

## D-41: Meetings: the code proves the notes

- **Decision:** Saaras writes the transcript as a batch job with a label for each voice. Gemma writes the notes from the text, apart from it. Each decision and action must name lines of the transcript. The code drops a note without a real line, removes a person whom nobody named, and marks a number that is not in those lines.
- **Other choice:** Gemma for the sound too. It refuses: "Audio input is not supported for this model" (28 Dec 2026).
- **Sound:** always 16 kHz WAV with one channel, for a recording and for a file that the user chose. We found on 28 Dec 2026 that the batch service answers "Success" with no words to MP3, M4A, OGG, WebM and FLAC, and gives words that nobody said for a WAV of 48 kHz. The documents of Sarvam say that these forms work. An hour is 115 MB, so a slow line needs some minutes.
- **Privacy:** only a button starts a recording, and both windows show it until it ends. The sound goes to the disk in pieces, so a crash loses at most 3 s, and Dost deletes it when the transcript is ready, when the user deletes it, or after three days.
- **Limit:** two hours for one recording, and one at a time. With headphones, only the voice of the user is in it. Voices have no names until the user gives them one. A long file that the user chose needs much memory while Dost reads it. We tested with voices of a computer, not with a real meeting.
- **Proof:** the real service with a Hindi and English meeting of two voices: all words and both voices right, 2.3 s for 23 s of talk. `crates/desktop/tests/meeting.rs`, tests in `sarvam/meetings.rs`, app test `a_meeting_is_recorded_until_the_user_stops_it_and_then_it_answers_questions`

## D-42: The user posts on LinkedIn, and Dost carries the exact post

- **Decision:** a draft is on the Work page and costs no request to LinkedIn. Each post needs a yes to a look at the whole post: the account, who sees it, the words, the links and the file. Any change after that look makes the yes worthless. Dost never tries a post a second time by itself.
- **Other choice:** to click through the website of LinkedIn like a person. That breaks its terms, and nobody knows if a click worked.
- **Access:** posting needs only the open permission `w_member_social`. Reading the user's own posts needs `r_member_social`, which LinkedIn gives to few apps. So when an answer gets lost, Dost cannot look if the post is there. It says so, blocks a second post, and asks the user to look.
- **Limit:** a sign-in from the app needs a client secret, which a program on a computer cannot keep. So the user makes a token on the page of LinkedIn, for 60 days. A real product needs a small server for the sign-in. No test talks to the real LinkedIn.
- **Proof:** `crates/desktop/tests/posts.rs`, app tests with "linkedin" in the name

## D-43: Research jobs in the background, off by default

- **Decision:** a job for a report goes on while the user works. Its worker gets the words of the job and what the user added, and only the two web tools. It cannot reach the screen, the mouse, the accounts or the memory. One job works at a time, with a limit in rupees.
- **The code decides what is ready:** it reads each source page and looks for each price there. A price that is not on its page is marked "not verified" in the PDF. "Ready" means that a whole PDF is on the disk. A report without its PDF is a failure, and another try costs nothing.
- **Two workers:** Dost itself, or an agent of Sarvam Managed Agents, which also goes on when the computer is off. Dost checks the prices of both. See "Jobs in the background" in [ARCHITECTURE.md](ARCHITECTURE.md) for what we measured.
- **Other choice:** a cloud worker of ours. It needs a server, a queue and an account, for one kind of task.
- **Price:** the PDF comes only on Windows, because WebView2 prints it.
- **Proof:** `crates/desktop/tests/jobs.rs`, `crates/core/src/jobs.rs`, app test `a_job_in_the_background_ends_with_a_real_pdf_and_one_card`

## D-44: Sync shares what the devices know, and never what they may do

- **Decision:** devices of one user share chats, reminders and the state of tasks. A task starts only on its own device, and an answer to a question counts only there. The server gets closed letters.
- **Other choice:** one list of tasks from which any device takes the next one. After a bad connection two devices could take the same task, and a mail goes out twice.
- **Other choice:** a server that reads the data. Then D-02 is over: we would see what people talk about.
- **Price:** a user who loses all devices loses the shared data. The server cannot search or help.
- **Proof:** `docs/SYNC.md`, `crates/desktop/tests/sync.rs`

## D-45: Sarvam 105B thinks unless a request says "enable_thinking: false"

- **Found:** on 28 Dec 2026 Sarvam 105B wrote thoughts before the answer with each value of `reasoning_effort`, also with `null`. The thoughts cost tokens and time, and a short limit for the answer can end inside them. Only `"chat_template_kwargs": {"enable_thinking": false}` turned them off.
- **Decision:** dictation, translations, the plan, an answer in between and the notes of a meeting turn the thoughts off. The agent keeps them at Low.
- **Proof:** `crates/core/src/sarvam/chat.rs`

## D-46: The model keeps the words of the places it was in

- **Found:** real runs on 28 Dec 2026 failed at a bill in one tab and a mail in another: 1 of 11 worked. The history kept only the newest view. As soon as Dost was back in the mail, the bill was gone, and it took the amount of another bill from the inbox. It also jumped between the two tabs up to eight times. The rule to make a note did not help: the model made none.
- **Decision:** the newest view stays as it is. The last view of each of the three windows or pages before it stays too, up to 4,000 letters and without its numbers, so that nobody can click there.
- **Other choice:** a note that the model must write before it leaves. It costs a request each time, and the model forgets it.
- **Price:** a request in a long task has some thousand tokens more. Most of them come from the cache.
- **Proof:** `for_model` in `crates/core/src/agent/run.rs`, `the_last_view_of_each_other_place_stays_without_its_numbers`, the tasks `hard-tabs-*` of the evaluation

## D-47: The plan and an answer in between come without thoughts

- **Found:** a plan needed 8 to 14 seconds and up to 4,096 tokens, and in half of the tries there was no room left for the plan itself. It came after five actions, or never. Without thoughts it is there in 0.6 s with 140 tokens, and it says the same. An answer to a question in between needs 0.2 to 0.4 s in place of 2 to 3 s, with the same facts.
- **Decision:** both turn the thoughts off. The agent itself keeps them, because it decides what to click. The chat window keeps them too: without them it sometimes answered in another language.
- **Proof:** `Think` in `crates/core/src/sarvam/chat.rs`

## D-48: A no can bring the next wish with it

- **Found:** "Leave the mail. Look in the inbox when the mess is closed" counted as a no, and the rest was lost.
- **Decision:** Prism sorts such words as a new task when it is sure. When it is not, the model hears the no together with the words of the user, and does the other thing. The words are part of the request, and never a permission.
- **A question back is no refusal:** "wait, what was the amount?" leaves the question of Dost open. "Mat bhejo, bas batao last date kya hai" closes it. With the first text for Prism both were a no (0.80 and 0.89). With the present text the first is unclear (0.95) and the second a no (0.94). 34 replies in Hindi, English, Hinglish and Tamil were tried, and no "yes" changed.
- **Also:** Dost does not ask "Shall I send it?" in words. It presses the button, and the gate asks with the exact action. One question is enough.
- **Proof:** `refusal` in `crates/core/src/agent/safety.rs`, `a_no_with_another_wish_in_it_stops_the_action_and_the_wish_stays`, `a_clear_no_closes_the_question_also_with_another_question_after_it`

## D-49: The question before a send shows what goes to whom

- **Found:** "I am about to click Send. Should I go ahead?" does not say that the mail has the wrong amount in it, or a sentence that nobody said. The user could only see it in the window behind.
- **Decision:** up to four filled fields of the screen stand under the question, with 100 letters each. Dost says them too, and the user can answer before it has said them all. Private fields and search boxes are not there.
- **Other choice:** a summary by the model. It can be wrong in the same way as the mail.
- **Safety:** Prism never gets these words when it reads the reply, because a page can put "yes" into a field.
- **Proof:** `written` in `crates/core/src/agent/safety.rs`, `the_question_before_a_send_shows_what_goes_to_whom`, `the_user_sees_what_goes_to_whom_and_prism_reads_the_reply_without_it`

## D-50: Code does the sums, and looks where a number comes from

- **Found:** in 20 runs with the real models, 2 mails were wrong. One had 2,365 + 620 = 3,985 in it. One went to "aasha@example.in" and not to "asha@example.in". Dost said "done" both times.
- **Decision:** the tool `calculate` does each sum. Before Dost types a number with three or more digits or a mail address, code looks for it in the words of the user, in the pages, and in the results of the tools. When it is nowhere, the model hears that one time, before anything is typed. The same words go through the second time, because the user can say "two thousand" in words. An amount of money in an answer gets the same check.
- **Other choice:** a second model that reads the mail again. It costs a request each time and can make the same mistake.
- **Price:** one short request more when the number is new. A year is not checked, and neither is a number with one or two digits.
- **Proof:** `crates/core/src/agent/sums.rs`, `a_wrong_sum_and_a_wrong_address_go_back_to_the_model_before_dost_types_them`, the tasks `hard-tabs-sum` and `hard-shop-total`

## D-51: An offer on the way is no mistake of the page

- **Found:** a shop offers insurance before the cooker goes into the cart. Dost went back and added the cooker again, up to six times (4 of 4 runs with our practice page). It never told the user about the offer.
- **Decision:** Dost goes on without the extra and never takes it by itself. In its answer it says what the offer was and its price, and asks if the user wants it. When it clicks the same thing from the same view a second time, it hears that it goes in a circle. When the price of the offer is not in the answer, the answer goes back to the model one time.
- **Other choice:** a question before the next step. The task would stand still for something that the user did not ask for.
- **Proof:** `crates/core/src/agent/detour.rs`, the task `hard-shop-extra` with `tests/pages/cooker.html`

## D-52: The Android app shows the pages of the desktop app, and the rest is native

- **Decision:** the window of the Android app is a web view with the files of `ui/`. The engine, the microphone, the speaker, the panel over other apps and the accessibility service are native. `mobile/page/` holds the few differences.
- **Other choice:** draw every page again in Kotlin (as in the first preview, with one screen and a list of settings), or use Tauri for Android too.
- **Price:** a change in `ui/` can break the phone, so look at the phone page of the preview too. The panel draws the bird a second time, in Kotlin.
- **Gain:** the phone has the tour, Home, Chat, the birds, the memory, the bills and all settings, with one design. A new setting comes to both at once.
- **Limit:** a web view stops when another app opens, so nothing that Dost needs during a task may live in the pages.
- **Proof:** `mobile/`, `crates/android`, `takes_a_task_that_the_user_types_in_the_pages` and `hears_the_user_while_another_app_is_in_front` in `crates/android/tests/emulator.rs`.

## D-53: The same round again is no progress

- **Found:** in the runs with the real models, Dost typed "gud" and "jaggery" into a search in turn for 78 seconds, because the shop has none. In another run it pressed Save and OK ten times in 64 seconds. Each step changed the screen, so the limit for steps that change nothing did not count them.
- **Decision:** code compares the view before, the action and the view after. The same three for the second time give a hint, and from the third time each step counts as two steps without a change. Dost then stops after about nine steps of such a round, and says what is not there or what does not work.
- **Also found:** "two small packets of tea" ended with 3 packets in one run and with 15 in another. A plan came after the first packet was in the cart, and Dost began again at step 1 of the plan. Then it lost count. So a first plan is dropped after the first action, and the model hears the number of each click on the same item.
- **Other choice:** fewer steps for each task. Long tasks that make progress would end too early.
- **Limit:** a page that shows a new text each time, such as a clock, hides the round. Games, media keys and scrolling do not count.
- **Proof:** `rounds` in `crates/core/src/agent/detour.rs`, `the_same_round_again_and_again_ends_with_what_is_not_there`, the tasks `hard-shop-missing` and `claim-popup-gone`

## D-54: An answer belongs to the open question first

- **Found:** a reader of the code looked for words that do the wrong thing. "Nahi, iske baad Calendar kholo" went to the list, and the question before a send stayed open. "Mat karo" could take a waiting task off the list and not answer the question. A task from the list could begin in the short time between two sentences of the user.
- **Decision:** while a question is open, code reads a clear yes or no at the start of the words before it looks at the list. What follows ("after this, ...") goes to the list and allows nothing. The list begins its next task only when no question is open and nobody talks. "Stop" as a word does the same as the hotkey. While a question is open it is also a no, and the list waits.
- **Other choice:** Prism for all of it. It is right in most cases, and a wrong send cannot be taken back.
- **Proof:** `opening`, `cancels` and `ends_all` in `crates/core/src/agent/follow.rs`, `crates/core/tests/controls.rs`

## D-55: A yes is only for the words that the question showed

- **Found:** after the yes, the gate looked again at the button and its window, but not at the text in the fields. A page or a second person could change the mail while the question was open.
- **Decision:** Dost reads the filled fields again after the yes. When one of them is another one now, nothing goes out. The model hears that the action was not done, and a new question shows the new words.
- **Price:** one more look at the screen for each question that showed fields.
- **Proof:** `still_there` in `crates/core/src/agent/safety.rs`

## D-56: A copy of the secret does not link a device

- **Found:** the secret of the synced devices never changes. A device that the user unlinked still knew it, and the server let it come in again as a new device.
- **Decision:** the server gives a pass together with the letter of a code. The pass works one time and for ten minutes, and without it no device comes in. When a device is unlinked, all open codes and passes of the account end.
- **Also:** a device that comes back to the same account has its old number again. Without that, nobody could start the weekly tasks that it had saved.
- **Limit:** who has a copy of the secret and also the data of the server can read the letters. A new secret for all devices after an unlink would close that. It is not there yet.
- **Proof:** `a_device_that_comes_back_is_the_same_one_and_a_copy_of_its_secret_opens_no_door` in `crates/desktop/tests/sync.rs`

## D-57: The user chooses the model for tasks, and Sarvam 105B is the start

- **Decision:** the settings have "Model for tasks": Sarvam 105B or GLM 5.3 Flash, both on the API of Sarvam. A new installation starts with Sarvam 105B. Dictation and the managed agents always use Sarvam 105B.
- **Measured** (28 Dec, 27 practice tasks, two times with each model, planning on): Sarvam 105B did 54 of 54, GLM 51 of 54. The middle time was 6.7 s and 7.2 s. No run said "done" for work that was not done, and none did something that the user did not ask for. In the three failures GLM asked "what is the note?", but the note was on the open page.
- **Thinking level:** GLM accepts only low, high and max, and answers "none" and "medium" with an error. With no level it can think for 10 to 15 seconds. So `least_effort` and `effort` in `settings.rs` give each model its own levels.
- **Permission replies:** the question to Prism now joins the words of two branches. In 40 replies to a question about a mail it was right 39 times, and before 32 times. The one mistake that is left takes "please" as a yes.
- **Other choice:** GLM as the start. It is not faster in the middle, and it asks when it should look.
- **Limit:** `hide_codes` hides the number near the words "pin", "code", "password" and "otp" in an answer. It can also hide a postal pin code.
- **Proof:** `the_model_that_the_user_chose_does_the_whole_task`, the table of levels in `crates/core/tests/sarvam.rs`, `--compare glm` in `crates/eval`

## D-58: In a call, Dost listens for one sentence, and only after a tap

- **Decision:** in a call the microphone opens after a tap or the assistant gesture, and closes after one sentence. When Android gives silence, Dost offers a field for typing. Dost does not speak into the call and never touches its buttons.
- **Other choice:** only typing in a call, or the open microphone as usual.
- **Price:** each request and each spoken yes needs a tap. On the loudspeaker the other person can be heard during that sentence.
- **Gain:** what the user says to the other person does not go to Sarvam, and a "haan" to a friend is not a yes to Dost.
- **Limit:** tested with an imitation of a call app and a call of the emulator, on Android 17. A phone maker can have other rules for the microphone.
- **Proof:** `works_in_a_call_and_leaves_the_call_alone` in `crates/android/tests/emulator.rs`

## D-59: On a phone the microphone stays open, and silence stays there

- **Decision:** after one tap the microphone of the Android app stays open until the user closes it. In a quiet time only a check on the phone listens. The connection to Sarvam opens with the first sound that is as loud as speech.
- **Other choice:** close after 45 quiet seconds, as on a computer, or keep the connection open all the time.
- **Price:** the microphone of the phone uses some battery. A TV or another person can start a request.
- **Gain:** a talk with free hands, and silence costs no credits.
- **Limit:** the check looks only at loudness. A very soft voice in a loud room does not wake Dost, and a loud noise opens the connection for about six seconds.
- **Proof:** `the_microphone_stays_open_and_sends_nothing_until_somebody_speaks` in `crates/android/tests/phone.rs`, `talks_back_and_forth_and_shows_words_only_without_a_voice` in `crates/android/tests/emulator.rs`, and the tests in `crates/core/src/wake.rs`

## D-60: Elder mode gives a sentence more time, and joins its parts

- **Decision:** in elder mode Sarvam ends a sentence after 1400 ms of silence and not after 700 ms. After that Dost waits 0.9 s more for a next part, or 3.5 s when the last word is one that ends no request, such as "ko" or "aur". All parts become one request. A short answer to a question of Dost counts at once.
- **Other choice:** one long silence for all sentences, or a model that says if a sentence is complete.
- **Price:** each request starts about 1.6 s later. The list of words is short in the languages that join such a word to the one before it, such as Tamil.
- **Gain:** "Ravi ko ... call karo" is one task, and Dost does not start with half of it.
- **Limit:** the times are a first guess. Nobody of the right age has tried them yet.
- **Proof:** `crates/core/tests/elder.rs` and `elder_mode_joins_the_parts_of_a_sentence` in `crates/android/tests/phone.rs`. Saaras accepted 1400 ms on 28 December 2026.

## D-61: Elder mode is one switch with its own panel, and a table has its labels

- **Decision:** the switch is in the settings of the phone and starts off. The panel of elder mode is a view of its own (`ElderView`) inside the panel that was there. Its labels come from a fixed table in ten languages (`mobile/page/words.js`) that the pages read too. "Phir se bolo" and "dheere bolo" are fixed phrases: the whole sentence must be this wish. Then Dost says the open question or the last answer again, without a request to the model.
- **Other choice:** larger letters in the usual panel, or a translation of each label by Mayura.
- **Price:** two layouts to keep, and a table that somebody must check for each language.
- **Gain:** the usual panel does not change. The labels are there at once, also without a connection, and the same word is always at the same place.
- **Limit:** no person who speaks these languages at home has checked the table. Nobody has seen the panel on a real phone yet. Errors stay in English.
- **Proof:** `again_and_slower_are_the_whole_sentence_and_nothing_else` in `crates/core/tests/elder.rs`, `elder_mode_says_the_last_words_again_without_a_model` in `crates/android/tests/phone.rs`, and pictures of the page at 100, 130 and 200 percent of the letter size

## D-62: "Is this a fraud?" has two answers, and no model writes them

- **Decision:** in elder mode, "yeh sach hai kya?" or the button under the panel starts one check of the screen. First come fixed rules for eight clear signs (a digital arrest, a code to tell, a PIN to get money, an app that shows the screen, an `.apk` file, a strange link, a threat with a private number, a fee for a prize or a loan). Without a sign, Sarvam Prism reads the last five messages one by one and the whole screen. At 0.92 or more Dost says "This looks like fraud". Below it, or without Prism, Dost says "I cannot be sure. Ask someone you trust". Both sentences are fixed texts in 11 languages. When the user asks in other words, the model can call the check, and the fixed sentence still takes the place of its answer. Then the panel has buttons for the trusted person and for 1930. They open the dialler, and the user calls.
- **Other choice:** the chat model reads the message and answers, or Dost watches all messages and warns by itself.
- **Price:** word lists that somebody must check for each language. "I cannot be sure" is also the answer for the message of a son.
- **Gain:** a wrong answer can never be "this is safe". The clear cases need no connection and no credits.
- **Limit:** measured on 28 December 2026 with the 40 messages of `crates/core/tests/fraud.json`, which we wrote after real cases, and with 24 more that the limit did not see. Rules and Prism together found 20 of 20 and 12 of 12 frauds. The rules alone found 17 of 20 and 9 of 12: a false relative, a false job, a son in prison, a false parcel, a tax refund and a false officer need Prism. One real message of 32 was a false alarm: the delivery code of a shop (Prism 0.97). A recharge message came close (0.91). A screen with six real messages gave up to 0.91. Nobody has tested it with real messages of real people, and no person who speaks the languages at home has checked the sentences.
- **Proof:** `crates/core/tests/fraud.rs`, and `is_this_a_fraud_has_two_answers_and_no_model_writes_them` in `crates/android/tests/phone.rs`

## D-63: "Ghar wapas" goes to the home screen, and the done list says what Dost did

- **Decision:** the panel of elder mode has a button "Go home". The app shows the home screen at once. The engine stops the voice, the microphone, the task and its question. Then Dost says one sentence. "Nothing was sent" comes only when a task was open, no action ended in the middle, the gate let no risky action begin, and no step has a word such as "send" or an Enter. If a risky action began, Dost names it. In all other cases Dost says only that it stopped. By voice, only "ghar wapas" and "home screen" do the same. "Ghar jaana hai" is a wish for a taxi.
- **Other choice:** the model says what it did.
- **Price:** Dost sometimes says "the last step may have worked" when nothing went out.
- **Gain:** the sentence cannot be a guess of a model. It comes at once, also when Sarvam 105B does not answer.
- **Limit:** the list has only the risky actions that Prism found. If Prism takes a "Send" for harmless and the button has another name, the list does not know it. What the user sent with their own hand is not in it.
- **Proof:** `ghar_wapas_stops_everything_and_says_only_what_the_list_proves` in `crates/android/tests/phone.rs`, and `ghar_wapas_is_the_button_and_not_a_wish_for_a_taxi` in `crates/core/tests/elder.rs`

## D-64: One trusted person, whom only the user can call

- **Decision:** the settings of elder mode have one name and one number. The user can change or remove them at any time. The panel offers this person after "Is this a fraud?" and under each question for permission ("Ask Asha first"). The button opens the dialler with the number, and the user presses the green button. The question of Dost stays open and comes back when the call ends, or after 20 seconds without a call. "Pehle beti se pooch loon" does the same and is no yes. "Ghar walon ko phone lagao" works too, through a tool that tells the model neither the name nor the number.
- **Other choice:** Dost calls or writes to this person by itself, or a list of several persons.
- **Price:** two taps more for a call. The voice of Dost says "someone you trust" and never the name.
- **Gain:** nobody gets a report about the user in secret. The name and the number are in no request to Sarvam.
- **Limit:** when the user lets Dost read the screen of the dialler or of the contacts, the text of that screen goes to Sarvam as always, and the number can be in it. The offer is only a button: Dost does not say it, because then a "haan" could mean two things.
- **Proof:** `the_user_can_ask_the_trusted_person_and_the_question_waits` in `crates/android/tests/phone.rs`, and `who_wants_to_ask_somebody_first_says_no_yes` in `crates/core/tests/elder.rs`

## D-65: A reminder of elder mode speaks until somebody answers, and it is no medical device

- **Decision:** in elder mode the model saves "yaad dilana" as a reminder (`remind`), and not as a task. At its time Dost says it, and again every three minutes, five times at most. The panel has the buttons "It is done" and "Later". Fixed phrases read "ho gaya" and "baad mein" in ten languages. A no, a stop and all unclear words count as "later", never as "done". "Later" brings the same words again after ten minutes. Without an answer, a daily reminder comes again the next day, and one for one time stays in the list. Only if the user agreed before in the settings, Dost then offers to call the trusted person. For a medicine Dost says that it is only a reminder and not a medical device, and the settings say it too.
- **Other choice:** the alarm clock of the phone, or a message to the family after a missed reminder.
- **Price:** one more permission of Android, to stay awake for at most 20 minutes while a reminder waits.
- **Gain:** a person who was in the kitchen hears it the second time. Nobody learns about a missed reminder in secret.
- **Limit:** Android can delay the first alarm by some minutes. A phone that is off says nothing. On a locked phone Dost speaks and shows a notification, but the large panel comes only after the phone is open. Nobody has tested it on a real phone over a day.
- **Proof:** `a_reminder_of_elder_mode_speaks_again_and_only_a_clear_answer_is_done` in `crates/core/tests/session.rs`, `a_reminder_is_done_only_when_the_user_says_so` in `crates/core/tests/elder.rs`, `a_daily_reminder_that_the_user_puts_off_comes_soon_and_also_tomorrow` in `crates/core/tests/later.rs`, and `a_reminder_for_a_medicine_waits_for_ho_gaya_and_says_what_it_is_not` in `crates/android/tests/phone.rs`

## D-66: A family member sets the phone up in one go

- **Decision:** "Set up for Maa or Papa" is on the first page of the tour and in the settings of elder mode. It has four short pages: the name and the key of Sarvam, the language and the letters, the trusted person, and the accessibility service. Dost tries a new key with one short sentence of the voice before it goes on. The first three pages save in one step at the end of the third, with elder mode on. The page for the accessibility service has three small drawings and a button that opens the settings of Android. While they are open, the voice says the steps in the chosen language.
- **Other choice:** the tour with eight steps, and the settings after it. Or a setup from another phone.
- **Price:** the family must still make a key at Sarvam and paste it by hand. The drawings show the common words of Android, and some phones use others.
- **Gain:** the parent never sees a key or a page of settings. A setup that somebody stops halfway changes nothing.
- **Limit:** Android lets no app turn on an accessibility service by itself, so this step stays. Nobody has done the setup with it on a phone of another maker.
- **Proof:** `a_family_member_sets_the_phone_up_in_one_go` in `crates/android/tests/phone.rs`, and pictures of all pages in Chromium with 360 px (28 December 2026)

## D-67: A lesson helps a little less each time

- **Decision:** Dost counts how often the user did a lesson to its end. The first time, the sentence and the circle come at once. The second time the circle waits about 8 seconds. After that the sentence waits 8 seconds and the circle 17, and Dost says "You know this. Try the step yourself". After the third time Dost says that the user can do it alone now.
- **Other choice:** the model decides how much to help, or the same help for ever.
- **Price:** the count is in the memory of Dost, so it works only while "Memory" is on. Another way to say the same request can count as another lesson.
- **Gain:** the aim is that the user does not need Dost for this any more.
- **Limit:** not yet tried with older people.
- **Proof:** `Help` in `crates/core/src/agent/guide.rs`, `after_three_lessons_the_user_can_do_it_alone`, `help_comes_when_the_user_waits`

## D-68: "Show a paper" reads bills, visits, letters and medicine, and says no dose

- **Decision:** one request to Sarvam Document AI for all papers. Code decides what the paper is from the values that it found, and not the model. Of a medicine Dost says the name and the expiry date, and always "please ask your doctor or your chemist". In elder mode Dost asks "Should I remind you one day before?" with the values in the question, and only a yes saves it.
- **Other choice:** Gemma looks at the photo and explains it. Then a wrong amount or a dose could come from the model.
- **Price:** four to eight seconds, and one page of Document AI for each photo.
- **Gain:** a person who cannot read the letter hears what it says, in their language.
- **Measured** (28 Dec, the real Document AI with five made-up papers in Hindi and English): the kind, the dates, the time and the amounts were right on all five. The fee on a hospital card did not make it a bill, and a prescription gave only the next visit.
- **Limit:** made-up papers from a computer, no photos of real paper, and no handwriting.
- **Proof:** `crates/core/src/sarvam/documents.rs`, `crates/core/tests/bill.rs`, `elder_mode_reads_a_paper_aloud_and_saves_a_reminder_only_after_a_yes`

## D-69: A message in a language that the user cannot read is read back first, and code checks the facts

- **Decision:** in elder mode, before a message goes out, Dost looks at the fields that the question shows. If their words cannot be in the language of the user, Mayura translates them, and the voice says the translation in place of the message. The screen shows both. Code in `read_back.rs` compares the two texts: each number, date, time and link must be the same, and also the day of the week and the half of the day. If something is different, Sarvam 105B translates one time more, with the same check. If that is wrong too, Dost says that it cannot read the message without a mistake. A name that the translation lost stands at the end. For such a message Dost always asks, also when the request of the user counts as permission.
- **Other choice:** the model that wrote the message also says what is in it. Or marks in place of the numbers, which Mayura must keep.
- **Price:** two or three more requests to Mayura for each such message, about one second.
- **Gain:** the user hears what goes out before the yes, and never a wrong number. On 28 December 2026 we sent 8 messages in 10 languages to the real Mayura. In 75 of the 80 translations the check found the same facts. Two had a wrong number: 983000 for 98300, and "one thousand fifteen" for 1,150. Three were right but had a number in words. Sarvam 105B then translated all five with the right numbers, two times out of two.
- **Limit:** the check does not see a wrong word that is no number, day or name: Mayura made "money" out of "payesh". It finds names by capital letters and by their consonants, so a name in a message with Indian letters, or one that begins a sentence, is not checked. A question of the user about a reply that came in is answered by Sarvam 105B alone. Dost shows and says the first 300 letters of a field.
- **Proof:** `crates/core/tests/read_back.rs`, with translations of the real Mayura, and `a_message_in_another_language_is_read_back_before_it_goes_out` in `crates/android/tests/phone.rs`

## D-70: A link that acts goes to the gate, and an ordinary link does not

- **Decision:** a click on a link needs no check, unless the name or the address says that it does something: "Delete", "Log out", `/unsubscribe`, `?action=delete`, also in ten scripts of India. For such a link Prism gets its own question: does the click itself do something at once?
- **Other choice:** a check for every link, or none as before.
- **Price:** about 0.3 s for a link with such a word, also for a headline such as "How to delete an account".
- **Gain:** a web page could delete, pay or log out behind a plain link, without a question.
- **Measured** (28 Dec, 54 links in English and Hindi, two requests): with the general question 6 were wrong, with this one 3. The three are "Google Pay", "Cancel" and "Mark as read", and there Dost asks one time too often.
- **Limit:** a link with a harmless name and address can still do something. Nothing on the screen shows that.
- **Proof:** the tests in `crates/core/src/agent/links.rs`, `a_link_that_acts_goes_to_the_gate`, `a_link_gets_its_own_question_because_most_of_them_only_open_a_page`

## D-71: One list of private fields, and a page cannot write items

- **Decision:** the app, the Android app and the extension know the same names of private fields: PIN, MPIN, passcode, one-time and security codes, card numbers, and these words in the scripts of India. "PIN code" and "पिन कोड" are postal codes and stay open. In a view only a real item starts with a number in brackets, and a quote in a name becomes a single one. A part of a page that nobody can read gets a line that says so.
- **Other choice:** one list for each program, as before. The two had already grown apart.
- **Price:** a field that is only called "Pin" counts as private, also in a form for an address. The user fills it.
- **Gain:** Dost does not type into such a field and never reads it. A page cannot show a false recipient under the question before a send.
- **Proof:** `crates/driver/tests/private-fields.json` with 133 names, `the_extension_has_the_same_private_fields`, `a_text_or_a_name_cannot_look_like_a_field`, `knows_private_fields_in_many_languages_and_says_what_it_cannot_read`

## D-72: Profanity and Funny are two switches, only for the words of Dost to the user

- **Decision:** each switch adds one part to the style of the bird, and both start off. The rules for them stand outside the style: what Dost types, writes or sends for the user keeps its own tone. The questions before a risky action are fixed sentences of the app, so they do not change.
- **Other choice:** more birds with that manner, or free words in the field for the own bird.
- **Price:** about 150 tokens in each request while a switch is on.
- **Gain:** the user keeps the bird and changes only the tone. The style is not saved in the talk, so the talk goes on and the next answer already has the new tone.
- **Limit:** the words come from the model, and it can forget the joke or the swear word in one answer.
- **Proof:** `profanity_and_funny_are_two_switches_that_do_not_depend_on_the_bird`, `a_new_tone_counts_from_the_next_answer_in_the_same_talk`, `every_switch_of_the_settings_stays_after_a_restart`

## D-73: "Here" means the window in front

- **Decision:** when the request says "here", "yahan" or "isme", does not ask to open something, and the model wants to open a program first, Dost holds that step one time and says: the user means the window in front. When the model still wants to open it, it can. The description of the `paint` tool says that a canvas in a page or in any program is enough.
- **Other choice:** only words in the prompt. We tried it, and it was not enough.
- **Price:** one more request in the rare case that the user says "here" and wants another program.
- **Gain:** "Yahan ek ghar banao" opened Windows Paint while a page for drawing was in front.
- **Measured** (28 Dec, the real model with a made-up screen): before, 0 of 8 runs drew in the window in front. After, 11 of 11. "Paint kholo aur ek ghar banao" still opens Paint, 3 of 3.
- **Limit:** not measured with the real mouse.
- **Proof:** `here_means_the_window_in_front_and_not_a_program_with_the_same_name` in `crates/core/tests/done.rs`

## D-74: Planning starts off

Replaced by D-81.

- **Decision:** "Multi-agent planning" is off for a new user. The switch stays. A user who has saved settings keeps the old choice.
- **Other choice:** on, as before, because hard tasks could need it. The rule from #34 was: planning stays on only with a gain that repeats on hard tasks.
- **Price:** when the work stalls, no second request looks for another way. Dost still thinks harder after a failure.
- **Gain:** one or two requests less for a long task, and a shorter wait in the slowest runs: 24.5 s, not 56.5 s.
- **Measured** (26 to 28 Dec, Sarvam 105B at Low): 136 of 143 runs passed with planning, 139 of 143 without. In one run with planning the wrong tea went into the cart. The difference is small, so this says "no gain" and not "worse".
- **Proof:** `multi_agent_planning_is_off_until_the_user_turns_it_on` in `crates/app/tests/app.rs` and `crates/extension/tests/extension.rs`

## D-75: Dost waits 0.7 s of silence before a sentence is over

- **Decision:** the wait stays at 700 ms, although it is the longest fixed wait before Dost begins.
- **Other choice:** 500 ms or 300 ms.
- **Price:** the text of a sentence comes about 0.9 s after the last sound.
- **Measured** (28 Dec, the voice of Bulbul into the real Saaras, 4 sentences in Hindi, Hinglish, Tamil and English, 3 times each; 3 sentences with a pause in the middle):

| Silence | Last sound to final text, middle and longest | Whole sentences in one piece | With a pause of 0.35 s, 0.55 s, 0.85 s |
|---|---|---|---|
| 300 ms | 580 ms, 754 ms | 6 of 12 | 2, 0 and 0 of 3 |
| 500 ms | 755 ms, 866 ms | 12 of 12 | 3, 2 and 0 of 3 |
| 700 ms | 943 ms, 1025 ms | 12 of 12 | 3, 3 and 0 of 3 |

- **Gain:** half a sentence is a wrong task: "Write a mail to Asha" and then "and ask about the meeting". 0.2 s is not worth that.
- **Limit:** a made-up voice and a small number of sentences. Real people pause longer.
- **Proof:** `stt_url` in `crates/core/src/sarvam/stt.rs`

## D-76: The voice of a family member says nice words only

- **Decision:** the user can let Dost talk in the voice of someone in the family, with the voice library of Sarvam (desktop app, off by default). The person reads a sentence aloud inside Dost. That sentence is their permission, and its last three words are new each time. Saaras must hear all three words and 70% of the others, or Dost makes no voice. There is no way to give a file. A new voice is off until the user turns it on.
- **Who says what:** the voice can only say answers, reminders and lessons. A question, a word about money, a private value or a fraud, a task that got stuck and every other sentence have the voice of Dost. `may_be_family` decides this at one place, and a sentence that nobody named there gets the voice of Dost. After an error of the clone, Dost shows the error, Bulbul says the same sentence, and Dost does not try the clone for one minute. A voice stream that sends nothing for 10 s is an error too.
- **Switching:** turning the voice on or off, or taking it away, changes the voice of the engine that runs. A new engine would close the microphone, forget the talk and hear nothing while it starts.
- **Not that person:** while the voice is on, the floating window and the settings say "AI voice", and the prompt says that Dost is an AI and never that person.
- **The end:** "Take this voice away" stops the voice in the middle of the word and forgets it at once. Then Dost deletes it at Sarvam and says so only after 204 or 404. Without that answer the voice stays on a list, and Dost tries again at each start, with the key that made it. The name is on the disk before the request, so a crash leaves no voice that Dost does not know.
- **Other choice:** the clip with each sentence (`ref_audio`), without a saved voice. Then the recording stays on the disk of the user and goes to Sarvam with every answer.
- **Price:** the first sound comes about 0.3 s later. ₹2 for 1,000 letters, the same as Bulbul.
- **Measured** (28 Dec, only with a voice of Bulbul as the "person", 5 sentences in each language, the middle one):

| First sound | Hindi | English |
|---|---|---|
| Voice of the library | 413 ms | 399 ms |
| Bulbul v4 Flash | 115 ms | 123 ms |

- **Limit:** everybody in the same Sarvam workspace can see and use the voice, and the page says so before the recording. After the 204, Sarvam still spoke with the voice for up to 45 s; after 60 s it was gone, two times of two. The list of words about money is not complete in every language. A good imitation of a person who reads the sentence would pass, so this is a permission and no proof of who somebody is.
- **Proof:** `crates/core/src/agent/voice.rs`, `crates/core/src/sarvam/voices.rs`, `crates/desktop/src/family.rs`, `crates/core/tests/voices.rs`, `crates/desktop/tests/family.rs`

## D-77: A recording becomes a note on a page of its own

- **Decision:** "Turn a recording into a note" sends a file that the user chose to Dictate of Sarvam (a job, up to one hour). The page says the length, the price and where the sound goes before it goes. The user gets a text to change and copy. Nothing in this path knows the agent or the session, so words in a recording start no task and answer no question: "send it" stays text.
- **What to check:** the model lists names, dates and amounts, and code shows only those that stand in the note. A number that Saaras did not hear as a number gets "listen again". A number that somebody said and that is not in the note is shown too, because a speaker can correct a date.
- **When the second step fails:** the words as heard are the note, and the page says so.
- **Other choice:** Saaras and then Sarvam 105B, as in "Hold to dictate". Dictate does both in one request and takes a whole hour.
- **Price:** ₹0.50 for one minute. Dost deletes the job at Sarvam when the note is here. While a job still runs, nobody can delete it, and Sarvam keeps it for 7 days.
- **Measured** (28 Dec, a made-up voice in Hindi and English, 4 kinds of file): the note came after 3.5 to 5 s, and "14, nahi nahi, 16 January" became 16 January with 14 shown as left out. No recording of a real person was used.
- **Proof:** `crates/core/src/sarvam/recording.rs`, `crates/core/tests/recording.rs`, `a_recording_becomes_a_note_only_after_the_user_sends_it_and_its_words_start_nothing`

## D-78: Code compares two bills, and no model writes a number

- **Decision:** the user chooses two files. Document AI reads each one, the user can correct the values beside the name of its file, and code makes the text: both months, both amounts, the difference and the last date. The translation counts only when it has the same numbers. The text stays on the page until the user copies it, so a second try can never send something two times.
- **A question and no guess:** a month or an amount that is missing, two bills for the same month, another company, or a month between the two that is missing. For the last two the user can say that the files are right.
- **Other choice:** Cowork of Sarvam, as #42 asks. It has no public API: it is a web app. Managed Agents has one, and Dost uses it for work in the background, but this task needs no agent.
- **Price:** two files of one company and nothing else. Dost does not look for the bills itself.
- **Measured** (28 Dec, 5 made-up papers): Document AI read the month of all 3 bills that have one ("NOV-2026", "दिसंबर 2026", "01/11/2026 to 30/11/2026"), and left it empty on the bill without a month and on a hospital card.
- **Proof:** `crates/core/src/bills.rs`, `crates/core/tests/bills.rs`, `two_bills_become_a_text_and_a_missing_month_becomes_a_question`

## D-79: Dost talks low at the first sound, and is quiet at the first words

- **Decision:** when Sarvam hears that somebody begins to talk into a sentence of Dost, the voice goes down to a fifth at once. The first two words of the user then make it quiet. After 4.5 s without words it is normal again.
- **The own voice:** the first words of Saaras come in Latin letters in every language ("Main Ravi" for मैं रवि). So `echo.rs` compares the consonants, in the order in which Dost says them. After three echoes of its own voice, Dost does not go down any more: the microphone hears it too well there.
- **An answer is no echo:** people answer with the words of the question ("Haan, bhej do"). So a sentence counts when it brings a yes, a no or another number, when its first words made Dost quiet, or when it began 0.7 s after the voice of Dost. While Dost still talks, its exact words ("Ravi ko") are taken for an echo: say them again after it.
- **Other choice:** quiet at the first sound. Then a door or a cough ends a sentence.
- **Measured** (28 Dec, 7 made-up sentences in Hindi, Tamil and English into a question of Dost, real Saaras). The voice of Dost was mixed into the microphone, as an echo canceller leaves it:

| | Before | Now |
|---|---|---|
| Something happens to the voice of Dost, middle | 1.8 s (quiet) | 0.35 s (low), then quiet as before |
| Dost stops itself, echo of -20 dB | 8 of 8 | 0 of 3 |
| Dost stops itself, echo of -30 dB | 3 of 4 | 3 of 3. The rule for joined words came after that. It knows these words, but nobody measured it again |
| Interruptions without an echo that were lost | 1 of 14 | the same |

  The lost one was "Ruko" alone, which Saaras heard as "Ate". The message was still not sent: no interruption became a yes.
- **No yes by accident:** an interruption takes the approval back, and the changed message gets a new question. A "haan" that began before the question opened does not count.
- **Voice Agents of Sarvam:** not used. An agent can only be made by hand in their dashboard, and it needs its own key and the numbers of the organisation and the workspace. So #42 part 3 improves the present way, and the comparison with a Voice Agents session is open.
- **Limit:** made-up voices and an added echo, no real room.
- **Proof:** `the_echo_of_dost_is_found_also_in_other_letters`, `ruko_kal_nahi_parson_makes_dost_quiet_and_the_new_day_needs_its_own_yes`, `a_correction_that_does_not_arrive_leaves_the_mail_unsent`, `an_answer_with_the_words_of_dost_is_no_echo`

## D-80: In Chrome, one worker does the sync

- **Decision:** only the service worker of the extension talks to the server for the devices. The panel and the settings page ask it, and it hears each change of the list from Chrome itself.
- **Other choice:** each open page syncs, as the desktop app does. Two pages would then send the same thing, and a closed panel would get nothing.
- **Decision:** the extension uses `aes-gcm`, `hkdf` and `sha2` for the lock, and the other places keep `ring`.
- **Other choice:** `ring` for WebAssembly. It needs a C compiler on each computer that builds the extension.
- **Price:** two libraries for one lock. A test compares them, because a difference would close the letters for the other side.
- **Limit:** no chats in the extension, and the keys lie in its storage without encryption, like the API key.
- **Proof:** `the_browser_and_the_computer_lock_in_the_same_way`, `a_linked_computer_shares_reminders_and_sees_how_a_task_goes`

## D-81: A new user starts with everything on

- **Decision:** a new user has multi-agent planning, Freefall, tasks across monitors, research jobs, terminals and "Skip per-action prompts" on, and a trained model as the second reader of a yes or a no: MuRIL since [D-92](#d-92-muril-is-the-second-reader-from-the-start), before that sarvam-1 with LoRA. "Fill private fields" stays off.
- **Other choice:** each of them off until the user finds it, as before (D-31, D-74). Most users never open the settings, so they never saw what Dost can do.
- **Price:** the text of the window goes to Sarvam with every request, a request that names the action and its target needs no second question, and planning costs one or two requests more for a long task (D-74 has the numbers).
- **What stays:** Prism compares the words of the user with the action. A saved task, words from a page, a changed recipient and a request without a target still ask. A command, a terminal and Registry Editor still show the exact text each time. Elder mode always asks.
- **Nobody is surprised:** the welcome tour says this before the first task and has the switch "Ask me every time". Somebody who used Dost before keeps every choice, and a switch that is new for them stays off (`Settings::from_saved`).
- **Proof:** `a_new_user_starts_with_everything_on_and_an_update_turns_nothing_on` in `crates/core/src/settings.rs`, `a_new_user_keeps_the_new_defaults_and_an_old_profile_keeps_its_own` in `crates/desktop/src/store.rs`

## D-82: Dost never asks if a task should go on

- **Decision:** the question "Should I leave the task before and do only this?" is gone. When Prism is not sure what new words belong to, the model gets them with a note about the task before, and no permission from before counts.
- **Decision:** stop words come before every other rule, need no model and clear the list of tasks too. "The last one" is the newest wish that is not done.
- **Other choice:** a stop that holds the list, as before. Then old tasks could come back with one wrong "continue".
- **Price:** a task that waited is lost after a stop. The user says it again.
- **Proof:** `a_stop_in_any_words_ends_the_task_its_question_and_the_list`, `the_last_wish_goes_off_the_list_and_the_open_question_stays` in `crates/core/tests/controls.rs`

## D-83: The user changes the settings of Dost with words

- **Decision:** one tool for all settings, `change_setting`. A change that takes no care away needs no question when the user ordered it. All others always ask, with the warning, also when "Skip per-action prompts" is on.
- **Other choice:** a question before every change. It is safe too, but "memory band karo" followed by "should I?" is one question too many.
- **Other choice:** Dost clicks through its own settings page. It is slow, it needs the window, and the driver does not touch the windows of Dost.
- **Price:** the new setting counts after the present task, because the engine starts again. The conversation before it is gone then, as after a change on the settings page.
- **Measured** (28 Dec, the real Prism, 34 requests in Hindi, Hinglish, English, Tamil and Bengali, each with a change beside it): 18 of 19 orders were clear, and the other one only gets a question. 14 of 15 texts, questions, orders for other apps and opposite orders gave no permission. The one that did was "Asha ka naam likho" for the name of the user.
- **Proof:** `words_of_a_page_change_no_setting_without_a_question`, `less_care_more_access_and_more_money_always_get_a_question_with_the_warning` in `crates/core/tests/controls.rs`, `a_setting_changes_with_words_and_the_next_engine_has_it` in `crates/android/tests/phone.rs`

## D-84: Dost has a taste, and none for serious decisions

- **Decision:** each bird has fixed tastes in the code, so the answer to "what is your favourite colour?" is always the same. For everyday questions Dost picks one thing and says why. For medicine, law, money and danger it never picks.
- **Other choice:** the model invents a taste each time. Then Bulbul likes green today and blue tomorrow.
- **Other choice:** a check of each answer by Prism. It costs a request for every talk, and the rule in the prompt comes first.
- **Price:** about 350 tokens more in each request. They are at the end of the prompt and stay the same, so Sarvam can keep them in its cache.
- **Proof:** `every_bird_has_its_own_taste_and_none_for_a_serious_decision` in `crates/core/tests/mascots.rs`

## D-85: On a phone, Dost searches first and swipes with a real finger

- **Decision:** to reach something by its name, Dost uses the search of the app in one step (`find`). To go through reels or a feed, it swipes like a finger, and one call does many swipes with a pause.
- **Other choice:** the scroll action of Android, and one request to the model for each swipe.
- **Price:** a swipe can touch something under it. Sideways it uses only the app's own action, because a finger could delete a mail.
- **Gain:** reels move, a chat opens in one step, and a long feed costs one request.
- **Proof:** `goes_through_a_feed...`, `opens_a_chat_by_its_name...` and `finds_a_setting...` in `crates/android/tests/emulator.rs`

## D-86: Dost plays from pictures, and chess has an engine on the phone

- **Decision:** an app without text comes with a picture whose things have numbers. For chess, the phone itself reads the board and thinks.
- **Other choice:** let the model for language choose the chess moves from a picture.
- **Price:** one more library (`cozy-chess`, MIT) for the rules, and code that reads a board. Dost says no when it cannot read a position surely.
- **Gain:** no move that the rules do not have, and no request to Sarvam for each move.
- **Limit:** a look takes some seconds, so fast games do not work. Dost does not play against a stranger, because that is cheating.
- **Proof:** the tests in `crates/android/src/chess.rs`, and `plays_chess...` and `shoots_a_slingshot...` in `crates/android/tests/emulator.rs`

## D-87: Alarms, calls and switches use Android and not taps

- **Decision:** five tools call the functions of Android. A call always asks, and the model sees only the last four digits of a contact.
- **Other choice:** open the app and tap, as in every other app.
- **Price:** permissions for contacts and calls. Android asks for them at the first use.
- **Gain:** one step in place of about six, and it works with each phone maker's app.
- **Proof:** `does_everyday_things_with_android_itself` in `crates/android/tests/emulator.rs`, `calls_only_after_a_yes...` in `crates/android/tests/phone.rs`

## D-88: A check for fraud listens to a whole call, after a yes in that call

- **Decision:** this is an exception to D-58. The user turns it on in the settings, and says yes again in each call. Then the microphone stays open until the call ends, and a warning comes on the screen and by vibration.
- **Other choice:** listen to every call without a question, or never.
- **Price:** the voices of both sides go to Sarvam, and each minute costs credits. The call must be on the loudspeaker. The user must tell the other person.
- **Gain:** a warning while the fraud goes on, and not after the money is gone.
- **Limit:** it can miss a fraud and it can be wrong, and the page says so. Tested with an imitation of a call and of Sarvam. We did not measure how often the real model is right.
- **Proof:** `asks_in_a_call_then_warns_of_fraud...` in `crates/android/tests/emulator.rs`, `warns_of_fraud_in_a_call...` in `crates/android/tests/phone.rs`

## D-89: On a phone, the model for tasks sees the screen

- **Decision:** a new installation on Android uses GLM 5.3 Flash. It gets a picture of the screen with the text after each step.
- **Other choice:** Sarvam 105B, which gets only text. Gemma describes a picture to it, and details are lost. The user can still choose it.
- **Price:** by the list of Sarvam, GLM costs 13.50 rupees for a million new tokens and 45 for the output, and Sarvam 105B costs 10 and 25. A picture adds tokens and a moment to each step. More of the screen leaves the phone: see PRIVACY.md.
- **Gain:** icons without names, games, photos and the result of a step are visible to the model that decides.
- **Limit:** on 54 practice tasks of the desktop, which are all text, Sarvam 105B did 54 and GLM 51. We did not measure phone tasks with the real models.
- **Proof:** `a_model_that_sees_gets_the_screen_but_never_a_private_field` in `crates/android/tests/phone.rs`

## D-90: The chess engine is chess-rs

- **Decision:** the app has the engine chess-rs (crate `chess-rs-uci`, MIT or Apache 2.0) in place of our own small search.
- **Other choice:** Stockfish. It is stronger, but its licence is GPL 3, and Dost used the MIT license at the time of this decision.
- **Price:** about 13 MB more in the test app. Its library for endgame files does not compile for ARM phones, so `vendor/pyrrhic-rs` stands in for it, without files.
- **Gain:** it won 8 of 8 games against our search, with 60 ms for each move.
- **Proof:** the tests in `crates/android/src/chess.rs`

## D-91: An address or the location needs a yes

- **Decision:** Dost asks the user before it chooses, confirms or changes a delivery address, and before it turns on the location.
- **Other choice:** only tell the model not to do it. In a test it still turned on the location and confirmed an address in a food app, because the app asked for one first.
- **Price:** one more question in an app that has no address yet.
- **Gain:** no app learns where the user is, and no order goes to a wrong place, without the user.
- **Proof:** `where_the_user_is_and_where_an_order_goes_needs_a_yes` in `crates/core/tests/safety.rs`

## D-92: MuRIL is the second reader from the start

- **Decision:** a new user has MuRIL, version 2, as the second reader of a yes or a no, in place of sarvam-1 with LoRA (D-81). A yes still needs Prism too (D-36).
- **Other choice:** sarvam-1 with LoRA, version 2. It is the most accurate: with Prism it has 1,370 of 1,450 written and 739 of 784 spoken replies right, and MuRIL 1,346 and 722. But it needs a Python program and 5 GB beside Dost, and its licence keeps it out of the app. So nearly every user had Prism alone.
- **Price:** a file of 250 MB and about 400 MB of memory. The desktop app gets the file one time from our release and checks its SHA-256. It does not do this when Windows says that the user pays for each MB. On a phone the user adds the file. Until it is there, Prism reads alone, as before. 28 of 324 real yes in the written replies must be said again.
- **Gain:** of 1,735 replies that are not a yes, Prism alone takes 116 for a yes, Prism with MuRIL 16, and Prism with sarvam-1 15. MuRIL answers in about 0.05 s and sends nothing.
- **Limit:** models wrote the replies, and no real user said them. The stop words of the app are not part of these numbers. The question that Dost asks Prism today lets more false yes through (116) than the one of 27 December (87).
- **Proof:** `only_the_whole_and_right_file_becomes_the_model` in `crates/desktop/tests/reply.rs`, `training/results/bench.md`, made on 29 December 2026 with the question of the app, and `a_new_user_starts_with_everything_on_and_an_update_turns_nothing_on` in `crates/core/src/settings.rs`

## Template

```
## D-NN: Short name

- **Decision:**
- **Other choice:**
- **Price:**
- **Gain:**
- **Proof:** file or test
```
