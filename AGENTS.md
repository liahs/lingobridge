# Notes for coding agents

Rust desktop app for Linux: local live speech translation. Read
[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) before changing the pipeline or audio routing.

## Commands

    cargo build --release
    cargo test --release
    cargo fmt
    python3 testclips/fetch.py && cargo run --release --bin bench
    cargo run --release --example live -- paplay 45     # QUIET=1 tests muting

Debug builds of the model libraries are very slow; use `--release`.

## Rules

- Never record a PulseAudio stream that may not exist: `parec` falls back to the microphone.
- Anything that moves or mutes another app's audio must be undone on stop, on exit and at the next
  start.
- Do not save audio. Save text only when the user asks.
- The only network use is downloading models, voices and voice components.
- Models run off the UI thread.
- Every language needs an entry in `translate.rs`, and in `speak.rs` if it has a voice.
- `src/say.py` is GPL-3.0-or-later; keep Piper code out of the MIT sources.
- Do not commit models, recordings or downloaded test clips.

## Testing audio safely

Play test clips into a temporary null sink so nothing is heard and no microphone is used:

    pactl load-module module-null-sink sink_name=lt_test   # prints a module id
    paplay --device=lt_test clip.wav
    pactl unload-module <id>

Do not record a person's microphone or app audio without asking them.

## Before reporting a change as done

Run the tests. For window changes, look at both themes and the subtitle bar. State what was not
tried.
