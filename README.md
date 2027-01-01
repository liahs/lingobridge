<img src="assets/lingobridge.png" alt="" width="96">

# LingoBridge

Live speech translation for Linux meetings, calls and videos. Speech recognition, translation and
voices all run on your own computer. Written in Rust.

![Main window](docs/images/window-dark.png)

> Early software (0.1). It has been tried on one machine. In meetings, only sending a translated
> voice to the other person has been tried.

## What it does

- Captions what you hear (all system sound, one app or a microphone) and what you say
- Detects the spoken language and shows the original with its translation, in 24 languages
- Reads translations aloud, optionally muting the original
- Speaks your translation into a virtual microphone that meeting apps can select
- Male or female voice, or matched to the speaker's pitch
- Subtitle bar that stays on top, light and dark themes, transcript export

![Subtitle bar](docs/images/subtitle-bar.png)

## Requirements

- Linux with PipeWire or PulseAudio (developed on Linux Mint 22.3)
- Rust 1.95 or newer
- A Vulkan GPU is strongly recommended. Development machine: i5-9300HF, 16 GB RAM, GTX 1050 3 GB
- About 1 GB of disk for models, more for voices

## Install

    sudo apt install build-essential pkg-config cmake clang libclang-dev libvulkan-dev glslc \
        spirv-headers pulseaudio-utils curl python3-venv fonts-noto-core fonts-noto-cjk
    git clone https://github.com/liahs/lingobridge.git && cd lingobridge
    cargo run --release

`./scripts/install.sh` adds LingoBridge to your application menu.

The first build takes several minutes. The first run downloads about 800 MB of models to
`~/.local/share/lingobridge/models`. Without a Vulkan GPU, build with `--no-default-features`
(much slower).

For spoken translations, install the voice engine once. Voices download on first use.

    python3 -m venv ~/.local/share/lingobridge/piper
    ~/.local/share/lingobridge/piper/bin/pip install "piper-tts[zh,ja,th]"

## Use

1. **Them**: choose what to listen to, their language (or automatic) and the language you want.
2. **You**: choose your microphone, your language and the language to translate into.
3. Press **Start listening**.

Use headphones, so your microphone does not pick up the other side.

| Option | Effect |
|---|---|
| Speak it to me | Reads their translation on your default output |
| Mute original | Moves the source to a silent output while listening. Stop or close the app to restore it |
| Speak to the meeting | Choose **LingoBridge-microphone** in your meeting app; others hear only the translated voice |

If the app is killed while the original is muted, start it again to restore the sound.

## Using it in a meeting

    Your voice:   real mic -> LingoBridge -> LingoBridge-microphone -> meeting -> others
    Their voice:  meeting -> LingoBridge -> your headphones

1. Under **You**, choose your real microphone, your language and theirs, and tick
   **Speak to the meeting**. This creates **LingoBridge-microphone**.
2. Under **Them**, choose the browser or meeting app. It is listed once it plays sound; press the
   refresh button (while stopped) to update the lists.
3. Press **Start listening**.
4. In the meeting, set the microphone to **LingoBridge-microphone** and the speakers to your
   headphones. In Google Meet: **More options > Settings > Audio**. In Zoom, Teams and others,
   look in the app's audio settings.
5. Say one sentence and pause. Check on a second device that others hear the translation.

- Leave the system's input (Sound settings) on your real microphone. LingoBridge-microphone is
  chosen only in the meeting app, and it carries only the translated voice.
- LingoBridge-microphone disappears when LingoBridge closes, so switch the meeting back to your
  normal microphone afterwards. Check the setting again each time you rejoin.
- A Bluetooth headset's microphone lowers its sound quality. Using the laptop's microphone and
  listening through the headset avoids this.
- If a microphone or app is missing, stop and press refresh. If the meeting app does not show
  LingoBridge-microphone, reload the page or restart the app.

## Speed and accuracy

On the development machine: transcription about 0.6 s per English clip, and captions about 1 to 4 s
after a pause. English word error rate was about 5% on 30 FLEURS clips. Other hardware, languages
and noisy microphones will differ.

## Known limits

- Nepali is experimental: speech recognition is poor, and Nepali is sometimes detected as Hindi
- Translation and voice trail the speaker by a few seconds; fast dialogue can skip spoken sentences
- Some languages have only a male or only a female voice
- The male Chinese voice is a lowered copy of another voice and may sound less natural
- Right-to-left text mixed with other scripts may be ordered wrongly

## Privacy

Audio is processed in memory and not saved. Text is saved only when you press the save button.
The network is used to download models, voices and voice components.

## Documentation

- [Product requirements](docs/PRD.md)
- [Architecture and code structure](docs/ARCHITECTURE.md)
- [Contributing](CONTRIBUTING.md) and [notes for coding agents](AGENTS.md)
- [Third-party models and licences](THIRD_PARTY_NOTICES.md)

## Licence

MIT, except `src/say.py` (GPL-3.0-or-later). **The default translation model, NLLB-200, is for
non-commercial use only.** See [third-party notices](THIRD_PARTY_NOTICES.md).
