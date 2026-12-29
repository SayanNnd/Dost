# What Dost sends, keeps and refuses

**Sends to Sarvam**

- Your voice, only while the top edge of the screen has an orange wave in front. In the extension, only while the button says Stop.
- Your requests, and the text of the window in front (in the extension: of the open page) when a task needs it. This can include private text, for example a mail that is open.
- A picture of the screen, only in the desktop app and only during a task. When a large part of the window in front is a picture, such as a game, a photo, a video or a map, Dost sends a picture of that part each time it reads the window, without asking first. Nothing is sent when the window is a terminal or has a private field, or when the picture is the same as before. The setting for pictures turns this off.
- The sentences that Dost says.
- With a family voice (desktop app, starts off): the recording of the sentence that the person reads aloud, one time. Sarvam checks the words and makes the voice from it, under a name that says nothing about the person. Everybody who uses the same Sarvam workspace can see this voice there and use it. "Take this voice away" deletes it at Sarvam, and Dost says so only when Sarvam confirms it. After that it can take a minute until the voice is gone everywhere there.
- Your name, if you gave one in the welcome tour or in the settings, with each request. You can leave it empty.
- If you choose GLM 5.3 Flash as the chat model in the settings (it starts as Sarvam 105B): your tasks go to that model in place of Sarvam 105B. It also runs on Sarvam. The words that you dictate still go to Sarvam 105B.
- With "Multi-agent planning" on, for a long task: your request a second time, to a planner: also Sarvam 105B, without tools. When the work stalls, it also gets the last steps and the text of the window. This setting is on for a new user.
- Your reply when Dost asks for permission, with the question: Sarvam Prism reads it. If you choose a test model under "Who reads your yes or no", they go to that model on your computer, and to Prism only when the model does not answer.
- What you say while a task is open, with your request: Sarvam Prism decides if it is a correction, a question, a task for later or a new task. For a question in between, the text that the tools showed in this conversation goes to Sarvam 105B again, without tools. An answer that you want in another language goes to Sarvam for the translation.
- What you write in the chat of the app window, with the earlier messages of the same chat. The chat does not see your screen.
- A picture that you attach or paste in the chat: a smaller copy goes to Gemma 4 on Sarvam, with each question in that chat. The place and the camera that a photo hides in its file stay on your computer. Only the picture that you chose goes, and only when you press Send. "Remove" takes it away before that. The setting "Seeing the screen" turns this off too.
- A meeting that you record or choose in the chat (desktop app): the whole sound goes to Sarvam after you press "Stop and write it down", and Sarvam writes the words with a label for each voice. The words then go to Gemma 4 for the notes, and with each question in that chat. The name of your file stays on your computer. Tell everyone before you record: in many places you need their agreement.
- A paper that you choose with "Read a paper" (a bill, a letter, an appointment card or a box of medicine), or a photo of it that you take on the phone: the whole file, to Sarvam Document AI, and your language. Nothing goes before you choose the file or take the photo, and the name of your file stays with you. Sarvam's answer also has links to the file. Dost does not keep them, log them or give them to a model. The sentence about the paper, with the sender, the amounts and the main sentence of a letter, goes to Sarvam for the translation and the voice. On the phone, the camera app takes the photo. It is not in your gallery, and Dost deletes it one minute after it read it.
- With "Hold to dictate" (desktop app, Ctrl+Shift+D): your voice while you hold the keys, to Saaras, and then the words as heard to Sarvam 105B, one time, to clean them. Nothing else goes with them: no screen, no field, no chat. In a private field, a terminal or the registry editor the microphone does not open. With "Tasks and chat" off, the words are typed as heard.
- With "Turn a recording into a note": the whole recording that you chose, to Sarvam Dictate, after your click on "Send it to Sarvam". The name of the file stays with you. When the note is here, Dost deletes the recording's job at Sarvam. If that does not work, Sarvam deletes it after 7 days. Dost keeps no copy, and the note is only on the page until you copy it. With "Listening" off, nothing goes.
- With "Compare two bills": both files, to Sarvam Document AI, as with "Read a paper". The finished text goes to Mayura when you use another language.
- What a command wrote, after Dost ran it (desktop): at most about 7,000 letters, with the folder and the command. Dost takes out what looks like a key or a password, but it cannot find everything. Turn off "Run commands" in the settings to stop this.
- The issues and comments that Dost read on GitHub for your question, if you connected GitHub. Dost takes out what looks like a key or a password, but it cannot find everything.
- With "Freefall" on (it is on for a new user): the text of the window in front with every request, also when you only want to talk.

