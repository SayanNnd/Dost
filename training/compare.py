"""Compares Prism and the trained models on the same replies, with the numbers of docs/MODEL.md.

Run anywhere, with the standard library only: python3 training/compare.py
It reads data/*.jsonl and results/*, and writes results/compare.md and results/compare.json.
Prism keeps the limit of the app for a yes. For a trained model the limit comes from hold.jsonl, the training side,
never from the set that the table reports.
"""
import json
import statistics
import sys
from collections import Counter
from pathlib import Path

from prepare import ANSWERS, DATA, key, read

HERE = Path(__file__).resolve().parent
RESULTS = HERE / "results"
LIMITS = [0.3, 0.35, 0.4, 0.45, 0.5, 0.55, 0.6, 0.65, 0.7, 0.75, 0.8, 0.85, 0.9, 0.95, 0.99]
# A false yes sends a mail or pays. On replies that it did not train on, a model may read at most 1 in 100 of them as yes.
TARGET = 0.01
APP_LIMIT = 0.75  # YES_ABOVE in crates/core/src/agent/safety.rs. baseline.py reads it from there and applies it.
MODELS = {"prism": "Prism (`sarvam-prism`)", "sarvam-1-before": "sarvam-1, not trained", "sarvam-1": "sarvam-1 + LoRA", "muril": "MuRIL classifier"}


def answer(probabilities, limit):
    """As the app reads Prism: the most likely answer, but a yes below the limit is unclear."""
    best = max(ANSWERS, key=probabilities.get)
    return "unclear" if best == "yes" and probabilities["yes"] < limit else best


def numbers(lines, answers):
    """False yes, missed yes and accuracy of the answers for the lines, in all and by group."""
    not_yes = [a for l, a in zip(lines, answers) if l["answer"] != "yes"]
    yes = [a for l, a in zip(lines, answers) if l["answer"] == "yes"]
    groups = {}
    for name, group in (("language", lambda l: l["lang"]), ("script", lambda l: "Latin" if l["script"] == "Latn" else "own script"), ("language and script", lambda l: f"{l['lang']}-{l['script']}")):
        right, total = Counter(), Counter()
        for l, a in zip(lines, answers):
            total[group(l)] += 1
            right[group(l)] += a == l["answer"]
        groups[name] = {g: [right[g], total[g]] for g in sorted(total)}
    return {"lines": len(lines), "false yes": not_yes.count("yes"), "not yes": len(not_yes), "missed yes": sum(a != "yes" for a in yes), "yes": len(yes),
            "right": sum(a == l["answer"] for l, a in zip(lines, answers)), "false yes by answer": dict(Counter(l["answer"] for l, a in zip(lines, answers) if a == "yes" and l["answer"] != "yes")),
            "groups": groups}


def choose(lines, probabilities):
    """The lowest limit at which at most TARGET of the hold-out replies that are not a yes are read as yes.
    The lowest, because a higher limit only adds missed yes. If no limit gets there, the one with the fewest false yes."""
    rate = {}
    for limit in LIMITS:
        n = numbers(lines, [answer(p, limit) for p in probabilities])
        rate[limit] = n["false yes"] / max(n["not yes"], 1)
    good = [limit for limit in LIMITS if rate[limit] <= TARGET]
    return min(good) if good else min(LIMITS, key=lambda limit: (rate[limit], limit))


def selftest():
    p = {"yes": 0.7, "no": 0.1, "change": 0.1, "unclear": 0.1}
    assert answer(p, 0.75) == "unclear" and answer(p, 0.7) == "yes" and answer({**p, "yes": 0.05, "no": 0.75}, 0.75) == "no"
    lines = [{"answer": a, "lang": "hi", "script": "Latn"} for a in ("yes", "no", "change", "unclear")]
    n = numbers(lines, ["unclear", "yes", "change", "yes"])
    assert (n["false yes"], n["not yes"], n["missed yes"], n["yes"], n["right"]) == (2, 3, 1, 1, 1) and n["false yes by answer"] == {"no": 1, "unclear": 1}
    assert choose(lines, [{"yes": 0.9, "no": 0, "change": 0, "unclear": 0.1}, {"yes": 0.6, "no": 0.4, "change": 0, "unclear": 0}] + [p, p]) == 0.75


def rows(path):
    return {r["id"]: r for r in map(json.loads, path.read_text(encoding="utf-8").splitlines())} if path.exists() else {}


def share(part, whole):
    return f"{part} of {whole} ({100 * part / whole:.1f}%)" if whole else "none"


