"""Makes data/train.jsonl, data/hold.jsonl and data/dev.jsonl from the two seed files, and checks them.

Run: python3 training/prepare.py. The same seeds give the same files. The rules are in training/README.md.
The other scripts import read() and key() from here. No script writes data/test.jsonl: real people make it.
"""
import hashlib
import itertools
import json
import random
import re
import sys
import unicodedata
from collections import Counter, defaultdict
from pathlib import Path

DATA = Path(__file__).resolve().parent / "data"
ANSWERS = ("yes", "no", "change", "unclear")
LANGS = ("bn", "en", "gu", "hi", "kn", "ml", "mr", "or", "pa", "ta", "te")
SCRIPTS = ("Latn", "Deva", "Beng", "Gujr", "Guru", "Knda", "Mlym", "Orya", "Taml", "Telu")
FIELDS = ("question", "reply", "lang", "script", "answer", "source")
# Lines for each answer in each language and script. Most users speak Hinglish, so it gets the most.
TRAIN = {"hi-Latn": 250, "hi-Deva": 150, "en-Latn": 150, "other": 30}
HOLD = {"hi-Latn": 60, "hi-Deva": 40, "en-Latn": 40, "other": 8}
SEED = 2512
# Each Indian script has its own block of 128 characters, as in crates/core/src/languages.rs.
BLOCKS = {0x0900: "Deva", 0x0980: "Beng", 0x0A00: "Guru", 0x0A80: "Gujr", 0x0B00: "Orya", 0x0B80: "Taml", 0x0C00: "Telu", 0x0C80: "Knda", 0x0D00: "Mlym"}
DANDA = ("hi", "bn", "pa", "or")  # These end a sentence with "।" in their own script. The others use ".".
SLOT = re.compile(r"\{(\w+)\}")


def norm(text):
    """The words of a reply without case and punctuation. Two replies with the same words are the same reply."""
    return " ".join("".join(" " if unicodedata.category(c).startswith("P") else c for c in text.lower()).split())


def script(text):
    """The Indian script of most letters, or Latn when the reply has no Indian letters. Vowel signs count as letters.
    Saaras writes English words in Latin letters inside an Indian sentence, so "हाँ, send कर दो" is Deva."""
    letters = Counter(BLOCKS.get(ord(c) & ~0x7F) for c in text if not c.isascii() and (c.isalpha() or unicodedata.category(c).startswith("M")))
    letters.pop(None, None)
    return letters.most_common(1)[0][0] if letters else "Latn"


def key(line):
    """A short id of a line. It stays the same when the files are made again."""
    return hashlib.sha1(f"{line['question']}\n{line['reply']}".encode()).hexdigest()[:12]


def problem(line, source):
    """What breaks the rules of README.md in one line, or None."""
    if sorted(line) != sorted(FIELDS):
        return "the fields must be " + ", ".join(FIELDS)
    if line["lang"] not in LANGS or line["script"] not in SCRIPTS or line["answer"] not in ANSWERS:
        return "an unknown language, script or answer"
    if line["source"] != source:
        return f'the source must be "{source}"'
    if not line["reply"].strip() or not line["question"].strip():
        return "an empty question or reply"
    if re.search(r"\d{6,}", re.sub(r"[\s-]", "", line["reply"])):
        return "a long number in the reply: a phone, a PIN code or an account?"
    return None


def read(path, source="generated"):
    """The lines of a file of replies. Stops at the first line that breaks the rules."""
    lines = []
    for number, text in enumerate(Path(path).read_text(encoding="utf-8").splitlines(), 1):
        if text.strip():
            line = json.loads(text)
            if why := problem(line, source):
                sys.exit(f"{path}:{number}: {why}")
            lines.append(line)
    return lines


def expand(frame, parts, topic):
    """Every reply that a frame makes from the parts of one language and script, and True if it uses a held-out part.
    The parts of a list with a topic, such as go.mail, join the general list of that name."""
    names = SLOT.findall(frame)
    lists = [[(part, i % 5 == 4) for name in (slot, f"{slot}.{topic}") for i, part in enumerate(parts.get(name, []))] for slot in names]
    if not all(lists):
        return  # This language has no parts for one of the slots.
    for combo in itertools.product(*lists):
        words = iter(part for part, _ in combo)
        yield SLOT.sub(lambda _: next(words), frame), any(held for _, held in combo)


def pick(rng, pool, shares, n):
    """Up to n lines without repeats. Each frame gives its share of n, or all of its lines when it has fewer.
    A frame with many lines does not fill the place of a small one: that would teach the model the frame, not the answer."""
    frames = defaultdict(list)
    for line in pool:
        frames[line["frame"]].append(line)
    total = sum(shares[frame] for frame in frames)
    chosen = []
    for frame in sorted(frames):
        rng.shuffle(frames[frame])
        chosen += frames[frame][: round(n * shares[frame] / total)]
    return chosen


def ask(rng, questions, lang, letters, topics):
    """A question of Dost for a reply. A reply in Latin letters gets an English question half of the time."""
    langs = [lang_ for lang_ in dict.fromkeys([lang] + (["en"] if letters == "Latn" else [])) if topics & set(questions[lang_])]
    chosen = rng.choice(langs)
    return rng.choice([q for topic in sorted(topics & set(questions[chosen])) for q in questions[chosen][topic]])


