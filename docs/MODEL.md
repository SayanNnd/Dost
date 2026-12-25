# The fine-tuned model

**Status:** in work. The code will be in `training/`. Dost does not need this model: Sarvam Prism does the job today.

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
| [`sarvamai/sarvam-1`](https://huggingface.co/sarvamai/sarvam-1), 2B | Made for Indian languages and for fine-tuning. Small enough for one GPU with LoRA | The licence is non-commercial. The weights must stay out of the MIT-licensed app |
| [`sarvamai/sarvam-30b`](https://huggingface.co/sarvamai/sarvam-30b) | Apache licence | 32B parameters: too large for a free GPU |

We start with `sarvam-1`. Read its licence file before you publish an adapter.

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
3. It is an option that is off by default.

If one is not true, we publish the numbers and keep Prism. That is also a result.

## Results

None yet. Put here: date, base model, number of training and test sentences, the table above for both models, and what went wrong.
