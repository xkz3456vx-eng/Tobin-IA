//! Narration audio per scene, through a content-addressed cache: an audio already
//! generated is never requested (nor billed) again.
use crate::elevenlabs::{voice_settings, ElevenLabs};
use crate::model::{Storyboard, VoiceStyle};
use crate::text::{clean_narration, Alignment};
use crate::timeline::CHARS_PER_SECOND;
use crate::Result;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub enum Voice {
    ElevenLabs(ElevenLabs),
    Local(crate::local::Speech),
    /// Offline placeholder voice: silence of the estimated length (cached demo audio when available).
    Test,
}

pub struct SceneAudio {
    pub path: PathBuf,
    pub alignment: Option<Alignment>,
    /// Characters actually sent to ElevenLabs for this scene (0 when cached or offline).
    pub billed_chars: usize,
}

impl Voice {
    pub fn cache_key(&self, text: &str, style: VoiceStyle) -> String {
        let id = match self {
            Voice::ElevenLabs(el) => serde_json::json!([
                el.cfg.voice_id,
                el.cfg.model_id,
                el.cfg.output_format,
                voice_settings(style)
            ])
            .to_string(),
            Voice::Local(s) => {
                serde_json::json!(["speech", s.port, s.path, s.model, s.voice]).to_string()
            }
            Voice::Test => "test-voice".into(),
        };
        let hash = Sha256::digest(format!("{id}\n{text}"));
        hash.iter().map(|b| format!("{b:02x}")).collect()
    }

    /// Audio of scene `i`, from the cache or generated.
    pub fn scene_audio(
        &self,
        cache: &Path,
        sb: &Storyboard,
        i: usize,
        pron: &BTreeMap<String, String>,
    ) -> Result<SceneAudio> {
        let text = clean_narration(&sb.scenes[i].narration, pron);
        let neighbour = |j: Option<usize>| {
            j.and_then(|j| sb.scenes.get(j))
                .map(|s| clean_narration(&s.narration, pron))
                .unwrap_or_default()
        };
        self.audio(
            cache,
            &text,
            sb.scenes[i].style_voix,
            &neighbour(i.checked_sub(1)),
            &neighbour(Some(i + 1)),
        )
    }

    pub fn clip_audio(
        &self,
        cache: &Path,
        text: &str,
        pron: &BTreeMap<String, String>,
    ) -> Result<SceneAudio> {
        self.audio(
            cache,
            &clean_narration(text, pron),
            VoiceStyle::Neutre,
            "",
            "",
        )
    }

    fn audio(
        &self,
        cache: &Path,
        text: &str,
        style: VoiceStyle,
        previous: &str,
        next: &str,
    ) -> Result<SceneAudio> {
        let key = self.cache_key(text, style);
        let path = cache.join(format!("{key}.audio"));
        let align_path = cache.join(format!("{key}.json"));
        let read_align = || {
            std::fs::read(&align_path)
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
                // A damaged cache file must not reach code that indexes by character.
                .filter(Alignment::is_consistent)
        };
        if path.exists() {
            return Ok(SceneAudio {
                path,
                alignment: read_align(),
                billed_chars: 0,
            });
        }
        std::fs::create_dir_all(cache)?;
        let (audio, alignment, billed_chars) = match self {
            Voice::ElevenLabs(el) => {
                let t = el.tts(text, style, previous, next)?;
                (t.audio, t.alignment, text.chars().count())
            }
            Voice::Local(server) => (server.speak(text)?, None, 0),
            Voice::Test => {
                let dur = text.chars().count() as f64 / CHARS_PER_SECOND;
                (silent_wav(dur), Some(Alignment::proportional(text, dur)), 0)
            }
        };
        if let Some(a) = &alignment {
            std::fs::write(&align_path, serde_json::to_vec(a).unwrap())?;
        }
        // Written last and atomically: a present audio file always means a complete cache entry.
        let tmp = path.with_extension("part");
        std::fs::write(&tmp, audio)?;
        std::fs::rename(&tmp, &path)?;
        Ok(SceneAudio {
            path,
            alignment: alignment.or_else(read_align),
            billed_chars,
        })
    }
}

