//! `config.toml` in the OS config folder. Never holds a secret.
use crate::{Result, StudioError};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub claude: ClaudeCfg,
    pub elevenlabs: ElevenCfg,
    pub paths: Paths,
    pub video: VideoCfg,
    /// Word → spoken form applied before text-to-speech (e.g. "n8n" = "n huit n").
    pub pronunciations: BTreeMap<String, String>,
}

/// How the app reaches Claude.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Connection {
    /// Claude API with an API key (billed per token).
    #[default]
    Api,
    /// The `claude` command (Claude Code) and its own login, e.g. a Claude subscription.
    ClaudeCode,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ClaudeCfg {
    pub connection: Connection,
    /// Path of the `claude` command; empty = PATH and the usual install folders.
    pub cli_path: String,
    /// Claude Opus model ID. The app never switches to another model on its own.
    pub model: String,
    pub max_tokens: u32,
    pub timeout_s: u64,
    pub anthropic_version: String,
    /// `output_config.effort` ("low" … "max"); empty = API default.
    pub effort: String,
    pub base_url: String,
}

impl Default for ClaudeCfg {
    fn default() -> Self {
        Self {
            connection: Connection::Api,
            cli_path: String::new(),
            model: "claude-opus-5-5".into(),
            max_tokens: 16000,
            timeout_s: 600,
            anthropic_version: "2026-10-21".into(),
            effort: "high".into(),
            base_url: "https://api.anthropic.com".into(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ElevenCfg {
    /// ID of an existing voice the account is allowed to use. The app never creates or clones voices.
    pub voice_id: String,
    pub model_id: String,
    pub output_format: String,
    pub base_url: String,
    pub timeout_s: u64,
}

impl Default for ElevenCfg {
    fn default() -> Self {
        Self {
            voice_id: String::new(),
            model_id: "eleven_multilingual_v2".into(),
            output_format: "mp3_44100_128".into(),
            base_url: "https://api.elevenlabs.io".into(),
            timeout_s: 120,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Paths {
    /// Empty = look up `ffmpeg` / `ffprobe` in PATH.
    pub ffmpeg: String,
    pub ffprobe: String,
    /// Empty = OS data folder.
    pub data_dir: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct VideoCfg {
    pub fps: u32,
    pub crf: u32,
    pub subtitles_burned_in: bool,
    pub loudnorm: bool,
}

impl Default for VideoCfg {
    fn default() -> Self {
        Self {
            fps: 30,
            crf: 18,
            subtitles_burned_in: true,
            loudnorm: true,
        }
    }
}

fn dirs() -> Option<directories::ProjectDirs> {
    directories::ProjectDirs::from("fr", "Tobin IA", "Tobin IA Video Studio")
}

impl Config {
    pub fn path() -> Option<PathBuf> {
        dirs().map(|d| d.config_dir().join("config.toml"))
    }

    /// Loads the config, creating it with defaults on first launch.
    pub fn load() -> Result<Self> {
        let Some(path) = Self::path() else {
            return Ok(Self::default());
        };
        match std::fs::read_to_string(&path) {
            Ok(s) => toml::from_str(&s)
                .map_err(|e| StudioError::Config(format!("{} : {e}", path.display()))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let cfg = Self::default();
                cfg.save()?;
                Ok(cfg)
            }
            Err(e) => Err(e.into()),
        }
    }

    pub fn save(&self) -> Result<()> {
        let path = Self::path()
            .ok_or_else(|| StudioError::Config("dossier de configuration introuvable".into()))?;
        std::fs::create_dir_all(path.parent().unwrap())?;
        let text = toml::to_string_pretty(self).map_err(|e| StudioError::Config(e.to_string()))?;
        std::fs::write(path, text)?;
        Ok(())
    }

    pub fn data_dir(&self) -> PathBuf {
        if !self.paths.data_dir.is_empty() {
            return PathBuf::from(&self.paths.data_dir);
        }
        dirs()
            .map(|d| d.data_dir().to_path_buf())
            .unwrap_or_else(|| PathBuf::from("tobin-ia-data"))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn example_config_parses_and_roundtrips() {
        let cfg: super::Config =
            toml::from_str(include_str!("../../../config.example.toml")).unwrap();
        assert_eq!(cfg.claude.model, "claude-opus-5-5");
        let again: super::Config = toml::from_str(&toml::to_string_pretty(&cfg).unwrap()).unwrap();
        assert_eq!(again.elevenlabs.model_id, cfg.elevenlabs.model_id);
    }
}
