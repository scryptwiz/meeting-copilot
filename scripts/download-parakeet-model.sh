#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DEST_DIR="$ROOT/src-tauri/models/parakeet-tdt-0.6b-v3-int8"
BASE_URL="https://huggingface.co/istupakov/parakeet-tdt-0.6b-v3-onnx/resolve/main"

FILES=(
  "vocab.txt"
  "config.json"
  "nemo128.onnx"
  "decoder_joint-model.int8.onnx"
  "encoder-model.int8.onnx"
)

mkdir -p "$DEST_DIR"

download() {
  local file="$1"
  local out="$DEST_DIR/$file"
  if [[ -f "$out" ]]; then
    echo "Already present: $out"
    return 0
  fi
  echo "Downloading $file → $out"
  if command -v curl >/dev/null 2>&1; then
    curl -L --fail --progress-bar -o "$out.partial" "$BASE_URL/$file"
  elif command -v wget >/dev/null 2>&1; then
    wget -O "$out.partial" "$BASE_URL/$file"
  else
    echo "Need curl or wget to download models." >&2
    exit 1
  fi
  mv "$out.partial" "$out"
}

for f in "${FILES[@]}"; do
  download "$f"
done

ls -lh "$DEST_DIR"
echo "Done. Model dir: $DEST_DIR"
