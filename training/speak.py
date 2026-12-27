"""Speaks benchmark replies with Bulbul and writes down what Saaras hears: out/spoken.jsonl. Needs the key: see collect.py.

Every second recording gets noise at 5 to 15 dB. The answer stays what the person said, also when Saaras hears it wrongly.
"""
import array
import base64
import concurrent.futures as cf
import io
import json
import os
import random
import re
import sys
import time
import urllib.request
import uuid
import wave

from collect import API, HERE

# The voices of the app: name_language_style.
VOICES = re.findall(r'\("(\w+_(\w+?)_\w+)", (?:true|false)\)', (HERE.parent / "crates/core/src/languages.rs").read_text())


def post(path, data, kind="application/json"):
    for n in range(6):
        try:
            with urllib.request.urlopen(urllib.request.Request(API + path, data, {"api-subscription-key": os.environ["SARVAM_API_KEY"], "content-type": kind}), timeout=60) as answer:
                return json.load(answer)
        except OSError as e:
            if getattr(e, "code", 0) in (400, 422):
                print(e.read()[:200], file=sys.stderr)
                return None
            time.sleep(min(20, 2**n))


def noisy(sound, rng):
    """The same recording with white noise."""
    with wave.open(io.BytesIO(sound)) as f:
        facts, samples = f.getparams(), array.array("h", f.readframes(f.getnframes()))
    level = (sum(s * s for s in samples) / max(len(samples), 1)) ** 0.5 / 10 ** (rng.uniform(5, 15) / 20)
    out = io.BytesIO()
    with wave.open(out, "wb") as f:
        f.setparams(facts)
        f.writeframes(array.array("h", (max(-32768, min(32767, int(s + rng.gauss(0, level)))) for s in samples)).tobytes())
    return out.getvalue()


def transcribe(sound, code):
    """What Saaras writes down for a wav file, in the mode of the app."""
    edge, fields = uuid.uuid4().hex, {"model": "saaras:v4", "mode": "codemix", "language_code": code}
    form = "".join(f'--{edge}\r\nContent-Disposition: form-data; name="{k}"\r\n\r\n{v}\r\n' for k, v in fields.items())
    form += f'--{edge}\r\nContent-Disposition: form-data; name="file"; filename="a.wav"\r\nContent-Type: audio/wav\r\n\r\n'
    return post("/speech-to-text", form.encode() + sound + f"\r\n--{edge}--\r\n".encode(), f"multipart/form-data; boundary={edge}")


def hear(n, line):
    rng, code = random.Random(n), ("od" if line["lang"] == "or" else line["lang"]) + "-IN"
    voice = rng.choice([v for v, of in VOICES if line["lang"] in (of[:2], of[2:])])
    said = post("/text-to-speech", json.dumps({"text": line["reply"], "target_language_code": code, "model": "bulbul:v4-flash", "speaker": voice, "pace": round(rng.uniform(0.9, 1.25), 2), "speech_sample_rate": 16000}).encode())
    if not said:
        return None
    sound, noise = base64.b64decode(said["audios"][0]), n % 2 == 1
    if noise:
        sound = noisy(sound, rng)
    heard = transcribe(sound, code)
    return heard and {"n": n, "said": line["reply"], "heard": heard["transcript"].strip(), "voice": voice, "noise": noise}


if __name__ == "__main__":
    lines = [json.loads(l) for l in (HERE / "out" / "bench.chosen.jsonl").read_text().splitlines()]
    todo = [(n, l) for n, l in enumerate(lines) if l["lang"] == "en" or l["script"] != "Latn"]
    with cf.ThreadPoolExecutor(12) as pool:
        got = [g for g in pool.map(lambda job: hear(*job), todo) if g]
    (HERE / "out" / "spoken.jsonl").write_text("".join(json.dumps(g, ensure_ascii=False) + "\n" for g in got))
    print(len(got), "of", len(todo), "heard;", sum(not g["heard"] for g in got), "with no words")