/// 16-bit mono 24 kHz silent WAV.
pub fn silent_wav(seconds: f64) -> Vec<u8> {
    let rate = 24_000u32;
    let data_len = (seconds.max(0.1) * rate as f64) as u32 * 2;
    let mut w = Vec::with_capacity(44 + data_len as usize);
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + data_len).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    for v in [1u16, 1] {
        w.extend_from_slice(&v.to_le_bytes());
    }
    for v in [rate, rate * 2] {
        w.extend_from_slice(&v.to_le_bytes());
    }
    for v in [2u16, 16] {
        w.extend_from_slice(&v.to_le_bytes());
    }
    w.extend_from_slice(b"data");
    w.extend_from_slice(&data_len.to_le_bytes());
    w.resize(44 + data_len as usize, 0);
    w
}

/// Offline demo: storyboard plus locally recorded test narration (no network, no cost).
pub mod demo {
    use super::*;

    pub const STORYBOARD: &str = include_str!("../../../examples/demo/storyboard.json");
    const AUDIO: [(&[u8], &str); 3] = [
        (
            include_bytes!("../../../examples/demo/audio/s01.mp3"),
            include_str!("../../../examples/demo/audio/s01.json"),
        ),
        (
            include_bytes!("../../../examples/demo/audio/s02.mp3"),
            include_str!("../../../examples/demo/audio/s02.json"),
        ),
        (
            include_bytes!("../../../examples/demo/audio/s03.mp3"),
            include_str!("../../../examples/demo/audio/s03.json"),
        ),
    ];

    pub fn storyboard() -> Storyboard {
        serde_json::from_str(STORYBOARD).expect("demo storyboard is valid")
    }

    /// Puts the demo narration in the cache of the offline test voice.
    pub fn install_audio(cache: &Path) -> Result<()> {
        std::fs::create_dir_all(cache)?;
        let sb = storyboard();
        for (scene, (audio, align)) in sb.scenes.iter().zip(AUDIO) {
            let key = Voice::Test.cache_key(
                &clean_narration(&scene.narration, &BTreeMap::new()),
                scene.style_voix,
            );
            std::fs::write(cache.join(format!("{key}.json")), align)?;
            std::fs::write(cache.join(format!("{key}.audio")), audio)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock;

    #[test]
    fn second_run_uses_the_cache_and_does_not_call_the_api() {
        let dir = std::env::temp_dir().join(format!("tobin-cache-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let m = mock::serve(vec![(200, crate::elevenlabs::tests::ok_body())]);
        let voice = Voice::ElevenLabs(crate::elevenlabs::tests::client(&m.url));
        let sb = demo::storyboard();
        let a = voice.scene_audio(&dir, &sb, 0, &BTreeMap::new()).unwrap();
        assert!(a.billed_chars > 0 && a.alignment.is_some());
        let b = voice.scene_audio(&dir, &sb, 0, &BTreeMap::new()).unwrap();
        assert_eq!((a.path, b.billed_chars), (b.path, 0));
        assert_eq!(m.requests.lock().unwrap().len(), 1);
        let body: serde_json::Value =
            serde_json::from_str(&m.requests.lock().unwrap()[0].body).unwrap();
        assert_eq!(body["next_text"].as_str().unwrap(), sb.scenes[1].narration);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn damaged_cached_alignment_is_ignored() {
        let dir = std::env::temp_dir().join(format!("tobin-align-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        demo::install_audio(&dir).unwrap();
        let sb = demo::storyboard();
        let key = Voice::Test.cache_key(
            &clean_narration(&sb.scenes[0].narration, &BTreeMap::new()),
            sb.scenes[0].style_voix,
        );
        let bad = r#"{"characters":["a","b"],"character_start_times_seconds":[0.0],"character_end_times_seconds":[0.1,0.2]}"#;
        std::fs::write(dir.join(format!("{key}.json")), bad).unwrap();
        let a = Voice::Test
            .scene_audio(&dir, &sb, 0, &BTreeMap::new())
            .unwrap();
        assert!(a.alignment.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn silent_wav_has_the_right_length() {
        let w = silent_wav(1.0);
        assert_eq!(w.len(), 44 + 48_000);
        assert_eq!(&w[..4], b"RIFF");
    }
}
