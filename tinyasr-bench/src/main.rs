//! Compares Whisper and TinyASR on testclips/, with translation loaded as in the app.
//! Run from the repository root:
//!   python3 testclips/fetch.py && python3 tinyasr-bench/fetch.py
//!   cargo run --release --manifest-path tinyasr-bench/Cargo.toml -- whisper|tinyasr
//! FORCE=1 gives the engine the spoken language instead of detecting it.

use anyhow::{anyhow, Result};
use lingobridge::{models, stt::Stt, translate::Nllb};
use std::{collections::HashMap, time::Instant};

const THREADS: usize = 4;
/// TinyASR pack and the code it uses for each clip language.
const PACKS: &[(&str, &str, &str)] = &[
    ("en", "en-ru-uk", "en"),
    ("hi", "hi-mr-ur", "hi"),
    ("ur", "hi-mr-ur", "ur"),
    ("de", "fr-de", "de"),
    ("fr", "fr-de", "fr"),
    ("zh", "zh", "zh-Hans"),
];

struct Tiny {
    lid: tinyasr::lid::Model,
    packs: HashMap<&'static str, tinyasr::Models>,
}

impl Tiny {
    fn load() -> Result<Self> {
        let dir = "tinyasr-bench/models";
        let vad = format!("{dir}/silero_vad.onnx");
        let mut lid = tinyasr::lid::Model::from_file(format!("{dir}/tinylid.bin")).map_err(|e| anyhow!(e))?;
        lid.set_vad(&std::fs::read(&vad)?).map_err(|e| anyhow!(e))?;
        lid.set_threads(THREADS);
        let mut packs = HashMap::new();
        for &(_, pack, _) in PACKS {
            if !packs.contains_key(pack) {
                let mut m =
                    tinyasr::Models::load_file(format!("{dir}/{pack}.tzf"), &vad).map_err(|e| anyhow!(e))?;
                m.set_threads(THREADS);
                packs.insert(pack, m);
            }
        }
        Ok(Self { lid, packs })
    }

    /// Returns the language and the text; the text is empty if no pack covers the language.
    fn transcribe(&self, audio: &[f32], forced: Option<&str>) -> Result<(String, String)> {
        let lang = match forced {
            Some(l) => l.to_string(),
            // No candidates: choose among every language tinylid knows, as Whisper does.
            None => self.lid.detect(audio, &[]).map_or("??".into(), |d| d.0),
        };
        let Some(&(_, pack, code)) = PACKS.iter().find(|p| p.0 == lang) else {
            return Ok((lang, String::new()));
        };
        let mut t = tinyasr::Transcription::new(&self.packs[pack], code, tinyasr::DEFAULT_BEAM)
            .map_err(|e| anyhow!(e))?;
        t.push(audio);
        t.finish();
        let mut text = String::new();
        for word in t.flatten() {
            // `join` words attach to the one before, as Chinese characters do.
            if !word.join && !text.is_empty() {
                text.push(' ');
            }
            text.push_str(&word.text);
        }
        Ok((lang, text))
    }
}

/// CPU seconds used by this process, all threads (Linux counts in hundredths).
fn cpu_seconds() -> f64 {
    let stat = std::fs::read_to_string("/proc/self/stat").unwrap_or_default();
    let fields: Vec<&str> = stat.rsplit(')').next().unwrap_or("").split_whitespace().collect();
    let ticks = |i: usize| fields.get(i).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
    (ticks(11) + ticks(12)) / 100.0
}

/// Lower case without punctuation; Chinese is compared by character, others by word.
fn units(text: &str, lang: &str) -> Vec<String> {
    let clean: String = text
        .to_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_punctuation() || "।，。！？、：；“”‘’«»„…–—¿¡（）".contains(c)
            {
                ' '
            } else {
                c
            }
        })
        .collect();
    if lang == "zh" {
        clean
            .chars()
            .filter(|c| !c.is_whitespace())
            .map(String::from)
            .collect()
    } else {
        clean.split_whitespace().map(String::from).collect()
    }
}

/// Edit distance between two sequences.
fn errors(reference: &[String], heard: &[String]) -> usize {
    let mut row: Vec<usize> = (0..=heard.len()).collect();
    for (i, r) in reference.iter().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, h) in heard.iter().enumerate() {
            let best = (diagonal + (r != h) as usize).min(row[j] + 1).min(row[j + 1] + 1);
            diagonal = row[j + 1];
            row[j + 1] = best;
        }
    }
    row[heard.len()]
}

