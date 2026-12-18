//! Core logic of Tobin IA Vidéo Studio: data model, validation, configuration,
//! secrets, Claude and ElevenLabs clients, captions/visemes, timeline, projects.
pub mod assistant;
pub mod claude;
pub mod cloud_video;
pub mod config;
pub mod elevenlabs;
pub mod error;
pub mod facebook;
pub mod instagram;
pub mod local;
pub mod logo_gen;
pub mod mistral;
pub mod model;
pub mod project;
pub mod secrets;
pub mod stats;
pub mod text;
pub mod tiktok;
pub mod timeline;
pub mod validate;
pub mod voice;
pub mod x;
pub mod youtube;

pub use error::{Result, StudioError};

/// Default brand facts handed to the AI as data (replaceable in Réglages → Marque).
pub const BRAND_FACTS: &str = include_str!("../../../tobin_facts.md");
/// Prompt to paste into ChatGPT or Gemini: it interviews the user, then returns a character sheet (JSON).
pub const CHARACTER_PROMPT: &str = include_str!("../../../prompts/personnage.md");
/// Prompt to paste into ChatGPT or Gemini: it interviews the user, then draws a logo (PNG).
pub const LOGO_PROMPT: &str = include_str!("../../../prompts/logo.md");
/// Default company logo (replaceable in Réglages → Marque).
pub const DEFAULT_LOGO_SVG: &str = include_str!("../../../assets/brand/logo-tobin-ia.svg");

/// A child process that never opens a console window (Windows GUI app).
pub fn command(program: impl AsRef<std::ffi::OsStr>) -> std::process::Command {
    #[allow(unused_mut)]
    let mut c = std::process::Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    c
}

#[cfg(test)]
pub(crate) mod mock;
