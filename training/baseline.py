"""Measures Sarvam Prism on the development replies, with the request that Dost sends today.

The texts of the request come from the Rust code each time (fn read_permission and fn read in crates/core/src/agent/safety.rs,
the body in crates/core/src/sarvam/decide.rs), so this script has no second copy of them. It needs the key, so it runs
on a computer of the team, never on the build machine. Load the key only for this one command:
  ( set -a; . path/to/sarvam.env; set +a; exec python3 training/baseline.py )
It writes one line for each reply to results/prism.<set>.jsonl. A second run asks only for the replies that have no line.
"""
import argparse
import json
import os
import re
import sys
import time
import urllib.error
import urllib.request
from pathlib import Path

from prepare import DATA, key, read

HERE = Path(__file__).resolve().parent
REPO = HERE.parent
RESULTS = HERE / "results"
RUPEES_PER_TOKEN = 4 / 1_000_000  # Prism: ₹4 for 1 million tokens, the team's note of 24 December 2026.
STRING = r'"((?:[^"\\]|\\[\s\S])*)"'  # Also with a line break after a backslash, as Rust permits.


def app_request():
    """The address, the model, the instructions, the four criteria and the limit for a yes, as the app has them."""
    safety, decide, settings = (Path(REPO, p).read_text(encoding="utf-8") for p in ("crates/core/src/agent/safety.rs", "crates/core/src/sarvam/decide.rs", "crates/core/src/settings.rs"))
    text = lambda s: json.loads('"' + re.sub(r"\\\n\s*", "", s) + '"')
    ask, yes = re.search(r"\nasync fn read_permission\((?:(?!\n}).)*?let ask = " + STRING + r";(?:(?!\n}).)*?read\(decide, question, reply, ask, " + STRING + r"\)", safety, re.S).groups()
    read_fn = re.search(r"\nasync fn read\(.*?\n}\n", safety, re.S).group(0)
    # The shape of the request. If the code changes it, this script must change too.
    shape = ['json!({ "question": question, "reply": reply })', 'json!({ "answer": {', '"type": "choice",', '"instructions": ask,', '"yes": yes,']
    assert all(part in read_fn for part in shape), "fn read in safety.rs has a new shape. Update baseline.py."
    assert 'json!({ "model": "sarvam-prism", "state": state, "questions": questions })' in decide, "decide.rs has a new body. Update baseline.py."
    criteria = {"yes": text(yes)} | {name: text(s) for name, s in re.findall(r'"(no|change|unclear)": ' + STRING, read_fn)}
    url = re.search(r"api_base: " + STRING, settings).group(1) + re.search(r"post\(settings, " + STRING, decide).group(1)
    limit = float(re.search(r"const YES_ABOVE: f64 = ([\d.]+);", safety).group(1))
    assert list(criteria) == ["yes", "no", "change", "unclear"] and 0 < limit < 1 and url.startswith("https://api.sarvam.ai/")
    return url, text(ask), criteria, limit


def body(ask, criteria, line):
    """The body of decide() in decide.rs. The app keeps the order of the keys (serde_json with preserve_order)."""
    state = {"question": line["question"], "reply": line["reply"]}
    return {"model": "sarvam-prism", "state": state, "questions": {"answer": {"type": "choice", "instructions": ask, "criteria": criteria}}}


def decide(answer, limit):
    """What fn read in safety.rs makes of Prism's answer: a strange choice never means yes, a yes below the limit is unclear,
    and no choice at all is an error, which the app reads as unclear."""
    choice = answer.get("choice")
    if not isinstance(choice, str):
        return "unclear"
    choice = choice if choice in ("yes", "change", "unclear") else "no"
    p = (answer.get("probabilities") or {}).get("yes")
    return "unclear" if choice == "yes" and not (isinstance(p, (int, float)) and p >= limit) else choice


def tokens(usage):
    """The tokens that Prism counted for one request."""
    usage = usage or {}
    return usage.get("total_tokens") or sum(v for k, v in usage.items() if k in ("prompt_tokens", "completion_tokens", "input_tokens", "output_tokens"))


def selftest():
    assert decide({"choice": "yes", "probabilities": {"yes": 0.74}}, 0.75) == "unclear"
    assert decide({"choice": "yes", "probabilities": {"yes": 0.75}}, 0.75) == "yes"
    assert decide({"choice": "maybe"}, 0.75) == "no" and decide({}, 0.75) == "unclear"
    assert tokens({"prompt_tokens": 10, "completion_tokens": 2}) == 12 and tokens({"total_tokens": 9}) == 9 and tokens(None) == 0


