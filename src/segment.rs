//! Cuts a live audio stream into utterances at pauses (Silero VAD).

use anyhow::Result;
use whisper_rs::{WhisperVadContext, WhisperVadContextParams};

pub const RATE: usize = 16_000;
/// Samples covered by one VAD probability.
const FRAME: usize = 512;
const THRESHOLD: f32 = 0.5;
const PAUSE: usize = RATE * 45 / 100;
const PAD: usize = RATE / 5;
const MAX: usize = RATE * 10;
/// Shortest stretch worth checking for a finished sentence.
const PARTIAL: usize = RATE * 5 / 2;

#[derive(Debug, PartialEq)]
pub enum Cut {
    /// Keep collecting.
    Wait,
    /// Nothing but silence: drop all except the last few samples.
    Silence,
    /// The first `n` samples are one utterance.
    At(usize),
}

pub fn decide(probs: &[f32], len: usize) -> Cut {
    let voiced = probs.iter().filter(|&&p| p >= THRESHOLD).count();
    let Some(last) = probs.iter().rposition(|&p| p >= THRESHOLD) else {
        return Cut::Silence;
    };
    let speech_end = ((last + 1) * FRAME).min(len);
    if len - speech_end >= PAUSE {
        // Under a quarter of a second of voice is a click or a cough.
        return if voiced * FRAME < RATE / 4 {
            Cut::Silence
        } else {
            Cut::At((speech_end + PAD).min(len))
        };
    }
    if len < MAX {
        return Cut::Wait;
    }
    // Speaker has not paused: cut at the quietest frame of the last three seconds.
    let from = probs.len().saturating_sub(3 * RATE / FRAME);
    let quietest = (from..probs.len()).min_by(|&a, &b| probs[a].total_cmp(&probs[b]));
    Cut::At(quietest.map_or(len, |i| (i * FRAME).min(len)))
}

/// Audio to process, with its position in the stream.
pub struct Piece {
    pub audio: Vec<f32>,
    pub start: u64,
    /// The speaker has not paused yet; more of this audio will follow.
    pub partial: bool,
}

pub struct Segmenter {
    vad: WhisperVadContext,
    buffer: Vec<f32>,
    /// Stream position of `buffer[0]`.
    start: u64,
}

impl Segmenter {
    pub fn new(model: &str) -> Result<Self> {
        let mut params = WhisperVadContextParams::new();
        params.set_n_threads(1);
        params.set_use_gpu(false);
        Ok(Self {
            vad: WhisperVadContext::new(model, params)?,
            buffer: Vec::new(),
            start: 0,
        })
    }

    fn take(&mut self, n: usize) -> Vec<f32> {
        let n = n.min(self.buffer.len());
        self.start += n as u64;
        self.buffer.drain(..n).collect()
    }

    /// Adds audio (about half a second at a time). Audio before `done` has already
    /// been captioned. `want_partial` asks for a snapshot while speech continues.
    pub fn push(&mut self, audio: &[f32], done: u64, want_partial: bool) -> Result<Option<Piece>> {
        self.take(done.saturating_sub(self.start) as usize);
        if audio.is_empty() {
            return Ok(None);
        }
        self.buffer.extend_from_slice(audio);
        self.vad.detect_speech(&self.buffer)?;
        Ok(match decide(self.vad.probabilities(), self.buffer.len()) {
            Cut::Wait => (want_partial && self.buffer.len() >= PARTIAL).then(|| Piece {
                audio: self.buffer.clone(),
                start: self.start,
                partial: true,
            }),
            Cut::Silence => {
                self.take(self.buffer.len().saturating_sub(PAD));
                None
            }
            Cut::At(n) => {
                let start = self.start;
                Some(Piece {
                    audio: self.take(n),
                    start,
                    partial: false,
                })
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn probs(pattern: &[(f32, usize)]) -> Vec<f32> {
        pattern
            .iter()
            .flat_map(|&(p, n)| std::iter::repeat(p).take(n))
            .collect()
    }

    #[test]
    fn cuts_at_pause_and_ignores_clicks() {
        let spoken = probs(&[(0.9, 40), (0.1, 25)]);
        assert_eq!(decide(&spoken, 65 * FRAME), Cut::At(40 * FRAME + PAD));
        assert_eq!(decide(&probs(&[(0.9, 40), (0.1, 5)]), 45 * FRAME), Cut::Wait);
        assert_eq!(decide(&probs(&[(0.1, 40)]), 40 * FRAME), Cut::Silence);
        assert_eq!(decide(&probs(&[(0.9, 3), (0.1, 25)]), 28 * FRAME), Cut::Silence);
    }

    #[test]
    fn forces_a_cut_when_nobody_pauses() {
        let mut p = probs(&[(0.9, 384)]);
        p[360] = 0.2;
        assert_eq!(decide(&p, 384 * FRAME), Cut::At(360 * FRAME));
    }
}
