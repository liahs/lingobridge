//! A microphone that meeting apps can select. It carries only what we play into `SINK`.

use anyhow::{ensure, Context, Result};
use std::process::Command;

pub const SINK: &str = "lingobridge_out";
pub const SOURCE: &str = "lingobridge_mic";
pub const NAME: &str = "LingoBridge-microphone";

/// A loaded PulseAudio module, unloaded when dropped.
pub struct Module(String);

impl Module {
    fn load(args: &[String]) -> Result<Self> {
        let out = Command::new("pactl")
            .arg("load-module")
            .args(args)
            .output()
            .context("running pactl")?;
        ensure!(
            out.status.success(),
            "pactl: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
        Ok(Self(String::from_utf8_lossy(&out.stdout).trim().to_string()))
    }

    pub fn null_sink(name: &str, description: &str) -> Result<Self> {
        Self::load(&[
            "module-null-sink".into(),
            format!("sink_name={name}"),
            format!("sink_properties=device.description={description}"),
        ])
    }
}

impl Drop for Module {
    fn drop(&mut self) {
        let _ = Command::new("pactl").args(["unload-module", &self.0]).status();
    }
}

/// Removes devices left behind if an earlier run was killed.
pub fn remove_stale() {
    let Ok(out) = Command::new("pactl")
        .args(["list", "short", "modules"])
        .env("LC_ALL", "C.UTF-8")
        .output()
    else {
        return;
    };
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        if [SINK, SOURCE, crate::audio::QUIET]
            .iter()
            .any(|name| line.contains(name))
        {
            if let Some(id) = line.split_whitespace().next() {
                drop(Module(id.to_string()));
            }
        }
    }
}

/// The fields drop in order: the microphone first, then the sink it reads.
pub struct VirtualMic {
    _source: Module,
    _sink: Module,
}

impl VirtualMic {
    pub fn create() -> Result<Self> {
        let sink = Module::null_sink(SINK, "LingoBridge-voice")?;
        let source = Module::load(&[
            "module-remap-source".into(),
            format!("master={SINK}.monitor"),
            format!("source_name={SOURCE}"),
            format!("source_properties=device.description={NAME}"),
        ])?;
        Ok(Self {
            _source: source,
            _sink: sink,
        })
    }
}
