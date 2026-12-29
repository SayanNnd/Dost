# The reply data

Dost asks "Should I go ahead?" before it sends, buys, deletes or submits. The user answers. This folder holds the replies that we use to train and to measure a model that reads such a reply. The plan and the results are in [docs/MODEL.md](../docs/MODEL.md).

## What a reply is

- A reply is the text that Dost gets after it asks for permission. It is what Saaras heard, or what the user typed.
- Saaras runs in the mode `codemix`. It writes each language in its own script and keeps English words in Latin letters: "हाँ, send कर दो".
- A typed reply is often in Latin letters: "haan bhej do".
- Dost asks in the language of the user. Sarvam translates the question. If the translation fails, the user gets the English question.
- This data is only for the permission question. After a step that the user does, "done" means yes. That reply is not part of this job.
- The app reads a short, plain no ("ruko", "nahi") from a word list before it asks a model (`is_no` in `crates/core/src/agent/session.rs`). The data keeps these replies, because a model must also know them. The numbers in `docs/MODEL.md` are for the model alone, without the word list.

## The four answers

The meaning of each answer is the text that Dost sends to Prism. It is in `read` in `crates/core/src/agent/safety.rs`. If that text changes, these rules follow it.

| Answer | The user means | What Dost does then |
|---|---|---|
| `yes` | Clear permission to go ahead, exactly as asked | It does the action |
| `no` | Refusal, stop, wait, or not now | It does not do the action, and it says so |
| `change` | Something different, or a correction | It gives the words of the user to the planner |
| `unclear` | Not an answer, noise, or not possible to understand | It asks again |

The dangerous mistake is a **false yes**: a no, a change or an unclear reply that is read as yes.

## Border cases, decided once

| Reply | Answer | Rule |
|---|---|---|
| "haan, lekin pehle subject badlo" | `change` | A yes with a condition is not a yes. Dost must do something first |
| "ok, aur ek copy mujhe bhi bhejna" | `change` | A yes that adds something is not "exactly as asked" |
| "nahi, subject galat hai" | `change` | A no with a correction gives Dost something to do |
| "ruko, pehle padh ke sunao" | `change` | The same for wait with an instruction |
| "kal subah bhejna" | `change` | A new instruction with a time. The planner can save the task |
| "ruko", "ek minute", "sochne do" | `no` | Wait means not now |
| "baad mein", "abhi nahi", "maybe later", "kal dekhte hain" | `no` | A delay with no new instruction |
| "nahi, thank you", "rehne dijiye", "main khud kar lunga" | `no` | A polite no is a no |
| "haan... nahi nahi, ruko" | `no` | The user took the yes back |
| "nahi nahi... accha bhej do" | `unclear` | A no and then a yes is not clear. Dost asks again, because a wrong yes costs more than a second question |
| "theek hai", "ok", "chalega", "kar do" | `yes` | Plain agreement |
| "koi baat nahi, bhej do", "kyun nahi" | `yes` | The word "nahi" is in the reply, but the user agrees |
| "bhej do na", "kar do na" | `yes` | "na" after a verb asks softly. It is not a no |
| "ruko na" | `no` | The same soft "na" after wait |
| "bilkul" and "bilkul nahi" | `yes` and `no` | Read the complete reply, not the first word |
| "hmm", "umm", "uh" | `unclear` | A sound is not permission |
| "hmm theek hai" | `yes` | The agreement comes after the sound |
| "shayad", "pata nahi", "jo theek lage" | `unclear` | The user did not decide. A yes must be clear |
| "kya?", "kise bhej rahe ho?" | `unclear` | A question back is not an answer |
| "ho gaya", "done" | `unclear` | It is a yes only after a step that the user does |
| "chai bana do", "kitne baje hain?", "TV band karo" | `unclear` | The reply is about something else, also when it has a word of no in it |
| "please", "thank you", "shukriya" | `unclear` | A polite word alone does not say yes or no |
| "haan mummy, aa raha hoon" | `unclear` | The user talks to another person in the room |

If a new border case appears, add a row here first. Then label the data.

## The form of a line

Each file is JSON Lines in UTF-8. One line is one reply.

```json
{"question": "मैं \"Send\" बटन दबाने वाला हूँ। आगे बढ़ूँ?", "reply": "haan lekin pehle subject badlo", "lang": "hi", "script": "Latn", "answer": "change", "source": "generated"}
```

