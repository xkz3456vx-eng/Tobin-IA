//! Core logic of Tobin IA Vidéo Studio: data model, validation, configuration,
//! secrets, Claude and ElevenLabs clients, captions/visemes, timeline, projects.
pub mod claude;
pub mod config;
pub mod elevenlabs;
pub mod error;
pub mod model;
pub mod project;
pub mod secrets;
pub mod text;
pub mod timeline;
pub mod validate;
pub mod voice;

pub use error::{Result, StudioError};

/// Brand facts handed to Claude as data (single source of truth for the brand).
pub const BRAND_FACTS: &str = include_str!("../../../tobin_facts.md");

#[cfg(test)]
pub(crate) mod mock;
