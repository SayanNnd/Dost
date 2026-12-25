"""Gets a track from its page on the Free Music Archive, and keeps what the page says about the licence.

    python tools/music.py get PAGE_URL...     downloads each track into .cache/music/<name>/ and prints the licence
    python tools/music.py look                prints length, loudness and tempo of every downloaded track

A track is used in the film only when its own page shows CC0 or CC BY. CREDITS.md has the result.
"""
import hashlib
import html
import json
import re
import subprocess
import sys
from pathlib import Path

import numpy as np

HOME = Path(__file__).resolve().parents[1] / ".cache" / "music"
AGENT = "Mozilla/5.0 (X11; Linux x86_64) film-build"
LICENCE = re.compile(r"CC0 1\.0 Universal|Attribution(?:-[A-Za-z]+)* \d\.\d[^<\n]{0,40}|creativecommons\.org/(?:licenses|publicdomain)/[a-z0-9./-]+")


def fetch(url, to=None):
    cmd = ["curl", "-sS", "-L", "-m", "120", "-A", AGENT, url] + (["-o", str(to)] if to else [])
    return subprocess.run(cmd, check=True, capture_output=True, text=not to).stdout


def get(page):
    text = fetch(page)
    found = [json.loads(html.unescape(m)) for m in re.findall(r"data-track-info='([^']+)'", text)]
    track = next(t for t in found if t["url"].rstrip("/") == page.rstrip("/"))
    place = HOME / track["handle"]
    place.mkdir(parents=True, exist_ok=True)
    fetch(track["fileUrl"], place / "track.mp3")
    info = {
        "title": track["title"], "artist": track["artistName"], "album": track.get("albumTitle"), "page": page,
        "licence_on_page": sorted(set(LICENCE.findall(text))),
        "sha256": hashlib.sha256((place / "track.mp3").read_bytes()).hexdigest(),
    }
    (place / "info.json").write_text(json.dumps(info, indent=1, ensure_ascii=False))
    print(json.dumps(info, ensure_ascii=False))


def sound(file, rate=22050):
    raw = subprocess.run(["ffmpeg", "-v", "error", "-i", str(file), "-ac", "1", "-ar", str(rate), "-f", "f32le", "-"], check=True, capture_output=True).stdout
    return np.frombuffer(raw, np.float32), rate


def tempo(x, rate):
    """The two most likely tempos, from how often the loud moments repeat."""
    hop = 256
    frames = np.lib.stride_tricks.sliding_window_view(x, 1024)[::hop] * np.hanning(1024)
    flux = np.maximum(0, np.diff(np.log1p(100 * np.abs(np.fft.rfft(frames, axis=1))), axis=0)).sum(1)
    flux -= flux.mean()
    own = np.correlate(flux, flux, "full")[len(flux) - 1:]
    per = rate / hop
    lags = np.arange(int(per * 60 / 200), int(per * 60 / 60))
    best = lags[np.argsort(own[lags])[::-1]]
    out = []
    for lag in best:
        bpm = 60 * per / lag
        if all(abs(bpm - b) > 4 for b in out):
            out.append(round(float(bpm), 1))
        if len(out) == 2:
            break
    return out


def look():
    for place in sorted(HOME.iterdir()):
        x, rate = sound(place / "track.mp3")
        second = np.sqrt(np.add.reduceat(x * x, np.arange(0, len(x), rate)) / rate)
        shape = "".join(" .:-=+*#%@"[min(9, int(v * 30))] for v in second)
        info = json.loads((place / "info.json").read_text())
        print(f"{info['title'][:28]:28} {len(x) / rate:6.1f}s  tempo {tempo(x, rate)}  loud by second |{shape}|")


if __name__ == "__main__":
    if sys.argv[1] == "get":
        for url in sys.argv[2:]:
            get(url)
    else:
        look()
