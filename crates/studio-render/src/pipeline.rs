//! Storyboard → MP4 (+ SRT): voice, timing, narration track, frames, FFmpeg, FFprobe check.
use crate::ffmpeg::{read_log, Ff, Probe};
use crate::raster;
use crate::scene::Composition;
use rayon::prelude::*;
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use studio_core::model::{Format, Storyboard};
use studio_core::text::srt;
use studio_core::validate;
use studio_core::voice::Voice;
use studio_core::{Result, StudioError};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Validation,
    Voice,
    Narration,
    Frames,
    Check,
}

impl Step {
    pub const ALL: [Step; 5] = [
        Step::Validation,
        Step::Voice,
        Step::Narration,
        Step::Frames,
        Step::Check,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Step::Validation => "Validation du storyboard",
            Step::Voice => "Voix (une requête par scène, avec cache)",
            Step::Narration => "Calage et piste audio",
            Step::Frames => "Rendu des images et assemblage FFmpeg",
            Step::Check => "Contrôle FFprobe",
        }
    }
}

pub enum Event {
    Started(Step),
    Done(Step),
    Log(String),
    Frames {
        done: usize,
        total: usize,
    },
    Preview {
        width: u32,
        height: u32,
        rgba: Vec<u8>,
    },
}

pub struct Options {
    pub format: Format,
    pub out: PathBuf,
    pub cache_dir: PathBuf,
    pub subtitles: bool,
    pub fps: u32,
    pub crf: u32,
    pub loudnorm: bool,
    pub pronunciations: BTreeMap<String, String>,
    /// Company logo and uniform text drawn in the video.
    pub marks: crate::rig::Marks,
}

#[derive(Debug)]
pub struct Output {
    pub mp4: PathBuf,
    pub srt: PathBuf,
    pub probe: Probe,
    pub expected_duration: f64,
    pub billed_chars: usize,
}

/// Every second pixel of every second row… down to about 270 px wide, for live previews.
pub fn downscale(rgba: &[u8], w: u32, h: u32, factor: u32) -> (u32, u32, Vec<u8>) {
    let (nw, nh) = (w / factor, h / factor);
    let mut out = Vec::with_capacity((nw * nh * 4) as usize);
    for y in 0..nh {
        for x in 0..nw {
            let i = (((y * factor) * w + x * factor) * 4) as usize;
            out.extend_from_slice(&rgba[i..i + 4]);
        }
    }
    (nw, nh, out)
}