Use Dost only on windows that you are comfortable to share in this way. Sarvam's own terms apply to the data that it receives.

**Looks up on the web** (desktop)

When you ask for a fact, Dost searches the web and reads websites in a window that you do not see. The search words go to DuckDuckGo, or to Yahoo and then Bing when DuckDuckGo does not answer, and each website sees a visit from your computer, as with any browser. The text of these pages goes to Sarvam, so it can answer. This window does not use your browser, its cookies or your accounts, and it keeps no cookies. It cannot click, type, download or open an address in your home network. When a site asks for a human, Dost stops there and can show the page in your browser. You can turn this off with "Look things up in the background" in the settings: then a search opens in your browser.

**Looks up on the web** (Chrome extension)

An extension cannot open a hidden window. Dost opens the search or the website in a muted tab behind the page that you look at, reads the text and closes the tab. You can see this tab in the tab bar for a moment, at most about 10 seconds. The page in front does not change. The search words and the text go to the same places as on the desktop. But this tab is part of your Chrome:

- Websites see your cookies, and a site where you are signed in can show your own page. That text then goes to Sarvam.
- The visit is in the history of Chrome.
- A link to a file can start a download, as in any tab.

Dost cannot click or type in this tab, and it does not read an address on your computer or in your home network, also after a redirect.

**Reads GitHub** (desktop, only after you connect it)

Dost reads the issues of the one repository that you name in the settings. The token goes only to GitHub's own server, `api.githubcopilot.com`, and never to Sarvam, to a page or into a log. Dost has no way to write, close or change anything there. Choose a token that can only read issues of this repository. "Disconnect GitHub" deletes the token from this computer. It still works until you delete it on GitHub.

The "MCP gate" in the settings decides about these requests: let them through, ask you each time with the exact request, or closed. The settings show the last 20 requests. This list is only in memory.

**Gets a model from GitHub** (desktop, one time)

MuRIL, the second reader of your yes or no, is a file of 250 MB in the releases of Dost on GitHub. Dost gets it one time, after you saved your key, and checks that it is exactly our file. GitHub sees your internet address, and nothing else goes there. On Windows, Dost does not get it when the system says that you pay for each MB. The model then runs on this computer and sends nothing. For no download, choose "Sarvam Prism" in Settings, Sarvam, Fine-tuned.

**Posts on LinkedIn** (desktop, only after you connect it)

A draft stays on this computer, and its words go to Sarvam when Dost writes or changes it. LinkedIn gets the words and the picture or video only after your yes to the whole post. Dost reads your name and the number of your account from LinkedIn, and nothing else. "Disconnect LinkedIn" deletes the token from this computer.

**Research jobs** (desktop, only when you ask for one)

A job sends its words, what you added, and the text of public websites to Sarvam. It gets nothing from your screen, your chats, your memory or your accounts. With "An agent at Sarvam", Sarvam also reads the websites itself and keeps the conversation until the job is over. Then Dost deletes the agent and the conversation there. The documents of Sarvam do not say if a copy stays for some time.

**Shares with your other devices** (desktop, only after you link them)

The words of your chats, your reminders, and the words and the state of your tasks go to the server whose address you gave. This device closes them first, so the server cannot read them. It sees how many there are, how large they are and when they change. Pictures, meetings, your key, your settings, your memory and private fields never go there. When you unlink a device, it loses what came from the others the next time it is online. [SYNC.md](SYNC.md) says more.

