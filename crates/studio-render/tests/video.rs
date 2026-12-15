//! End-to-end offline demo: storyboard + local test narration → MP4 + SRT, checked with FFprobe.
use std::sync::atomic::AtomicBool;
use studio_core::config::Paths;
use studio_core::model::Format;
use studio_core::voice::{demo, Voice};
use studio_render::ffmpeg::Ff;
use studio_render::pipeline::{produce, Event, Options};

#[test]
fn demo_video_in_both_formats() {
    let Ok(ff) = Ff::locate(&Paths::default()) else {
        eprintln!("FFmpeg absent : test ignoré");
        return;
    };
    let dir = std::env::temp_dir().join(format!("tobin-video-{}", std::process::id()));
    let cache = dir.join("cache");
    demo::install_audio(&cache).unwrap();
    for format in [Format::Vertical, Format::Horizontal] {
        let opt = Options {
            format,
            out: dir.join(format!("demo_{}.mp4", format.tag())),
            cache_dir: cache.clone(),
            subtitles: true,
            fps: 30,
            crf: 23,
            loudnorm: true,
            pronunciations: Default::default(),
            marks: Default::default(),
        };
        let mut frames = 0;
        let out = produce(
            &demo::storyboard(),
            &Voice::Test,
            &ff,
            &opt,
            &AtomicBool::new(false),
            &mut |e| {
                if let Event::Frames { done, .. } = e {
                    frames = done;
                }
            },
        )
        .unwrap();
        let (w, h) = format.size();
        assert_eq!((out.probe.width, out.probe.height), (w, h));
        assert_eq!(
            (
                out.probe.video_codec.as_str(),
                out.probe.audio_codec.as_str()
            ),
            ("h264", "aac")
        );
        assert!(
            (out.probe.duration - out.expected_duration).abs() <= 0.15,
            "{out:?}"
        );
        assert!(
            (15.0..=20.0).contains(&out.expected_duration),
            "démo de {} s",
            out.expected_duration
        );
        assert_eq!(out.billed_chars, 0, "la démo ne doit rien facturer");
        assert!(std::fs::read_to_string(&out.srt)
            .unwrap()
            .contains("Tobin IA"));
        assert!(frames > 400);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn cancelling_leaves_no_partial_file() {
    let Ok(ff) = Ff::locate(&Paths::default()) else {
        return;
    };
    let dir = std::env::temp_dir().join(format!("tobin-cancel-{}", std::process::id()));
    let opt = Options {
        format: Format::Vertical,
        out: dir.join("x.mp4"),
        cache_dir: dir.join("cache"),
        subtitles: true,
        fps: 30,
        crf: 23,
        loudnorm: false,
        pronunciations: Default::default(),
        marks: Default::default(),
    };
    let cancel = AtomicBool::new(false);
    let r = produce(
        &demo::storyboard(),
        &Voice::Test,
        &ff,
        &opt,
        &cancel,
        &mut |e| {
            if let Event::Frames { .. } = e {
                cancel.store(true, std::sync::atomic::Ordering::Relaxed);
            }
        },
    );
    assert!(matches!(r, Err(studio_core::StudioError::Cancelled)));
    assert!(!opt.out.exists() && !opt.out.with_extension("part.mp4").exists());
    let _ = std::fs::remove_dir_all(&dir);
}