pub fn produce(
    sb: &Storyboard,
    voice: &Voice,
    ff: &Ff,
    opt: &Options,
    cancel: &AtomicBool,
    on: &mut dyn FnMut(Event),
) -> Result<Output> {
    let check_cancel = || {
        if cancel.load(Ordering::Relaxed) {
            Err(StudioError::Cancelled)
        } else {
            Ok(())
        }
    };

    on(Event::Started(Step::Validation));
    validate::check_storyboard(sb).map_err(StudioError::Validation)?;
    for w in validate::warnings(sb) {
        on(Event::Log(format!("Avertissement : {w}")));
    }
    on(Event::Done(Step::Validation));

    on(Event::Started(Step::Voice));
    let mut audio = Vec::new();
    let mut files = Vec::new();
    let mut billed = 0;
    for i in 0..sb.scenes.len() {
        check_cancel()?;
        let a = voice.scene_audio(&opt.cache_dir, sb, i, &opt.pronunciations)?;
        let dur = ff.probe(&a.path)?.duration;
        on(Event::Log(format!(
            "Scène {}/{} : {dur:.2} s{}",
            i + 1,
            sb.scenes.len(),
            if a.billed_chars > 0 {
                format!(", {} caractères envoyés à ElevenLabs", a.billed_chars)
            } else {
                " (voix locale, cache ou test)".into()
            }
        )));
        billed += a.billed_chars;
        files.push(a.path);
        audio.push((dur, a.alignment));
    }
    on(Event::Done(Step::Voice));

    on(Event::Started(Step::Narration));
    let mut comp = Composition::new(sb.clone(), opt.format, audio, opt.subtitles);
    comp.marks = opt.marks.clone();
    let total_s = comp.duration();
    if let Some(dir) = opt.out.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let srt_path = opt.out.with_extension("srt");
    std::fs::write(&srt_path, srt(&comp.captions))?;
    let work = opt.out.with_extension("work");
    std::fs::create_dir_all(&work)?;
    let narration = work.join("narration.wav");
    let pads: Vec<(PathBuf, f64)> = files
        .into_iter()
        .zip(&comp.timings)
        .map(|(f, t)| (f, t.dur))
        .collect();
    ff.narration_track(&pads, &narration, opt.loudnorm)?;
    on(Event::Log(format!("Durée totale : {total_s:.2} s")));
    on(Event::Done(Step::Narration));

    on(Event::Started(Step::Frames));
    let (w, h) = opt.format.size();
    let total = (total_s * opt.fps as f64).round() as usize;
    let tmp = opt.out.with_extension("part.mp4");
    let log = work.join("ffmpeg.log");
    let mut child = ff.encoder(w, h, opt.fps, opt.crf, &narration, &tmp, &log)?;
    let result = (|| -> Result<()> {
        let mut stdin = child.stdin.take().unwrap();
        for chunk in (0..total).collect::<Vec<_>>().chunks(16) {
            check_cancel()?;
            let frames: Vec<Result<Vec<u8>>> = chunk
                .par_iter()
                .map(|&n| raster::render(&comp.frame_svg(n as f64 / opt.fps as f64), w, h))
                .collect();
            for f in frames {
                stdin
                    .write_all(&f?)
                    .map_err(|_| StudioError::Ffmpeg(read_log(&log)))?;
            }
            let done = chunk.last().unwrap() + 1;
            on(Event::Frames { done, total });
            if chunk[0] % 32 == 0 {
                let last = raster::render(&comp.frame_svg(chunk[0] as f64 / opt.fps as f64), w, h)?;
                let (pw, ph, px) = downscale(&last, w, h, 4);
                on(Event::Preview {
                    width: pw,
                    height: ph,
                    rgba: px,
                });
            }
        }
        Ok(())
    })();
    if let Err(e) = result {
        let _ = child.kill();
        let _ = child.wait();
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    let status = child.wait()?;
    if !status.success() {
        let _ = std::fs::remove_file(&tmp);
        return Err(StudioError::Ffmpeg(read_log(&log)));
    }
    std::fs::rename(&tmp, &opt.out)?;
    let _ = std::fs::remove_dir_all(&work);
    on(Event::Done(Step::Frames));

    on(Event::Started(Step::Check));
    let probe = ff.probe(&opt.out)?;
    let mut problems = Vec::new();
    if (probe.width, probe.height) != (w, h) {
        problems.push(format!(
            "dimensions {}×{} au lieu de {w}×{h}",
            probe.width, probe.height
        ));
    }
    if probe.video_codec != "h264" || probe.audio_codec != "aac" {
        problems.push(format!(
            "codecs {}/{} au lieu de h264/aac",
            probe.video_codec, probe.audio_codec
        ));
    }
    if (probe.duration - total_s).abs() > 0.2 {
        problems.push(format!(
            "durée {:.2} s au lieu de {total_s:.2} s",
            probe.duration
        ));
    }
    if !problems.is_empty() {
        return Err(StudioError::Ffmpeg(format!(
            "contrôle FFprobe échoué : {}",
            problems.join(", ")
        )));
    }
    on(Event::Log(format!(
        "FFprobe : {}×{}, {} + {}, {:.2} s",
        probe.width, probe.height, probe.video_codec, probe.audio_codec, probe.duration
    )));
    on(Event::Done(Step::Check));
    Ok(Output {
        mp4: opt.out.clone(),
        srt: srt_path,
        probe,
        expected_duration: total_s,
        billed_chars: billed,
    })
}

/// Default output path of a project video.
pub fn output_path(dir: &Path, title: &str, format: Format) -> PathBuf {
    let slug: String = title
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .split('-')
        .filter(|s| !s.is_empty())
        .take(8)
        .collect::<Vec<_>>()
        .join("-");
    dir.join(format!(
        "{}_{}.mp4",
        if slug.is_empty() { "video" } else { &slug },
        format.tag()
    ))
}
