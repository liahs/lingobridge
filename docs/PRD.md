# Product requirements

## Problem

People in meetings, calls or videos in another language need to follow and reply without sending
their audio to a cloud service.

## Users

- Someone following a meeting or video in a language they do not speak well
- Someone who wants to answer in their own language and be heard in another

## Goals

1. Translate what the user hears and says, live, on a mid-range Linux laptop.
2. Show which language is being spoken.
3. Keep audio and text on the device.
4. Be usable without a terminal once installed.

## Non-goals (for now)

- Windows, macOS or mobile
- Copying a speaker's own voice
- Word-by-word simultaneous interpretation
- Telling apart several speakers in one audio stream

## Requirements and status

| Requirement | Status |
|---|---|
| Choose their language or detect it; choose the target language | Done |
| Choose your own language and target | Done |
| Capture all system sound, one app, or a microphone | Done |
| Captions with original and translation | Done |
| Caption a finished sentence without waiting for a pause | Done, not reliable on every sentence |
| Read translations aloud; mute the original | Done |
| Send the translated voice to meeting apps | Done, not yet tried in a real call |
| Male, female or speaker-matched voice | Done, where the language has both |
| Subtitle bar, light and dark themes | Done |
| Transcript export on request only | Done |
| Remember chosen audio sources | Planned |
| `.deb` package with menu entry and voice engine setup | Planned |
| Better Nepali speech recognition | Planned |

## Quality targets

| Measure | Target | Latest (development machine) |
|---|---|---|
| Caption after a pause | 5 s or less | about 1 to 4 s on test clips |
| English word error rate, clean speech | 10% or less | about 5% (30 FLEURS clips) |

## Constraints

- 3 GB of GPU memory, so small models
- The default translation model (NLLB-200) is non-commercial. A commercial release needs a
  replacement such as MADLAD-400, with speed and quality measured again.

## Open questions

- Is the spoken voice natural enough to use in a meeting?
- How much delay will the other side of a call accept?
