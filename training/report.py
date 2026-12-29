"""Compares every model on the two benchmarks and writes results/bench.md. Standard library only: python3 training/report.py

Prism keeps the limit of the app for a yes. A trained model gets its limit from its own hold-out replies. A chat model has no limit.
"""
import json
import statistics
from collections import defaultdict

from compare import APP_LIMIT, RESULTS, answer, choose, numbers, rows, share
from prepare import DATA, key, read

MODELS = {
    "prism": "Prism, the first question of the app", "prism-strict": "Prism, the stricter question", "prism-now": "Prism, the question of 29 December", "sarvam-105b": "Sarvam 105B", "glm5.3-flash": "GLM 5.3 Flash",
    "sarvam-1": "sarvam-1 + LoRA, version 1", "sarvam-1-v2": "sarvam-1 + LoRA, version 2", "muril-v2": "MuRIL, version 2",
}
TRAINED = {"sarvam-1": "hold", "sarvam-1-v2": "hold2", "muril-v2": "hold2"}


def limit_of(model):
    if model in TRAINED:
        lines, held = read(DATA / f"{TRAINED[model]}.jsonl"), rows(RESULTS / f"{model}.{TRAINED[model]}.jsonl")
        return choose(lines, [held[key(l)]["probabilities"] for l in lines])
    return APP_LIMIT if model.startswith("prism") else 0


def agree(prism, second):
    """As `agree` in crates/core/src/agent/safety.rs."""
    return "unclear" if second == "yes" != prism else second


def main():
    assert [agree(*p) for p in (("yes", "yes"), ("no", "yes"), ("yes", "no"), ("no", "change"))] == ["yes", "unclear", "no", "change"]
    md = ["# The benchmark of replies", "", "Made by `training/report.py`. Models wrote the replies, three models labelled them, and a second reader decided the disputed ones. No real user said them.", ""]
    for name, title in (("dev", "The older development replies"), ("bench", "Written replies"), ("bench-spoken", "Spoken replies, as Saaras heard them"), ("test", "Replies of real people")):
        if not (DATA / f"{name}.jsonl").exists():
            continue
        lines = read(DATA / f"{name}.jsonl", source="person" if name == "test" else "generated")
        table, by = [], defaultdict(dict)
        found = {}
        for model, label in MODELS.items():
            got = rows(RESULTS / f"{model}.{name}.jsonl")
            if sum(key(l) in got for l in lines) < len(lines):
                print(f"{model} has {len(got)} of {len(lines)} answers for {name}: left out")
                continue
            limit = limit_of(model)
            found[model] = [answer(got[key(l)]["probabilities"], limit) for l in lines]
            n = numbers(lines, found[model])
            times = [got[key(l)]["seconds"] for l in lines if "seconds" in got[key(l)]]
            facts = RESULTS / f"{model}.json"
            seconds = statistics.median(times) if times else json.loads(facts.read_text())["reply seconds median"]
            table.append(f"| {label} | {limit or '-'} | {share(n['right'], n['lines'])} | {share(n['false yes'], n['not yes'])} | {share(n['missed yes'], n['yes'])} | {seconds:.2f} s |")
            for lang, (right, total) in n["groups"]["language"].items():
                by[lang][label] = f"{100 * right / total:.0f}%"
        for second in ("sarvam-1-v2", "muril-v2"):
            if not {"prism-now", second} <= found.keys():
                continue
            n = numbers(lines, [agree(*pair) for pair in zip(found["prism-now"], found[second])])
            name = "**The app: a yes needs Prism and MuRIL**" if second == "muril-v2" else "A yes needs Prism and sarvam-1 + LoRA, version 2"
            table.append(f"| {name} | - | {share(n['right'], n['lines'])} | {share(n['false yes'], n['not yes'])} | {share(n['missed yes'], n['yes'])} | - |")
        md += [f"## {title}: {len(lines)}", "", "| Model | Limit for a yes | Right | False yes | Missed yes | Time for one reply |", "|---|---|---|---|---|---|", *table, ""]
        labels = list(next(iter(by.values()), {}))
        md += ["Right, by language:", "", "| Language | " + " | ".join(labels) + " |", "|---" * (len(labels) + 1) + "|", *(f"| {lang} | " + " | ".join(by[lang][l] for l in labels) + " |" for lang in sorted(by)), ""]
    (RESULTS / "bench.md").write_text("\n".join(md))
    print("\n".join(l for l in md if l.startswith(("##", "| ")) and "%" in l and l.count("|") == 7 or l.startswith("##")))


if __name__ == "__main__":
    main()
