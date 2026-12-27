#!/usr/bin/env bash
# Makes the data again, trains both models and compares them with Prism. Runs on the build machine and needs no key:
#   T=~/dost/tools training/run.sh
# T is the folder with training-venv/ and the Hugging Face cache hf/. The weights go to $T/training-out/.
# Prism's answers (results/prism.dev.jsonl) come from training/baseline.py. It needs the key, so it runs on another computer.
set -euo pipefail
cd "$(dirname "$0")/.."
: "${T:?Set T to the folder with training-venv and hf}"
# At most 16 threads: other people use this machine. The tokenizer would take every core without the last setting.
export OMP_NUM_THREADS=16 MKL_NUM_THREADS=16 HF_HOME="$T/hf" TOKENIZERS_PARALLELISM=false
python3 training/prepare.py
for base in muril sarvam-1; do
  nice -n 19 "$T/training-venv/bin/python" training/train.py --base "$base" --out "$T/training-out/$base"
done
python3 training/compare.py
