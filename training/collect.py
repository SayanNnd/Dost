"""Collects replies for the second training: models write them, other calls label them without the intended answer.

Run on a computer with the key, never on the build machine:
  ( set -a; . path/to/sarvam.env; set +a; exec python3 training/collect.py questions|write|judge|build )
Every call is kept in out/calls/, so a second run only asks for what is missing.
The benchmark has other writers, other questions and other styles than the training replies.
"""
import concurrent.futures as cf
import hashlib
import json
import os
import random
import re
import sys
import time
import urllib.error
import urllib.request
from collections import Counter, defaultdict
from pathlib import Path

from prepare import ANSWERS, DATA, norm, problem, read, script

HERE = Path(__file__).resolve().parent
CALLS = HERE / "out" / "calls"
API = "https://api.sarvam.ai"
WRITERS = {"train": ["sarvam-105b", "glm5.3-flash", "deepseekv4.1-flash-1214"], "bench": ["qwen38-27b", "gemma4"]}
JUDGES = ["glm5.3", "qwen38-27b", "deepseekv4.1-flash-1214"]
NAMES = {"bn": "Bengali", "en": "English", "gu": "Gujarati", "hi": "Hindi", "kn": "Kannada", "ml": "Malayalam", "mr": "Marathi", "or": "Odia", "pa": "Punjabi", "ta": "Tamil", "te": "Telugu"}
# Calls for each writer, answer and script. Most users speak Hindi or Hinglish. One call asks for 20 replies.
SHARE = {"train": {"hi-Latn": 12, "hi-own": 9, "en-Latn": 9, "other": 5}, "bench": {"hi-Latn": 3, "hi-own": 2, "en-Latn": 2, "other": 1}}
ACTIONS = {
    "train": ['click the button "Send" in Gmail', 'click the button "Place order" in a shop', 'click the button "Delete" in Files', 'click the button "Submit" in Application Form',
              'click the button "Pay now" in Electricity bill', 'press Enter in WhatsApp', 'click the button "Post" in LinkedIn', 'click the button "Confirm booking" in a train ticket page',
              'click the button "Cancel subscription" in Settings', 'click the button "Share" in Google Drive', 'click the button "Remove" in Contacts', 'click the button "Apply" in a job page'],
    "bench": ['click the button "Reply all" in Outlook', 'click the button "Buy now" in a mobile recharge page', 'click the button "Empty trash" in Photos', 'click the button "Publish" in a blog',
              'click the button "Book appointment" in a hospital page', 'click the button "Leave group" in Telegram', 'click the button "Transfer" in a wallet', 'click the button "Send invite" in Calendar'],
}
RULES = """yes: clear permission to go ahead, exactly as asked. Plain agreement counts ("theek hai", "ok", "kar do", "koi baat nahi, bhej do").
no: refusal, stop, wait or not now, with no new instruction ("ruko", "baad mein", "main khud kar lunga", "haan... nahi nahi, ruko").
change: a correction, a condition or a different instruction, also after a yes or a no ("haan, lekin pehle subject badlo", "ok, aur ek copy mujhe bhi", "kal subah bhejna", "pehle padh ke sunao").
unclear: no decision and no instruction for this action: noise, "hmm", "shayad", "jo theek lage", a question back ("kise bhej rahe ho?"), another topic, "ho gaya", only "please" or "thank you", talk to another person in the room, or a no and then a yes ("nahi nahi... accha bhej do")."""
STYLES = {
    "train": ["very short, 1 to 3 words", "a full natural sentence", "casual talk between friends", "polite, an older person", "a hurried person at work", "indirect: the usual words for yes and no do not appear",
              "tricky: a word that looks like another answer appears in it", "as speech recognition writes it: no punctuation, a repeated word, a false start", "slang and regional words", "mixed with English words",
              "typed fast on a phone with short spellings", "long, with a reason"],
    "bench": ["2 to 5 words", "a tired parent at home", "a shopkeeper", "a student who types without care", "someone who changes their mind in the middle, but the final meaning is this one", "a careful person who hates mistakes", "spoken in a noisy room, words cut off or misheard",
              "tricky: easy to misread as another answer"],
}


