//! Audio sources and capture through PipeWire's PulseAudio tools (pactl, parec).

use crate::virtual_mic::{self, Module};
use anyhow::{Context, Result};
use serde_json::Value;
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Default)]
pub enum Source {
    /// Everything played on the default output.
    #[default]
    SystemSound,
    /// One application's playback. `index` is its stream when listed; apps replace
    /// their streams (pause, next episode), so capture looks the app up by name.
    App {
        index: u32,
        app: String,
        label: String,
    },
    DefaultMic,
    Mic {
        device: String,
        label: String,
    },
}

impl Source {
    pub fn label(&self) -> &str {
        match self {
            Source::SystemSound => "All system sound",
            Source::DefaultMic => "Default microphone",
            Source::App { label, .. } | Source::Mic { label, .. } => label,
        }
    }

    fn args(&self) -> Vec<String> {
        match self {
            Source::SystemSound => vec!["--device=@DEFAULT_MONITOR@".into()],
            Source::App { index, .. } => vec![format!("--monitor-stream={index}")],
            Source::DefaultMic => {
                let device = real_mic().unwrap_or_else(|| "@DEFAULT_SOURCE@".into());
                vec![format!("--device={device}")]
            }
            Source::Mic { device, .. } => vec![format!("--device={device}")],
        }
    }
}

fn pactl(kind: &str) -> Vec<Value> {
    Command::new("pactl")
        .args(["-f", "json", "list", kind])
        .env("LC_ALL", "C.UTF-8")
        .output()
        .ok()
        .and_then(|o| serde_json::from_slice(&o.stdout).ok())
        .unwrap_or_default()
}

/// Applications currently playing audio.
pub fn apps() -> Vec<Source> {
    pactl("sink-inputs")
        .iter()
        .filter_map(|s| {
            let p = &s["properties"];
            let app = p["application.name"].as_str().or(p["node.name"].as_str())?;
            if app == "lingobridge-voice" {
                return None;
            }
            let label = match p["media.name"].as_str() {
                Some(media) => format!("{app}: {media}"),
                None => app.to_string(),
            };
            Some(Source::App {
                index: s["index"].as_u64()? as u32,
                app: app.to_string(),
                label,
            })
        })
        .collect()
}

pub fn mics() -> Vec<Source> {
    pactl("sources")
        .iter()
        .filter_map(|s| {
            let device = s["name"].as_str()?.to_string();
            if device.ends_with(".monitor") || device == crate::virtual_mic::SOURCE {
                return None;
            }
            let label = s["description"].as_str().unwrap_or(&device).to_string();
            Some(Source::Mic { device, label })
        })
        .collect()
}

fn default_source() -> Option<String> {
    let out = Command::new("pactl").arg("get-default-source").output().ok()?;
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string()).filter(|s| !s.is_empty())
}

/// Whether a source carries our own spoken translations.
fn is_ours(device: &str) -> bool {
    device == virtual_mic::SOURCE || device.starts_with(virtual_mic::SINK)
}

/// The default microphone, or another one if the default is our own.
fn pick_mic(default: Option<String>, mics: &[Source]) -> Option<String> {
    default.filter(|d| !is_ours(d)).or_else(|| {
        mics.iter().find_map(|m| match m {
            Source::Mic { device, .. } if !is_ours(device) => Some(device.clone()),
            _ => None,
        })
    })
}

fn real_mic() -> Option<String> {
    pick_mic(default_source(), &mics())
}

/// Whether the system's default input is our own virtual microphone.
pub fn default_mic_is_ours() -> bool {
    default_source().is_some_and(|d| is_ours(&d))
}

/// Changing the system's default input moves running recordings along. Moves ours
/// back if it landed on our own microphone, where it would hear only silence.
fn keep_off_own_mic(pid: u32) {
    let Some(ours) = pactl("sources")
        .iter()
        .find(|s| s["name"] == virtual_mic::SOURCE)
        .and_then(|s| s["index"].as_u64())
    else {
        return;
    };
    let pid = pid.to_string();
    let moved = pactl("source-outputs").iter().find_map(|s| {
        let wrong = s["properties"]["application.process.id"].as_str() == Some(pid.as_str())
            && s["source"].as_u64() == Some(ours);
        wrong.then(|| s["index"].as_u64()).flatten()
    });
    if let (Some(index), Some(device)) = (moved, real_mic()) {
        let _ = Command::new("pactl")
            .args(["move-source-output", &index.to_string(), &device])
            .status();
    }
}

/// The app's stream to record right now, preferring one that is playing.
fn stream_of(wanted: &str) -> Option<u32> {
    let streams = pactl("sink-inputs");
    let mut matching = streams.iter().filter(|s| {
        let p = &s["properties"];
        p["application.name"].as_str().or(p["node.name"].as_str()) == Some(wanted)
    });
    let first = matching.clone().next();
    let playing = matching.find(|s| s["corked"] == false);
    Some(playing.or(first)?["index"].as_u64()? as u32)
}

fn exists(index: u32) -> bool {
    pactl("sink-inputs")
        .iter()
        .any(|s| s["index"].as_u64() == Some(index.into()))
}

