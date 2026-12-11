# Meeting Copilot

Local-first meeting capture for macOS (Tauri + React). Mic + system audio → on-device Parakeet ASR → live transcript and notes.

## Setup

```bash
bun install
./scripts/download-parakeet-model.sh
bun run tauri:dev
```

### ASR model

Weights are **not** in git. Download NVIDIA Parakeet TDT 0.6B v3 (INT8 ONNX) into `src-tauri/models/parakeet-tdt-0.6b-v3-int8/`:

```bash
bun run asr:download
# or: ./scripts/download-parakeet-model.sh
```

| File | Size (approx) |
| --- | --- |
| `encoder-model.int8.onnx` | ~652MB |
| `decoder_joint-model.int8.onnx` | ~18MB |
| `vocab.txt` | ~94KB |
| `nemo128.onnx` | ~140KB |

Source: [istupakov/parakeet-tdt-0.6b-v3-onnx](https://huggingface.co/istupakov/parakeet-tdt-0.6b-v3-onnx) (from [nvidia/parakeet-tdt-0.6b-v3](https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3)).

Override path:

```bash
export MEETING_COPILOT_PARAKEET_MODEL=/absolute/path/to/parakeet-tdt-0.6b-v3-int8
```

Without a model, the app still runs but falls back to the scripted demo transcript.

## Dev

- Frontend: Vite + React (`bun run dev`)
- Desktop shell: `bun run tauri:dev`