#[derive(Default)]
struct Sum {
    clips: usize,
    right: usize,
    errors: usize,
    units: usize,
    audio: f64,
    stt: f64,
    cpu: f64,
    translate: f64,
}

fn main() -> Result<()> {
    let engine = std::env::args().nth(1).unwrap_or_default();
    let (mut whisper, tiny) = match engine.as_str() {
        "whisper" => (
            Some(Stt::load(&models::path(models::WHISPER), THREADS as i32)?),
            None,
        ),
        "tinyasr" => (None, Some(Tiny::load()?)),
        _ => return Err(anyhow!("usage: tinyasr-bench whisper|tinyasr")),
    };
    let nllb = Nllb::load(&models::path("nllb"), THREADS)?;
    let forced = std::env::var("FORCE").is_ok();
    let mut sums: Vec<(String, Sum)> = Vec::new();

    // The first pass compiles GPU shaders and starts threads; keep it out of the timings.
    let mut wav = hound::WavReader::open("testclips/en_0.wav")?;
    let warm: Vec<f32> = wav.samples::<f32>().collect::<Result<_, _>>()?;
    match (&mut whisper, &tiny) {
        (Some(w), _) => drop(w.transcribe(&warm, None)?),
        (_, Some(t)) => drop(t.transcribe(&warm, None)?),
        _ => unreachable!(),
    }
    nllb.translate("Hello.", "en", "ne")?;

    for row in std::fs::read_to_string("testclips/clips.tsv")?.lines() {
        let mut f = row.split('\t');
        let (file, lang, reference) = (f.next().unwrap(), f.next().unwrap(), f.next().unwrap());
        let mut wav = hound::WavReader::open(format!("testclips/{file}"))?;
        let audio: Vec<f32> = wav.samples::<f32>().collect::<Result<_, _>>()?;

        let (cpu, start) = (cpu_seconds(), Instant::now());
        let (detected, text) = match (&mut whisper, &tiny) {
            (Some(w), _) => {
                let t = w.transcribe(&audio, forced.then_some(lang))?;
                (t.language.to_string(), t.text)
            }
            (_, Some(t)) => t.transcribe(&audio, forced.then_some(lang))?,
            _ => unreachable!(),
        };
        let (stt, cpu) = (start.elapsed().as_secs_f64(), cpu_seconds() - cpu);
        let target = if lang == "en" { "ne" } else { "en" };
        let start = Instant::now();
        let translated = nllb.translate(&text, &detected, target);
        let translate = start.elapsed().as_secs_f64();
        println!(
            "{file} stt={stt:.2}s lang={detected}\n  ref  : {reference}\n  heard: {text}\n  -> {target}: {}",
            translated.unwrap_or_else(|e| e.to_string())
        );

        if sums.last().is_none_or(|s| s.0 != lang) {
            sums.push((lang.to_string(), Sum::default()));
        }
        let s = &mut sums.last_mut().unwrap().1;
        let want = units(reference, lang);
        s.clips += 1;
        s.right += (detected == lang) as usize;
        s.errors += errors(&want, &units(&text, lang));
        s.units += want.len();
        s.audio += audio.len() as f64 / 16000.0;
        s.stt += stt;
        s.cpu += cpu;
        s.translate += translate;
    }

    println!(
        "\n{engine}{}",
        if forced {
            ", language given"
        } else {
            ", language detected"
        }
    );
    println!("lang  detected  error%  stt s/clip  cpu s/clip  translate s/clip  x realtime");
    for (lang, s) in &sums {
        let n = s.clips as f64;
        println!(
            "{lang:<5} {:>6}/{:<2} {:>6.1} {:>11.2} {:>11.2} {:>17.2} {:>11.1}",
            s.right,
            s.clips,
            100.0 * s.errors as f64 / s.units as f64,
            s.stt / n,
            s.cpu / n,
            s.translate / n,
            s.audio / s.stt,
        );
    }
    let status = std::fs::read_to_string("/proc/self/status")?;
    println!(
        "{}",
        status
            .lines()
            .find(|l| l.starts_with("VmHWM"))
            .unwrap_or_default()
    );
    Ok(())
}
