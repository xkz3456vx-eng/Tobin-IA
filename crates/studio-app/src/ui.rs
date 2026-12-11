//! Desktop interface (eframe/egui), in French. Heavy work runs on background threads.
use eframe::egui::{self, Color32, CornerRadius, RichText, Stroke, TextureHandle, Vec2};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use studio_core::claude::{Claude, Usage, VideoRequest};
use studio_core::config::Config;
use studio_core::elevenlabs::ElevenLabs;
use studio_core::model::*;
use studio_core::project::Project;
use studio_core::secrets::{self, KeyKind, KeySource};
use studio_core::voice::{demo, Voice};
use studio_core::{validate, Result, StudioError};
use studio_render::ffmpeg::Ff;
use studio_render::pipeline::{self, Event, Output, Step};
use studio_render::raster;
use studio_render::scene::{Composition, LOGO_SVG};

const NIGHT: Color32 = Color32::from_rgb(0x03, 0x07, 0x16);
const NIGHT2: Color32 = Color32::from_rgb(0x07, 0x10, 0x33);
const BORDER: Color32 = Color32::from_rgb(0x1B, 0x2A, 0x66);
const BLUE: Color32 = Color32::from_rgb(0x00, 0x40, 0xFF);
const LIGHT_BLUE: Color32 = Color32::from_rgb(0x7A, 0x9C, 0xFF);
const CYAN: Color32 = Color32::from_rgb(0x00, 0xD4, 0xFF);
const TEXT2: Color32 = Color32::from_rgb(0xA9, 0xB4, 0xD0);
const OK: Color32 = Color32::from_rgb(0x3C, 0x8C, 0x52);
const WARN: Color32 = Color32::from_rgb(0xE8, 0xA3, 0x3D);
const ERR: Color32 = Color32::from_rgb(0xE5, 0x48, 0x4D);

fn rgba_icon(svg: &str, size: u32) -> (u32, u32, Vec<u8>) {
    (
        size,
        size,
        raster::render(svg, size, size).unwrap_or_else(|_| vec![0; (size * size * 4) as usize]),
    )
}

pub fn run() -> std::result::Result<(), String> {
    let (w, h, rgba) = rgba_icon(LOGO_SVG, 128);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Tobin IA Vidéo Studio")
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([1100.0, 720.0])
            .with_icon(Arc::new(egui::IconData {
                rgba,
                width: w,
                height: h,
            })),
        ..Default::default()
    };
    eframe::run_native(
        "Tobin IA Vidéo Studio",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
    .map_err(|e| e.to_string())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Screen {
    Subject,
    Storyboard,
    Generation,
    Preview,
    Settings,
}

enum Msg {
    Storyboard(Result<(Storyboard, Usage)>),
    Scene(usize, Result<(Scene, Usage)>),
    Pipeline(Event),
    Finished(Result<Output>),
    Voices(Result<Vec<(String, String)>>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum StepState {
    Waiting,
    Running,
    Done,
    Failed,
}

struct App {
    cfg: Config,
    data_dir: PathBuf,
    project: Project,
    screen: Screen,
    status: String,
    error: Option<String>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    busy: Option<String>,
    cancel: Arc<AtomicBool>,
    ffmpeg_ok: bool,
    // Subject screen
    doc_path: String,
    // Storyboard screen
    selected: Option<usize>,
    demand: String,
    thumbs: HashMap<u64, TextureHandle>,
    // Generation screen
    steps: Vec<(Step, StepState)>,
    frames: (usize, usize),
    live: Option<TextureHandle>,
    log: Vec<String>,
    // Preview screen
    export_format: Format,
    preview_t: f64,
    preview: Option<TextureHandle>,
    last_output: Option<Output>,
    // Settings
    key_input: [String; 2],
    voices: Vec<(String, String)>,
    voice_test: bool,
    new_pron: (String, String),
    logo: TextureHandle,
    sheet: Option<TextureHandle>,
}

fn texture(ctx: &egui::Context, name: &str, w: u32, h: u32, rgba: &[u8]) -> TextureHandle {
    ctx.load_texture(
        name,
        egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba),
        egui::TextureOptions::LINEAR,
    )
}

fn style(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "inter".into(),
        Arc::new(egui::FontData::from_static(raster::INTER_REGULAR)),
    );
    fonts.font_data.insert(
        "grotesk".into(),
        Arc::new(egui::FontData::from_static(raster::SPACE_GROTESK_BOLD)),
    );
    fonts
        .families
        .get_mut(&egui::FontFamily::Proportional)
        .unwrap()
        .insert(0, "inter".into());
    fonts.families.insert(
        egui::FontFamily::Name("title".into()),
        vec!["grotesk".into(), "inter".into()],
    );
    ctx.set_fonts(fonts);
    ctx.style_mut(|s| {
        let v = &mut s.visuals;
        *v = egui::Visuals::dark();
        v.panel_fill = NIGHT;
        v.window_fill = NIGHT2;
        v.extreme_bg_color = Color32::from_rgb(0x04, 0x0B, 0x24);
        v.selection.bg_fill = BLUE;
        v.hyperlink_color = LIGHT_BLUE;
        for w in [
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.noninteractive,
            &mut v.widgets.open,
        ] {
            w.corner_radius = CornerRadius::same(10);
        }
        v.widgets.inactive.weak_bg_fill = NIGHT2;
        v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(0x0D, 0x1A, 0x4D);
        v.widgets.active.weak_bg_fill = Color32::from_rgb(0x00, 0x1E, 0x9E);
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
        s.spacing.item_spacing = Vec2::new(8.0, 8.0);
        s.spacing.button_padding = Vec2::new(12.0, 6.0);
        s.text_styles
            .insert(egui::TextStyle::Body, egui::FontId::proportional(14.0));
        s.text_styles
            .insert(egui::TextStyle::Button, egui::FontId::proportional(14.0));
        s.text_styles.insert(
            egui::TextStyle::Heading,
            egui::FontId::new(24.0, egui::FontFamily::Name("title".into())),
        );
    });
}

fn title(ui: &mut egui::Ui, text: &str, size: f32) {
    ui.label(
        RichText::new(text)
            .font(egui::FontId::new(
                size,
                egui::FontFamily::Name("title".into()),
            ))
            .color(Color32::WHITE),
    );
}

fn primary(ui: &mut egui::Ui, enabled: bool, text: &str) -> egui::Response {
    ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(text).color(Color32::WHITE).strong())
            .fill(BLUE)
            .min_size(Vec2::new(0.0, 36.0)),
    )
}

fn card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::default()
        .fill(NIGHT2)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(CornerRadius::same(16))
        .inner_margin(14.0)
        .show(ui, add)
        .inner
}

fn chip(ui: &mut egui::Ui, text: &str, color: Color32) {
    egui::Frame::default()
        .fill(color.gamma_multiply(0.25))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).small().color(Color32::WHITE));
        });
}

fn combo<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    id: &str,
    value: &mut T,
    all: &[T],
    name: fn(T) -> &'static str,
) -> bool {
    let before = *value;
    egui::ComboBox::from_id_salt(id)
        .selected_text(name(*value))
        .show_ui(ui, |ui| {
            for &v in all {
                ui.selectable_value(value, v, name(v));
            }
        });
    *value != before
}

