"""Makes data/test.jsonl from the files of voices/index.html: real replies of real people.

  python3 training/people.py read FILE...    writes out/people.jsonl. A recording needs the key (see collect.py): about 1 paisa a second
  Then read out/people.jsonl. Delete each line with a name or something private, and each line where the words do not fit the answer.
  python3 training/people.py build           writes data/test.jsonl and says how far it is from the goal
The recordings never go into git. Delete the files when the test set is ready.
"""
import base64
import hashlib
import json
import sys
from collections import Counter, defaultdict
from pathlib import Path

from prepare import ANSWERS, DATA, LANGS, key, norm, problem, script

OUT = Path(__file__).resolve().parent / "out" / "people.jsonl"
GOAL = {"replies": 300, "people": 20, "not yes": 200}


def lines_of(data):
    """The replies of one file. The file comes from outside, so nothing in it is trusted."""
    if "I agree that the Dost team publishes" not in str(data.get("consent")) or data.get("lang") not in LANGS:
        raise ValueError("no consent, or an unknown language")
    person = hashlib.sha1(str(data.get("person")).encode()).hexdigest()[:8]
    for line in data["lines"][:12]:
        if line["answer"] not in ANSWERS:
            raise ValueError("an unknown answer")
        yield person, data["lang"], line


def gather(files, hear):
    have = [json.loads(t) for t in OUT.read_text(encoding="utf-8").splitlines()] if OUT.exists() else []
    known = {(r["person"], r["at"]) for r in have}  # A second run does not pay for the same recording again.
    OUT.parent.mkdir(exist_ok=True)
    with OUT.open("a", encoding="utf-8") as out:
        for file in files:
            try:
                rows = list(lines_of(json.loads(Path(file).read_text(encoding="utf-8"))))
            except (ValueError, KeyError, TypeError, AttributeError) as error:
                print(f"{file}: left out: {error}", file=sys.stderr)
                continue
            for person, lang, line in rows:
                said = [("typed", str(line["typed"])[:200])] if line.get("typed") else []
                if line.get("audio"):
                    said.append(("spoken", base64.b64decode(line["audio"])[:400_000]))
                for how, reply in said:
                    at = f"{hashlib.sha1((line['question'] + line['answer']).encode()).hexdigest()[:8]}-{how}"
                    if (person, at) in known:
                        continue
                    if how == "spoken":
                        heard = hear(reply, ("od" if lang == "or" else lang) + "-IN")
                        reply = heard["transcript"] if heard else ""
                    if reply.strip():
                        out.write(json.dumps({"person": person, "at": at, "how": how, "lang": lang, "answer": line["answer"], "reply": reply.strip(), "question": str(line["question"])[:300]}, ensure_ascii=False) + "\n")


def build(rows):
    """The lines of the test set, and why the others are not in it."""
    meanings, left = defaultdict(set), Counter()
    for r in rows:
        meanings[norm(r["reply"])].add(r["answer"])
    lines = {}
    for r in rows:
        line = {"question": r["question"], "reply": r["reply"], "lang": r["lang"], "script": script(r["reply"]), "answer": r["answer"], "source": "person"}
        if len(meanings[norm(r["reply"])]) > 1:
            left["two people meant different things with the same words"] += 1
        elif why := problem(line, "person"):
            left[why] += 1
        else:
            lines[key(line)] = line
    return list(lines.values()), left


def selftest():
    row = {"person": "a", "question": "Go ahead?", "lang": "hi", "answer": "yes"}
    lines, left = build([{**row, "reply": "haan bhej do"}, {**row, "reply": "ho gaya"}, {**row, "reply": "Ho gaya!", "answer": "unclear"}, {**row, "reply": "98640 12345 pe bhejo"}])
    assert [l["reply"] for l in lines] == ["haan bhej do"] and sum(left.values()) == 3, (lines, left)
    for bad in ({}, {"consent": "no", "lang": "hi"}, {"consent": "I agree that the Dost team publishes", "lang": "xx"}):
        try:
            list(lines_of(bad))
        except ValueError:
            continue
        raise AssertionError(bad)


def main():
    selftest()
    if sys.argv[1:2] == ["read"] and sys.argv[2:]:
        from speak import transcribe  # Only this part needs the key.
        gather(sys.argv[2:], transcribe)
        print(f"Now read {OUT} and delete the lines that must not stay.")
    elif sys.argv[1:] == ["build"]:
        rows = [json.loads(t) for t in OUT.read_text(encoding="utf-8").splitlines() if t.strip()]
        lines, left = build(rows)
        (DATA / "test.jsonl").write_text("".join(json.dumps(l, ensure_ascii=False) + "\n" for l in lines), encoding="utf-8")
        have = {"replies": len(lines), "people": len({r["person"] for r in rows}), "not yes": sum(l["answer"] != "yes" for l in lines)}
        print("; ".join(f"{name} {have[name]} of {goal}" for name, goal in GOAL.items()), dict(left))
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()
