# Third-party models, data and software

Models and voices are downloaded at run time and are not part of this repository. Check each
licence before redistributing or using them commercially.

| Component | Use | Licence |
|---|---|---|
| [NLLB-200 600M](https://huggingface.co/facebook/nllb-200-distilled-600M), [CTranslate2 conversion](https://huggingface.co/JustFrederik/nllb-200-distilled-600M-ct2-int8) | Translation | **CC-BY-NC 4.0 (non-commercial)** |
| [Whisper](https://github.com/openai/whisper) via [whisper.cpp](https://github.com/ggml-org/whisper.cpp) | Speech to text | MIT |
| [Silero VAD](https://github.com/snakers4/silero-vad) | Pause detection | MIT |
| [CTranslate2](https://github.com/OpenNMT/CTranslate2) | Translation runtime | MIT |
| [Piper](https://github.com/OHF-Voice/piper1-gpl) | Voice engine, installed separately | GPL-3.0 |
| [Piper voices](https://huggingface.co/rhasspy/piper-voices) | Voices | Differs per voice; see each model card |
| [FLEURS](https://huggingface.co/datasets/google/fleurs) | Benchmark clips | CC-BY 4.0 |
| [egui / eframe](https://github.com/emilk/egui) | Window | MIT or Apache-2.0 |

Rust dependencies and their versions are listed in `Cargo.lock`.
