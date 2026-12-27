"""Asks a trained model for its answers, without training:
  python training/predict.py ADAPTER.safetensors NAME SET...   sarvam-1. Writes results/NAME.SET.jsonl
  python training/predict.py FOLDER muril-v2 test              MuRIL, from the folder of the Hugging Face repo
"""
import os
import sys

import torch
from peft import set_peft_model_state_dict
from safetensors.torch import load_file

from prepare import DATA, read
from train import BASES, accuracy, muril, predict, sarvam_1, write

path, name, *sets = sys.argv[1:]
torch.set_num_threads(int(os.environ.get("OMP_NUM_THREADS", 16)))
if os.path.isdir(path):
    model, logits, _ = muril(BASES["muril"])
    model.load_state_dict(load_file(f"{path}/model.safetensors"))
else:
    model, logits, _ = sarvam_1(BASES["sarvam-1"])
    missing = set_peft_model_state_dict(model, load_file(path)).unexpected_keys
    assert not missing, missing
for part in sets:
    lines = read(DATA / f"{part}.jsonl", source="person" if part == "test" else "generated")
    probabilities = predict(model, logits, lines)
    write(name, part, lines, probabilities)
    print(name, part, f"accuracy {accuracy(lines, probabilities):.3f}", flush=True)
