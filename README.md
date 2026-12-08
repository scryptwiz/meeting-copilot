# Meeting Copilot

Local-first meeting capture for macOS (Tauri + React). Mic + system audio → on-device Whisper → live transcript and notes.

## Setup

```bash
bun install
./scripts/download-whisper-model.sh
bun run tauri:dev
```

### Whisper models

Model weights are **not** in git (`*.bin` is ignored). Everyone downloads their own copy into `src-tauri/models/`:

| Command | File | Size (approx) | Notes |
| --- | --- | --- | --- |
| `./scripts/download-whisper-model.sh small` | `ggml-small.bin` | ~465MB | Default — multilingual, better accents |
| `./scripts/download-whisper-model.sh medium` | `ggml-medium.bin` | ~1.5GB | Higher quality, slower |
| `./scripts/download-whisper-model.sh base.en` | `ggml-base.en.bin` | ~140MB | English-only fallback |

The app picks the first file it finds, in order: `medium` → `small` → `small.en` → `base` → `base.en`.

Override path anytime:

```bash
export MEETING_COPILOT_WHISPER_MODEL=/absolute/path/to/ggml-small.bin
```

Weights come from the public [whisper.cpp](https://huggingface.co/ggerganov/whisper.cpp) Hugging Face repo.

Without a model, the app still runs but falls back to the scripted demo transcript.

## Dev

- Frontend: Vite + React (`bun run dev`)
- Desktop shell: `bun run tauri:dev`
- IDE: VS Code / Cursor + Tauri + rust-analyzer