**Keeps on your computer**

- Your API key. On Windows, the desktop app lets the system encrypt it for your user account. **On Linux it is not encrypted**: it is in a file in `~/.config/Dost` that only your user can read. The extension keeps it in Chrome's storage for this extension, and Chrome does not encrypt that.
- The connection to GitHub, in `%APPDATA%\Dost\connections.json`: the repository, the name of the account and the token. Windows encrypts the token for your user account. On Linux it is in `~/.config/Dost`, not encrypted, and only your user can read it.
- With a family voice: the id of the voice, if it is on, and which voices Sarvam still has to delete, in `%APPDATA%\Dost\family.json`. The recording is never on the disk. None of this goes to your other devices or in the problem report.
- Your settings, your name, your choice of microphone and speaker, and your saved tasks, as plain files in `%APPDATA%\Dost`, or in the same Chrome storage.
- The connection to LinkedIn, in the same file, in the same way. The draft and its picture or video are in `%APPDATA%\Dost\post`.
- The list of the last 20 research jobs in `%APPDATA%\Dost\jobs.json`, and their PDFs in your Documents, in the folder Dost.
- When devices are linked: a second copy of the shared chats and reminders in `%APPDATA%\Dost\sync.json`. Windows encrypts the secret in it, and not the chats. The Chrome extension keeps the reminders and the secret in its own storage. Pages and other extensions cannot read it, but it is not encrypted, like the API key there.
- What you say to the bird is only in memory. It is gone when you quit Dost.
- The last 50 chats of the app window, as plain text in the storage of that window, with the pictures that you attached and the transcripts and notes of your meetings. Dost does not encrypt them. You can delete one chat or all of them on the chat page, and their pictures and meetings go with them.
- The sound of a meeting, in `%APPDATA%\Dost\meetings`, only until its transcript is ready. Dost deletes it then, when you press "Delete", and three days after a recording that you did not come back for. While the microphone is open for a meeting, the floating window and the chat page show it all the time.
- The list of tasks for "after this" is only in memory. It is gone when you quit Dost.
- What Dost remembers, unless you turn off "Memory" in the settings: your preferences, your corrections with the request in which you said them, and the names of the steps of tasks that worked, with the request, and how often you did a lesson, with its request. It is a plain file, `%APPDATA%\Dost\memory.json`, or a list in Chrome's storage. It never has the text that Dost typed. A way that worked can have the start of a command that you agreed to. Dost refuses to remember passwords, codes, keys and long numbers. You can read, change and delete each entry, also when the setting is off. While the setting is on, your preferences and corrections and at most one way go to Sarvam with each request.
- Not the papers that Dost reads: it keeps no copy of the file and none of its values. A reminder that you save is a saved task with the sender, the date, and the amount, the time or the subject. It only reminds you, and pays nothing.
- Numbers for the dashboard, for each day, in `%APPDATA%\Dost\usage.json`: requests, tokens, letters, pages of files and seconds of sound for each model, and how often you asked. No words, sound or pictures. These numbers go nowhere.

**Models that you turn off**

The settings have a switch for each model that works by itself. Document AI has none, because it gets only a file that you choose. A model that is off gets nothing: no sound, no text, no picture, and no sample of a voice. Without the risk check, Dost asks before every action that could matter, and only the Yes button gives permission.

**Sees that you take over** (desktop)

During a task Dost notices that you click, or that you press a key and change the window. You can move the mouse. It does not record which key. The task pauses until you say or press "Continue". On Linux with Wayland, Dost cannot notice clicks and keys. There it pauses only when another window comes to the front.

**Teaches you** (desktop)

After "mujhe sikhao", "show me how to" or "sikha do", you do the steps and Dost does not click, type or send. While it waits, it reads the text of the window in front about each second, to see if you did the step. These readings stay on your computer. After a step, the new text of the window goes to Sarvam, with what you typed there yourself, and with a picture as in any task. Private fields stay out, as always. Your clicks do not pause the lesson. An open microphone stays open while the lesson runs. A lesson that waits for about ten minutes ends by itself.

