//! Scene timing: scene length follows its audio.
use crate::model::{Storyboard, TransitionType};

/// Characters spoken per second, used before the real audio exists.
pub const CHARS_PER_SECOND: f64 = 14.0;
/// Silence kept after each narration.
pub const BREATH_S: f64 = 0.35;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SceneTiming {
    pub start: f64,
    pub dur: f64,
    pub audio_dur: f64,
    /// Length of the transition into the next scene, taken from the end of this scene.
    pub transition: f64,
}

impl SceneTiming {
    pub fn end(&self) -> f64 {
        self.start + self.dur
    }
}

pub fn estimate_audio_s(text: &str) -> f64 {
    text.chars().count() as f64 / CHARS_PER_SECOND
}

pub fn compute(sb: &Storyboard, audio_durs: &[f64]) -> Vec<SceneTiming> {
    let mut start = 0.0;
    let last = sb.scenes.len().saturating_sub(1);
    sb.scenes
        .iter()
        .zip(audio_durs)
        .enumerate()
        .map(|(i, (s, &audio_dur))| {
            let dur = (audio_dur + BREATH_S).max(s.min_visual_duration_s.unwrap_or(1.0));
            let default = match s.transition.kind {
                TransitionType::Cut => 0.0,
                TransitionType::Fade => 0.3,
                _ => 0.4,
            };
            let transition = if i == last {
                0.0
            } else {
                s.transition.duration_s.unwrap_or(default).min(dur / 2.0)
            };
            let t = SceneTiming {
                start,
                dur,
                audio_dur,
                transition,
            };
            start += dur;
            t
        })
        .collect()
}

pub fn total(timings: &[SceneTiming]) -> f64 {
    timings.last().map(SceneTiming::end).unwrap_or(0.0)
}
