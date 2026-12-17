//! Single Wan shot, with an optional, separately supplied narration.
use crate::ffmpeg::{command, Ff};
use crate::pipeline::{Event, Output, Step};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use studio_core::config::Config;
use studio_core::project::Project;
use studio_core::text::{captions, srt, words, Alignment};
use studio_core::voice::Voice;
use studio_core::{Result, StudioError};

pub fn produce(
    project: &Project,
    config: &Config,
    voice: &Voice,
    root: &Path,
    cancel: &AtomicBool,
    on: &mut dyn FnMut(Event),
) -> Result<Output> {
    let format = project
        .format
        .unwrap_or(studio_core::model::Format::Vertical);
    let ff = Ff::locate(&config.paths)?;
    on(Event::Started(Step::Frames));
    let bytes = match config.realistic.engine {
        studio_core::cloud_video::Engine::Wan => {
            config
                .comfy
                .generate(&project.clip_description, format, cancel)?
        }
        _ => config
            .realistic
            .generate(&project.clip_description, format, cancel)?,
    };
    assemble(&ff, project, voice, root, config, bytes, cancel, on)
}

#[allow(clippy::too_many_arguments)]
fn assemble(
    ff: &Ff,
    project: &Project,
    voice: &Voice,
    root: &Path,
    config: &Config,
    bytes: Vec<u8>,
    cancel: &AtomicBool,
    on: &mut dyn FnMut(Event),
) -> Result<Output> {
    let format = project
        .format
        .unwrap_or(studio_core::model::Format::Vertical);
    let check = || {
        if cancel.load(Ordering::Relaxed) {
            Err(StudioError::Cancelled)
        } else {
            Ok(())
        }
    };
    let dir = project.dir(root).join("out");
    std::fs::create_dir_all(&dir)?;
    let id = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let dir = dir.join(format!("plan-{id}"));

    let source = dir.join("source.mp4");
    let mp4 = dir.join(format!("plan-{id}.mp4"));
    let subtitles = mp4.with_extension("srt");
    std::fs::create_dir(&dir)?;
    std::fs::write(&source, bytes)?;
    let result = (|| {
        let clip = ff.probe(&source)?;
        if clip.width == 0 || clip.height == 0 || !(0.1..=60.0).contains(&clip.duration) {
            return Err(StudioError::Render(
                "Aucun plan vidéo exploitable dans le fichier reçu.".into(),
            ));
        }
        check()?;
        on(Event::Done(Step::Frames));
        let narration = project.clip_narration.trim();
        let mut duration = clip.duration;
        let mut billed = 0;
        let mut mux = command(&ff.ffmpeg);
        mux.args(["-nostdin", "-v", "error", "-n", "-i"])
            .arg(&source);
        if !narration.is_empty() {
            on(Event::Started(Step::Voice));
            if matches!(voice, Voice::Test) {
                return Err(StudioError::Config(
                    "Sélectionnez une voix ou effacez le texte à lire.".into(),
                ));
            }
            let audio =
                voice.clip_audio(&root.join("cache/audio"), narration, &config.pronunciations)?;
            let seconds = ff.probe(&audio.path)?.duration;
            if !(0.01..=300.0).contains(&seconds) {
                return Err(StudioError::Render("Durée audio invalide.".into()));
            }
            check()?;
            billed = audio.billed_chars;
            let alignment = Alignment::proportional(narration, seconds);
            std::fs::write(&subtitles, srt(&captions(&words(&alignment, 0.0), format)))?;
            mux.arg("-i")
                .arg(audio.path)
                .args(["-map", "0:v:0", "-map", "1:a:0", "-c:a", "aac"]);
            if seconds > duration {
                mux.args([
                    "-vf",
                    &format!("tpad=stop_mode=clone:stop_duration={}", seconds - duration),
                    "-c:v",
                    "libx264",
                    "-pix_fmt",
                    "yuv420p",
                ]);
                duration = seconds;
            } else {
                mux.args(["-c:v", "copy"]);
            }
            on(Event::Done(Step::Voice));
        } else {
            mux.args(["-map", "0:v:0", "-c:v", "copy", "-an"]);
        }
        on(Event::Started(Step::Check));
        let output = mux
            .args(["-map_metadata", "-1", "-movflags", "+faststart"])
            .arg(&mp4)
            .output()?;
        if !output.status.success() {
            return Err(StudioError::Ffmpeg(
                "Assemblage du plan Wan impossible.".into(),
            ));
        }
        let probe = ff.probe(&mp4)?;
        if probe.video_codec != "h264"
            || (!narration.is_empty() && probe.audio_codec != "aac")
            || (probe.duration - duration).abs() > 0.25
        {
            return Err(StudioError::Render(
                "Format ou durée de la vidéo Wan invalide.".into(),
            ));
        }
        check()?;
        on(Event::Done(Step::Check));
        Ok(Output {
            mp4: mp4.clone(),
            srt: subtitles.clone(),
            probe,
            expected_duration: duration,
            billed_chars: billed,
        })
    })();
    let _ = std::fs::remove_file(source);
    if result.is_err() {
        let _ = std::fs::remove_file(mp4);
        let _ = std::fs::remove_file(subtitles);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use studio_core::{local::Speech, model::VoiceStyle, voice::silent_wav};

    #[test]
    fn wan_assembly_handles_silence_and_longer_cached_voice() {
        let config = Config::default();
        let Ok(ff) = Ff::locate(&config.paths) else {
            return;
        };
        let root = std::env::temp_dir().join(format!("tobin-clip-{}", std::process::id()));
        let cache = root.join("cache/audio");
        std::fs::create_dir_all(&cache).unwrap();
        let source = root.join("clip.mp4");
        assert!(command(&ff.ffmpeg)
            .args([
                "-v",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "color=size=64x64:duration=0.5",
                "-c:v",
                "libx264"
            ])
            .arg(&source)
            .status()
            .unwrap()
            .success());
        let assemble_test = |project: &Project, voice: &Voice| {
            assemble(
                &ff,
                project,
                voice,
                &root,
                &config,
                std::fs::read(&source).unwrap(),
                &AtomicBool::new(false),
                &mut |_| {},
            )
            .unwrap()
        };
        let mut project = Project::new();
        let silent = assemble_test(&project, &Voice::Test);
        assert!(silent.probe.audio_codec.is_empty() && !silent.srt.exists());
        project.clip_narration = "Bonjour".into();
        let voice = Voice::Local(Speech::default());
        let key = voice.cache_key("Bonjour", VoiceStyle::Neutre);
        std::fs::write(cache.join(format!("{key}.audio")), silent_wav(1.0)).unwrap();
        let out = assemble_test(&project, &voice);
        assert_eq!(out.probe.audio_codec, "aac");
        assert!((out.probe.duration - 1.0).abs() < 0.1);
        assert!(std::fs::read_to_string(out.srt)
            .unwrap()
            .contains("Bonjour"));
        std::fs::remove_dir_all(root).unwrap();
    }
}
