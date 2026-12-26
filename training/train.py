"""Trains a small model to read a reply as yes, no, change or unclear, and writes its answers for hold, dev and test.

Two bases, see docs/MODEL.md: sarvam-1 with LoRA (the first choice) and MuRIL as a classifier with four answers (small and
fast). There is no GPU, so both run on the processor. Run it on the build machine, with no key and no token:
  OMP_NUM_THREADS=16 HF_HOME=$T/hf nice -n 19 python training/train.py --base muril --out $T/training-out/muril
Weights go to --out and never into git. The answers go to results/<name>.<set>.jsonl, the facts of the run to results/<name>.json.
For sarvam-1 it also writes the answers of the model before training (results/sarvam-1-before.*), to show what training adds.
"""
import argparse
import json
import os
import platform
import random
import statistics
import time
from pathlib import Path

import torch
from safetensors.torch import save_file
from transformers import AutoModelForCausalLM, AutoModelForSequenceClassification, AutoTokenizer

from prepare import ANSWERS, DATA, key, read

HERE = Path(__file__).resolve().parent
RESULTS = HERE / "results"
SEED = 2512
# The revision is fixed, so the same command trains the same model. Neither download needs a sign-in.
BASES = {
    "sarvam-1": {"name": "sarvamai/sarvam-1", "revision": "e9607337286ddf496d4a2562b194e489dcf3feea", "epochs": 2, "lr": 2e-4, "batch": 16},
    # 4 epochs at 3e-5 ended with a training loss of 0.48 and a hold accuracy that still rose, so MuRIL gets more.
    "muril": {"name": "google/muril-base-cased", "revision": "afd9f36c7923d54e97903922ff1b260d091d202f", "epochs": 8, "lr": 5e-5, "batch": 32},
}
PROMPT = "Question: {question}\nReply: {reply}\nAnswer:"
LORA = {"r": 16, "lora_alpha": 32, "lora_dropout": 0.05, "target_modules": ["q_proj", "k_proj", "v_proj", "o_proj"]}


def sarvam_1(base):
    """sarvam-1 reads the prompt. The answer is the next word: its four first tokens give the four probabilities."""
    from peft import LoraConfig, get_peft_model, get_peft_model_state_dict

    tok = AutoTokenizer.from_pretrained(base["name"], revision=base["revision"])
    tok.pad_token, tok.padding_side = tok.eos_token, "left"  # Left, so that the last place is the answer in every row.
    words = [tok(" " + answer, add_special_tokens=False).input_ids[0] for answer in ANSWERS]
    assert len(set(words)) == 4, "two answers start with the same token"
    model = AutoModelForCausalLM.from_pretrained(base["name"], revision=base["revision"], dtype=torch.bfloat16)
    model = get_peft_model(model, LoraConfig(**LORA))

    def logits(lines):
        batch = tok([PROMPT.format(**line) for line in lines], return_tensors="pt", padding=True)
        places = (batch.attention_mask.cumsum(-1) - 1).clamp(min=0)
        out = model(input_ids=batch.input_ids, attention_mask=batch.attention_mask, position_ids=places, logits_to_keep=1)
        return out.logits[:, -1, words].float()

    def save(out):
        # Only the adapter, in plain safetensors. lora.json says how to put it back on the base.
        save_file({k: v.contiguous() for k, v in get_peft_model_state_dict(model).items()}, out / "adapter.safetensors")
        (out / "lora.json").write_text(json.dumps({**base, **LORA, "prompt": PROMPT, "answers": ANSWERS}, indent=1))

    return model, logits, save


def muril(base):
    """MuRIL reads the reply and the question as a pair, and a new layer on top gives the four answers."""
    tok = AutoTokenizer.from_pretrained(base["name"], revision=base["revision"])
    model = AutoModelForSequenceClassification.from_pretrained(base["name"], revision=base["revision"], num_labels=4)

    def logits(lines):
        batch = tok([l["reply"] for l in lines], [l["question"] for l in lines], truncation="only_second", max_length=96, padding=True, return_tensors="pt")
        return model(**batch).logits

    def save(out):
        save_file({k: v.contiguous() for k, v in model.state_dict().items()}, out / "classifier.safetensors")
        (out / "classifier.json").write_text(json.dumps({**base, "answers": ANSWERS, "input": "reply, then question"}, indent=1))

    return model, logits, save


def predict(model, logits, lines, batch=32):
    model.eval()
    with torch.no_grad():
        return [p for i in range(0, len(lines), batch) for p in torch.softmax(logits(lines[i : i + batch]), -1).tolist()]


def write(name, part, lines, probabilities):
    rows = [{"id": key(l), "reply": l["reply"], "probabilities": {a: round(p, 5) for a, p in zip(ANSWERS, ps)}} for l, ps in zip(lines, probabilities)]
    (RESULTS / f"{name}.{part}.jsonl").write_text("".join(json.dumps(r, ensure_ascii=False) + "\n" for r in rows), encoding="utf-8")


