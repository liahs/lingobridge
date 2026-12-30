//! Saved settings. No audio or text is stored here.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Default, Debug)]
pub enum Voice {
    /// Male or female like the person speaking.
    #[default]
    Match,
    Female,
    Male,
}

impl Voice {
    pub fn female(self, pitch: Option<f32>) -> bool {
        match self {
            Voice::Match => pitch.is_none_or(|hz| hz > 165.0),
            Voice::Female => true,
            Voice::Male => false,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(default)]
pub struct Config {
    pub i_speak: String,
    /// `None` detects their language.
    pub they_speak: Option<String>,
    pub theirs_into: String,
    pub mine_into: String,
    pub listen_to_them: bool,
    pub listen_to_me: bool,
    /// Speak their translated speech on the default output.
    pub read_aloud: bool,
    /// Speak my translated speech into the virtual microphone.
    pub speak_to_them: bool,
    /// Mute the original while the translation is read aloud.
    pub mute_original: bool,
    pub voice: Voice,
    /// Size of the subtitles in the compact bar; the full window scales with it.
    pub text_size: f32,
    pub light: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            i_speak: "en".into(),
            they_speak: None,
            theirs_into: "en".into(),
            mine_into: "es".into(),
            listen_to_them: true,
            listen_to_me: true,
            read_aloud: false,
            speak_to_them: false,
            mute_original: true,
            voice: Voice::Match,
            text_size: 24.0,
            light: false,
        }
    }
}

fn path() -> PathBuf {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".config"))
        .join("lingobridge/config.json")
}

impl Config {
    pub fn load() -> Self {
        std::fs::read(path())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let path = path();
        if let (Some(dir), Ok(json)) = (path.parent(), serde_json::to_vec_pretty(self)) {
            let _ = std::fs::create_dir_all(dir).and_then(|_| std::fs::write(&path, json));
        }
    }
}