fn open_path(path: &std::path::Path) {
    let program = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    let _ = std::process::Command::new(program).arg(path).spawn();
}

fn hash_of(v: &impl serde::Serialize, extra: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    serde_json::to_string(v).unwrap_or_default().hash(&mut h);
    extra.hash(&mut h);
    h.finish()
}

impl App {
    fn new(cc: &eframe::CreationContext) -> Self {
        style(&cc.egui_ctx);
        let (cfg, error) = match Config::load() {
            Ok(c) => (c, None),
            Err(e) => (Config::default(), Some(e.to_string())),
        };
        let (tx, rx) = channel();
        let (w, h, rgba) = rgba_icon(LOGO_SVG, 96);
        let ffmpeg_ok = Ff::locate(&cfg.paths).is_ok();
        let voice_test = cfg.elevenlabs.voice_id.is_empty();
        Self {
            data_dir: cfg.data_dir(),
            cfg,
            project: Project::new(),
            screen: Screen::Subject,
            status: if ffmpeg_ok {
                "Prêt.".into()
            } else {
                format!(
                    "FFmpeg introuvable : {}.",
                    studio_render::ffmpeg::install_hint()
                )
            },
            error,
            tx,
            rx,
            busy: None,
            cancel: Arc::new(AtomicBool::new(false)),
            ffmpeg_ok,
            doc_path: String::new(),
            selected: None,
            demand: String::new(),
            thumbs: HashMap::new(),
            steps: Vec::new(),
            frames: (0, 0),
            live: None,
            log: Vec::new(),
            export_format: Format::Vertical,
            preview_t: 0.0,
            preview: None,
            last_output: None,
            key_input: Default::default(),
            voices: Vec::new(),
            voice_test,
            new_pron: Default::default(),
            logo: texture(&cc.egui_ctx, "logo", w, h, &rgba),
            sheet: None,
        }
    }

    fn save(&mut self) {
        if let Err(e) = self.project.save(&self.data_dir) {
            self.error = Some(e.to_string());
        }
    }

    fn cache_dir(&self) -> PathBuf {
        self.data_dir.join("cache").join("audio")
    }

    fn spawn(
        &mut self,
        label: &str,
        ctx: &egui::Context,
        job: impl FnOnce(Sender<Msg>, Arc<AtomicBool>) + Send + 'static,
    ) {
        self.busy = Some(label.to_owned());
        self.error = None;
        self.cancel = Arc::new(AtomicBool::new(false));
        let (tx, cancel, ctx) = (self.tx.clone(), self.cancel.clone(), ctx.clone());
        std::thread::spawn(move || {
            job(tx, cancel);
            ctx.request_repaint();
        });
    }

    fn claude(&self) -> Result<Claude> {
        Ok(Claude::new(
            &self.cfg.claude,
            secrets::get_key(KeyKind::Anthropic)?,
        ))
    }

    fn handle(&mut self, msg: Msg, ctx: &egui::Context) {
        match msg {
            Msg::Storyboard(r) => {
                self.busy = None;
                match r {
                    Ok((sb, usage)) => {
                        self.project.add_usage(usage);
                        self.export_format = sb.format;
                        self.project.storyboard = Some(sb);
                        self.project.undo.clear();
                        self.save();
                        self.screen = Screen::Storyboard;
                        self.status = format!(
                            "Storyboard reçu ({} jetons en sortie).",
                            usage.output_tokens
                        );
                    }
                    Err(e) => self.fail(e),
                }
            }
            Msg::Scene(i, r) => {
                self.busy = None;
                match r {
                    Ok((scene, usage)) => {
                        self.project.add_usage(usage);
                        if let Some(sb) = self.project.storyboard.as_mut() {
                            self.project.undo.push((i, sb.scenes[i].clone()));
                            sb.scenes[i] = scene;
                        }
                        self.save();
                        self.status = format!("Scène {} modifiée par le réalisateur.", i + 1);
                    }
                    Err(e) => self.fail(e),
                }
            }
            Msg::Pipeline(e) => match e {
                Event::Started(s) => self.set_step(s, StepState::Running),
                Event::Done(s) => self.set_step(s, StepState::Done),
                Event::Log(l) => self.log.push(l),
                Event::Frames { done, total } => self.frames = (done, total),
                Event::Preview {
                    width,
                    height,
                    rgba,
                } => self.live = Some(texture(ctx, "live", width, height, &rgba)),
            },
            Msg::Finished(r) => {
                self.busy = None;
                match r {
                    Ok(out) => {
                        self.project.elevenlabs_chars += out.billed_chars as u64;
                        self.project.last_video = Some(out.mp4.clone());
                        self.status = format!("Vidéo prête : {}", out.mp4.display());
                        self.log.push(self.status.clone());
                        self.preview_t = 0.0;
                        self.preview = None;
                        self.last_output = Some(out);
                        self.save();
                        self.screen = Screen::Preview;
                    }
                    Err(e) => {
                        if let Some(s) = self.steps.iter_mut().find(|s| s.1 == StepState::Running) {
                            s.1 = StepState::Failed;
                        }
                        self.log.push(format!("Échec : {e}"));
                        self.fail(e);
                    }
                }
            }
            Msg::Voices(r) => {
                self.busy = None;
                match r {
                    Ok(v) => {
                        self.status = format!("{} voix ElevenLabs disponibles.", v.len());
                        self.voices = v;
                    }
                    Err(e) => self.fail(e),
                }
            }
        }
    }

    fn fail(&mut self, e: StudioError) {
        if let StudioError::InvalidJson { raw, .. } = &e {
            let dir = self.project.dir(&self.data_dir).join("debug");
            let _ = std::fs::create_dir_all(&dir)
                .and_then(|_| std::fs::write(dir.join("claude_reponse_invalide.txt"), raw));
        }
        self.error = Some(e.to_string());
    }

    fn set_step(&mut self, step: Step, state: StepState) {
        if let Some(s) = self.steps.iter_mut().find(|s| s.0 == step) {
            s.1 = state;
        }
    }

    fn start_generation(&mut self, ctx: &egui::Context) {
        let Some(sb) = self.project.storyboard.clone() else {
            return;
        };
        if let Err(errs) = validate::check_storyboard(&sb) {
            self.error = Some(format!("Storyboard invalide : {}", errs.join(" ; ")));
            return;
        }
        let voice = if self.voice_test {
            Voice::Test
        } else {
            match secrets::get_key(KeyKind::ElevenLabs)
                .and_then(|k| ElevenLabs::new(&self.cfg.elevenlabs, k))
            {
                Ok(el) => Voice::ElevenLabs(el),
                Err(e) => return self.fail(e),
            }
        };
        let ff = match Ff::locate(&self.cfg.paths) {
            Ok(ff) => ff,
            Err(e) => return self.fail(e),
        };
        let opt = pipeline::Options {
            format: self.export_format,
            out: pipeline::output_path(
                &self.project.dir(&self.data_dir).join("out"),
                &sb.title,
                self.export_format,
            ),
            cache_dir: self.cache_dir(),
            subtitles: self.cfg.video.subtitles_burned_in,
            fps: self.cfg.video.fps,
            crf: self.cfg.video.crf,
            loudnorm: self.cfg.video.loudnorm,
            pronunciations: self.cfg.pronunciations.clone(),
        };
        self.steps = Step::ALL.iter().map(|&s| (s, StepState::Waiting)).collect();
        self.frames = (0, 0);
        self.log.clear();
        self.live = None;
        self.screen = Screen::Generation;
        let test = matches!(voice, Voice::Test);
        self.spawn("Génération de la vidéo…", ctx, move |tx, cancel| {
            if test {
                let _ = demo::install_audio(&opt.cache_dir);
            }
            let r = pipeline::produce(&sb, &voice, &ff, &opt, &cancel, &mut |e| {
                let _ = tx.send(Msg::Pipeline(e));
            });
            let _ = tx.send(Msg::Finished(r));
        });
    }

