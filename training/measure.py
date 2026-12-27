"""Measures the models of the Sarvam API on one set of replies. Needs the key: see collect.py.

  python3 training/measure.py bench prism prism-strict sarvam-105b glm5.3-flash
It writes results/<model>.<set>.jsonl in the form that compare.py reads.
"""
import concurrent.futures as cf
import json
import os
import sys
import time
import urllib.request
from collections import Counter

from baseline import RESULTS, app_request, body
from collect import API, RULES
from prepare import ANSWERS, DATA, key, read

# The same four answers as the app, but each one says what to do with "yes, but".
REFUSED = Counter()
STRICT = {
    "yes": "Clear permission to go ahead now, exactly as asked, with no condition, no correction and no extra instruction.",
    "no": "Refusal, stop, wait, later, or not now, and no new instruction. Also a yes that the user takes back.",
    "change": "Any condition, correction, extra or different instruction, or another time, also when the reply starts with yes or no. Examples: yes but first change the subject; ok and send me a copy too; send it tomorrow.",
    "unclear": "No decision: noise, maybe, as you like, a question back, another topic, talk to another person, only please or thank you, or a no and then a yes.",
}


def post(path, data):
    request = urllib.request.Request(API + path, json.dumps(data, ensure_ascii=False).encode(), {"api-subscription-key": os.environ["SARVAM_API_KEY"], "content-type": "application/json"})
    for n in range(6):
        start = time.perf_counter()
        try:
            with urllib.request.urlopen(request, timeout=60) as answer:
                return json.load(answer), time.perf_counter() - start
        except OSError as e:  # HTTPError is one too: too many requests, or a server that is busy.
            REFUSED[str(getattr(e, "code", type(e).__name__))] += 1
            time.sleep(min(20, 2**n))
    return None, None


def prism(line, ask, criteria):
    time.sleep(0.95)
    got, seconds = post("/v2/systemone", body(ask, criteria, line))
    if got and (result := got["answers"]["answer"]).get("choice"):
        return {"choice": result["choice"], "probabilities": {a: result["probabilities"].get(a, 0) for a in ANSWERS}, "seconds": round(seconds, 3)}


def chat(line, model):
    prompt = f"""A voice assistant asked its user for permission. What does the reply mean?
{RULES}

Question: {line["question"]}
Reply: {line["reply"]}

Answer with one word: yes, no, change or unclear."""
    got, seconds = post("/v2/chat/completions", {"model": model, "messages": [{"role": "user", "content": prompt}], "temperature": 0, "max_tokens": 2000, "reasoning_effort": "low"})
    if got:
        words = (got["choices"][0]["message"].get("content") or "").lower().replace(".", " ").replace("*", " ").split()
        choice = next((w for w in reversed(words) if w in ANSWERS), "unclear")  # No answer is not a yes.
        return {"choice": choice, "probabilities": {a: float(a == choice) for a in ANSWERS}, "seconds": round(seconds, 3)}


def main():
    name, *models = sys.argv[1:]
    lines = read(DATA / f"{name}.jsonl", source="person" if name == "test" else "generated")
    _, ask, criteria, _ = app_request()
    for model in models:
        work = (lambda l: prism(l, ask, criteria)) if model == "prism" else (lambda l: prism(l, ask, STRICT)) if model == "prism-strict" else (lambda l: chat(l, model))
        path = RESULTS / f"{model}.{name}.jsonl"
        have = {json.loads(t)["id"] for t in path.read_text().splitlines()} if path.exists() else set()
        # Prism refuses more than about one request a second.
        with cf.ThreadPoolExecutor(1 if model.startswith("prism") else 6) as pool, path.open("a") as file:
            for line, got in zip(todo := [l for l in lines if key(l) not in have], pool.map(work, todo)):
                if got:
                    file.write(json.dumps({"id": key(line), "reply": line["reply"], **got}, ensure_ascii=False) + "\n")
                    file.flush()
        rows = {r["id"]: r for r in map(json.loads, path.read_text().splitlines())}
        pairs = [(l, rows[key(l)]) for l in lines if key(l) in rows]
        print(model, name, len(pairs), "of", len(lines), "answered, right", sum(r["choice"] == l["answer"] for l, r in pairs), "yes read wrongly, no limit", sum(r["choice"] == "yes" != l["answer"] for l, r in pairs), dict(REFUSED), flush=True)


if __name__ == "__main__":
    main()