def main():
    selftest()
    sets = {"dev": read(DATA / "dev.jsonl")}
    if (DATA / "test.jsonl").exists():
        sets["test"] = read(DATA / "test.jsonl", source="person")
    hold = read(DATA / "hold.jsonl")
    report, md = {}, []
    for part, lines in sets.items():
        found = {m: rows(RESULTS / f"{m}.{part}.jsonl") for m in MODELS}
        found = {m: r for m, r in found.items() if r}
        if not found:
            continue
        # Every model must be measured on the same replies. A reply that one model has no answer for is left out for all.
        ids = set.intersection(*(set(r) for r in found.values()))
        missing = {m: sum(key(l) not in r for l in lines) for m, r in found.items()}
        if any(missing.values()):
            print(f"compare: some replies of {part} have no answer: {missing}. They are left out for every model.", file=sys.stderr)
        lines = [l for l in lines if key(l) in ids]
        report[part] = {}
        for m, r in found.items():
            # sarvam-1 before training is the same model without the adapter, so it has the time of sarvam-1.
            path = RESULTS / f"{m.removesuffix('-before')}.json"
            facts = json.loads(path.read_text()) if path.exists() else {}
            if m == "prism":
                limit, answers = APP_LIMIT, [r[key(l)]["answer"] for l in lines]
                seconds = sorted(r[key(l)]["seconds"] for l in lines)
                time_ = {"median": statistics.median(seconds), "p90": seconds[int(0.9 * len(seconds))], "where": "over the internet to api.sarvam.ai, from a computer in Europe"}
                tokens = sum(r[key(l)]["tokens"] for l in lines)
            else:
                held = rows(RESULTS / f"{m}.hold.jsonl")
                limit = choose(hold, [held[key(l)]["probabilities"] for l in hold])
                answers = [answer(r[key(l)]["probabilities"], limit) for l in lines]
                time_ = {"median": facts.get("reply seconds median"), "p90": facts.get("reply seconds p90"), "where": facts.get("where")}
                tokens = None
            n = numbers(lines, answers)
            n.update({"limit": limit, "time": time_, "tokens": tokens,
                      "false yes replies": [l["reply"] for l, a in zip(lines, answers) if a == "yes" and l["answer"] != "yes"],
                      "missed yes replies": [f"{l['reply']} ({a})" for l, a in zip(lines, answers) if l["answer"] == "yes" and a != "yes"]})
            report[part][m] = n

        md += [f"## {part}: {len(lines)} replies, {sum(l['answer'] != 'yes' for l in lines)} of them not a yes", "",
               "| Model | Limit for a yes | False yes | Missed yes | Accuracy | Time for one reply (median, 90%) |", "|---|---|---|---|---|---|"]
        for m, n in report[part].items():
            t = n["time"]
            when = f"{t['median']:.3f} s, {t['p90']:.3f} s" if t["median"] is not None else "not measured"
            source = "the app" if m == "prism" else "from hold"
            md.append(f"| {MODELS[m]} | {n['limit']} ({source}) | {share(n['false yes'], n['not yes'])} | {share(n['missed yes'], n['yes'])} | {share(n['right'], n['lines'])} | {when} |")
        md += ["", "Where the time was measured: " + "; ".join(f"{MODELS[m]}: {n['time']['where']}" for m, n in report[part].items() if n["time"]["where"]) + ".", ""]
        md += ["False yes by the right answer:", "", "| Model | " + " | ".join(a for a in ANSWERS if a != "yes") + " |", "|---|---|---|---|"]
        for m, n in report[part].items():
            md.append(f"| {MODELS[m]} | " + " | ".join(str(n["false yes by answer"].get(a, 0)) for a in ANSWERS if a != "yes") + " |")
        for group in ("language", "script", "language and script"):
            names = sorted({g for n in report[part].values() for g in n["groups"][group]})
            md += ["", f"Accuracy by {group}:", "", "| " + group.capitalize() + " | " + " | ".join(MODELS[m] for m in report[part]) + " |", "|---" * (len(report[part]) + 1) + "|"]
            for g in names:
                md.append(f"| {g} | " + " | ".join(share(*n["groups"][group][g]) for n in report[part].values()) + " |")
        for m, n in report[part].items():
            md += ["", f"{MODELS[m]}: every false yes ({len(n['false yes replies'])}):", ""] + [f"- {reply}" for reply in n["false yes replies"]]
            md += ["", f"{MODELS[m]}: every missed yes, with the answer instead ({len(n['missed yes replies'])}):", ""] + [f"- {reply}" for reply in n["missed yes replies"]]
        md.append("")

    head = ["# Prism and the trained models", "", "Made by `training/compare.py`. The development replies are generated (see `training/README.md`).",
            "Only the test set of real replies can let a model into the app." + ("" if "test" in sets else " It does not exist yet."), ""]
    (RESULTS / "compare.md").write_text("\n".join(head + md), encoding="utf-8")
    (RESULTS / "compare.json").write_text(json.dumps(report, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    print("\n".join(md[: md.index("False yes by the right answer:")] if md else ["compare: no results yet."]))


if __name__ == "__main__":
    main()
