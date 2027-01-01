# Architecture

## Data flow

```mermaid
flowchart LR
  A[App, system sound or mic] -->|parec, 16 kHz mono| B[Capture thread]
  B --> C[Segmenter: Silero VAD]
  C -->|utterances and partial snapshots| D[Worker thread]
  D --> E[Whisper: text and language]
  E --> F[NLLB-200: translation]
  F --> G[Window: captions]
  G --> H[Speaker thread: Piper]
  H --> I[Headphones]
  H --> J[Virtual microphone]
```

## Threads and processes

- **UI thread** (egui): settings, captions, starting and stopping. It never runs a model.
- **One capture thread per side** (Them, Me): reads `parec` and cuts audio at pauses.
- **One worker thread**: owns both models and handles utterances in order, so they share the GPU.
- **Speaker threads**: one for your headphones, one for the virtual microphone. Each drives a
  Python process (`say.py`) that keeps voices loaded. If speech falls behind, old sentences are
  dropped.

## When a caption is produced

1. **Pause**: 0.45 s of silence ends an utterance.
2. **Finished sentence**: while someone keeps talking, the worker gets a snapshot about once a
   second. A sentence is accepted when two snapshots agree on it and more speech follows. The
   captioned audio is then dropped, tracked by stream position so nothing repeats.
3. **Limit**: after 10 s without either, the audio is cut at its quietest recent point.

Whisper's encoder window is shortened to the length of the audio (at least 512 frames), which
roughly halves transcription time.

## Audio routing

- **One app**: `parec --monitor-stream`. Apps replace their streams on pause or next episode, so
  the stream is looked up by app name again. A missing stream must never be recorded: `parec`
  would fall back to the microphone.
- **Mute original**: a null sink `lingobridge_quiet` is loaded, the source's streams are moved
  to it and its monitor is recorded. Unloading it returns the streams to the normal output.
- **Virtual microphone**: a null sink `lingobridge_out` remapped to the source
  `lingobridge_mic`.
- Modules left by a killed process are removed at the next start.

## Code structure

| Path | Contents |
|---|---|
| `src/main.rs` | Window, subtitle bar, themes, fonts |
| `src/icons.rs` | Line icons |
| `src/pipeline.rs` | Capture-to-worker flow and caption events |
| `src/audio.rs` | Listing sources, capture, muting |
| `src/segment.rs` | Pause detection and utterance cutting |
| `src/stt.rs` | Speech to text, language, first finished sentence |
| `src/translate.rs` | Language table and translation |
| `src/speak.rs`, `src/say.py` | Voice table and spoken output |
| `src/virtual_mic.rs` | PulseAudio modules |
| `src/pitch.rs` | Pitch estimate for voice matching |
| `src/models.rs` | Model paths and downloads |
| `src/config.rs` | Saved settings |
| `src/bin/bench.rs` | Speed and accuracy benchmark |
| `tinyasr-bench/` | Whisper against TinyASR on the benchmark clips (built separately) |
| `examples/live.rs` | Headless run of the pipeline on a playing app |
| `testclips/fetch.py` | Downloads benchmark speech clips |
| `assets/` | App icon |
| `packaging/`, `scripts/install.sh` | Menu entry and per-user install |

## Files on disk

- Settings: `~/.config/lingobridge/config.json`
- Models and voices: `~/.local/share/lingobridge/models`
- Voice engine: `~/.local/share/lingobridge/piper`