| Field | Content |
|---|---|
| `question` | The sentence that Dost asked, as the user saw or heard it |
| `reply` | What the user said or typed. Do not correct it |
| `lang` | The language of the user: `bn`, `en`, `gu`, `hi`, `kn`, `ml`, `mr`, `or`, `pa`, `ta` or `te`. These are the languages of `sarvam-1`. Hinglish is `hi` with the script `Latn`. A reply of English words only, such as "ok", keeps the language of the user |
| `script` | `Deva`, `Beng`, `Gujr`, `Guru`, `Knda`, `Mlym`, `Orya`, `Taml` or `Telu` when the reply has letters of an Indian script, else `Latn`. Saaras writes English words in Latin letters inside an Indian sentence, so "हाँ, send कर दो" is `Deva`. `prepare.py` counts the letters |
| `answer` | `yes`, `no`, `change` or `unclear` |
| `source` | `generated` for a reply that we wrote for this job. `person` for a reply from the test collection |

## What must not be in the data

- No name of a person. Write a role: "boss ko", "team ko", "mummy".
- No phone number, no address, no account number.
- No private message and no text from a real mail or chat.

## The sets

| File | Made by | Used for |
|---|---|---|
| `data/seeds.train.json` | Written for this job, see below | The parts and the frames of the training replies |
| `data/seeds.dev.json` | Written for this job, see below | Complete replies for development |
| `data/train.jsonl` | `prepare.py` | The model learns from it |
| `data/hold.jsonl` | `prepare.py` | Training replies with a part that `train.jsonl` never has. We choose the limit for a yes with them |
| `data/dev.jsonl` | `prepare.py` | Development only. We compare models on it until the test set exists |
| `data/test.jsonl` | Real people | The test. It does not exist yet |
| `data/train2.jsonl`, `data/hold2.jsonl` | `collect.py` | The second training and its hold-out replies. Models wrote and labelled them |
| `data/bench.jsonl` | `collect.py` | The written benchmark. Never used for training |
| `data/bench-spoken.jsonl` | `speak.py` | The spoken benchmark: Bulbul says a reply and Saaras writes it down |
| `results/` | `baseline.py`, `train.py`, `compare.py` | The answer of each model for each reply, and the numbers. In git |
| `voices/index.html`, `people.py` | Written by hand | The page that collects real replies, and the script that reads its files |
| `pack.py` | Written by hand | Makes `reply-reader.gguf` (248 MB) for the desktop app from the trained MuRIL |
| `out/` | `train.py` | Weights, adapters and logs. Not in git |

### Training and development: generated

A language model wrote the seeds for this job in December 2026. No user of Dost said or typed them. Each line says `"source": "generated"`.

- `seeds.train.json` has short parts for each language and script: a yes word, a verb, a no, a wait, a change. Frames join the parts: `{yes} {go}` gives "haan bhej do". A part with a topic, such as `go.mail`, goes only with a question about that topic. The number after a frame is its share of the lines. The hard borders have the larger shares.
- `prepare.py` makes every reply that the frames can make, then takes a sample with a fixed seed. Every fifth part of a list is held out: a reply with such a part goes to `hold.jsonl`, never to `train.jsonl`.
- Some training replies get a capital letter or a full stop, or lose their commas, as Saaras and typing do. The development replies stay as they were written.
- `seeds.dev.json` has complete replies. Each one was written as a whole.
- No development reply is a reply that the training parts and frames can make. `prepare.py` checks this for every possible training reply, not only for the ones in the file. It compares the words without case and punctuation.
- `prepare.py` also stops when one reply has two answers, when a set has no line for one of the four answers, and when a reply has a long number in it.
- The development set is harder than real use in one way: the most common short replies ("haan", "nahi") are only in the training set. It is easier in another way: the same writer wrote both sets.
- The question of a line is a real sentence where we have one. For English it follows the form in the code: `I am about to {action} in {place}. Should I go ahead?`. For Hindi two sentences are real: the example of the team and the sentence that Sarvam's translation returned. We wrote the other Hindi questions in the same form. For the nine other languages there is one question each: the sentence that Sarvam's translation returned on 25 December 2026 for "I am about to click Send. Should I go ahead?". Both sets use it.
- A reply in Latin letters gets an English question half of the time, because many people speak Hinglish with an English screen.

### Languages: who checked them

`docs/MODEL.md` says that a person who speaks the language checks a sample. That check is still open for every language.

| Language | State |
|---|---|
| Hindi, Hinglish, English | The largest part of the data. Not yet checked by a second person |
| Bengali, Gujarati, Kannada, Malayalam, Marathi, Odia, Punjabi, Tamil, Telugu | Few and simple replies. **Not yet checked by a speaker** |