def post(url, data, secret):
    """One request, with the retries of post_with in http.rs: two more tries after 429, 502 and 503."""
    for attempt in range(3):
        request = urllib.request.Request(url, data=data, headers={"api-subscription-key": secret, "content-type": "application/json"})
        start = time.perf_counter()
        try:
            with urllib.request.urlopen(request, timeout=60) as response:
                return response.status, json.load(response), time.perf_counter() - start
        except urllib.error.HTTPError as error:
            detail = error.read().decode("utf-8", "replace")[:300]
            if error.code in (429, 502, 503) and attempt < 2:
                wait = float(error.headers.get("retry-after") or 0) or 0.4 * 2**attempt
                time.sleep(min(wait, 10))
                continue
            return error.code, detail, time.perf_counter() - start
        except (urllib.error.URLError, TimeoutError) as error:
            return 0, type(error).__name__, time.perf_counter() - start
    return 0, "no answer", 0.0


def main():
    selftest()
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--set", default="dev", choices=["dev", "test"])
    parser.add_argument("--limit", type=int, default=0, help="ask for at most this many new replies (0: all)")
    parser.add_argument("--pause", type=float, default=0.5, help="seconds between two requests")
    parser.add_argument("--budget", type=float, default=15.0, help="rupees for all Prism runs together")
    parser.add_argument("--show", action="store_true", help="print the first answer of Prism as it came")
    args = parser.parse_args()

    url, ask, criteria, limit = app_request()
    secret = os.environ.get("SARVAM_API_KEY", "")
    if not secret:
        sys.exit("baseline: SARVAM_API_KEY is not set. Load it for this command only, as the docstring shows.")
    say = lambda text: print(str(text).replace(secret, "***"), flush=True)  # Nothing that this script prints can hold the key.

    lines = read(DATA / f"{args.set}.jsonl", source="person" if args.set == "test" else "generated")
    RESULTS.mkdir(exist_ok=True)
    out = RESULTS / f"prism.{args.set}.jsonl"
    done = {json.loads(t)["id"] for t in out.read_text(encoding="utf-8").splitlines()} if out.exists() else set()
    spent = sum(json.loads(t)["tokens"] for f in RESULTS.glob("prism.*.jsonl") for t in f.read_text(encoding="utf-8").splitlines())
    todo = [line for line in lines if key(line) not in done][: args.limit or None]
    say(f"{args.set}: {len(lines)} replies, {len(done)} done, {len(todo)} to ask. Spent before: {spent} tokens, ₹{spent * RUPEES_PER_TOKEN:.3f}. Limit for yes: {limit}")

    asked, failures, largest = 0, 0, 2000
    with out.open("a", encoding="utf-8") as file:
        for line in todo:
            if (spent + largest) * RUPEES_PER_TOKEN > args.budget:
                say(f"Stop: the next request could pass the budget of ₹{args.budget}.")
                break
            data = json.dumps(body(ask, criteria, line), ensure_ascii=False, separators=(",", ":")).encode()
            status, answer, seconds = post(url, data, secret)
            if status != 200:
                say(f"Prism returned {status} for {key(line)}: {answer}")
                if status in (401, 402, 403) or re.search(r"credit|quota|balance", str(answer), re.I):
                    sys.exit("baseline: Sarvam refused the key or the account has no credits. Stop.")
                failures += 1
                if failures == 3:
                    sys.exit("baseline: three errors in a row. Stop.")
                time.sleep(5)
                continue
            failures = 0
            if args.show and asked == 0:
                say(json.dumps(answer, ensure_ascii=False, indent=1))
            result = (answer.get("answers") or {}).get("answer") or {}
            used = tokens(answer.get("usage"))
            spent, largest, asked = spent + used, max(largest, used), asked + 1
            row = {"id": key(line), "reply": line["reply"], "answer": decide(result, limit), "choice": result.get("choice"),
                   "yes": (result.get("probabilities") or {}).get("yes"), "probabilities": result.get("probabilities"),
                   "seconds": round(seconds, 3), "tokens": used, "usage": answer.get("usage")}
            file.write(json.dumps(row, ensure_ascii=False) + "\n")
            file.flush()
            if asked % 25 == 0:
                say(f"{asked} asked, {spent} tokens in all, ₹{spent * RUPEES_PER_TOKEN:.3f}")
            time.sleep(args.pause)
    say(f"Done: {asked} asked in this run. All Prism runs: {spent} tokens, ₹{spent * RUPEES_PER_TOKEN:.3f}.")


if __name__ == "__main__":
    main()
