#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DEST_DIR="$ROOT/src-tauri/models"
BASE_URL="https://huggingface.co/ggerganov/whisper.cpp/resolve/main"

MODEL="${1:-small}"
FILE="ggml-${MODEL}.bin"
URL="${BASE_URL}/${FILE}"
OUT="${DEST_DIR}/${FILE}"

mkdir -p "$DEST_DIR"

if [[ -f "$OUT" ]]; then
  echo "Already present: $OUT"
  ls -lh "$OUT"
  exit 0
fi

echo "Downloading $FILE → $OUT"
echo "Source: $URL"

if command -v curl >/dev/null 2>&1; then
  curl -L --fail --progress-bar -o "$OUT.partial" "$URL"
elif command -v wget >/dev/null 2>&1; then
  wget -O "$OUT.partial" "$URL"
else
  echo "Need curl or wget to download models." >&2
  exit 1
fi

mv "$OUT.partial" "$OUT"
ls -lh "$OUT"
echo "Done."
