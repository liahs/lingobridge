//! Reads translations aloud on the default output, using Piper voices.

use crate::models;
use anyhow::{bail, ensure, Context, Result};
use std::io::{BufRead, BufReader, Lines, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;

type Model = Option<(&'static str, u32)>;

/// (language, female voice, male voice) as (model, speaker), chosen by measured pitch.
/// Licences differ; check each model card before redistributing.
const VOICES: &[(&str, Model, Model)] = &[
    (
        "en",
        Some(("en_US-lessac-medium", 0)),
        Some(("en_GB-alan-medium", 0)),
    ),
    (
        "ne",
        Some(("ne_NP-google-medium", 0)),
        Some(("ne_NP-chitwan-medium", 0)),
    ),
    (
        "hi",
        Some(("hi_IN-priyamvada-medium", 0)),
        Some(("hi_IN-pratham-medium", 0)),
    ),
    ("ar", None, Some(("ar_JO-kareem-medium", 0))),
    (
        "bn",
        Some(("bn_BD-google-medium", 3)),
        Some(("bn_BD-google-medium", 0)),
    ),
    (
        "zh",
        Some(("zh_CN-huayan-medium", 0)),
        Some(("zh_CN-chaowen-medium", 0)),
    ),
    (
        "nl",
        Some(("nl_BE-nathalie-medium", 0)),
        Some(("nl_NL-pim-medium", 0)),
    ),
    (
        "fr",
        Some(("fr_FR-siwis-medium", 0)),
        Some(("fr_FR-gilles-medium", 0)),
    ),
    (
        "de",
        Some(("de_DE-kerstin-medium", 0)),
        Some(("de_DE-thorsten-medium", 0)),
    ),
    ("id", Some(("id_ID-news_tts-medium", 0)), None),
    ("it", Some(("it_IT-paola-medium", 0)), None),
    ("ja", Some(("ja_JP-kokoro-medium", 0)), None),
    ("ko", Some(("ko_KR-kss-medium", 0)), None),
    (
        "pl",
        Some(("pl_PL-gosia-medium", 0)),
        Some(("pl_PL-darkman-medium", 0)),
    ),
    ("pt", None, Some(("pt_BR-cadu-medium", 0))),
    (
        "ru",
        Some(("ru_RU-irina-medium", 0)),
        Some(("ru_RU-denis-medium", 0)),
    ),
    (
        "es",
        Some(("es_MX-ald-medium", 0)),
        Some(("es_ES-carlfm-medium", 0)),
    ),
    (
        "sv",
        Some(("sv_SE-alma-medium", 0)),
        Some(("sv_SE-nst-medium", 0)),
    ),
    ("ta", Some(("ta_IN-google-medium", 0)), None),
    ("th", Some(("th_TH-tsync2-medium", 0)), None),
    ("tr", None, Some(("tr_TR-dfki-medium", 0))),
    (
        "uk",
        Some(("uk_UA-lada-medium", 0)),
        Some(("uk_UA-ukrainian_tts-medium", 1)),
    ),
    (
        "ur",
        Some(("ur_PK-aegis_female-medium", 0)),
        Some(("ur_PK-fasih-medium", 0)),
    ),
    ("vi", Some(("vi_VN-vais1000-medium", 0)), None),
];

/// How far to lower a voice. Piper has no male Chinese voice, so a deeper one is made
/// from another voice.
fn pitch(language: &str, female: bool) -> f32 {
    if language == "zh" && !female {
        0.75
    } else {
        1.0
    }
}

pub struct Job {
    pub text: String,
    pub language: String,
    pub female: bool,
}

/// Downloads the voice for `language` if needed and returns its path and speaker. Where
/// there is only a male or only a female voice, that one is used.
fn voice(language: &str, female: bool) -> Result<(String, u32)> {
    let (_, f, m) = VOICES
        .iter()
        .find(|v| v.0 == language)
        .context("no voice for this language")?;
    let (name, id) = if female { f.or(*m) } else { m.or(*f) }.context("no voice for this language")?;
    let mut parts = name.split('-');
    let (locale, speaker, quality) = (
        parts.next().unwrap_or_default(),
        parts.next().unwrap_or_default(),
        parts.next().unwrap_or_default(),
    );
    let family = locale.split('_').next().unwrap_or_default();
    let base = format!(
        "https://huggingface.co/rhasspy/piper-voices/resolve/main/{family}/{locale}/{speaker}/{quality}/{name}.onnx"
    );
    for (file, url) in [
        (format!("voices/{name}.onnx.json"), format!("{base}.json")),
        (format!("voices/{name}.onnx"), base.clone()),
    ] {
        models::fetch(&file, &url)?;
    }
    Ok((models::path(&format!("voices/{name}.onnx")), id))
}

struct Piper {
    child: Child,
    input: ChildStdin,
    output: Lines<BufReader<ChildStdout>>,
}

impl Piper {
    fn start() -> Result<Self> {
        let python = models::dir().with_file_name("piper").join("bin/python");
        ensure!(
            python.exists(),
            "voice engine missing: see \"Spoken translations\" in the README"
        );
        // The Chinese voice downloads an extra model into the working directory.
        let mut child = Command::new(python)
            .current_dir(models::dir())
            .args(["-I", "-c", include_str!("say.py")])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let input = child.stdin.take().context("no input")?;
        let output = BufReader::new(child.stdout.take().context("no output")?).lines();
        Ok(Self { child, input, output })
    }

    /// Returns when the sentence has finished playing.
    fn say(&mut self, voice: &str, speaker: u32, pitch: f32, text: &str, device: Option<&str>) -> Result<()> {
        writeln!(
            self.input,
            "{}",
            serde_json::json!({ "voice": voice, "speaker": speaker, "pitch": pitch, "text": text, "device": device })
        )?;
        match self.output.next() {
            Some(Ok(reply)) if reply == "done" => Ok(()),
            Some(Ok(reply)) => bail!(reply),
            _ => bail!("the voice engine stopped"),
        }
    }
}

impl Drop for Piper {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Send (text, language code). Plays on `device`, or the default output.
/// `speaking` is true while sound is playing.
pub fn start(
    device: Option<&'static str>,
    speaking: Arc<AtomicBool>,
    on_error: impl Fn(String) + Send + 'static,
) -> Sender<Job> {
    let (tx, rx) = channel::<Job>();
    std::thread::spawn(move || {
        let mut piper = None;
        while let Ok(first) = rx.recv() {
            // If speech has fallen behind, keep only the two newest sentences.
            let mut waiting = vec![first];
            waiting.extend(rx.try_iter());
            for job in waiting.split_off(waiting.len().saturating_sub(3)) {
                let result = voice(&job.language, job.female).and_then(|(voice, speaker)| {
                    if piper.is_none() {
                        piper = Some(Piper::start()?);
                    }
                    speaking.store(true, Ordering::SeqCst);
                    piper.as_mut().context("no voice engine")?.say(
                        &voice,
                        speaker,
                        pitch(&job.language, job.female),
                        &job.text,
                        device,
                    )
                });
                speaking.store(false, Ordering::SeqCst);
                if let Err(e) = result {
                    on_error(format!("Could not speak: {e:#}"));
                    piper = None;
                }
            }
        }
    });
    tx
}
