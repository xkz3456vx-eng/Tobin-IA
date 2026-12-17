//! Projects saved as `<data>/projects/<id>/project.json` with their audio cache and outputs.
use crate::claude::Usage;
use crate::model::{Format, Storyboard};
use crate::Result;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Project {
    pub id: String,
    pub subject: String,
    pub wan: bool,
    pub clip_description: String,
    pub clip_narration: String,
    /// (file name, text)
    pub documents: Vec<(String, String)>,
    pub format: Option<Format>,
    pub target_duration_s: u32,
    pub storyboard: Option<Storyboard>,
    /// Previous version of each edited scene, for "Annuler la modification".
    pub undo: Vec<(usize, crate::model::Scene)>,
    pub last_video: Option<PathBuf>,
    pub claude_input_tokens: u64,
    pub claude_output_tokens: u64,
    pub elevenlabs_chars: u64,
}

impl Project {
    pub fn new() -> Self {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        Self {
            id: format!("p{secs}"),
            format: Some(Format::Vertical),
            target_duration_s: 45,
            ..Default::default()
        }
    }

    pub fn dir(&self, data_dir: &Path) -> PathBuf {
        data_dir.join("projects").join(&self.id)
    }

    pub fn add_usage(&mut self, u: Usage) {
        self.claude_input_tokens += u.input_tokens;
        self.claude_output_tokens += u.output_tokens;
    }

    pub fn save(&self, data_dir: &Path) -> Result<()> {
        let dir = self.dir(data_dir);
        std::fs::create_dir_all(&dir)?;
        let tmp = dir.join("project.json.part");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self).unwrap())?;
        std::fs::rename(tmp, dir.join("project.json"))?;
        Ok(())
    }

    /// Most recent first.
    pub fn list(data_dir: &Path) -> Vec<Project> {
        let mut v: Vec<Project> = std::fs::read_dir(data_dir.join("projects"))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                serde_json::from_slice(&std::fs::read(e.path().join("project.json")).ok()?).ok()
            })
            .collect();
        v.sort_by(|a, b| b.id.cmp(&a.id));
        v
    }
}
