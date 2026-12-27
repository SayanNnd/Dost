"""Reads replies for Dost with one of the models of docs/MODEL.md, on this computer only.

Dost asks it when "Who reads your yes or no" in the settings is not Sarvam Prism. Prism reads the reply when this program does
not run, has an error, or needs more than 2 seconds.
  python training/serve.py sarvam-1-lora --weights $T/training-out
sarvam-1 needs no weights of ours. sarvam-1-lora needs <weights>/sarvam-1/adapter.safetensors, and muril needs
<weights>/muril/classifier.safetensors. Version 2 is the same in sarvam-1-v2/ and muril-v2/, from the branch trideep-training.
They are not in git: train.py writes them. The first start downloads the base model.
When Dost asks for another model, this one makes room for it, and Prism answers until the new one is ready.
"""
import argparse
import json
import threading
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path

from safetensors.torch import load_file

from prepare import ANSWERS
from train import BASES, muril, predict, sarvam_1

PORT = 8425  # ADDRESS in crates/core/src/sarvam/local.rs.
MODELS = ("sarvam-1", "sarvam-1-lora", "sarvam-1-lora-v2", "muril", "muril-v2")
LONGEST = 64 * 1024


def load(name, weights):
    """The model and its function for the logits, as train.py makes them, with the trained weights on top."""
    if name.startswith("muril"):
        saved = load_file(weights / name / "classifier.safetensors")
        model, logits, _ = muril(BASES["muril"])
        model.load_state_dict(saved)
        return model, logits
    # A new LoRA adapter changes nothing until it is trained, so without our weights this is sarvam-1 as it is.
    saved = load_file(weights / name.replace("-lora", "") / "adapter.safetensors") if name != "sarvam-1" else None
    model, logits, _ = sarvam_1(BASES["sarvam-1"])
    if saved:
        from peft import set_peft_model_state_dict

        result = set_peft_model_state_dict(model, saved)
        assert not result.unexpected_keys, "the adapter does not fit sarvam-1"
    return model, logits


class Reader:
    """Holds one model at a time, because sarvam-1 needs about 5 GB."""

    def __init__(self, weights):
        self.weights, self.name, self.ready = weights, None, None

    def want(self, name):
        if name != self.name:
            self.name, self.ready = name, None
            threading.Thread(target=self.fetch, args=(name,), daemon=True).start()

    def fetch(self, name):
        print(f"{name}: loading", flush=True)
        try:
            ready = load(name, self.weights)
            predict(*ready, [{"question": "Should I send it?", "reply": "haan"}])  # The first answer is slow.
        except Exception as error:  # Prism goes on. To try again, start this program again.
            return print(f"{name}: {error}", flush=True)
        if self.name == name:
            self.ready = ready
            print(f"{name}: ready", flush=True)

    def read(self, line):
        return dict(zip(ANSWERS, predict(*self.ready, [line])[0]))


def handler(reader):
    class Handler(BaseHTTPRequestHandler):
        def do_POST(self):
            # A web page cannot send this type to another address without permission, and nobody gives it here.
            size = int(self.headers.get("content-length") or 0)
            if self.path != "/read" or self.headers.get("content-type") != "application/json" or not 0 < size <= LONGEST:
                return self.answer(400, {"error": "not a reply to read"})
            try:
                asked = json.loads(self.rfile.read(size))
                name, line = asked["model"], {"question": str(asked["question"]), "reply": str(asked["reply"])}
            except (ValueError, KeyError, TypeError):
                return self.answer(400, {"error": "not a reply to read"})
            if name not in MODELS:
                return self.answer(404, {"error": "no such model"})
            reader.want(name)
            if not reader.ready:
                return self.answer(503, {"error": "the model is not ready"})
            self.answer(200, {"model": name, "probabilities": reader.read(line)})

        def answer(self, status, value):
            body = json.dumps(value).encode()
            self.send_response(status)
            self.send_header("content-type", "application/json")
            self.send_header("content-length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

        def log_message(self, *_):
            pass  # The words of the user stay out of the terminal.

    return Handler


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("model", choices=MODELS)
    parser.add_argument("--weights", type=Path, default=Path(__file__).resolve().parent / "out", help="folder with sarvam-1/, muril/, sarvam-1-v2/ or muril-v2/ from train.py")
    args = parser.parse_args()
    reader = Reader(args.weights)
    reader.want(args.model)
    print(f"Dost can ask on 127.0.0.1:{PORT}. Ctrl+C stops it.", flush=True)
    try:
        HTTPServer(("127.0.0.1", PORT), handler(reader)).serve_forever()
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    main()