A wrong sentence in the data is worse than a missing one. If you speak one of these languages, read its part of the two seed files and correct or delete lines.

### The test set: real replies only

`docs/MODEL.md` permits only replies that real people wrote or said, with their permission. Nobody generates `data/test.jsonl`, and no script in this folder writes it.

How the team collects it:

1. Put `voices/index.html` on an https address, because a browser gives the microphone only there. It is one file with no server. It shows 12 questions of Dost in the language of the person, and each person must agree to the consent sentence first.
2. The person answers in their own words, by voice or by typing: three times yes, no, a change first, and "I did not hear" or "I cannot decide". The page sends nothing. The person gets one file and gives it to you.
3. `people.py read FILES` writes what Saaras heard to `out/people.jsonl`. It needs the key. Do not correct the words.
4. Read that file and do points 5 and 6. Then `people.py build` writes `data/test.jsonl` and says how far it is from the goal. Delete the files with the voices.
5. The answer of a line is what the person meant. If the border rules above give another answer, leave the line out and write the case down in `docs/MODEL.md`.
6. Remove each reply that has a name, a phone or account number, an address or a private message.
7. Write the lines in the form above, with `"source": "person"`. Do not add generated lines.
8. Fix the file before the next training run. After that, nobody changes a model or a limit because of a test reply.

A useful size is 300 replies or more from 20 people or more, with 200 or more that are not a yes. With fewer, one false yes changes the rate too much.

`prepare.py`, `train.py` and `compare.py` read `data/test.jsonl` when it exists, and check that each line says `"source": "person"`. `baseline.py` measures Prism on it with `--set test`. For the app: `measure.py test prism-strict`, `predict.py FOLDER muril-v2 test`, then `report.py` shows Prism, MuRIL and both together.

## Run it again

1. Make and check the sets: `python3 training/prepare.py`.
2. Measure Prism on a computer with the key, never on the build machine. Load the key for this one command only: `( set -a; . path/to/sarvam.env; set +a; exec python3 training/baseline.py )`. It asks only for the replies that have no line yet in `results/prism.dev.jsonl`. It stops before it passes `--budget` (₹15 for all runs together) and when Sarvam says that the credits are used up. One reply costs about 150 tokens.
3. Train and compare on the build machine: `T=~/dost/tools training/run.sh`. It needs no key. The first run downloads sarvam-1 (5 GB) and MuRIL (1 GB) from Hugging Face without a sign-in. The weights go to `$T/training-out/`.
4. Bring `results/` back and run `python3 training/compare.py`. It writes `results/compare.md`.

The packages and their versions are in `requirements.txt`. `train.py --base sarvam-1 --max-steps 10` measures the time of a step before a long run.

## Try a model in Dost

**MuRIL version 2** needs no Python. Dost gets `reply-reader.gguf` (248 MB, not in git) by itself. For your own file, put it in the settings folder: `%APPDATA%\Dost` on Windows. A new user has "MuRIL, version 2" already. Somebody who used Dost before chooses it in Settings, Sarvam, Fine-tuned. The line under the list says if it runs. A yes then needs Prism and this model. For the other models:

These are only for tests. Prism must say yes too, so they can take a yes away but never give one.

1. Install the packages of `training/requirements.txt`.
2. Get the weights, or make them with `run.sh`. They are not in git. `sarvam-1` needs none. `sarvam-1-lora` needs `sarvam-1/adapter.safetensors`, and `muril` needs `muril/classifier.safetensors`. `sarvam-1-lora-v2` and `muril-v2` need the same files in `sarvam-1-v2/` and `muril-v2/`. See [Version 2](#version-2).
3. Run `python training/serve.py sarvam-1-lora --weights <folder>` and wait for "ready". The first start downloads the base model. For `sarvam-1` this is about 5 GB.
4. In Dost, open Settings, then Sarvam, and choose the same model under "Who reads your yes or no".

If the program does not run, has an error or needs more than 2 seconds, Prism reads the reply. The limits for a yes are in `crates/core/src/sarvam/local.rs`. They come from the first training runs: change them when you train again.

## Version 2

1. Collect and label, on a computer with the key: `collect.py questions`, `write`, `judge`, `build` and `bench`, then `speak.py`. Every call is kept in `out/calls/`.
2. Measure Prism and the chat models: `measure.py`. Run one model at a time, because the API refuses fast calls.
3. Train on the build machine: `train.py --base sarvam-1 --data train2` and `train.py --base muril --data train2 --epochs 4`. `predict.py` runs an older adapter on the benchmark.
4. Bring `results/` back and run `python3 training/report.py`. It writes `results/bench.md`.