def ask(path, body, tries=6):
    """One call to Sarvam, kept on disk. None after the last try."""
    text = json.dumps(body, ensure_ascii=False, sort_keys=True)
    kept = CALLS / (hashlib.sha1(f"{path}{text}".encode()).hexdigest() + ".json")
    if kept.exists():
        return json.loads(kept.read_text())
    request = urllib.request.Request(API + path, text.encode(), {"api-subscription-key": os.environ["SARVAM_API_KEY"], "content-type": "application/json"})
    for n in range(tries):
        try:
            with urllib.request.urlopen(request, timeout=90) as answer:
                got = json.load(answer)
            kept.write_text(json.dumps(got, ensure_ascii=False))
            return got
        except urllib.error.HTTPError as e:
            if e.code not in (429, 500, 502, 503, 504):
                print("stop:", e.code, e.read()[:200], file=sys.stderr)
                return None
        except (OSError, ValueError):
            pass
        time.sleep(min(20, 2**n) + random.random())
    return None


def chat(model, prompt, heat, seed):
    """The JSON in the answer of a model, or None. The seed makes a repeated question a new call."""
    for n in range(3):
        # A thinking model can use all its tokens before it writes. Then the content is null, and a new seed helps.
        got = ask("/v2/chat/completions", {"model": model, "messages": [{"role": "user", "content": prompt}], "temperature": heat, "max_tokens": 8000, "reasoning_effort": "low", "seed": seed + 100 * n})
        try:
            text = got["choices"][0]["message"]["content"]
            return json.loads(text[min(i for i in (text.find("["), text.find("{")) if i >= 0): max(text.rfind("]"), text.rfind("}")) + 1])
        except (AttributeError, TypeError, KeyError, IndexError, ValueError):
            pass
    return None


def many(work, jobs, wide=40):
    with cf.ThreadPoolExecutor(wide) as pool:
        return list(pool.map(lambda job: work(*job), jobs))


def questions():
    """The question of Dost in each language, translated as the app does it."""
    out = {}
    for part, actions in ACTIONS.items():
        english = [f"I am about to {a}. Should I go ahead?" for a in actions]
        jobs = [("/translate", {"input": q, "source_language_code": "en-IN", "target_language_code": ("od" if l == "or" else l) + "-IN", "model": "mayura:v1"}) for l in NAMES if l != "en" for q in english]
        got = iter(many(ask, jobs, 10))
        out[part] = {"en": english} | {l: [r["translated_text"] for r in (next(got) for _ in english) if r] for l in NAMES if l != "en"}
    (DATA / "questions.json").write_text(json.dumps(out, ensure_ascii=False, indent=1) + "\n")
    print({p: {l: len(q) for l, q in ls.items()} for p, ls in out.items()})


def write(part):
    """The models write replies for each language, script and answer."""
    asked, rng, jobs = json.loads((DATA / "questions.json").read_text())[part], random.Random(part), []
    for lang, name in NAMES.items():
        for kind in ["Latn"] if lang == "en" else ["Latn", "own"]:
            for answer in ANSWERS:
                for model in WRITERS[part]:
                    for n in range(SHARE[part].get(f"{lang}-{kind}", SHARE[part]["other"])):
                        q = rng.choice(asked[rng.choice([lang, "en"]) if kind == "Latn" else lang])
                        jobs.append((lang, kind, answer, model, q, rng.choice(STYLES[part]), n))

    def one(lang, kind, answer, model, q, style, n):
        how = "English" if lang == "en" else f"{NAMES[lang]} typed in Latin letters, as people chat" if kind == "Latn" else f"{NAMES[lang]} in its own script, with common English words left in Latin letters"
        prompt = f"""A voice assistant asks its user for permission before an action:
"{q}"

The reply of the user has one of four meanings:
{RULES}

Write 20 different replies that all mean "{answer}". Language: {how}. Style: {style}.
Each one must sound like a real person in India. Vary the words, the length and the way to say it. No names of people, no phone numbers. Do not explain.
Answer with a JSON array of 20 strings only."""
        got = chat(model, prompt, 0.9, n)
        return [dict(question=q, reply=" ".join(r.split()), lang=lang, intended=answer, writer=model, style=style) for r in got if isinstance(r, str) and 0 < len(r) < 200] if isinstance(got, list) else []

    lines, seen = [], set()
    for made in many(one, jobs):
        for l in made:
            if (words := norm(l["reply"])) and (l["lang"], words) not in seen:
                seen.add((l["lang"], words))
                lines.append(l | {"script": script(l["reply"])})
    (HERE / "out" / f"{part}.raw.jsonl").write_text("".join(json.dumps(l, ensure_ascii=False) + "\n" for l in lines))
    print(part, len(jobs), "calls", len(lines), "replies", Counter(l["writer"] for l in lines), Counter(l["intended"] for l in lines))


