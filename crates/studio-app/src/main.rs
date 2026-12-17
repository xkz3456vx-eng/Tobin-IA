//! Tobin IA Vidéo Studio — desktop app (no argument) and command line.
// Windows: no console window behind the interface; the CLI re-attaches to the calling terminal.
#![cfg_attr(windows, windows_subsystem = "windows")]
mod ui;

use clap::{Parser, Subcommand};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use studio_core::claude::{Claude, VideoRequest};
use studio_core::config::Config;
use studio_core::elevenlabs::ElevenLabs;
use studio_core::model::{Format, Storyboard};
use studio_core::secrets::{get_key, KeyKind};
use studio_core::voice::{demo, Voice};
use studio_core::{validate, Result, StudioError};
use studio_render::ffmpeg::Ff;
use studio_render::pipeline::{self, Event, Options};

#[derive(Parser)]
#[command(
    name = "tobin-studio",
    version,
    about = "Tobin IA Vidéo Studio : une vidéo 2D animée à partir d'un sujet. Sans argument, ouvre l'interface."
)]
struct Cli {
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

fn parse_format(s: &str) -> std::result::Result<Format, String> {
    Format::ALL
        .iter()
        .copied()
        .find(|f| f.name() == s)
        .ok_or_else(|| "format attendu : 9:16 ou 16:9".into())
}

#[derive(Subcommand)]
enum Cmd {
    /// Démo hors ligne (storyboard et narration de test fournis, aucun appel payant).
    Demo {
        #[arg(long, value_parser = parse_format, default_value = "9:16")]
        format: Format,
        #[arg(long, default_value = "out/demo_9x16.mp4")]
        out: PathBuf,
    },
    /// Sujet → Claude Opus (storyboard) → voix sélectionnée → MP4. Appels payants possibles.
    Generate {
        #[arg(long)]
        sujet: String,
        #[arg(long = "document")]
        documents: Vec<PathBuf>,
        #[arg(long, value_parser = parse_format, default_value = "9:16")]
        format: Format,
        #[arg(long, default_value_t = 45)]
        duree: u32,
        #[arg(long)]
        out: Option<PathBuf>,
        /// Force le mode hors ligne pour la voix.
        #[arg(long)]
        voix_test: bool,
        /// S'arrête après le storyboard (sans narration ni rendu).
        #[arg(long)]
        storyboard_seul: bool,
    },
    /// Rend un storyboard JSON existant.
    Render {
        storyboard: PathBuf,
        #[arg(long, value_parser = parse_format)]
        format: Option<Format>,
        #[arg(long)]
        out: Option<PathBuf>,
        #[arg(long)]
        voix_test: bool,
    },
    /// Valide un storyboard JSON (schéma + règles).
    Validate { storyboard: PathBuf },
    /// Planche PNG de toutes les poses et expressions du personnage.
    Planche {
        #[arg(long, default_value = "out/personnage.png")]
        out: PathBuf,
    },
    /// Liste les voix ElevenLabs du compte (n'en crée aucune).
    Voix,
    /// Transcrit un fichier audio avec Voxtral (Réglages → Mistral). En mode API : appel facturé.
    Transcrire { audio: PathBuf },
    /// Prévision Timestral en local : une valeur par ligne (CSV : dernière colonne numérique).
    Prevoir {
        fichier: PathBuf,
        #[arg(long, default_value_t = 7)]
        horizon: usize,
    },
    /// Icône PNG de l'application (logo officiel), pour l'empaquetage.
    #[command(hide = true)]
    Icone {
        #[arg(long)]
        out: PathBuf,
        #[arg(long, default_value_t = 1024)]
        taille: u32,
    },
}

#[cfg(windows)]
fn attach_parent_console() {
    #[link(name = "kernel32")]
    extern "system" {
        fn AttachConsole(process_id: u32) -> i32;
    }
    // SAFETY: plain Win32 call; ATTACH_PARENT_PROCESS = u32::MAX. Failure (no parent console) is harmless.
    unsafe {
        AttachConsole(u32::MAX);
    }
}

fn main() {
    #[cfg(windows)]
    if std::env::args_os().len() > 1 {
        attach_parent_console();
    }
    let cli = Cli::parse();
    let Some(cmd) = cli.cmd else {
        if let Err(e) = ui::run() {
            eprintln!("Impossible d'ouvrir l'interface : {e}");
            std::process::exit(1);
        }
        return;
    };
    if let Err(e) = run(cmd) {
        eprintln!("Erreur : {e}");
        std::process::exit(1);
    }
}

fn voice(cfg: &Config, test: bool) -> Result<Voice> {
    if test || cfg.elevenlabs.offline {
        Ok(Voice::Test)
    } else if cfg.local_voice.enabled {
        if let Some(issue) = cfg.local_voice.issue() {
            return Err(studio_core::StudioError::Config(issue.into()));
        }
        Ok(Voice::Local(cfg.local_voice.clone()))
    } else {
        Ok(Voice::ElevenLabs(ElevenLabs::new(
            &cfg.elevenlabs,
            get_key(KeyKind::ElevenLabs)?,
        )?))
    }
}

fn render(
    cfg: &Config,
    sb: &Storyboard,
    format: Format,
    out: PathBuf,
    voice: &Voice,
) -> Result<()> {
    let ff = Ff::locate(&cfg.paths)?;
    let opt = Options {
        format,
        out,
        cache_dir: cfg.data_dir().join("cache").join("audio"),
        subtitles: cfg.video.subtitles_burned_in,
        fps: cfg.video.fps,
        crf: cfg.video.crf,
        loudnorm: cfg.video.loudnorm,
        pronunciations: cfg.pronunciations.clone(),
        marks: studio_render::rig::Marks::from_brand(&cfg.brand)?,
    };
    if matches!(voice, Voice::Test) {
        demo::install_audio(&opt.cache_dir)?;
    }
    let mut last = 0;
    let out = pipeline::produce(
        sb,
        voice,
        &ff,
        &opt,
        &AtomicBool::new(false),
        &mut |e| match e {
            Event::Started(s) => eprintln!("▶ {}", s.label()),
            Event::Log(l) => eprintln!("  {l}"),
            Event::Frames { done, total } if done * 10 / total > last => {
                last = done * 10 / total;
                eprintln!("  images {done} / {total}");
            }
            _ => {}
        },
    )?;
    println!("{}", out.mp4.display());
    eprintln!("Sous-titres : {}", out.srt.display());
    if out.billed_chars > 0 {
        eprintln!("Caractères envoyés à ElevenLabs : {}", out.billed_chars);
    }
    Ok(())
}

fn read_storyboard(path: &PathBuf) -> Result<Storyboard> {
    let text = std::fs::read_to_string(path)?;
    let value = validate::extract_json(&text).map_err(StudioError::Validation)?;
    validate::validate_storyboard(&value).map_err(StudioError::Validation)
}

/// One value per line; for CSV lines the last numeric field. Headers and blank lines are skipped.
fn read_series(text: &str) -> Vec<f64> {
    text.lines()
        .filter_map(|l| {
            l.split([',', ';', '\t'])
                .rev()
                .find_map(|c| c.trim().replace(' ', "").parse::<f64>().ok())
        })
        .collect()
}

fn run(cmd: Cmd) -> Result<()> {
    let cfg = Config::load()?;
    match cmd {
        Cmd::Demo { format, out } => render(&cfg, &demo::storyboard(), format, out, &Voice::Test),
        Cmd::Generate {
            sujet,
            documents,
            format,
            duree,
            out,
            voix_test,
            storyboard_seul,
        } => {
            let documents = documents
                .iter()
                .map(|p| {
                    Ok((
                        p.file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned(),
                        std::fs::read_to_string(p)?,
                    ))
                })
                .collect::<Result<Vec<_>>>()?;
            let claude = Claude::from_config(&cfg)?;
            eprintln!("▶ Claude ({}) écrit le storyboard…", cfg.claude.model);
            let req = VideoRequest {
                subject: sujet,
                documents,
                format: Some(format),
                target_duration_s: duree,
            };
            let (sb, usage) = claude.generate(&req).inspect_err(|e| {
                if let StudioError::InvalidJson { raw, .. } = e {
                    let _ = std::fs::write("claude_reponse_invalide.txt", raw);
                    eprintln!("Réponse brute enregistrée dans claude_reponse_invalide.txt");
                }
            })?;
            eprintln!(
                "  {} scènes, {} jetons en entrée, {} en sortie",
                sb.scenes.len(),
                usage.input_tokens,
                usage.output_tokens
            );
            let out = out.unwrap_or_else(|| {
                pipeline::output_path(std::path::Path::new("out"), &sb.title, format)
            });
            std::fs::create_dir_all(out.parent().unwrap_or(std::path::Path::new(".")))?;
            let sb_path = out.with_extension("storyboard.json");
            std::fs::write(&sb_path, serde_json::to_vec_pretty(&sb).unwrap())?;
            eprintln!("  storyboard : {}", sb_path.display());
            if storyboard_seul {
                return Ok(());
            }
            render(&cfg, &sb, format, out, &voice(&cfg, voix_test)?)
        }
        Cmd::Render {
            storyboard,
            format,
            out,
            voix_test,
        } => {
            let sb = read_storyboard(&storyboard)?;
            let format = format.unwrap_or(sb.format);
            let out = out.unwrap_or_else(|| {
                pipeline::output_path(std::path::Path::new("out"), &sb.title, format)
            });
            render(&cfg, &sb, format, out, &voice(&cfg, voix_test)?)
        }
        Cmd::Validate { storyboard } => {
            let sb = read_storyboard(&storyboard)?;
            println!(
                "Storyboard valide : « {} », {} scènes.",
                sb.title,
                sb.scenes.len()
            );
            for w in validate::warnings(&sb) {
                println!("Avertissement : {w}");
            }
            Ok(())
        }
        Cmd::Planche { out } => {
            std::fs::create_dir_all(out.parent().unwrap_or(std::path::Path::new(".")))?;
            studio_render::raster::render_png(
                &studio_render::rig::sheet_svg(&studio_render::rig::Marks::from_brand(&cfg.brand)?),
                &out,
            )?;
            println!("{}", out.display());
            Ok(())
        }
        Cmd::Icone { out, taille } => {
            let marks = studio_render::rig::Marks::from_brand(&cfg.brand)?;
            let svg = studio_render::scene::logo_document(&marks.logo_href, taille);
            studio_render::raster::render_png(&svg, &out)?;
            println!("{}", out.display());
            Ok(())
        }
        Cmd::Transcrire { audio } => {
            if cfg.voxtral.mode == studio_core::mistral::VoxtralMode::Api {
                eprintln!("▶ Voxtral par l'API Mistral : appel facturé à l'usage.");
            }
            let name = audio.display().to_string();
            println!(
                "{}",
                cfg.voxtral.transcribe(&std::fs::read(&audio)?, &name)?
            );
            Ok(())
        }
        Cmd::Prevoir { fichier, horizon } => {
            let series = read_series(&std::fs::read_to_string(&fichier)?);
            let f = cfg.timestral.forecast(&series, horizon)?;
            println!("pas\tmédiane\tbas (10 %)\thaut (90 %)");
            for i in 0..horizon {
                println!(
                    "{}\t{:.3}\t{:.3}\t{:.3}",
                    i + 1,
                    f.median[i],
                    f.low[i],
                    f.high[i]
                );
            }
            Ok(())
        }
        Cmd::Voix => {
            let el = ElevenLabs::new(&cfg.elevenlabs, get_key(KeyKind::ElevenLabs)?)?;
            for (id, name) in el.list_voices()? {
                println!("{id}\t{name}");
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn series_reader_skips_headers_and_takes_the_last_number() {
        let csv = "date;abonnés\n2026-12-01;120\n2026-12-02;1 250\n\n7\n";
        assert_eq!(super::read_series(csv), vec![120.0, 1250.0, 7.0]);
    }
}
