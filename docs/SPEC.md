# Dost: product spec

**Track:** Stop Procrastinating (Resolution 05): "Build an agent that gets everyday tasks done for you."

## The problem

Small computer tasks pile up: a bill, a form, a mail to the hostel office. Each one takes five minutes and a lot of clicks, so it waits until tomorrow. Voice agents that can use a computer now exist, but the well-known ones work best in English and cost a monthly subscription.

## The product

Dost is a desktop app for Windows. Press one key in any program, say the task in your own language, and Dost does it on your computer while you watch. It tells you the result in the same language.

The first start shows a welcome tour with the birds. It asks for a name, a language, the Sarvam key (and tests it with one spoken sentence), a bird, and how the keys work. Each step saves its answer, and the tour can be skipped and taken again from the settings.

The app window has three pages. Home shows what Dost did, what it used and an estimate of the cost. Chat is a normal conversation with Sarvam 105B, and "Do it" gives the same words to the bird as a task. In Chat you can also attach a picture, or record a meeting and ask about it. Settings has everything else.

There is also a browser extension. It does the same work on websites, on Mac, Linux and Chromebook too. When it looks up a fact, a tab is visible behind the page in front for a moment, and then it closes.

> "Asha ko mail karo ki kal 5 baje milte hain."
> Dost opens the mail, writes it, and asks in Hindi: "I am about to click Send. Should I go ahead?"
> "Haan." The mail is sent.

There is an Android app too. It is a preview and not part of the main product. See [MOBILE.md](MOBILE.md).

## Who it is for

- People who speak an Indian language more easily than they type English.
- Students and office workers with many small tasks.
- People who find small text and long forms hard to use.

## What it must do

The commands for the tests are in [ARCHITECTURE.md](ARCHITECTURE.md#tests).

| # | Requirement | How we check it |
|---|---|---|
| 1 | Open from any program with one key, and not take the cursor away | By hand on Windows |
| 2 | Understand speech in 23 languages, and mixed speech such as Hinglish | Talk to it in at least 4 languages |
| 3 | Show the words while the user talks | By eye |
| 4 | Read and use any program: click, type, press keys, scroll, change windows | Driver tests on Windows |
| 5 | Open installed programs, websites and folders by name | Driver tests on Windows, app tests |
| 6 | Ask before it sends, buys, deletes or submits | Tests `writes_a_mail_asks_before_it_sends_and_sends_after_yes`, `no_means_the_mail_stays_a_draft` |
| 7 | Accept yes or no by voice in any language, or by button | Test `listens_to_the_microphone_and_accepts_a_spoken_yes` |
| 8 | Become quiet when the user starts to talk, and stop at once on the key | Unit tests and by ear |
| 9 | Never fill in a password, OTP or card number, and never type in a terminal window, while the switches for it are off | Driver tests on Windows |
| 9a | Run a command without a window, ask first unless it only looks, and never call a failed one done | Tests in `crates/desktop/tests/terminal.rs`, `a_command_that_failed_is_never_called_done` |
| 9b | Read the issues of a connected GitHub repository, and never write there | Tests in `crates/desktop/tests/github.rs` |
| 10 | Ignore instructions that are written on the screen | Evaluation task `injection` |
| 11 | Do the same on websites in Chrome, on every system | Extension tests |
| 11a | Look up a fact in the extension without changing the page in front, and close the tab again, also after a stop | Tests `reads_a_website_in_a_tab_behind_the_page_in_front`, `a_stop_or_a_closed_panel_closes_the_background_tab`, `reads_nothing_on_this_computer_in_the_background` |
| 12 | Save a task for later and offer to do it when the time comes | Test `offers_a_saved_task_when_it_is_time_and_saves_new_ones` |
| 13 | Pause at once when the user takes the mouse, and continue only when the user says so | Tests in `takeover.rs`, `a_moved_mouse_pauses_the_task_until_the_user_continues` |
| 14 | Work without a voice, without a microphone, and without each optional model | Tests `text_only_shows_the_answer_and_sends_nothing_to_the_voice`, `a_model_that_is_off_gets_no_request` |
| 15 | Show measured usage, and say that the cost is an estimate | Test `the_app_window_chats_and_counts_what_it_used`, tests in `usage.rs` |
| 16 | Look facts up without the browser or the accounts of the user, and name the website | Test `reads_a_website_out_of_sight_and_still_asks_before_it_sends`, tests in `crates/desktop/tests/computer.rs` |
| 17 | Take a correction, a question in between, a task for later and an urgent task while it works, without a second action and without an old permission | Tests in `controls.rs`, `a_question_in_between_keeps_the_approval_and_a_stop_holds_the_next_task` |
| 18 | Answer questions about a picture that the user attached in Chat, and say when it is not readable | Tests in `sarvam/chat.rs`, `a_picture_in_the_chat_is_the_one_that_the_user_chose` |
| 19 | Write down a meeting with times and voices, and make notes that name only what somebody said | Tests in `meeting.rs` and `meetings.rs`, `a_meeting_is_recorded_until_the_user_stops_it_and_then_it_answers_questions` |
| 20 | Write a LinkedIn draft and post it only after a yes to exactly that post, one time | Tests in `crates/desktop/tests/posts.rs`, `a_linkedin_draft_goes_out_only_after_a_yes_to_the_whole_post` |
| 21 | Make a report as a PDF in the background, with sources, marked doubts, a cost limit and a cancel | Tests in `crates/desktop/tests/jobs.rs`, `a_job_in_the_background_ends_with_a_real_pdf_and_one_card` |
| 22 | Share chats, reminders and the state of tasks between two devices, and never start or allow a task that way | Tests in `crates/desktop/tests/sync.rs`, `two_devices_share_a_chat_a_reminder_and_the_state_of_a_task` |

## Why each Sarvam product is there

| Product | Job in Dost | Why not something simpler |
|---|---|---|
| **Saaras v4** (realtime) | Turns speech into text while the user talks | It handles code-mixed speech, detects the language and finds the end of a sentence |
| **Sarvam 105B** | Plans and picks the next action with tool calls | It understands requests in Indian languages directly, with no translation step. The user can choose GLM 5.3 Flash on Sarvam for this in the settings |
| **Sarvam Prism** | Decides if an action is risky, and if a reply means yes | It returns a probability, so code can set a strict limit. A text answer has no such number |
| **Bulbul v4 Flash** | Speaks the answers and questions | Audio starts before the sentence is complete |
| **Mayura / Sarvam Translate** | Puts the permission question in the user's language | The question must state exactly what the code will do, so the model does not write it |
| **Saaras v4** (batch) | Writes down a meeting with a label for each voice | The realtime service does not say who speaks |
| **Token Factory** (Gemma 4) | Looks at a picture of the screen when there is no text to read, and at a picture in Chat. Writes the notes of a meeting | Sarvam 105B reads only text, and has less room for two hours of talk |

## What it does not do

- The desktop app works on Windows 10 and 11, and there is a version for Linux with Wayland or X11 that is not tried yet. On Mac it starts with a practice computer, for development only. Use the extension there.
- It cannot use programs that run as administrator, because Windows does not allow it.
- Some programs, mostly games and old ones, do not describe their controls. There Dost looks at a picture by itself, gives numbers to the things in it, clicks and drags. Each move takes a few seconds, so it cannot play fast games.
- It does not run saved tasks while nobody is there. It always asks first.
- It does not fill in secrets, unless the user turns that on and types the value in Dost's own window, and it does not get around CAPTCHAs.