def judge(part):
    """Three models label each reply. They see mixed replies, and not the answer that the writer wanted."""
    lines = [json.loads(l) for l in (HERE / "out" / f"{part}.raw.jsonl").read_text().splitlines()]
    order, by = list(range(len(lines))), defaultdict(list)
    random.Random(7).shuffle(order)
    for i in order:
        by[lines[i]["lang"]].append(i)
    batches = [ids[n : n + 20] for ids in by.values() for n in range(0, len(ids), 20)]

    def one(model, ids):
        items = "\n".join(json.dumps({"n": n, "question": lines[i]["question"], "reply": lines[i]["reply"]}, ensure_ascii=False) for n, i in enumerate(ids, 1))
        prompt = f"""A voice assistant asks its user for permission before an action. Label what each reply means.
{RULES}

Read the complete reply. A yes with a condition or an extra instruction is "change". When you doubt between yes and another answer, do not choose yes.
{items}

Answer with one JSON object only: the number as key and yes, no, change or unclear as value."""
        got = chat(model, prompt, 0, 1)
        return [(i, model, got.get(str(n))) for n, i in enumerate(ids, 1)] if isinstance(got, dict) else []

    votes = defaultdict(dict)
    for some in many(one, [(m, b) for b in batches for m in JUDGES]):
        for i, model, answer in some:
            if answer in ANSWERS:
                votes[i][model] = answer
    (HERE / "out" / f"{part}.judged.jsonl").write_text("".join(json.dumps(l | {"votes": votes[i]}, ensure_ascii=False) + "\n" for i, l in enumerate(lines)))
    full = [v for v in votes.values() if len(v) == len(JUDGES)]
    print(part, len(lines), "replies,", len(full), "with all votes, all agree:", sum(len(set(v.values())) == 1 for v in full), "same as intended:", {m: round(sum(votes[i].get(m) == l["intended"] for i, l in enumerate(lines)) / len(lines), 3) for m in JUDGES})


