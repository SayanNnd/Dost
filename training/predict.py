"""Asks a trained adapter of sarvam-1 for its answers, without training:
  python training/predict.py ADAPTER.safetensors NAME SET...   writes results/NAME.SET.jsonl
"""
import os
import sys

import torch
from peft import set_peft_model_state_dict
from safetensors.torch import load_file

from prepare import DATA, read
from train import BASES, accuracy, predict, sarvam_1, write

path, name, *sets = sys.argv[1:]
torch.set_num_threads(int(os.environ.get("OMP_NUM_THREADS", 16)))
model, logits, _ = sarvam_1(BASES["sarvam-1"])
missing = set_peft_model_state_dict(model, load_file(path)).unexpected_keys
assert not missing, missing
for part in sets:
    lines = read(DATA / f"{part}.jsonl")
    probabilities = predict(model, logits, lines)
    write(name, part, lines, probabilities)
    print(name, part, f"accuracy {accuracy(lines, probabilities):.3f}", flush=True)