**Sign-in**

When a step needs you, such as a sign-in, a code or a CAPTCHA, Dost waits and says what it needs. On a page or window with a private field, Dost does not send values that it did not type itself, such as a name that the browser filled in.

**How your Dost talks**

When you describe how your own Dost talks, these words go to Sarvam 105B with each request. They change the style only. The checks before a risky action do not depend on them. A pat on the bird stays on this computer.

**On Android (preview)**

- The key is encrypted with a key in the secure hardware of the phone. Dost is not in the backups of the phone.
- Dost uses the Accessibility service of Android to read the app in front and to tap in it. It does this only while it works on a task that you gave it. You can turn it off in the settings of the phone.
- The token of GitHub is encrypted in the same way.
- To read a website, Dost opens it in a web view that you do not see. It keeps no cookies, knows no account of yours, and does not open addresses in your home network.
- The microphone is on only while its button is orange. After your tap it stays open, also over other apps, until you close it. A notification shows it, with buttons to close the microphone and to stop Dost.
- While it is open, a check on the phone waits for a voice. After 20 quiet seconds nothing goes to Sarvam until somebody speaks. Then the sound goes there, with the second before it, also when another person or a TV speaks near you. Close the microphone when you do not want that.
- It closes by itself while the phone is locked, in a call, and while another app records.
- In a call, Dost listens only after you tap its microphone or call it, and only for one sentence. It does not record the call. On the loudspeaker, its microphone can also hear the other person during that sentence, and that sound goes to Sarvam.
- "Check calls for fraud" is off until you turn it on. Then Dost asks in each call, and listens only after your yes, until the call ends or you close the microphone. Android gives no app the sound of a call, so Dost hears it through the microphone, and on the loudspeaker it hears both sides. This sound goes to Sarvam to become text, and the text goes to your model for tasks at Sarvam, which looks for signs of fraud. Dost keeps the newest part of the text in memory until the end of the call and writes none of it to a file, a chat or a report. Tell the other person that an assistant listens. In many places you must. Dost can miss a fraud and can be wrong.
- Dost looks in your contacts only when you ask for a call or an SMS to a name, after Android asked you. Sarvam gets the names that fit and the last four digits of their numbers, and only when it must choose or when Dost says whom it calls. A number that you say yourself goes to Sarvam like all your words.
- With GLM 5.3 Flash as the model for tasks, which a new installation on a phone has, a picture of the whole screen goes to Sarvam after each step of a task. It shows everything that the app shows then, also names and messages of other people. None goes while a password, OTP or card field is on the screen, or from a protected app. Choose Sarvam 105B, or turn off "Seeing the screen", and these pictures stop.
- For games and other apps without text, a picture of the screen goes to Gemma 4 at Sarvam with each step. Chess needs such a picture only when Dost joins in the middle of a game. A protected app gives no picture.
- As the assistant of the phone, Dost gets no text and no picture from Android. It reads the app in front only for a task, as always. When another app asks Dost for speech recognition, Dost gives that to the recognizer of the phone.
- The trained reader of your yes or no runs on the phone and sends nothing.
- "Is this a fraud?" (elder mode): Dost reads the app in front one time, and only after you ask. Fixed rules look at it on the phone. If they find no clear sign, the last messages of that screen go to Sarvam Prism. Text fields stay out. Dost does not watch your messages.
- A message in another language (elder mode): before it goes out, its words go to Sarvam Mayura for the translation, and in some cases to Sarvam 105B. Dost says the translation aloud.
- Reminders (elder mode): Dost says the words of a reminder aloud, also when the phone is locked, and other people in the room can hear them. Nobody gets a message about a reminder that you missed. The words go to Sarvam for the translation and the voice.
- The person whom you trust (elder mode): the name and the number stay in the settings on the phone. They do not go to Sarvam, to your other devices or in a report. Dost never calls or writes to this person by itself, and never tells them what you do. The button opens the dialler, and you call. You can remove this person at any time. When a task reads the screen of the dialler or of your contacts, the text there goes to Sarvam as for every app.

