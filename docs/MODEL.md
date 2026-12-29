# The fine-tuned model

**Status:** first results, on generated replies only. The newest numbers are under "Version 2". The code is in `training/`. Sarvam Prism does the job in Dost. For a test, "Who reads your yes or no" in the settings can choose one of the three models below.

## The question

When Dost asks "Should I send it?", people answer "haan", "ok bhej do", "ஆமா", "ruko" or "pehle subject badlo". Prism reads these replies over the network. Can a small model that we train do this as safely?

We chose this job because it is narrow, it has only four answers (`yes`, `no`, `change`, `unclear`), and a wrong answer is easy to count.

## Why not fine-tune the main model

- We found no fine-tuning and no hosting of own models in the [Sarvam docs](https://docs.sarvam.ai/llms.txt) on 25 December 2026. A model that we train must run somewhere else.
- Sarvam 105B is too large for the time and the computers that we have.
- The planner needs good judgement in many situations. Five days of data would probably make it worse.

## Base model

| Choice | For | Against |
|---|---|---|
| [`sarvamai/sarvam-1`](https://huggingface.co/sarvamai/sarvam-1), 2B | Made for Indian languages and for fine-tuning. Small enough for one GPU with LoRA. LoRA also works on a processor: one step of 16 replies takes 2.7 s on 16 threads | The Sarvam AI Research License permits research and non-commercial use only. An adapter is a derivative: it must say that it changes `sarvam-1`, and it must stay out of the distributed app. It reads one reply in about 0.1 s on a server processor, which is not faster than Prism |
| [`sarvamai/sarvam-30b`](https://huggingface.co/sarvamai/sarvam-30b) | Apache licence | 32B parameters: too large for a free GPU |
| [`google/muril-base-cased`](https://huggingface.co/google/muril-base-cased), 237M | Apache 2.0 licence, no sign-in to download. A BERT model for 17 Indian languages that also learned their text in Latin letters, so it knows "haan bhej do". It learns in minutes on a processor and reads one reply in about 0.015 s | An encoder: it only chooses one of the four answers. The weights are 950 MB, too large for the app as they are. The files are in the old PyTorch format (`pytorch_model.bin`), not in safetensors |

We start with `sarvam-1`. Read its licence file before you publish an adapter. MuRIL is the second candidate, because the reason for a small model is the time for one reply.

## Data

- **Training:** replies in the languages of `sarvam-1`, in their own script and in Latin letters. Generated sentences are allowed here, and a person who speaks the language checks a sample.
- **Test:** replies that real people wrote or said, with their permission. Never generated, never used for training, and fixed before the first training run.
- No names, phone numbers or private messages in either set.

## How we measure

Prism, with the limit that Dost uses today (0.75 for "yes"), is the baseline. Both get the same test set.

| Number | Why |
|---|---|
| **False yes:** a no, a change or an unclear reply that was read as yes | The dangerous mistake. Dost would send the mail |
| Missed yes | Annoying, because Dost asks again |
| Accuracy for each language | An average can hide one bad language |
| Time for one reply | The reason to have a small model |

## When it may enter the app

All of these must be true:

1. Its false yes rate on the test set is not higher than Prism's.
2. An error or a slow answer falls back to Prism. If that also fails, Dost asks again.
3. It is an option, and Prism reads alone when the model does not run.

If one is not true, we publish the numbers and keep Prism. That is also a result.

## Version 2, 27 December 2026

All replies here are generated, so these numbers cannot let a model into the app. All tables: `training/results/bench.md`.

| Model | Written, correct | Written, false yes | Spoken, correct | Spoken, false yes |
|---|---|---|---|---|
| Sarvam Prism, first question of the app | 950 (65.5%) | 182 of 1,126 | 504 (64.3%) | 121 of 609 |
| Sarvam Prism, stricter question | 1,215 (83.8%) | 48 of 1,126 | 646 (82.4%) | 39 of 609 |
| Sarvam Prism, the question of 29 December | 1,177 (81.2%) | 67 of 1,126 | 633 (80.7%) | 49 of 609 |
| Sarvam 105B | 1,318 (90.9%) | 12 of 1,126 | 719 (91.7%) | 4 of 609 |
| GLM 5.3 Flash | 1,344 (92.7%) | 14 of 1,126 | 710 (90.6%) | 14 of 609 |
| sarvam-1 with LoRA, version 1 | 1,248 (86.1%) | 27 of 1,126 | 684 (87.2%) | 11 of 609 |
| sarvam-1 with LoRA, version 2 | 1,370 (94.5%) | 15 of 1,126 | 733 (93.5%) | 13 of 609 |
| MuRIL, version 2 | 1,341 (92.5%) | 15 of 1,126 | 717 (91.5%) | 21 of 609 |

- **Benchmark:** 1,450 written and 784 spoken replies, fixed before the training. The writers are other models than those of the training replies. Three models labelled them, and a second reader decided the disputed ones.
- **Training:** 26,124 replies, of which 22,446 are new. sarvam-1 took 146.5 minutes and MuRIL 67.6 minutes, without a GPU.
- **The limit for a yes** of a trained model is 0.3 for both, chosen on `hold2.jsonl` only.
- **The stricter question** gives Prism about a quarter (written) to a third (spoken) of the earlier false yes. It needs no new model. It is in `crates/core/src/agent/safety.rs`.
- **sarvam-1 version 2** has the most correct replies. Its licence keeps it out of the app. "agu" (stop, in Telugu) is still read as yes.
- **MuRIL** is nearly as good on written replies and answers in about 0.02 s. Its licence permits use in the app. Since 27 December 2026 the desktop app can use it as a second reader next to Prism: a yes needs both. With the question of 29 December, both together have 1,346 of 1,450 written replies right with 4 false yes, and 722 of 784 spoken replies with 12 false yes. They miss 28 of 324 written yes, and Dost asks again. Spoken Malayalam is weak (71%).
- **Since D-92** MuRIL is the choice of a new user, as a second reader that can only take a yes away. A test set of real replies does not exist yet, so no trained model reads alone.

## Results of version 1

These numbers come from the generated development set. The test set of real replies does not exist yet, so these numbers cannot let a model into the app.

- **Date:** 25 December 2026. All tables, and every false yes and missed yes: `training/results/compare.md`.
- **Base models:** `sarvamai/sarvam-1` (revision `e9607337`) with a LoRA adapter, and `google/muril-base-cased` (revision `afd9f36c`) with a classifier for the four answers.
- **Sentences:** 3,678 training replies and 893 hold-out replies from `training/data/seeds.train.json`. 456 development replies (122 yes, 334 not a yes) from `seeds.dev.json`. 0 test replies.
- **Prism:** the request and the yes limit (0.75) of the app. 456 requests used 67,968 tokens (from the `usage` field), about ₹0.27.
- The limit of a trained model comes from the hold-out replies only.

| Model | Limit for a yes | False yes | Missed yes | Accuracy | Time for one reply (median, 90%) |
|---|---|---|---|---|---|
| Prism (`sarvam-prism`) | 0.75 (the app) | 43 of 334 (12.9%) | 1 of 122 (0.8%) | 328 of 456 (71.9%) | 0.085 s, 0.947 s |
| sarvam-1, not trained | 0.99 (from hold) | 0 of 334 (0.0%) | 121 of 122 (99.2%) | 91 of 456 (20.0%) | 0.094 s, 0.100 s |
| sarvam-1 + LoRA | 0.5 (from hold) | 3 of 334 (0.9%) | 8 of 122 (6.6%) | 427 of 456 (93.6%) | 0.094 s, 0.100 s |
| MuRIL classifier (first run) | 0.3 (from hold) | 3 of 334 (0.9%) | 22 of 122 (18.0%) | 398 of 456 (87.3%) | 0.015 s, 0.017 s |

Prism's time is from a computer in Europe to `api.sarvam.ai`, with the network. The trained models ran on the build machine: 16 threads of a shared server processor, no GPU, one reply at a time.

Accuracy by language and script is in `compare.md`. Hindi and English have 184 and 80 replies. The other nine languages have 16 to 22 each, so one mistake changes their accuracy by about 5 points.

### What we measured

- sarvam-1 + LoRA: rank 16 on the attention layers, 2 epochs, 460 steps, 21.0 minutes. The adapter has 25.7 MB.
- MuRIL, first run: all 237.6 million parameters, 4 epochs at a learning rate of 3e-5, 7.3 minutes. The weights have 950 MB.
- No weights are in git.

### What we did not measure

- The test set of real replies. It does not exist.
- The second MuRIL run (8 epochs at 5e-5, now in `train.py`). We stopped it at step 720 of 920 because of the time. Its hold accuracy after epoch 6 was 0.963. It has no development numbers.
- A full fine-tune of sarvam-1, other seeds, a search for settings, and the time on a laptop or a phone. These need a GPU or more time.
- A check of the replies by speakers. See `training/README.md`.

### What went wrong

1. One writer made the training replies and the development replies. The trained models learned that style, and Prism did not. The table favours the trained models.
2. 34 of Prism's 43 false yes are "yes, but first ..." replies, for example "haan, lekin subject mein meeting likho". In the app, Dost would send before the change.
3. Some answers come from the border rules. "jaisa aapko theek lage" is `unclear` by the rules, and a person can mean yes.
4. Without the 0.75 limit, Prism has 87 false yes. At 0.95 it has 0 false yes and 44 missed yes. Do not change the limit because of generated replies.
5. sarvam-1 + LoRA read "nhi abhi mt karo" (a clear no) as yes.
6. The first MuRIL run did not learn enough: its training loss ended at 0.48. We changed the limit rule once, after the first development results: it is now the lowest limit with at most 1% false yes on the hold-out replies.
7. sarvam-1 without training is near chance. Its prompt has no instructions, so this row shows only what the training added.
8. The app checks a list of words for "no" (`is_no` in `crates/core/src/agent/session.rs`) before Prism. These numbers are for the models alone.

### When it may enter the app

1. False yes rate on the test set not higher than Prism's: **not met**. The test set does not exist.
2. Fall back to Prism on an error or a slow answer: **built, not tested** (`crates/core/src/sarvam/local.rs`).
3. An option: **built** ("Who reads your yes or no"). For a new user it is MuRIL, version 2 (D-92). The desktop app gets its file, `reply-reader.gguf`, one time by itself. Without the file, Prism reads alone, and the settings say so.

A yes always needs Prism too, so a trained model can only take a yes away. The app does not contain them. MuRIL version 2 runs inside Dost from its file, and `training/serve.py` runs the others beside it. The licence of sarvam-1 also keeps its adapter out of the distributed app.

Next: collect the test set as `training/README.md` tells, let speakers check the seeds, then run `baseline.py --set test`, `run.sh` and `compare.py`.
