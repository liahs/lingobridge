//! Where the models live and how to fetch the missing ones. This is the only network access.

use anyhow::{ensure, Result};
use std::path::PathBuf;
use std::process::Command;

const HF: &str = "https://huggingface.co";
pub const WHISPER: &str = "ggml-small-q5_1.bin";
pub const VAD: &str = "ggml-silero-v5.1.2.bin";

pub fn dir() -> PathBuf {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".local/share"))
        .join("lingobridge/models")
}

pub fn path(name: &str) -> String {
    dir().join(name).to_string_lossy().into_owned()
}

fn files() -> Vec<(String, String)> {
    let mut files = vec![
        (
            WHISPER.to_string(),
            format!("{HF}/ggerganov/whisper.cpp/resolve/main/{WHISPER}"),
        ),
        (
            VAD.to_string(),
            format!("{HF}/ggml-org/whisper-vad/resolve/main/{VAD}"),
        ),
    ];
    for f in [
        "model.bin",
        "config.json",
        "sentencepiece.bpe.model",
        "shared_vocabulary.txt",
    ] {
        files.push((
            format!("nllb/{f}"),
            format!("{HF}/JustFrederik/nllb-200-distilled-600M-ct2-int8/resolve/main/{f}"),
        ));
    }
    files
}

/// Downloads whatever is missing, about 800 MB on first run.
pub fn download(progress: impl Fn(String)) -> Result<()> {
    let missing: Vec<_> = files()
        .into_iter()
        .filter(|(name, _)| !dir().join(name).exists())
        .collect();
    for (i, (name, url)) in missing.iter().enumerate() {
        progress(format!("Downloading {name} ({} of {})", i + 1, missing.len()));
        fetch(name, url)?;
    }
    Ok(())
}

/// Downloads `url` to `name` in the model folder unless it is already there.
pub fn fetch(name: &str, url: &str) -> Result<()> {
    let target = dir().join(name);
    if target.exists() {
        return Ok(());
    }
    std::fs::create_dir_all(target.parent().unwrap_or(&dir()))?;
    // Appended, not substituted, so "x.onnx" and "x.onnx.json" do not share a name.
    let part = PathBuf::from(format!("{}.part", target.display()));
    let status = Command::new("curl")
        .args(["-sfL", "-o"])
        .arg(&part)
        .arg(url)
        .status()?;
    ensure!(status.success(), "could not download {url}");
    std::fs::rename(part, target)?;
    Ok(())
}
