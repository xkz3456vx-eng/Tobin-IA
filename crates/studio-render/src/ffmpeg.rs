//! FFmpeg / FFprobe as external processes (no C binding).
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use studio_core::config::Paths;
use studio_core::{Result, StudioError};

pub struct Ff {
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Probe {
    pub duration: f64,
    pub width: u32,
    pub height: u32,
    pub video_codec: String,
    pub audio_codec: String,
}

pub fn install_hint() -> &'static str {
    if cfg!(target_os = "macos") {
        "installez-le avec « brew install ffmpeg »"
    } else if cfg!(windows) {
        "installez-le avec « winget install Gyan.FFmpeg » puis rouvrez l'application"
    } else {
        "installez-le avec « sudo apt install ffmpeg » (Debian/Ubuntu) ou le gestionnaire de paquets de votre distribution"
    }
}

/// A command that never opens a console window (Windows GUI app).
pub fn command(program: impl AsRef<std::ffi::OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    c
}

/// Where to look, in order: configured path, copy bundled next to the app, PATH, usual install folders.
fn candidates(configured: &str, name: &str) -> Vec<PathBuf> {
    if !configured.is_empty() {
        return vec![PathBuf::from(configured)];
    }
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let mut v = Vec::new();
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(Path::to_path_buf))
    {
        v.push(dir.join("ffmpeg").join(&file));
        v.push(dir.join(&file));
    }
    v.push(PathBuf::from(name));
    // Apps started from the Finder or the Start menu do not see the shell's PATH.
    let mut dirs: Vec<PathBuf> = [
        "/opt/homebrew/bin",
        "/usr/local/bin",
        "/opt/local/bin",
        r"C:\ffmpeg\bin",
    ]
    .iter()
    .map(PathBuf::from)
    .collect();
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        dirs.push(PathBuf::from(local).join(r"Microsoft\WinGet\Links"));
    }
    v.extend(dirs.into_iter().map(|d| d.join(&file)));
    v
}

fn tool(configured: &str, name: &str) -> Result<PathBuf> {
    candidates(configured, name)
        .into_iter()
        .find(|p| {
            command(p)
                .arg("-version")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success())
        })
        .ok_or_else(|| {
            StudioError::Ffmpeg(format!(
                "{name} introuvable : {}, ou indiquez son chemin dans Réglages → Chemins.",
                install_hint()
            ))
        })
}

fn run(cmd: &mut Command) -> Result<String> {
    let out = cmd
        .stdin(Stdio::null())
        .output()
        .map_err(|e| StudioError::Ffmpeg(e.to_string()))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(StudioError::Ffmpeg(tail(&String::from_utf8_lossy(
            &out.stderr,
        ))))
    }
}

/// Last 20 lines of FFmpeg's error output.
pub fn tail(stderr: &str) -> String {
    let lines: Vec<&str> = stderr.lines().collect();
    lines[lines.len().saturating_sub(20)..].join("\n")
}

impl Ff {
    pub fn locate(paths: &Paths) -> Result<Self> {
        Ok(Self {
            ffmpeg: tool(&paths.ffmpeg, "ffmpeg")?,
            ffprobe: tool(&paths.ffprobe, "ffprobe")?,
        })
    }

    pub fn probe(&self, file: &Path) -> Result<Probe> {
        let out = run(command(&self.ffprobe)
            .args([
                "-v",
                "error",
                "-show_entries",
                "format=duration:stream=codec_type,codec_name,width,height",
                "-of",
                "json",
            ])
            .arg(file))?;
        let v: serde_json::Value =
            serde_json::from_str(&out).map_err(|e| StudioError::Ffmpeg(e.to_string()))?;
        let mut p = Probe {
            duration: v["format"]["duration"]
                .as_str()
                .and_then(|d| d.parse().ok())
                .unwrap_or(0.0),
            ..Default::default()
        };
        for s in v["streams"].as_array().into_iter().flatten() {
            let codec = s["codec_name"].as_str().unwrap_or_default().to_owned();
            match s["codec_type"].as_str() {
                Some("video") => {
                    p.video_codec = codec;
                    p.width = s["width"].as_u64().unwrap_or(0) as u32;
                    p.height = s["height"].as_u64().unwrap_or(0) as u32;
                }
                Some("audio") => p.audio_codec = codec,
                _ => {}
            }
        }
        Ok(p)
    }

    /// Concatenates the scene narrations, each padded with silence to its scene length → 48 kHz stereo WAV.
    pub fn narration_track(
        &self,
        scenes: &[(PathBuf, f64)],
        out: &Path,
        loudnorm: bool,
    ) -> Result<()> {
        let mut cmd = command(&self.ffmpeg);
        cmd.args(["-y", "-hide_banner", "-loglevel", "error"]);
        let mut graph = String::new();
        for (i, (file, dur)) in scenes.iter().enumerate() {
            cmd.arg("-i").arg(file);
            graph.push_str(&format!("[{i}:a]aresample=48000,aformat=sample_fmts=fltp:channel_layouts=stereo,apad=whole_dur={dur:.3},atrim=0:{dur:.3}[a{i}];"));
        }
        for i in 0..scenes.len() {
            graph.push_str(&format!("[a{i}]"));
        }
        graph.push_str(&format!("concat=n={}:v=0:a=1", scenes.len()));
        if loudnorm {
            graph.push_str(",loudnorm=I=-16:TP=-1.5:LRA=11,aresample=48000");
        }
        graph.push_str("[out]");
        run(cmd
            .arg("-filter_complex")
            .arg(graph)
            .args(["-map", "[out]", "-c:a", "pcm_s16le", "-ar", "48000"])
            .arg(out))?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    /// Starts the H.264/AAC encoder reading raw RGBA frames on stdin. Errors go to `log`.
    pub fn encoder(
        &self,
        w: u32,
        h: u32,
        fps: u32,
        crf: u32,
        audio: &Path,
        out: &Path,
        log: &Path,
    ) -> Result<Child> {
        command(&self.ffmpeg)
            .args([
                "-y",
                "-hide_banner",
                "-loglevel",
                "error",
                "-f",
                "rawvideo",
                "-pix_fmt",
                "rgba",
                "-s",
                &format!("{w}x{h}"),
                "-r",
                &fps.to_string(),
                "-i",
                "pipe:0",
                "-i",
            ])
            .arg(audio)
            .args([
                "-c:v",
                "libx264",
                "-preset",
                "medium",
                "-crf",
                &crf.to_string(),
                "-pix_fmt",
                "yuv420p",
                "-profile:v",
                "high",
                "-c:a",
                "aac",
                "-b:a",
                "192k",
                "-ar",
                "48000",
                "-movflags",
                "+faststart",
                "-shortest",
                "-f",
                "mp4",
            ])
            .arg(out)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(log)?)
            .spawn()
            .map_err(|e| StudioError::Ffmpeg(e.to_string()))
    }

    /// Extracts one image (cover) from a video.
    pub fn snapshot(&self, video: &Path, t: f64, out: &Path) -> Result<()> {
        run(command(&self.ffmpeg)
            .args([
                "-y",
                "-hide_banner",
                "-loglevel",
                "error",
                "-ss",
                &format!("{t:.2}"),
                "-i",
            ])
            .arg(video)
            .args(["-frames:v", "1"])
            .arg(out))?;
        Ok(())
    }
}

pub fn read_log(log: &Path) -> String {
    let mut s = String::new();
    let _ = std::fs::File::open(log).and_then(|mut f| f.read_to_string(&mut s));
    tail(&s)
}