    fn ask_director(&mut self, i: usize, demand: String, ctx: &egui::Context) {
        let (Some(sb), Ok(claude)) = (self.project.storyboard.clone(), self.claude()) else {
            return self.error = Some(
                StudioError::MissingKey(KeyKind::Anthropic.label(), KeyKind::Anthropic.env_var())
                    .to_string(),
            );
        };
        self.spawn("Claude modifie la scène…", ctx, move |tx, _| {
            let _ = tx.send(Msg::Scene(i, claude.modify_scene(&sb, i, &demand)));
        });
    }

    // ---------- screens ----------

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.add(egui::Image::new(&self.logo).fit_to_exact_size(Vec2::splat(28.0)));
            title(ui, "Tobin IA Vidéo Studio", 15.0);
        });
        ui.add_space(20.0);
        let has_sb = self.project.storyboard.is_some();
        let items = [
            (
                Screen::Subject,
                "1  Sujet",
                true,
                !self.project.subject.is_empty(),
            ),
            (Screen::Storyboard, "2  Storyboard", has_sb, has_sb),
            (
                Screen::Generation,
                "3  Génération",
                !self.steps.is_empty(),
                self.last_output.is_some(),
            ),
            (
                Screen::Preview,
                "4  Aperçu et export",
                self.last_output.is_some(),
                false,
            ),
        ];
        for (screen, label, enabled, done) in items {
            self.nav(ui, screen, label, enabled, done);
        }
        ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
            ui.add_space(10.0);
            ui.label(
                RichText::new(format!("version {}", env!("CARGO_PKG_VERSION")))
                    .small()
                    .color(TEXT2),
            );
            self.nav(ui, Screen::Settings, "⚙  Réglages", true, false);
        });
    }

    fn nav(&mut self, ui: &mut egui::Ui, screen: Screen, label: &str, enabled: bool, done: bool) {
        let active = self.screen == screen;
        let text = RichText::new(format!("{label}{}", if done { "  ✓" } else { "" }))
            .color(if active { Color32::WHITE } else { TEXT2 });
        let b = egui::Button::new(text)
            .fill(if active {
                BLUE.gamma_multiply(0.2)
            } else {
                Color32::TRANSPARENT
            })
            .stroke(Stroke::NONE)
            .min_size(Vec2::new(196.0, 34.0));
        let r = ui.add_enabled(enabled, b);
        if active {
            ui.painter().rect_filled(
                egui::Rect::from_min_size(r.rect.min, Vec2::new(3.0, r.rect.height())),
                0.0,
                BLUE,
            );
        }
        if r.clicked() {
            self.screen = screen;
        }
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_centered(|ui| {
            let name = self
                .project
                .storyboard
                .as_ref()
                .map(|s| s.title.clone())
                .unwrap_or_else(|| "Nouveau projet".into());
            title(ui, &name, 18.0);
            chip(ui, self.export_format.name(), BLUE);
            let (state, color) = match (
                &self.busy,
                &self.error,
                &self.project.storyboard,
                &self.last_output,
            ) {
                (Some(_), _, _, _) => ("En cours…", CYAN),
                (_, Some(_), _, _) => ("Erreur", ERR),
                (_, _, _, Some(_)) => ("Vidéo prête", OK),
                (_, _, Some(_), _) => ("Storyboard prêt", LIGHT_BLUE),
                _ => ("Brouillon", TEXT2),
            };
            chip(ui, state, color);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Ouvrir le dossier du projet").clicked() {
                    let dir = self.project.dir(&self.data_dir);
                    let _ = std::fs::create_dir_all(&dir);
                    open_path(&dir);
                }
                if ui.button("Nouveau projet").clicked() {
                    self.project = Project::new();
                    self.last_output = None;
                    self.steps.clear();
                    self.selected = None;
                    self.screen = Screen::Subject;
                }
            });
        });
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        // Indicators are laid out first (right side) so a long status is truncated, not overlapped.
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            for (name, kind) in [
                ("ElevenLabs", KeyKind::ElevenLabs),
                ("Claude", KeyKind::Anthropic),
            ] {
                let ok = secrets::key_source(kind) != KeySource::Missing;
                ui.label(
                    RichText::new(format!("{name} {}", if ok { "✓" } else { "✗" })).color(if ok {
                        OK
                    } else {
                        TEXT2
                    }),
                );
            }
            let (text, color) = if self.ffmpeg_ok {
                ("FFmpeg détecté ✓", OK)
            } else {
                ("FFmpeg introuvable ✗", ERR)
            };
            ui.label(RichText::new(text).color(color));
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                if let Some(b) = &self.busy {
                    ui.spinner();
                    ui.label(RichText::new(b).color(CYAN));
                } else {
                    ui.add(egui::Label::new(RichText::new(&self.status).color(TEXT2)).truncate());
                }
            });
        });
    }

    fn error_banner(&mut self, ui: &mut egui::Ui) {
        let Some(e) = self.error.clone() else { return };
        egui::Frame::default()
            .fill(ERR.gamma_multiply(0.25))
            .stroke(Stroke::new(1.0_f32, ERR))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(10.0)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(e).color(Color32::WHITE));
                    if ui.small_button("Fermer").clicked() {
                        self.error = None;
                    }
                });
            });
        ui.add_space(8.0);
    }

    fn subject_screen(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        for p in dropped {
            self.add_document(&p);
        }
        ui.columns(2, |cols| {
            let ui = &mut cols[0];
            ui.heading("Quel sujet voulez-vous raconter ?");
            ui.label(RichText::new("Une phrase suffit. Claude Opus écrit le scénario et le storyboard ; vous relisez tout avant l'export.").color(TEXT2));
            let r = ui.add(egui::TextEdit::multiline(&mut self.project.subject).desired_rows(7).desired_width(f32::INFINITY).hint_text("Ex. : Expliquez en 45 secondes pourquoi un collaborateur IA ne doit rien envoyer sans validation humaine."));
            if r.lost_focus() {
                self.save();
            }
            let chars = self.project.subject.chars().count();
            ui.label(RichText::new(format!("{chars} caractères")).small().color(TEXT2));
            ui.add_space(12.0);
            title(ui, "Documents (facultatif)", 16.0);
            ui.label(RichText::new("Fichiers texte (.txt, .md) transmis à Claude comme données : glissez-les sur la fenêtre ou indiquez leur chemin.").small().color(TEXT2));
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.doc_path).hint_text("Chemin du fichier").desired_width(320.0));
                if ui.button("Ajouter").clicked() {
                    let p = PathBuf::from(self.doc_path.trim());
                    self.add_document(&p);
                }
            });
            let mut remove = None;
            for (i, (name, text)) in self.project.documents.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(format!("📄 {name} — {} caractères", text.chars().count()));
                    if ui.small_button("×").clicked() {
                        remove = Some(i);
                    }
                });
            }
            if let Some(i) = remove {
                self.project.documents.remove(i);
                self.save();
            }

            let ui = &mut cols[1];
            card(ui, |ui| {
                title(ui, "Format", 16.0);
                ui.horizontal(|ui| {
                    for (f, label, size) in [(Format::Vertical, "Short vertical 9:16\n1080 × 1920", Vec2::new(34.0, 60.0)), (Format::Horizontal, "Horizontal 16:9\n1920 × 1080", Vec2::new(60.0, 34.0))] {
                        let selected = self.project.format == Some(f);
                        let fr = egui::Frame::default().fill(if selected { BLUE.gamma_multiply(0.25) } else { NIGHT }).stroke(Stroke::new(if selected { 2.0_f32 } else { 1.0 }, if selected { BLUE } else { BORDER })).corner_radius(CornerRadius::same(10)).inner_margin(10.0);
                        let r = fr.show(ui, |ui| {
                            ui.set_width(150.0);
                            ui.vertical_centered(|ui| {
                                let (rect, _) = ui.allocate_exact_size(Vec2::new(80.0, 64.0), egui::Sense::hover());
                                ui.painter().rect_stroke(egui::Rect::from_center_size(rect.center(), size), 4.0, Stroke::new(2.0_f32, LIGHT_BLUE), egui::StrokeKind::Inside);
                                ui.label(label);
                            });
                        });
                        if r.response.interact(egui::Sense::click()).clicked() {
                            self.project.format = Some(f);
                            self.project.target_duration_s = if f == Format::Vertical { 45 } else { 120 };
                            self.export_format = f;
                        }
                    }
                });
                ui.add_space(8.0);
                title(ui, "Durée cible", 16.0);
                ui.add(egui::Slider::new(&mut self.project.target_duration_s, 20..=180).suffix(" s"));
                ui.label(RichText::new(format!("≈ {} caractères de narration", self.project.target_duration_s * 14)).small().color(TEXT2));
                ui.add_space(8.0);
                title(ui, "Modèle et voix", 16.0);
                ui.label(format!("Scénario et storyboard : Claude Opus ({})", self.cfg.claude.model));
                ui.label(if self.voice_test { "Voix : test hors ligne (aucun appel ElevenLabs)".to_owned() } else { format!("Voix ElevenLabs : {}", self.cfg.elevenlabs.voice_id) });
            });
            ui.add_space(12.0);
            let key_ok = secrets::key_source(KeyKind::Anthropic) != KeySource::Missing;
            let can = key_ok && !self.project.subject.trim().is_empty() && self.busy.is_none();
            ui.horizontal(|ui| {
                let r = primary(ui, can, "Générer le storyboard").on_disabled_hover_text(if key_ok { "Saisissez un sujet." } else { "Clé Claude absente : Réglages → Clés." });
                if r.clicked() {
                    self.generate_storyboard(ctx);
                }
                if self.busy.is_some() && ui.button("Annuler").clicked() {
                    self.busy = None;
                    self.status = "Demande abandonnée (la réponse sera ignorée).".into();
                    let (tx, rx) = channel();
                    self.tx = tx;
                    self.rx = rx;
                }
            });
            ui.label(RichText::new("Appel payant à l'API Claude (une requête, plus deux corrections au maximum si le JSON est invalide).").small().color(TEXT2));
            ui.add_space(8.0);
            if ui.button("Charger la démo hors ligne (gratuite)").clicked() {
                self.project = Project::new();
                self.project.subject = "Démo : rien ne part sans votre validation.".into();
                self.project.storyboard = Some(demo::storyboard());
                self.project.target_duration_s = 18;
                self.voice_test = true;
                self.export_format = Format::Vertical;
                self.save();
                self.screen = Screen::Storyboard;
            }
            ui.add_space(12.0);
            let projects = Project::list(&self.data_dir);
            if !projects.is_empty() {
                title(ui, "Projets récents", 16.0);
                egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
                    for p in projects.into_iter().take(12) {
                        let name = p.storyboard.as_ref().map(|s| s.title.clone()).unwrap_or_else(|| p.subject.chars().take(60).collect());
                        if ui.link(if name.is_empty() { p.id.clone() } else { name }).clicked() {
                            self.export_format = p.storyboard.as_ref().map(|s| s.format).or(p.format).unwrap_or(Format::Vertical);
                            self.screen = if p.storyboard.is_some() { Screen::Storyboard } else { Screen::Subject };
                            self.project = p;
                            self.last_output = None;
                            self.selected = None;
                        }
                    }
                });
            }
        });
    }

    fn add_document(&mut self, p: &std::path::Path) {
        match std::fs::read_to_string(p) {
            Ok(text) => {
                let name = p
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                self.project.documents.push((name, text));
                self.doc_path.clear();
                self.save();
            }
            Err(e) => {
                self.error = Some(format!(
                    "Lecture de {} impossible : {e} (fichiers texte seulement).",
                    p.display()
                ))
            }
        }
    }

    fn generate_storyboard(&mut self, ctx: &egui::Context) {
        let claude = match self.claude() {
            Ok(c) => c,
            Err(e) => return self.fail(e),
        };
        self.save();
        let req = VideoRequest {
            subject: self.project.subject.clone(),
            documents: self.project.documents.clone(),
            format: self.project.format,
            target_duration_s: self.project.target_duration_s,
        };
        self.spawn("Claude écrit le storyboard…", ctx, move |tx, _| {
            let _ = tx.send(Msg::Storyboard(claude.generate(&req)));
        });
    }

    fn thumb(
        &mut self,
        ctx: &egui::Context,
        sb: &Storyboard,
        i: usize,
        budget: &mut u32,
    ) -> Option<TextureHandle> {
        let prev_pose = i
            .checked_sub(1)
            .map(|k| sb.scenes[k].character.pose.name())
            .unwrap_or("");
        let key = hash_of(
            &sb.scenes[i],
            &format!("{}{prev_pose}{}", self.export_format.name(), sb.title),
        );
        if let Some(t) = self.thumbs.get(&key) {
            return Some(t.clone());
        }
        if *budget == 0 {
            ctx.request_repaint();
            return None;
        }
        *budget -= 1;
        let comp = Composition::estimate(sb.clone(), self.export_format);
        let (w, h) = if self.export_format == Format::Vertical {
            (216, 384)
        } else {
            (384, 216)
        };
        let rgba = raster::render(&comp.scene_still_svg(i), w, h).ok()?;
        let tex = texture(ctx, &format!("thumb{key}"), w, h, &rgba);
        self.thumbs.insert(key, tex.clone());
        Some(tex)
    }

    fn storyboard_screen(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let Some(mut sb) = self.project.storyboard.clone() else {
            ui.label("Aucun storyboard : générez-en un depuis l'écran Sujet.");
            return;
        };
        let mut changed = false;
        ui.horizontal(|ui| {
            changed |= ui
                .add(
                    egui::TextEdit::singleline(&mut sb.title)
                        .font(egui::FontId::new(
                            22.0,
                            egui::FontFamily::Name("title".into()),
                        ))
                        .desired_width(560.0),
                )
                .changed();
        });
        let comp = Composition::estimate(sb.clone(), self.export_format);
        ui.label(
            RichText::new(format!(
                "{} · {} scènes · durée estimée {:.0} s",
                sb.summary,
                sb.scenes.len(),
                comp.duration()
            ))
            .color(TEXT2),
        );
        if let Some(target) = sb.target_duration_s {
            if comp.duration() > target * 1.15 {
                ui.label(
                    RichText::new(format!(
                        "⚠ Durée estimée supérieure de plus de 15 % à la cible ({target:.0} s)."
                    ))
                    .color(WARN),
                );
            }
        }
        let errors = validate::check_storyboard(&sb).err().unwrap_or_default();
        for e in &errors {
            ui.label(RichText::new(format!("✗ {e}")).color(ERR));
        }

        if let Some(i) = self.selected.filter(|&i| i < sb.scenes.len()) {
            egui::SidePanel::right("edit")
                .exact_width(380.0)
                .frame(egui::Frame::default().fill(NIGHT2).inner_margin(14.0))
                .show_inside(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .show(ui, |ui| changed |= self.scene_editor(ui, ctx, &mut sb, i));
                });
        }

        egui::TopBottomPanel::bottom("sb_footer").frame(egui::Frame::default().inner_margin(egui::Margin::symmetric(0, 8))).show_inside(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label("Format d'export :");
                combo(ui, "export_format", &mut self.export_format, Format::ALL, Format::name);
                ui.checkbox(&mut self.voice_test, "Voix de test hors ligne");
                let can = errors.is_empty() && self.busy.is_none() && self.ffmpeg_ok;
                let label = if self.voice_test { "Valider et générer la vidéo (voix de test)" } else { "Valider et générer la voix + la vidéo" };
                let r = primary(ui, can, label).on_disabled_hover_text(if !self.ffmpeg_ok { "FFmpeg introuvable." } else { "Corrigez d'abord le storyboard." });
                if r.clicked() {
                    self.project.storyboard = Some(sb.clone());
                    self.save();
                    self.start_generation(ctx);
                }
                if ui.button("Exporter le storyboard (JSON)").clicked() {
                    let path = self.project.dir(&self.data_dir).join("storyboard.json");
                    match std::fs::create_dir_all(path.parent().unwrap()).and_then(|_| std::fs::write(&path, serde_json::to_vec_pretty(&sb).unwrap())) {
                        Ok(()) => self.status = format!("Storyboard exporté : {}", path.display()),
                        Err(e) => self.error = Some(e.to_string()),
                    }
                }
            });
            if !self.voice_test {
                let chars: usize = sb.scenes.iter().map(|s| s.narration.chars().count()).sum();
                ui.label(RichText::new(format!("ElevenLabs : au plus {chars} caractères facturés (les scènes déjà en cache ne sont pas renvoyées).")).small().color(TEXT2));
            }
        });

        let mut budget = 2;
        let mut action: Option<(usize, &str)> = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                for i in 0..sb.scenes.len() {
                    let tex = self.thumb(ctx, &sb, i, &mut budget);
                    let s = &sb.scenes[i];
                    let dur = comp.timings[i].dur;
                    let selected = self.selected == Some(i);
                    ui.allocate_ui_with_layout(
                        Vec2::new(280.0, 470.0),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            egui::Frame::default()
                                .fill(NIGHT2)
                                .stroke(Stroke::new(
                                    if selected { 2.0_f32 } else { 1.0 },
                                    if selected { BLUE } else { BORDER },
                                ))
                                .corner_radius(CornerRadius::same(16))
                                .inner_margin(10.0)
                                .show(ui, |ui| {
                                    ui.set_width(256.0);
                                    let size = if self.export_format == Format::Vertical {
                                        Vec2::new(144.0, 256.0)
                                    } else {
                                        Vec2::new(256.0, 144.0)
                                    };
                                    ui.vertical_centered(|ui| match &tex {
                                        Some(t) => {
                                            ui.add(
                                                egui::Image::new(t)
                                                    .fit_to_exact_size(size)
                                                    .corner_radius(8),
                                            );
                                        }
                                        None => {
                                            ui.add_sized(size, egui::Spinner::new());
                                        }
                                    });
                                    ui.horizontal(|ui| {
                                        chip(ui, &format!("{}", i + 1), BLUE);
                                        chip(ui, &format!("{dur:.1} s").replace('.', ","), TEXT2);
                                        chip(ui, s.purpose.name(), LIGHT_BLUE);
                                    });
                                    let narr: String = s.narration.chars().take(120).collect();
                                    ui.label(
                                        RichText::new(if narr.len() < s.narration.len() {
                                            format!("{narr}…")
                                        } else {
                                            narr
                                        })
                                        .color(Color32::WHITE),
                                    );
                                    ui.horizontal_wrapped(|ui| {
                                        chip(ui, s.background.preset.name(), TEXT2);
                                        chip(ui, s.character.pose.name(), TEXT2);
                                        chip(ui, s.character.expression.name(), TEXT2);
                                    });
                                    ui.horizontal(|ui| {
                                        if ui.button("Modifier").clicked() {
                                            action = Some((i, "edit"));
                                        }
                                        if ui.small_button("↑").on_hover_text("Monter").clicked()
                                        {
                                            action = Some((i, "up"));
                                        }
                                        if ui.small_button("↓").on_hover_text("Descendre").clicked()
                                        {
                                            action = Some((i, "down"));
                                        }
                                        if ui
                                            .small_button("Copie")
                                            .on_hover_text("Dupliquer")
                                            .clicked()
                                        {
                                            action = Some((i, "dup"));
                                        }
                                        if ui.small_button("🗑").on_hover_text("Supprimer").clicked()
                                        {
                                            action = Some((i, "del"));
                                        }
                                    });
                                });
                        },
                    );
                }
            });
        });
        if let Some((i, a)) = action {
            match a {
                "edit" => self.selected = Some(i),
                "up" if i > 0 => sb.scenes.swap(i, i - 1),
                "down" if i + 1 < sb.scenes.len() => sb.scenes.swap(i, i + 1),
                "dup" if sb.scenes.len() < 40 => {
                    let s = sb.scenes[i].clone();
                    sb.scenes.insert(i + 1, s);
                }
                "del" if sb.scenes.len() > 3 => {
                    sb.scenes.remove(i);
                    self.selected = None;
                }
                "del" => self.status = "Un storyboard garde au moins 3 scènes.".into(),
                _ => {}
            }
            if a != "edit" {
                for (k, s) in sb.scenes.iter_mut().enumerate() {
                    s.id = format!("s{:02}", k + 1);
                }
                self.project.undo.clear();
                changed = true;
            }
        }
        if changed {
            self.project.storyboard = Some(sb);
            self.save();
        }
    }

    /// Side panel "Modifier la scène". Returns true when the storyboard changed.
    fn scene_editor(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        sb: &mut Storyboard,
        i: usize,
    ) -> bool {
        let mut c = false;
        ui.horizontal(|ui| {
            title(ui, &format!("Scène {} ({})", i + 1, sb.scenes[i].id), 18.0);
            if ui.small_button("Fermer").clicked() {
                self.selected = None;
            }
        });
        let s = &mut sb.scenes[i];
        ui.label("Narration (texte lu par la voix)");
        c |= ui
            .add(
                egui::TextEdit::multiline(&mut s.narration)
                    .desired_rows(5)
                    .desired_width(f32::INFINITY),
            )
            .changed();
        ui.label("Texte à l'écran (60 caractères maximum)");
        let mut ost = s.on_screen_text.clone().unwrap_or_default();
        if ui
            .add(
                egui::TextEdit::singleline(&mut ost)
                    .char_limit(60)
                    .desired_width(f32::INFINITY),
            )
            .changed()
        {
            s.on_screen_text = (!ost.is_empty()).then_some(ost);
            if s.on_screen_text.is_none() {
                s.animations.retain(|a| a.target != "text");
            }
            c = true;
        }
        egui::Grid::new("scene_grid")
            .num_columns(2)
            .spacing([8.0, 6.0])
            .show(ui, |ui| {
                ui.label("Décor");
                ui.horizontal(|ui| {
                    c |= combo(
                        ui,
                        "preset",
                        &mut s.background.preset,
                        Preset::ALL,
                        Preset::name,
                    );
                    c |= combo(
                        ui,
                        "variant",
                        &mut s.background.variant,
                        Variant::ALL,
                        Variant::name,
                    );
                });
                ui.end_row();
                ui.label("Pose");
                c |= combo(ui, "pose", &mut s.character.pose, Pose::ALL, Pose::name);
                ui.end_row();
                ui.label("Expression");
                c |= combo(
                    ui,
                    "expr",
                    &mut s.character.expression,
                    Expression::ALL,
                    Expression::name,
                );
                ui.end_row();
                ui.label("Voix");
                c |= combo(
                    ui,
                    "style",
                    &mut s.style_voix,
                    VoiceStyle::ALL,
                    VoiceStyle::name,
                );
                ui.end_row();
                ui.label("Transition");
                c |= combo(
                    ui,
                    "transition",
                    &mut s.transition.kind,
                    TransitionType::ALL,
                    TransitionType::name,
                );
                ui.end_row();
                ui.label("Personnage");
                ui.horizontal(|ui| {
                    c |= ui.checkbox(&mut s.character.visible, "visible").changed();
                    c |= ui.checkbox(&mut s.character.flip, "miroir").changed();
                });
                ui.end_row();
                ui.label("Position x / y");
                ui.horizontal(|ui| {
                    c |= ui
                        .add(
                            egui::DragValue::new(&mut s.character.x)
                                .range(0.0..=1.0)
                                .speed(0.01),
                        )
                        .changed();
                    c |= ui
                        .add(
                            egui::DragValue::new(&mut s.character.y)
                                .range(0.0..=1.0)
                                .speed(0.01),
                        )
                        .changed();
                    c |= ui
                        .add(
                            egui::DragValue::new(&mut s.character.scale)
                                .range(0.5..=1.6)
                                .speed(0.01)
                                .prefix("× "),
                        )
                        .changed();
                });
                ui.end_row();
            });
        ui.separator();
        title(ui, "Accessoires", 15.0);
        let mut remove = None;
        for (j, p) in s.props.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                c |= combo(
                    ui,
                    &format!("prop{j}"),
                    &mut p.kind,
                    PropType::ALL,
                    PropType::name,
                );
                c |= ui
                    .add(egui::DragValue::new(&mut p.x).range(0.0..=1.0).speed(0.01))
                    .changed();
                c |= ui
                    .add(egui::DragValue::new(&mut p.y).range(0.0..=1.0).speed(0.01))
                    .changed();
                c |= ui
                    .add(
                        egui::DragValue::new(&mut p.scale)
                            .range(0.2..=3.0)
                            .speed(0.01)
                            .prefix("× "),
                    )
                    .changed();
                if ui.small_button("×").clicked() {
                    remove = Some(j);
                }
            });
            if matches!(
                p.kind,
                PropType::SpeechBubble
                    | PropType::ThoughtBubble
                    | PropType::NewsCard
                    | PropType::TitleCard
            ) {
                let mut t = p.text.clone().unwrap_or_default();
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut t)
                            .char_limit(80)
                            .hint_text("Texte de l'accessoire"),
                    )
                    .changed()
                {
                    p.text = (!t.is_empty()).then_some(t);
                    c = true;
                }
            }
        }
        if let Some(j) = remove {
            s.props.remove(j);
            // Animation targets are indices: drop the removed prop's and shift the following ones.
            s.animations.retain(|a| a.target() != Some(Target::Prop(j)));
            for a in &mut s.animations {
                if let Some(Target::Prop(k)) = a.target() {
                    if k > j {
                        a.target = format!("prop:{}", k - 1);
                    }
                }
            }
            c = true;
        }
        if s.props.len() < 3 && ui.button("+ Ajouter un accessoire").clicked() {
            s.props.push(Prop {
                kind: PropType::Lightbulb,
                x: 0.78,
                y: 0.32,
                scale: 1.0,
                rotation_deg: None,
                text: None,
                color: None,
            });
            c = true;
        }
        ui.separator();
        title(ui, "Mouvements", 15.0);
        let mut remove = None;
        for (j, a) in s.animations.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.label(format!(
                    "{} → {} ({:.0} %–{:.0} %)",
                    a.kind.name(),
                    a.target,
                    a.start * 100.0,
                    a.end * 100.0
                ));
                if ui.small_button("×").clicked() {
                    remove = Some(j);
                }
            });
        }
        if let Some(j) = remove {
            s.animations.remove(j);
            c = true;
        }
        ui.separator();
        title(ui, "Demander au réalisateur", 15.0);
        ui.label(
            RichText::new("Claude Opus modifie seulement cette scène (appel payant).")
                .small()
                .color(TEXT2),
        );
        ui.add(
            egui::TextEdit::multiline(&mut self.demand)
                .desired_rows(2)
                .desired_width(f32::INFINITY)
                .hint_text("Ex. : plus drôle, il montre l'écran du doigt, décor sombre"),
        );
        let key_ok =
            secrets::key_source(KeyKind::Anthropic) != KeySource::Missing && self.busy.is_none();
        ui.horizontal(|ui| {
            if primary(ui, key_ok && !self.demand.trim().is_empty(), "Envoyer").clicked() {
                let d = std::mem::take(&mut self.demand);
                self.ask_director(i, d, ctx);
            }
            if ui.add_enabled(key_ok, egui::Button::new("Régénérer cette scène")).clicked() {
                self.ask_director(i, "Propose une nouvelle version de cette scène, sur la même idée, avec une mise en scène différente.".into(), ctx);
            }
        });
        if let Some(pos) = self.project.undo.iter().rposition(|(k, _)| *k == i) {
            if ui
                .button("Annuler la modification du réalisateur")
                .clicked()
            {
                let (_, old) = self.project.undo.remove(pos);
                sb.scenes[i] = old;
                c = true;
            }
        }
        c
    }

    fn generation_screen(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.columns(3, |cols| {
            let ui = &mut cols[0];
            ui.heading("Génération");
            for (step, state) in &self.steps {
                let (icon, color) = match state {
                    StepState::Waiting => ("⏳", TEXT2),
                    StepState::Running => ("●", CYAN),
                    StepState::Done => ("✓", OK),
                    StepState::Failed => ("✗", ERR),
                };
                ui.label(RichText::new(format!("{icon}  {}", step.label())).color(color));
            }
            let (done, total) = self.frames;
            if total > 0 {
                ui.add(
                    egui::ProgressBar::new(done as f32 / total as f32)
                        .text(format!("images {done} / {total}"))
                        .fill(BLUE),
                );
            }
            ui.add_space(8.0);
            if self.busy.is_some() {
                if ui.button("Annuler").clicked() {
                    self.cancel.store(true, Ordering::Relaxed);
                }
            } else if self.steps.iter().any(|s| s.1 == StepState::Failed) {
                if primary(ui, true, "Reprendre (les voix déjà générées sont en cache)").clicked()
                {
                    self.start_generation(ctx);
                }
            } else if self.last_output.is_some() && primary(ui, true, "Voir l'aperçu").clicked() {
                self.screen = Screen::Preview;
            }

            let ui = &mut cols[1];
            title(ui, "Image en cours", 16.0);
            if let Some(t) = &self.live {
                let size = t.size_vec2();
                let scale = (ui.available_width() / size.x).min(560.0 / size.y);
                ui.add(
                    egui::Image::new(t)
                        .fit_to_exact_size(size * scale)
                        .corner_radius(8),
                );
            }

            let ui = &mut cols[2];
            title(ui, "Journal", 16.0);
            egui::ScrollArea::vertical()
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    for l in &self.log {
                        ui.label(
                            RichText::new(l)
                                .monospace()
                                .size(12.0)
                                .color(if l.starts_with("Échec") { ERR } else { TEXT2 }),
                        );
                    }
                });
        });
    }

    fn preview_screen(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let Some(out) = &self.last_output else {
            ui.label("Aucune vidéo pour l'instant.");
            return;
        };
        let (mp4, srt, probe) = (out.mp4.clone(), out.srt.clone(), out.probe.clone());
        ui.columns(2, |cols| {
            let ui = &mut cols[0];
            ui.heading("Aperçu de la vidéo");
            if self.preview.is_none() {
                self.preview = self.snapshot(ctx, &mp4);
            }
            if let Some(t) = &self.preview {
                let size = t.size_vec2();
                let scale = (ui.available_width() / size.x).min(620.0 / size.y);
                ui.add(egui::Image::new(t).fit_to_exact_size(size * scale).corner_radius(8));
            }
            let r = ui.add(egui::Slider::new(&mut self.preview_t, 0.0..=probe.duration.max(0.1)).suffix(" s").text("position"));
            if r.drag_stopped() || (r.changed() && !r.dragged()) {
                self.preview = self.snapshot(ctx, &mp4);
            }
            ui.label(RichText::new("Image extraite du MP4 final. Pour la lecture avec le son, ouvrez la vidéo dans le lecteur du système.").small().color(TEXT2));

            let ui = &mut cols[1];
            card(ui, |ui| {
                title(ui, "Fiche vidéo", 16.0);
                ui.label(format!("Fichier : {}", mp4.file_name().unwrap_or_default().to_string_lossy())).on_hover_text(mp4.display().to_string());
                ui.label(format!("Durée : {:.1} s · {}×{} · {} + {}", probe.duration, probe.width, probe.height, probe.video_codec, probe.audio_codec));
                if let Ok(m) = std::fs::metadata(&mp4) {
                    ui.label(format!("Taille : {:.1} Mo", m.len() as f64 / 1_048_576.0));
                }
                if let Some(sb) = &self.project.storyboard {
                    ui.label(format!("Scènes : {}", sb.scenes.len()));
                }
                ui.label(format!("Voix : {}", if self.voice_test { "test hors ligne".to_owned() } else { format!("ElevenLabs {}", self.cfg.elevenlabs.voice_id) }));
                ui.label(format!(
                    "Consommation du projet : Claude {} jetons en entrée / {} en sortie · ElevenLabs {} caractères",
                    self.project.claude_input_tokens, self.project.claude_output_tokens, self.project.elevenlabs_chars
                ));
                ui.label(format!("Sous-titres : {}", srt.file_name().unwrap_or_default().to_string_lossy())).on_hover_text(srt.display().to_string());
            });
            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                if primary(ui, true, "Ouvrir dans le lecteur du système").clicked() {
                    open_path(&mp4);
                }
                if ui.button("Ouvrir le dossier").clicked() {
                    open_path(mp4.parent().unwrap_or(std::path::Path::new(".")));
                }
                if ui.button("Enregistrer cette image comme couverture").clicked() {
                    let cover = mp4.with_extension("cover.png");
                    match Ff::locate(&self.cfg.paths).and_then(|ff| ff.snapshot(&mp4, self.preview_t, &cover)) {
                        Ok(()) => self.status = format!("Couverture : {}", cover.display()),
                        Err(e) => self.error = Some(e.to_string()),
                    }
                }
                if ui.button("Modifier le storyboard").clicked() {
                    self.screen = Screen::Storyboard;
                }
            });
            ui.label(RichText::new("L'application n'envoie rien : publiez vous-même le MP4 et le fichier .srt.").color(TEXT2));
        });
    }

    fn snapshot(&mut self, ctx: &egui::Context, mp4: &std::path::Path) -> Option<TextureHandle> {
        let png = std::env::temp_dir().join("tobin-studio-preview.png");
        let ff = Ff::locate(&self.cfg.paths).ok()?;
        ff.snapshot(
            mp4,
            self.preview_t
                .min(self.last_output.as_ref()?.probe.duration - 0.05)
                .max(0.0),
            &png,
        )
        .ok()?;
        let pixmap = resvg::tiny_skia::Pixmap::load_png(&png).ok()?;
        let (w, h) = (pixmap.width(), pixmap.height());
        let rgba: Vec<u8> = pixmap
            .pixels()
            .iter()
            .flat_map(|p| {
                let c = p.demultiply();
                [c.red(), c.green(), c.blue(), c.alpha()]
            })
            .collect();
        Some(texture(ctx, "preview", w, h, &rgba))
    }

    fn settings_screen(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.heading("Réglages");
            ui.columns(2, |cols| {
                let ui = &mut cols[0];
                card(ui, |ui| {
                    title(ui, "Clés API", 16.0);
                    ui.label(RichText::new("Stockées dans le trousseau du système, ou lues dans ANTHROPIC_API_KEY / ELEVENLABS_API_KEY (prioritaires). Jamais affichées ni écrites sur disque.").small().color(TEXT2));
                    for (k, kind) in [KeyKind::Anthropic, KeyKind::ElevenLabs].into_iter().enumerate() {
                        ui.add_space(6.0);
                        let src = match secrets::key_source(kind) {
                            KeySource::Env => "variable d'environnement",
                            KeySource::Keyring => "trousseau",
                            KeySource::Missing => "absente",
                        };
                        ui.label(format!("{} — source : {src}", kind.label()));
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut self.key_input[k]).password(true).hint_text("Coller la clé").desired_width(260.0));
                            if ui.button("Enregistrer dans le trousseau").clicked() && !self.key_input[k].trim().is_empty() {
                                match secrets::save_key(kind, &self.key_input[k]) {
                                    Ok(()) => self.status = format!("Clé {} enregistrée.", kind.label()),
                                    Err(e) => self.error = Some(e.to_string()),
                                }
                                self.key_input[k].clear();
                            }
                            if ui.button("Supprimer").clicked() {
                                if let Err(e) = secrets::delete_key(kind) {
                                    self.error = Some(e.to_string());
                                }
                            }
                        });
                    }
                });
                ui.add_space(10.0);
                card(ui, |ui| {
                    title(ui, "Claude", 16.0);
                    ui.horizontal(|ui| {
                        ui.label("Identifiant du modèle Opus");
                        ui.text_edit_singleline(&mut self.cfg.claude.model);
                    });
                    if !self.cfg.claude.model.contains("opus") {
                        ui.label(RichText::new("⚠ Ce studio est prévu pour Claude Opus uniquement.").color(WARN));
                    }
                    ui.horizontal(|ui| {
                        ui.label("Effort");
                        egui::ComboBox::from_id_salt("effort").selected_text(&self.cfg.claude.effort).show_ui(ui, |ui| {
                            for e in ["low", "medium", "high", "xhigh", "max"] {
                                ui.selectable_value(&mut self.cfg.claude.effort, e.to_owned(), e);
                            }
                        });
                    });
                    ui.label(RichText::new("Aucun repli automatique vers un autre modèle : en cas de refus ou d'erreur, l'application l'affiche.").small().color(TEXT2));
                });
                ui.add_space(10.0);
                card(ui, |ui| {
                    title(ui, "Voix ElevenLabs", 16.0);
                    ui.checkbox(&mut self.voice_test, "Voix de test hors ligne (aucun appel ElevenLabs)");
                    ui.horizontal(|ui| {
                        ui.label("voice_id");
                        ui.text_edit_singleline(&mut self.cfg.elevenlabs.voice_id);
                    });
                    ui.label(RichText::new("Identifiant d'une voix existante et autorisée sur votre compte. L'application ne crée ni ne clone de voix.").small().color(TEXT2));
                    let can = secrets::key_source(KeyKind::ElevenLabs) != KeySource::Missing && self.busy.is_none();
                    if ui.add_enabled(can, egui::Button::new("Lister mes voix (gratuit)")).clicked() {
                        match secrets::get_key(KeyKind::ElevenLabs).and_then(|k| ElevenLabs::new(&self.cfg.elevenlabs, k)) {
                            Ok(el) => self.spawn("Lecture des voix ElevenLabs…", ctx, move |tx, _| { let _ = tx.send(Msg::Voices(el.list_voices())); }),
                            Err(e) => self.fail(e),
                        }
                    }
                    for (id, name) in self.voices.clone() {
                        if ui.selectable_label(self.cfg.elevenlabs.voice_id == id, format!("{name} ({id})")).clicked() {
                            self.cfg.elevenlabs.voice_id = id;
                            self.voice_test = false;
                        }
                    }
                    ui.horizontal(|ui| {
                        ui.label("Modèle");
                        ui.text_edit_singleline(&mut self.cfg.elevenlabs.model_id);
                    });
                    ui.add_space(6.0);
                    title(ui, "Prononciations", 14.0);
                    let mut remove = None;
                    for (k, v) in &self.cfg.pronunciations {
                        ui.horizontal(|ui| {
                            ui.label(format!("« {k} » → « {v} »"));
                            if ui.small_button("×").clicked() {
                                remove = Some(k.clone());
                            }
                        });
                    }
                    if let Some(k) = remove {
                        self.cfg.pronunciations.remove(&k);
                    }
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.new_pron.0).hint_text("mot").desired_width(100.0));
                        ui.add(egui::TextEdit::singleline(&mut self.new_pron.1).hint_text("prononcé").desired_width(140.0));
                        if ui.button("Ajouter").clicked() && !self.new_pron.0.is_empty() {
                            let (k, v) = std::mem::take(&mut self.new_pron);
                            self.cfg.pronunciations.insert(k, v);
                        }
                    });
                });

                let ui = &mut cols[1];
                card(ui, |ui| {
                    title(ui, "Vidéo et chemins", 16.0);
                    ui.checkbox(&mut self.cfg.video.subtitles_burned_in, "Sous-titres incrustés (le .srt est toujours exporté)");
                    ui.checkbox(&mut self.cfg.video.loudnorm, "Normaliser le volume (loudnorm)");
                    ui.horizontal(|ui| {
                        ui.label("ffmpeg");
                        ui.add(egui::TextEdit::singleline(&mut self.cfg.paths.ffmpeg).hint_text("vide = PATH"));
                    });
                    ui.horizontal(|ui| {
                        ui.label("ffprobe");
                        ui.add(egui::TextEdit::singleline(&mut self.cfg.paths.ffprobe).hint_text("vide = PATH"));
                    });
                    ui.label(RichText::new(format!("Projets et cache : {}", self.data_dir.display())).small().color(TEXT2));
                    if let Some(p) = Config::path() {
                        ui.label(RichText::new(format!("Configuration : {}", p.display())).small().color(TEXT2));
                    }
                });
                ui.add_space(10.0);
                if primary(ui, true, "Enregistrer les réglages").clicked() {
                    match self.cfg.save() {
                        Ok(()) => {
                            self.ffmpeg_ok = Ff::locate(&self.cfg.paths).is_ok();
                            self.status = "Réglages enregistrés.".into();
                        }
                        Err(e) => self.error = Some(e.to_string()),
                    }
                }
                ui.add_space(10.0);
                card(ui, |ui| {
                    title(ui, "Personnage (poses et expressions)", 16.0);
                    if self.sheet.is_none() {
                        let svg = studio_render::rig::sheet_svg();
                        if let Ok(rgba) = raster::render(&svg, 770, 600) {
                            self.sheet = Some(texture(ctx, "sheet", 770, 600, &rgba));
                        }
                    }
                    if let Some(t) = &self.sheet {
                        let w = ui.available_width();
                        ui.add(egui::Image::new(t).fit_to_exact_size(Vec2::new(w, w * 600.0 / 770.0)));
                    }
                });
            });
        });
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        while let Ok(msg) = self.rx.try_recv() {
            self.handle(msg, ctx);
        }
        if self.busy.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
        egui::SidePanel::left("nav")
            .exact_width(220.0)
            .resizable(false)
            .frame(egui::Frame::default().fill(NIGHT2).inner_margin(12.0))
            .show(ctx, |ui| self.sidebar(ui));
        egui::TopBottomPanel::top("top")
            .exact_height(56.0)
            .frame(
                egui::Frame::default()
                    .fill(NIGHT)
                    .inner_margin(egui::Margin::symmetric(16, 8)),
            )
            .show(ctx, |ui| self.top_bar(ui));
        egui::TopBottomPanel::bottom("status")
            .exact_height(32.0)
            .frame(
                egui::Frame::default()
                    .fill(NIGHT2)
                    .inner_margin(egui::Margin::symmetric(16, 4)),
            )
            .show(ctx, |ui| self.status_bar(ui));
        egui::CentralPanel::default()
            .frame(egui::Frame::default().fill(NIGHT).inner_margin(18.0))
            .show(ctx, |ui| {
                self.error_banner(ui);
                match self.screen {
                    Screen::Subject => self.subject_screen(ui, ctx),
                    Screen::Storyboard => self.storyboard_screen(ui, ctx),
                    Screen::Generation => self.generation_screen(ui, ctx),
                    Screen::Preview => self.preview_screen(ui, ctx),
                    Screen::Settings => self.settings_screen(ui, ctx),
                }
            });
    }
}