def accuracy(lines, probabilities):
    return sum(ANSWERS[max(range(4), key=ps.__getitem__)] == l["answer"] for l, ps in zip(lines, probabilities)) / len(lines)


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--base", choices=BASES, required=True)
    parser.add_argument("--out", type=Path, help="folder for the weights (default: training/out/<base>)")
    parser.add_argument("--data", default="train", choices=["train", "train2"], help="train2: the replies of collect.py, with hold2 and the two benchmarks")
    parser.add_argument("--epochs", type=int, help="instead of the number in BASES")
    parser.add_argument("--rank", type=int, default=LORA["r"], help="rank of LoRA")
    parser.add_argument("--threads", type=int, default=16)
    parser.add_argument("--max-steps", type=int, default=0, help="stop after this many steps, to measure the time (0: all)")
    args = parser.parse_args()
    assert accuracy([{"answer": "no"}, {"answer": "yes"}], [[0.1, 0.7, 0.1, 0.1], [0.2, 0.3, 0.4, 0.1]]) == 0.5
    torch.set_num_threads(args.threads)
    torch.manual_seed(SEED)
    rng = random.Random(SEED)
    second = args.data == "train2"
    name = args.base + ("-v2" if second else "")
    LORA.update(r=args.rank, lora_alpha=2 * args.rank)
    base, out = BASES[args.base] | ({"epochs": args.epochs} if args.epochs else {}), args.out or HERE / "out" / name
    out.mkdir(parents=True, exist_ok=True)
    RESULTS.mkdir(exist_ok=True)
    say = lambda text: print(time.strftime("%H:%M:%S"), text, flush=True)

    train = read(DATA / f"{args.data}.jsonl")
    sets = {part: read(DATA / f"{part}.jsonl") for part in (["hold2", "dev", "bench", "bench-spoken"] if second else ["hold", "dev"])}
    hold = "hold2" if second else "hold"
    if (DATA / "test.jsonl").exists():
        sets["test"] = read(DATA / "test.jsonl", source="person")
    model, logits, save = (sarvam_1 if args.base == "sarvam-1" else muril)(base)
    say(f"{args.base}: {len(train)} training replies, {sum(p.numel() for p in model.parameters() if p.requires_grad):,} trainable parameters")

    if args.base == "sarvam-1" and not second and not args.max_steps:
        for part, lines in sets.items():
            probabilities = predict(model, logits, lines)
            write("sarvam-1-before", part, lines, probabilities)
            say(f"before training, {part}: accuracy {accuracy(lines, probabilities):.3f}")

    steps = base["epochs"] * -(-len(train) // base["batch"])
    optimizer = torch.optim.AdamW([p for p in model.parameters() if p.requires_grad], lr=base["lr"], weight_decay=0.01)
    warm = max(1, steps // 20)
    schedule = torch.optim.lr_scheduler.LambdaLR(optimizer, lambda s: min((s + 1) / warm, (steps - s) / (steps - warm)))
    labels = {answer: i for i, answer in enumerate(ANSWERS)}
    step, start, losses = 0, time.time(), []
    for epoch in range(base["epochs"]):
        order = rng.sample(train, len(train))
        model.train()
        for i in range(0, len(order), base["batch"]):
            lines = order[i : i + base["batch"]]
            loss = torch.nn.functional.cross_entropy(logits(lines), torch.tensor([labels[l["answer"]] for l in lines]))
            loss.backward()
            optimizer.step()
            schedule.step()
            optimizer.zero_grad()
            step, losses = step + 1, losses + [loss.item()]
            if step % 20 == 0 or step == args.max_steps:
                say(f"epoch {epoch + 1} step {step}/{steps} loss {statistics.mean(losses[-20:]):.4f} {(time.time() - start) / step:.2f} s a step")
            if step == args.max_steps:
                return say(f"stopped after {step} steps: a full run of {steps} steps takes about {steps * (time.time() - start) / step / 60:.0f} minutes")
        say(f"epoch {epoch + 1}: hold accuracy {accuracy(sets[hold], predict(model, logits, sets[hold])):.3f}")
        save(out)  # A stop in a long run then loses one epoch at most.
    seconds = time.time() - start

    for part, lines in sets.items():
        probabilities = predict(model, logits, lines)
        write(name, part, lines, probabilities)
        say(f"{part}: accuracy {accuracy(lines, probabilities):.3f}")

    # Time for one reply: one at a time, as the app would ask, after three to warm up.
    sample = rng.sample(sets["dev"], 53)
    model.eval()
    times = []
    with torch.no_grad():
        for line in sample:
            begin = time.perf_counter()
            logits([line])
            times.append(time.perf_counter() - begin)
    times = sorted(times[3:])
    facts = {"base": base["name"], "revision": base["revision"], "training replies": len(train), "epochs": base["epochs"], "steps": steps,
             "batch": base["batch"], "learning rate": base["lr"], "training minutes": round(seconds / 60, 1), "threads": args.threads,
             "reply seconds median": round(statistics.median(times), 4), "reply seconds p90": round(times[int(0.9 * len(times))], 4),
             "where": f"the build machine: {args.threads} threads of a {os.cpu_count()}-core {platform.machine()} server processor, shared, no GPU",
             "torch": torch.__version__, "lora": LORA if args.base == "sarvam-1" else None,
             "weights": {f.name: f.stat().st_size for f in out.iterdir() if f.suffix == ".safetensors"}}
    (RESULTS / f"{name}.json").write_text(json.dumps(facts, indent=1) + "\n")
    say(json.dumps(facts))


if __name__ == "__main__":
    main()