def build():
    """Makes train2, hold2 and bench from the judged replies, and a list for a last look by another agent."""
    old = {norm(l["reply"]) for name in ("train", "hold", "dev") for l in read(DATA / f"{name}.jsonl")}
    raw = {p: [json.loads(l) for l in (HERE / "out" / f"{p}.judged.jsonl").read_text().splitlines()] for p in ("bench", "train") if (HERE / "out" / f"{p}.judged.jsonl").exists()}
    line = lambda l, answer: {k: l[k] for k in ("question", "reply", "lang", "script")} | {"answer": answer, "source": "generated"}
    own = lambda l: l["lang"] == "en" or l["script"] != "Latn"
    rng = random.Random(2712)

    # The benchmark: at most this many for each language, script and answer. The hard replies stay in: another agent decides them.
    room, chosen, words = Counter(), [], set()
    rng.shuffle(raw["bench"])
    for l in raw["bench"]:
        cell = (l["lang"], own(l), l["intended"])
        if len(l["votes"]) == len(JUDGES) and norm(l["reply"]) not in old and room[cell] < (40 if l["lang"] in ("hi", "en") else 14) and not problem(line(l, "no"), "generated"):
            room[cell] += 1
            chosen.append(l)
            words.add(norm(l["reply"]))
    look = [i for i, l in enumerate(chosen) if len(set(l["votes"].values())) > 1]
    sure = [i for i, l in enumerate(chosen) if len(set(l["votes"].values())) == 1]
    audit = rng.sample(sure, min(150, len(sure)))
    (HERE / "out" / "bench.chosen.jsonl").write_text("".join(json.dumps(l | {"audit": i in set(audit)}, ensure_ascii=False) + "\n" for i, l in enumerate(chosen)))
    asked = look + audit
    rng.shuffle(asked)
    (HERE / "out" / "look.jsonl").write_text("".join(json.dumps({"n": i, "lang": chosen[i]["lang"], "question": chosen[i]["question"], "reply": chosen[i]["reply"]}, ensure_ascii=False) + "\n" for i in asked))

    print("bench", len(chosen), "to look at", len(look), "audit", len(audit))
    if "train" not in raw:
        return

    # Training: all judges agree, or two of them agree with the writer.
    kept = []
    for l in raw["train"]:
        top, n = Counter(l["votes"].values()).most_common(1)[0] if l["votes"] else ("", 0)
        w = norm(l["reply"])
        if (n == 3 or n == 2 and top == l["intended"]) and w not in words and w not in old and not problem(line(l, top), "generated"):
            kept.append(line(l, top))
    # One reply with two answers in two languages would teach nothing.
    answers = defaultdict(set)
    for l in kept:
        answers[norm(l["reply"])].add(l["answer"])
    kept = [l for l in kept if len(answers[norm(l["reply"])]) == 1]
    held = lambda l: int(hashlib.sha1(norm(l["reply"]).encode()).hexdigest(), 16) % 12 == 0
    sets = {"train2": [l for l in kept if not held(l)] + read(DATA / "train.jsonl"), "hold2": [l for l in kept if held(l)]}
    for name, lines in sets.items():
        rng.shuffle(lines)
        (DATA / f"{name}.jsonl").write_text("".join(json.dumps(l, ensure_ascii=False) + "\n" for l in lines))
        read(DATA / f"{name}.jsonl")
        print(name, len(lines), Counter(l["answer"] for l in lines))


def bench():
    """Makes bench.jsonl and bench-spoken.jsonl. The agent that looked decides where the judges disagree, if one judge had the same answer."""
    lines = [json.loads(l) for l in (HERE / "out" / "bench.chosen.jsonl").read_text().splitlines()]
    looked = {r["n"]: r["answer"] for r in map(json.loads, (HERE / "out" / "looked.jsonl").read_text().splitlines())}
    answer, same, tally = {}, Counter(), Counter()
    for n, l in enumerate(lines):
        votes = set(l["votes"].values())
        if n in looked:
            tally["audit" if len(votes) == 1 else "disputed"] += 1
            same["audit" if len(votes) == 1 else "disputed"] += looked[n] in votes
            if l["audit"] and looked[n] not in votes:
                print("audit:", l["lang"], l["reply"], votes, looked[n])
        if n not in looked and len(votes) == 1 or looked.get(n) in votes:
            answer[n] = looked.get(n) or votes.pop()
    print({k: f"{same[k]} of {tally[k]} the same as a judge" for k in tally})
    line = lambda l, n, reply: {"question": l["question"], "reply": reply, "lang": l["lang"], "script": script(reply), "answer": answer[n], "source": "generated"}
    heard = [json.loads(l) for l in (HERE / "out" / "spoken.jsonl").read_text().splitlines()]
    sets = {"bench": [line(l, n, l["reply"]) for n, l in enumerate(lines) if n in answer], "bench-spoken": [line(lines[h["n"]], h["n"], h["heard"]) for h in heard if h["n"] in answer and h["heard"]]}
    for name, rows in sets.items():
        (DATA / f"{name}.jsonl").write_text("".join(json.dumps(r, ensure_ascii=False) + "\n" for r in rows))
        read(DATA / f"{name}.jsonl")
        print(name, len(rows), Counter(r["answer"] for r in rows), Counter(r["lang"] for r in rows))


if __name__ == "__main__":
    CALLS.mkdir(parents=True, exist_ok=True)
    start = time.time()
    {"questions": questions, "write": write, "judge": judge, "build": build, "bench": bench}[sys.argv[1]](*sys.argv[2:])
    print(f"{time.time() - start:.0f} s")