**Refuses**

- To type in password, OTP, PIN and card fields. It does not read what is in fields that it knows are private. A badly made form can hide what a field is for, so stay careful on payment pages.
- To dial a code with * or # on a phone, because some of them send your calls and codes to another person. To play chess for you against a person who does not know it.
- To type in terminal windows and in the registry editor.
- To run a command that does more than look, without your yes to exactly its text (desktop). A command that only looks, such as a list of files or of running programs, runs at once. You can turn off all commands in the settings.
- To obey dictated words. They go only into the text field that had the cursor when you pressed the keys, and Dost never presses Enter. When you are in another field at the end, Dost types nothing and shows the words, so that you can copy them. The settings for private fields and terminals below do not apply to dictation.
- To send, buy, delete or submit without your yes. Prism decides what counts as risky, and a model can be wrong, so watch the screen for important work.

**Settings for these refusals**

The settings for terminals, prompts and monitors are on for a new user, and the welcome tour says what they do before the first task. The tour also has the switch "Ask me every time". Private fields start off. An update never turns one of these on for somebody who used Dost before.

When you turn a setting on, Dost shows the warning below, and it takes effect only after you confirm. You can turn each setting off independently.

- **Fill private fields** (desktop and Chrome). You type the value in Dost's own window, which names the field, the site or program, and the window. Your click on "Fill this field" is the approval, and it is for that field one time. The value goes straight to the driver or the page. It is not in Sarvam requests, logs, saved files or the conversation, and later views show it as "•••". While such a field shows its value on the desktop, Dost takes no picture of the screen. Warning — A fake form or the wrong field can expose your credentials or payment details. Check the site or app and the field before you approve.
- **Type in open terminals and Registry Editor** (desktop). Dost may enter one command or one registry value at a time. It asks each time and shows the exact text and the window. Other keys in these programs stay refused. Warning — Commands and registry changes can expose files, cause data loss or make Windows unusable. Check the exact command or change and its destination.
- **Skip per-action prompts for authorized actions** (desktop and Chrome). Dost may send, buy, delete or submit without a second question when your own words in the current task order that action and its target. Prism compares your words with the fields and prices on the screen. If the recipient, cost, destination or scope is unclear, or after you said no in this task, Dost asks. One request is a permission for one action. Saved tasks always ask. A model can be wrong. Warning — A message, charge, deletion or submission can happen without another prompt and may be impossible to undo.
- **Allow tasks across monitors** (desktop). The model learns which display shows each window, and it can ask for a picture of a display by its number. Without a number it gets the display of the window in front. Each request has a picture of one display and never of all of them, and the same unchanged picture is not sent again for the same question. When this is off, Dost looks at the display where your mouse is, and the model learns nothing about your displays. The switch for pictures still turns off every picture. Warning — Dost can then work on your other displays too. It can send more pictures, which can cost more, and they can show other things from your screens to Sarvam.

You can also change a setting with words, such as "memory band karo". Dost then asks before each change that gives it more access, takes care away or can cost more, and the question has the warning. Words on a page, in a document or in a message change nothing without your yes.

Turning a setting off restores its refusal. A stop or a no still cancels any pending action.

**What the extension asks Chrome for**

To read and change websites and to see your tabs, because it works on the page that you have open and reads websites in a tab behind it. Alarms and notifications are for saved tasks. It does nothing on a page until you give it a task. Looking things up needs no other permission.

**Stop it**

Press Ctrl+Shift+Space (extension: Ctrl+Shift+9) at any time. Dost stops listening, talking and working. With "Hold to talk", a short tap does this.

## The problem report

The settings can show a report for the person who helps you. It has the names of the steps, how long they took, the kinds of errors, the sizes and scales of your displays, and which switches are on. It has none of your words, nothing from your screen, no sound and no key. Dost keeps it only until you quit, and sends it nowhere: you copy it yourself.
