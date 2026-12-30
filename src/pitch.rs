//! Rough voice pitch, to choose a male or female voice.

use crate::segment::RATE;

/// Median fundamental frequency in Hz of the voiced parts of 16 kHz audio.
pub fn median(audio: &[f32]) -> Option<f32> {
    let window = RATE / 25;
    let (shortest, longest) = (RATE / 400, RATE / 60);
    let mut found = Vec::new();
    for frame in audio.windows(window).step_by(window) {
        let mean = frame.iter().sum::<f32>() / window as f32;
        let x: Vec<f32> = frame.iter().map(|v| v - mean).collect();
        if (x.iter().map(|v| v * v).sum::<f32>() / window as f32).sqrt() < 0.01 {
            continue;
        }
        let match_at = |lag: usize| {
            let (a, b) = (&x[..window - lag], &x[lag..]);
            let dot: f32 = a.iter().zip(b).map(|(a, b)| a * b).sum();
            let norm = a.iter().map(|v| v * v).sum::<f32>() * b.iter().map(|v| v * v).sum::<f32>();
            dot / (norm.sqrt() + 1e-9)
        };
        let scores: Vec<f32> = (shortest..longest).map(match_at).collect();
        let best = scores.iter().copied().fold(0.0, f32::max);
        if best > 0.5 {
            // The first strong match, so a multiple of the period is not picked.
            if let Some(i) = scores.iter().position(|&s| s > 0.9 * best) {
                // Climb from there to the top of that peak.
                let i = (i..scores.len() - 1)
                    .find(|&j| scores[j + 1] <= scores[j])
                    .unwrap_or(i);
                found.push(RATE as f32 / (shortest + i) as f32);
            }
        }
    }
    found.sort_by(f32::total_cmp);
    found.get(found.len() / 2).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_pitch_of_a_tone() {
        for hz in [110.0f32, 220.0] {
            let tone: Vec<f32> = (0..RATE)
                .map(|i| (i as f32 * hz * std::f32::consts::TAU / RATE as f32).sin())
                .collect();
            assert!((median(&tone).unwrap() - hz).abs() < 6.0);
        }
        assert_eq!(median(&vec![0.0; RATE]), None);
    }
}