/// A silent output that apps are moved to while only the translation should be heard.
pub const QUIET: &str = "lingobridge_quiet";

fn parec(source: &Source, quiet: bool) -> std::io::Result<Child> {
    let args = if quiet {
        vec![format!("--device={QUIET}.monitor")]
    } else {
        source.args()
    };
    Command::new("parec")
        .args([
            "--raw",
            "--format=float32le",
            "--rate=16000",
            "--channels=1",
            "--latency-msec=100",
        ])
        .args(args)
        .stdout(Stdio::piped())
        .spawn()
}

/// Moves the source's streams (all apps but our own voice for system sound) into
/// the silent output, including ones that appear later.
fn hush(source: &Source) {
    let Some(sink) = pactl("sinks")
        .iter()
        .find(|s| s["name"] == QUIET)
        .and_then(|s| s["index"].as_u64())
    else {
        return;
    };
    for stream in pactl("sink-inputs") {
        let p = &stream["properties"];
        let app = p["application.name"]
            .as_str()
            .or(p["node.name"].as_str())
            .unwrap_or_default();
        let wanted = match source {
            Source::App { app: name, .. } => app == name,
            _ => app != "lingobridge-voice",
        };
        if wanted && stream["sink"].as_u64() != Some(sink) {
            if let Some(index) = stream["index"].as_u64() {
                let _ = Command::new("pactl")
                    .args(["move-sink-input", &index.to_string(), QUIET])
                    .status();
            }
        }
    }
}

pub struct Capture {
    stopped: Arc<AtomicBool>,
    child: Arc<Mutex<Option<Child>>>,
    /// Removing it sends the apps back to the normal output.
    silent_output: Option<Module>,
}

impl Capture {
    /// Calls `on_audio` with half-second blocks of 16 kHz mono audio until dropped.
    /// `on_end` is called when capturing is over.
    pub fn start(
        source: &Source,
        quiet: bool,
        mut on_audio: impl FnMut(&[f32]) + Send + 'static,
        on_end: impl FnOnce() + Send + 'static,
    ) -> Result<Self> {
        Command::new("parec")
            .arg("--version")
            .output()
            .context("running parec (package pulseaudio-utils)")?;
        let quiet = quiet && matches!(source, Source::App { .. } | Source::SystemSound);
        let silent_output = quiet
            .then(|| Module::null_sink(QUIET, "LingoBridge-muted"))
            .transpose()?;
        let capture = Self {
            stopped: Arc::default(),
            child: Arc::default(),
            silent_output,
        };
        let (stopped, slot, mut source) = (capture.stopped.clone(), capture.child.clone(), source.clone());
        std::thread::spawn(move || {
            while !stopped.load(Ordering::SeqCst) {
                // Given a stream that is gone, parec records the microphone instead,
                // so only ever record a stream that exists now.
                let mut stream = None;
                if quiet {
                    hush(&source);
                }
                if let (false, Source::App { index, app, .. }) = (quiet, &mut source) {
                    let Some(current) = stream_of(app) else {
                        std::thread::sleep(Duration::from_millis(500));
                        continue;
                    };
                    *index = current;
                    stream = Some(current);
                }
                let Ok(mut child) = parec(&source, quiet) else {
                    break;
                };
                let Some(mut out) = child.stdout.take() else { break };
                let pid = child.id();
                let mic = matches!(source, Source::DefaultMic | Source::Mic { .. });
                if let Ok(mut slot) = slot.lock() {
                    *slot = Some(child);
                }
                // Dropped while parec was starting: do not leave it running.
                if stopped.load(Ordering::SeqCst) {
                    kill(&slot);
                }
                let mut bytes = [0u8; 8000 * 4];
                while out.read_exact(&mut bytes).is_ok() {
                    // Check before using the block, so no microphone audio slips through.
                    if stream.is_some_and(|i| !exists(i)) {
                        break;
                    }
                    let block: Vec<f32> = bytes
                        .chunks_exact(4)
                        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                        .collect();
                    on_audio(&block);
                    if mic {
                        keep_off_own_mic(pid);
                    }
                    if quiet {
                        hush(&source);
                    }
                }
                kill(&slot);
                if stream.is_none() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(200));
            }
            on_end();
        });
        Ok(capture)
    }
}

fn kill(slot: &Mutex<Option<Child>>) {
    if let Some(mut child) = slot.lock().ok().and_then(|mut s| s.take()) {
        let _ = child.kill();
        let _ = child.wait();
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::SeqCst);
        kill(&self.child);
        self.silent_output.take();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_picks_our_own_microphone() {
        let mic = |device: &str| Source::Mic {
            device: device.into(),
            label: device.into(),
        };
        let mics = [mic(virtual_mic::SOURCE), mic("built_in")];
        let pick = |d: &str| pick_mic(Some(d.into()), &mics);
        assert_eq!(pick("headset").as_deref(), Some("headset"));
        assert_eq!(pick(virtual_mic::SOURCE).as_deref(), Some("built_in"));
        assert_eq!(pick("lingobridge_out.monitor").as_deref(), Some("built_in"));
        assert_eq!(pick_mic(Some(virtual_mic::SOURCE.into()), &[]), None);
    }
}
