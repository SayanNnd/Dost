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

from baseline import RESULTS, app_request, body
from collect import API, RULES
from prepare import ANSWERS, DATA, key, read

# The same four answers as the app, but each one says what to do with "yes, but".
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
        except OSError:  # HTTPError is one too: too many requests, or a server that is busy.
            time.sleep(min(20, 2**n))
    return None, None


def prism(line, ask, criteria):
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
    lines = read(DATA / f"{name}.jsonl")
    _, ask, criteria, _ = app_request()
    for model in models:
        work = (lambda l: prism(l, ask, criteria)) if model == "prism" else (lambda l: prism(l, ask, STRICT)) if model == "prism-strict" else (lambda l: chat(l, model))
        with cf.ThreadPoolExecutor(8) as pool:
            got = list(pool.map(work, lines))
        rows = [{"id": key(l), "reply": l["reply"], **g} for l, g in zip(lines, got) if g]
        (RESULTS / f"{model}.{name}.jsonl").write_text("".join(json.dumps(r, ensure_ascii=False) + "\n" for r in rows))
        right = sum(g["choice"] == l["answer"] for l, g in zip(lines, got) if g)
        print(model, name, len(rows), "of", len(lines), "answered, right", right, "yes read wrongly, no limit", sum(g["choice"] == "yes" != l["answer"] for l, g in zip(lines, got) if g), flush=True)


if __name__ == "__main__":
    main()
