//! Speech to text with language detection (whisper.cpp).

use anyhow::{Context, Result};
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters, WhisperState};

pub struct Transcript {
    /// ISO 639-1 code of the spoken language, e.g. "ne".
    pub language: &'static str,
    pub text: String,
    /// The first finished sentence, if more speech follows it, and the number of
    /// samples it spans.
    pub first_sentence: Option<(String, usize)>,
}

pub struct Stt {
    state: WhisperState,
    threads: i32,
}

impl Stt {
    pub fn load(model: &str, threads: i32) -> Result<Self> {
        let ctx = WhisperContext::new_with_params(model, WhisperContextParameters::default())
            .with_context(|| format!("loading {model}"))?;
        Ok(Self {
            state: ctx.create_state()?,
            threads,
        })
    }

    /// `audio` is 16 kHz mono. `language` forces a language; `None` detects it.
    pub fn transcribe(&mut self, audio: &[f32], language: Option<&str>) -> Result<Transcript> {
        let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        params.set_language(Some(language.unwrap_or("auto")));
        params.set_n_threads(self.threads);
        params.set_no_context(true);
        params.set_print_special(false);
        params.set_print_progress(false);
        params.set_print_realtime(false);
        params.set_print_timestamps(false);
        params.set_token_timestamps(true);
        // whisper.cpp skips anything shorter than a second.
        let mut padded = audio.to_vec();
        padded.resize(padded.len().max(17_600), 0.0);
        // Encode only as much as was said (50 frames a second) instead of 30 s.
        params.set_audio_ctx((padded.len() as i32 / 320 + 128).clamp(512, 1500));
        self.state.full(params, &padded)?;

        let id = self.state.full_lang_id_from_state();
        let mut text = String::new();
        let mut words = Vec::new();
        let mut sentence: Option<(String, usize)> = None;
        let mut first_sentence = None;
        for segment in self.state.as_iter() {
            let tokens = (0..segment.n_tokens()).filter_map(|i| segment.get_token(i));
            let logprob = tokens.map(|t| t.token_data().plog).sum::<f32>() / segment.n_tokens().max(1) as f32;
            if !is_noise(segment.no_speech_probability(), logprob) && !is_sound_tag(&segment.to_str_lossy()?)
            {
                text.push_str(&segment.to_str_lossy()?);
                for token in (0..segment.n_tokens()).filter_map(|i| segment.get_token(i)) {
                    let bytes = token.to_bytes()?;
                    if bytes.starts_with(b"[_") || bytes.starts_with(b"<|") {
                        continue;
                    }
                    // A sentence only counts once something comes after it.
                    if first_sentence.is_none() && !String::from_utf8_lossy(bytes).trim().is_empty() {
                        first_sentence = sentence.take();
                    }
                    words.extend_from_slice(bytes);
                    let so_far = String::from_utf8_lossy(&words);
                    let ends = so_far
                        .trim_end()
                        .ends_with(['.', '?', '!', '。', '？', '！', '।']);
                    sentence = (ends && so_far.trim().chars().count() > 3).then(|| {
                        (
                            so_far.trim().to_string(),
                            token.token_data().t1.max(0) as usize * 160,
                        )
                    });
                }
            }
        }
        Ok(Transcript {
            language: whisper_rs::get_lang_str(id).unwrap_or("??"),
            text: text.trim().to_string(),
            first_sentence,
        })
    }
}

/// Whether to skip a segment. The no-speech score alone also flags some clear speech, so the
/// words must be doubtful too (mean token log probability).
fn is_noise(no_speech: f32, logprob: f32) -> bool {
    no_speech >= 0.6 && logprob < -0.55
}

/// Whether a segment is only a tag such as "[Pause]" or "(upbeat music)", not speech.
fn is_sound_tag(text: &str) -> bool {
    let text = text.trim();
    [('[', ']'), ('(', ')')].iter().any(|&(open, close)| {
        text.strip_prefix(open)
            .and_then(|rest| rest.strip_suffix(close))
            .is_some_and(|inside| !inside.contains([open, close]))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_confident_speech_with_a_high_no_speech_score() {
        assert!(!is_noise(0.69, -0.44)); // an English sentence that used to be dropped
        assert!(is_noise(0.94, -0.61)); // "[BLANK_AUDIO]" from silence
        assert!(!is_noise(0.05, -0.9));
    }

    #[test]
    fn recognizes_segments_that_are_only_a_sound_tag() {
        assert!(is_sound_tag(" [Pause]"));
        assert!(is_sound_tag(" (upbeat music)"));
        assert!(!is_sound_tag(" The park (KNP) is in the north."));
        assert!(!is_sound_tag("(one) and (two)"));
    }
}