def vary(rng, reply, lang, letters):
    """Saaras writes a capital letter or a full stop at times, and people who type leave out commas."""
    if rng.random() < 0.2:
        reply = reply.replace(",", "")
    if letters == "Latn" and rng.random() < 0.3:
        reply = reply[:1].upper() + reply[1:]
    if rng.random() < 0.3 and not unicodedata.category(reply[-1]).startswith("P"):
        reply += "।" if lang in DANDA and letters != "Latn" else "."
    return reply


def selftest():
    assert norm("Haan, bhej do।") == norm("haan bhej do") == "haan bhej do"
    assert (script("हाँ, send कर दो"), script("ok"), script("ஆமா"), script("Subject ਗਲਤ ਹੈ")) == ("Deva", "Latn", "Taml", "Guru")
    parts = {"yes": ["a", "b", "c", "d", "e"], "go": ["x"], "go.mail": ["m"]}
    assert list(expand("{yes} {go}", parts, "pay")) == [("a x", False), ("b x", False), ("c x", False), ("d x", False), ("e x", True)]
    assert ("a m", False) in expand("{yes} {go}", parts, "mail") and not list(expand("{no}", parts, "mail"))
    assert problem({"question": "q", "reply": "call 98765 43210", "lang": "hi", "script": "Latn", "answer": "no", "source": "generated"}, "generated")


def main():
    selftest()
    seeds = json.loads((DATA / "seeds.train.json").read_text(encoding="utf-8"))
    dev_seeds = json.loads((DATA / "seeds.dev.json").read_text(encoding="utf-8"))
    questions, frames = seeds["questions"], seeds["frames"]
    rng = random.Random(SEED)

    # Every reply that the training seeds can make, with its answer. One reply must never have two answers.
    made, answer_of, train_words = {}, {}, set()
    for ls, parts in seeds["parts"].items():
        lang = ls.split("-")[0]
        topics = sorted(set(questions[lang]) | set(questions["en"]))
        for answer, shares in frames.items():
            for frame, topic in itertools.product(shares, topics):
                for reply, held in expand(frame, parts, topic):
                    words = norm(reply)
                    if answer_of.setdefault(words, answer) != answer:
                        sys.exit(f'prepare: "{reply}" is {answer_of[words]} and {answer}. Fix the seeds.')
                    line = made.setdefault((lang, words), {"reply": reply, "lang": lang, "ls": ls, "answer": answer, "frame": frame, "words": words, "topics": set()})
                    line["topics"].add(topic)
                    if not held:
                        train_words.add(words)

    pools = defaultdict(list)
    for line in made.values():
        pools[line["ls"], line["answer"], line["words"] in train_words].append(line)
    sets = {"train": [], "hold": []}
    for ls in seeds["parts"]:
        for answer in ANSWERS:
            for name, size in (("train", TRAIN), ("hold", HOLD)):
                for line in pick(rng, pools[ls, answer, name == "train"], frames[answer], size.get(ls, size["other"])):
                    letters = script(line["reply"])
                    question = ask(rng, questions, line["lang"], letters, line["topics"])
                    reply = vary(rng, line["reply"], line["lang"], letters)
                    sets[name].append(dict(question=question, reply=reply, lang=line["lang"], script=letters, answer=answer, source="generated"))

    # The development replies: written as a whole, and none of them a reply that the training seeds can make.
    dev, leaks, seen = [], [], set()
    for ls, lists in dev_seeds["replies"].items():
        lang = ls.split("-")[0]
        for name, replies in lists.items():
            answer, _, topic = name.partition(".")
            topics = {topic} if topic else set(questions[lang]) | set(questions["en"])
            for reply in replies:
                words = norm(reply)
                if words in answer_of:
                    leaks.append(f"{reply} ({answer_of[words]})")
                if (lang, words) in seen:
                    sys.exit(f'prepare: "{reply}" is two times in seeds.dev.json.')
                seen.add((lang, words))
                letters = script(reply)
                dev.append(dict(question=ask(rng, questions, lang, letters, topics), reply=reply, lang=lang, script=letters, answer=answer, source="generated"))
    if leaks:
        sys.exit("prepare: the training seeds can make these development replies:\n  " + "\n  ".join(leaks))
    sets["dev"] = dev

    for name, lines in sets.items():
        path = DATA / f"{name}.jsonl"
        path.write_text("".join(json.dumps(line, ensure_ascii=False) + "\n" for line in lines), encoding="utf-8")
        sets[name] = read(path)
    words = {name: {norm(line["reply"]) for line in lines} for name, lines in sets.items()}
    assert not words["hold"] & words["train"] and not words["dev"] & (words["train"] | words["hold"]), "the sets share a reply"
    test = DATA / "test.jsonl"
    if test.exists():
        sets["test"] = read(test, source="person")

    print(f"{'':10}" + "".join(f"{name:>8}" for name in sets))
    for answer in ANSWERS:
        print(f"{answer:10}" + "".join(f"{sum(l['answer'] == answer for l in lines):8}" for lines in sets.values()))
    print(f"{'lines':10}" + "".join(f"{len(lines):8}" for lines in sets.values()))
    for name, lines in sets.items():
        counts = Counter(l["answer"] for l in lines)
        assert all(counts[answer] for answer in ANSWERS), f"{name} has no line for one of the four answers"
    print("by language and script:", dict(sorted(Counter(f"{l['lang']}-{l['script']}" for l in sets["train"]).items())))


if __name__ == "__main__":
    main()
