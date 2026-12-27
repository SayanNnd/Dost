"""Packs the trained MuRIL into one small file for the desktop app: 8-bit numbers, with the tokenizer inside.

  python training/pack.py FOLDER reply-reader.gguf      FOLDER has model.safetensors and tokenizer.json
The app reads it in crates/desktop/src/reply.rs, from the folder of its settings. Needs: gguf, safetensors, numpy.
"""
import json
import sys
from pathlib import Path

import gguf
from safetensors.numpy import load_file

folder, out = Path(sys.argv[1]), sys.argv[2]
assert json.loads((folder / "config.json").read_text())["id2label"] == {"0": "yes", "1": "no", "2": "change", "3": "unclear"}
writer = gguf.GGUFWriter(out, "bert")
writer.add_string("tokenizer.json", (folder / "tokenizer.json").read_text(encoding="utf-8"))
for name, tensor in load_file(folder / "model.safetensors").items():
    if name.endswith("position_ids"):
        continue
    # Only the large tables get small numbers. The norms, the biases and the last layer stay exact.
    small = tensor.ndim == 2 and tensor.shape[1] % 32 == 0 and "classifier" not in name and "token_type" not in name and "position" not in name
    kind = gguf.GGMLQuantizationType.Q8_0 if small else gguf.GGMLQuantizationType.F32
    writer.add_tensor(name, gguf.quantize(tensor, kind), raw_dtype=kind)
writer.write_header_to_file()
writer.write_kv_data_to_file()
writer.write_tensors_to_file()
writer.close()
print(out, Path(out).stat().st_size // 2**20, "MB")
