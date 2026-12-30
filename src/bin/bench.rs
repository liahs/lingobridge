//! Times transcription and translation on the clips listed in testclips/clips.tsv.
//! Usage: bench [whisper-model]

use anyhow::Result;
use lingobridge::{stt::Stt, translate::Nllb};
use std::time::Instant;

fn main() -> Result<()> {
    let model = std::env::args()
        .nth(1)
        .unwrap_or_else(|| lingobridge::models::path(lingobridge::models::WHISPER));
    let mut stt = Stt::load(&model, 4)?;
    let nllb = Nllb::load(&lingobridge::models::path("nllb"), 4)?;
    let (mut n, mut right, mut total, mut worst) = (0, 0, 0.0, 0.0f64);
    let limit = std::env::args()
        .nth(2)
        .and_then(|a| a.parse().ok())
        .unwrap_or(usize::MAX);
    for row in std::fs::read_to_string("testclips/clips.tsv")?
        .lines()
        .filter(|r| r.starts_with(&std::env::var("ONLY").unwrap_or_default()))
        .step_by(
            std::env::var("STEP")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(1),
        )
        .take(limit)
    {
        let mut f = row.split('\t');
        let (file, lang, reference) = (f.next().unwrap(), f.next().unwrap(), f.next().unwrap());
        let mut wav = hound::WavReader::open(format!("testclips/{file}"))?;
        let audio: Vec<f32> = wav.samples::<f32>().collect::<Result<_, _>>()?;

        let start = Instant::now();
        let heard = stt.transcribe(&audio, std::env::var("FORCE").is_ok().then_some(lang))?;
        let stt_s = start.elapsed().as_secs_f64();
        let target = if lang == "en" { "ne" } else { "en" };
        let start = Instant::now();
        let translated = nllb.translate(&heard.text, heard.language, target);
        let tr_s = start.elapsed().as_secs_f64();

        n += 1;
        right += (heard.language == lang) as u32;
        total += stt_s + tr_s;
        worst = worst.max(stt_s + tr_s);
        println!(
            "{file} len={:.1}s stt={stt_s:.1}s tr={tr_s:.1}s lang={}\n  ref : {reference}\n  heard: {}\n  -> {target}: {}",
            audio.len() as f64 / 16000.0,
            heard.language,
            heard.text,
            translated.unwrap_or_else(|e| e.to_string()),
        );
    }
    println!(
        "\n{model}: language {right}/{n}, mean {:.1}s, worst {worst:.1}s",
        total / n as f64
    );
    Ok(())
}
