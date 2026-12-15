//! Desktop interface (eframe/egui), in French. Heavy work runs on background threads.
use eframe::egui::{self, Color32, CornerRadius, RichText, Stroke, TextureHandle, Vec2};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use studio_core::claude::{find_cli, Claude, Usage, VideoRequest};
use studio_core::config::{Config, Connection};
use studio_core::elevenlabs::ElevenLabs;
use studio_core::model::*;
use studio_core::project::Project;
use studio_core::secrets::{self, KeyKind, KeySource};
use studio_core::voice::{demo, Voice};
use studio_core::{validate, Result, StudioError};
use studio_render::ffmpeg::Ff;
use studio_render::pipeline::{self, Event, Output, Step};
use studio_render::raster;
use studio_render::rig::Marks;
use studio_render::scene::{logo_document, Composition};

const NIGHT: Color32 = Color32::from_rgb(0x03, 0x07, 0x16);
const NIGHT2: Color32 = Color32::from_rgb(0x07, 0x10, 0x33);
const BORDER: Color32 = Color32::from_rgb(0x1B, 0x2A, 0x66);
const TEXT: Color32 = Color32::from_rgb(0xE6, 0xEA, 0xF5);
const MUTED: Color32 = Color32::from_rgb(0x71, 0x80, 0x96);
const INPUT: Color32 = Color32::from_rgb(0x04, 0x0B, 0x24);
const HOVER: Color32 = Color32::from_rgb(0x0D, 0x1A, 0x4D);
const TEXT2: Color32 = Color32::from_rgb(0xA9, 0xB4, 0xD0);
const OK: Color32 = Color32::from_rgb(0x3C, 0x8C, 0x52);
const WARN: Color32 = Color32::from_rgb(0xE8, 0xA3, 0x3D);
const ERR: Color32 = Color32::from_rgb(0xE5, 0x48, 0x4D);

// Brand colours of the interface (Réglages → Marque); Tobin IA blues by default.
static PRIMARY: AtomicU32 = AtomicU32::new(0x0040FF);
static ACCENT: AtomicU32 = AtomicU32::new(0x00D4FF);

fn rgb32(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

fn blue() -> Color32 {
    rgb32(PRIMARY.load(Ordering::Relaxed))
}

fn cyan() -> Color32 {
    rgb32(ACCENT.load(Ordering::Relaxed))
}

fn light_blue() -> Color32 {
    match PRIMARY.load(Ordering::Relaxed) {
        0x0040FF => rgb32(0x7A9CFF),
        _ => blue().lerp_to_gamma(Color32::WHITE, 0.48),
    }
}

fn dark_blue() -> Color32 {
    match PRIMARY.load(Ordering::Relaxed) {
        0x0040FF => rgb32(0x001E9E),
        _ => blue().lerp_to_gamma(Color32::BLACK, 0.4),
    }
}

fn set_theme_colours(m: &Marks) {
    let v = |hex: &str| {
        studio_core::config::rgb(hex)
            .map(|c| (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32)
    };
    PRIMARY.store(v(&m.primary).unwrap_or(0x0040FF), Ordering::Relaxed);
    ACCENT.store(v(&m.accent).unwrap_or(0x00D4FF), Ordering::Relaxed);
}

/// Colour picker row (Grid) for a `#RRGGBB` setting.
fn colour_row(ui: &mut egui::Ui, label: &str, hex: &mut String) {
    ui.label(label);
    let mut c = studio_core::config::rgb(hex).unwrap_or([0, 0, 0]);
    ui.horizontal(|ui| {
        if ui.color_edit_button_srgb(&mut c).changed() {
            *hex = format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2]);
        }
        ui.label(caption(hex.as_str()));
    });
    ui.end_row();
}

fn rgba_icon(svg: &str, size: u32) -> (u32, u32, Vec<u8>) {
    (
        size,
        size,
        raster::render(svg, size, size).unwrap_or_else(|_| vec![0; (size * size * 4) as usize]),
    )
}

pub fn run() -> std::result::Result<(), String> {
    let cfg = Config::load().unwrap_or_default();
    let marks = Marks::from_brand(&cfg.brand).unwrap_or_default();
    let (w, h, rgba) = rgba_icon(&logo_document(&marks.logo_href, 128), 128);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(cfg.brand.product_name.clone())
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
        &cfg.brand.product_name,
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
    /// Character sheet pasted from ChatGPT or Gemini.
    character_sheet: String,
    logo: TextureHandle,
    sheet: Option<TextureHandle>,
    /// Cached so the OS keychain is not read on every frame.
    keys: [KeySource; 2],
    cli: Option<std::result::Result<PathBuf, String>>,
    /// Company logo and uniform text (Réglages → Marque).
    marks: Marks,
}

fn texture(ctx: &egui::Context, name: &str, w: u32, h: u32, rgba: &[u8]) -> TextureHandle {
    ctx.load_texture(
        name,
        egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba),
        egui::TextureOptions::LINEAR,
    )
}

/// Single-line field with the same height as buttons.
fn input(text: &mut String) -> egui::TextEdit<'_> {
    egui::TextEdit::singleline(text).margin(egui::Margin::symmetric(10, 8))
}

fn title_font(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name("title".into()))
}

/// Tobin IA look (tobin-ia.com): night background, blue accents, Space Grotesk titles, Inter text.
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
    ctx.set_theme(egui::ThemePreference::Dark);
    ctx.style_mut_of(egui::Theme::Dark, |s| {
        let v = &mut s.visuals;
        v.panel_fill = NIGHT;
        v.window_fill = NIGHT2;
        v.extreme_bg_color = INPUT;
        v.faint_bg_color = NIGHT2;
        v.selection.bg_fill = blue();
        v.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
        v.hyperlink_color = light_blue();
        v.slider_trailing_fill = true;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT);
        v.widgets.inactive.weak_bg_fill = NIGHT2;
        v.widgets.inactive.bg_fill = BORDER; // slider rails, checkbox and radio backgrounds
        v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
        v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
        v.widgets.hovered.weak_bg_fill = HOVER;
        v.widgets.hovered.bg_fill = HOVER;
        v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
        v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, light_blue());
        v.widgets.active.weak_bg_fill = dark_blue();
        v.widgets.active.bg_fill = dark_blue();
        v.widgets.open.weak_bg_fill = HOVER;
        for w in [
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.noninteractive,
            &mut v.widgets.open,
        ] {
            w.corner_radius = CornerRadius::same(10);
            w.expansion = 0.0;
        }
        v.window_corner_radius = CornerRadius::same(16);
        s.spacing.item_spacing = Vec2::new(10.0, 10.0);
        s.spacing.button_padding = Vec2::new(16.0, 8.0);
        s.spacing.interact_size = Vec2::new(40.0, 34.0);
        s.spacing.slider_width = 220.0;
        s.text_styles
            .insert(egui::TextStyle::Body, egui::FontId::proportional(15.0));
        s.text_styles
            .insert(egui::TextStyle::Button, egui::FontId::proportional(15.0));
        s.text_styles
            .insert(egui::TextStyle::Small, egui::FontId::proportional(13.0));
        s.text_styles
            .insert(egui::TextStyle::Monospace, egui::FontId::monospace(13.0));
        s.text_styles
            .insert(egui::TextStyle::Heading, title_font(28.0));
    });
}

fn title(ui: &mut egui::Ui, text: &str, size: f32) {
    ui.label(
        RichText::new(text)
            .font(title_font(size))
            .color(Color32::WHITE),
    );
}

fn caption(text: impl Into<String>) -> RichText {
    RichText::new(text).size(13.0).color(TEXT2)
}

/// Page title and one-line explanation, identical on every screen.
fn page_header(ui: &mut egui::Ui, heading: &str, subtitle: &str) {
    title(ui, heading, 28.0);
    ui.label(RichText::new(subtitle).color(TEXT2));
    ui.add_space(14.0);
}

fn primary(ui: &mut egui::Ui, enabled: bool, text: &str) -> egui::Response {
    ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(text).color(Color32::WHITE).strong())
            .fill(blue())
            .stroke(Stroke::NONE)
            .min_size(Vec2::new(0.0, 40.0)),
    )
}

fn primary_wide(ui: &mut egui::Ui, enabled: bool, text: &str) -> egui::Response {
    let w = ui.available_width();
    ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(text).color(Color32::WHITE).strong())
            .fill(blue())
            .stroke(Stroke::NONE)
            .min_size(Vec2::new(w, 44.0)),
    )
}

fn secondary_wide(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let w = ui.available_width();
    ui.add(egui::Button::new(text).min_size(Vec2::new(w, 40.0)))
}

fn card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::default()
        .fill(NIGHT2)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(CornerRadius::same(16))
        .inner_margin(20.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// Card with a section title.
fn section<R>(ui: &mut egui::Ui, heading: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let r = card(ui, |ui| {
        title(ui, heading, 17.0);
        ui.add_space(4.0);
        add(ui)
    });
    ui.add_space(14.0);
    r
}

fn chip(ui: &mut egui::Ui, text: &str, color: Color32) {
    egui::Frame::default()
        .fill(color.gamma_multiply(0.22))
        .stroke(Stroke::new(1.0_f32, color.gamma_multiply(0.6)))
        .corner_radius(CornerRadius::same(255))
        .inner_margin(egui::Margin::symmetric(10, 3))
        .show(ui, |ui| {
            ui.add(egui::Label::new(RichText::new(text).size(12.5).color(Color32::WHITE)).extend());
        });
}

/// Label / value row inside an `egui::Grid`.
fn kv(ui: &mut egui::Ui, key: &str, value: impl Into<String>) {
    ui.label(caption(key));
    ui.label(value.into());
    ui.end_row();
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
        let (cfg, mut error) = match Config::load() {
            Ok(c) => (c, None),
            Err(e) => (Config::default(), Some(e.to_string())),
        };
        let (tx, rx) = channel();
        let marks = Marks::from_brand(&cfg.brand).unwrap_or_else(|e| {
            error = Some(e.to_string());
            Marks::default()
        });
        set_theme_colours(&marks);
        style(&cc.egui_ctx);
        let (w, h, rgba) = rgba_icon(&logo_document(&marks.logo_href, 96), 96);
        let ffmpeg_ok = Ff::locate(&cfg.paths).is_ok();
        let voice_test = cfg.elevenlabs.voice_id.is_empty();
        let mut app = Self {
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
            character_sheet: String::new(),
            logo: texture(&cc.egui_ctx, "logo", w, h, &rgba),
            sheet: None,
            keys: [KeySource::Missing; 2],
            cli: None,
            marks,
        };
        app.refresh_status();
        app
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
        Claude::from_config(&self.cfg)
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
            marks: self.marks.clone(),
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
        let Some(sb) = self.project.storyboard.clone() else {
            return;
        };
        let claude = match self.claude() {
            Ok(c) => c,
            Err(e) => return self.fail(e),
        };
        self.spawn("Claude modifie la scène…", ctx, move |tx, _| {
            let _ = tx.send(Msg::Scene(i, claude.modify_scene(&sb, i, &demand)));
        });
    }

    // ---------- screens ----------

    fn refresh_status(&mut self) {
        self.keys = [
            secrets::key_source(KeyKind::Anthropic),
            secrets::key_source(KeyKind::ElevenLabs),
        ];
        let c = &self.cfg.claude;
        self.cli = match c.connection {
            Connection::ClaudeCode => {
                Some(find_cli(&c.cli_path, "claude").map_err(|e| e.to_string()))
            }
            Connection::Codex => Some(find_cli(&c.codex_path, "codex").map_err(|e| e.to_string())),
            Connection::Api => None,
        };
        self.ffmpeg_ok = Ff::locate(&self.cfg.paths).is_ok();
    }

    /// Claude can be called (API key present, or the `claude` command found).
    fn claude_ready(&self) -> bool {
        match self.cfg.claude.connection {
            Connection::Api => self.keys[0] != KeySource::Missing,
            Connection::ClaudeCode | Connection::Codex => matches!(self.cli, Some(Ok(_))),
        }
    }

    /// Name shown to the user for the AI connection.
    fn ai_name(&self) -> &'static str {
        match self.cfg.claude.connection {
            Connection::Api => "Claude API",
            Connection::ClaudeCode => "Claude Code",
            Connection::Codex => "Codex",
        }
    }

    /// Reloads the company logo and uniform text after the brand settings changed.
    fn apply_brand(&mut self, ctx: &egui::Context) {
        match Marks::from_brand(&self.cfg.brand) {
            Ok(m) => self.marks = m,
            Err(e) => self.error = Some(e.to_string()),
        }
        set_theme_colours(&self.marks);
        style(ctx);
        let (w, h, rgba) = rgba_icon(&logo_document(&self.marks.logo_href, 96), 96);
        self.logo = texture(ctx, "logo", w, h, &rgba);
        self.thumbs.clear();
        self.sheet = None;
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(
            self.cfg.brand.product_name.clone(),
        ));
    }

    fn claude_hint(&self) -> &'static str {
        match self.cfg.claude.connection {
            Connection::Api => "Clé API Claude absente : Réglages → Connexion à l'IA.",
            Connection::ClaudeCode => {
                "Commande « claude » introuvable : Réglages → Connexion à l'IA."
            }
            Connection::Codex => "Commande « codex » introuvable : Réglages → Connexion à l'IA.",
        }
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.add(egui::Image::new(&self.logo).fit_to_exact_size(Vec2::splat(38.0)));
            ui.vertical(|ui| {
                ui.add_space(1.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(&self.cfg.brand.company_name)
                            .font(title_font(18.0))
                            .color(Color32::WHITE),
                    )
                    .truncate(),
                );
                ui.label(caption("Studio vidéo"));
            });
        });
        ui.add_space(30.0);
        ui.label(RichText::new("ÉTAPES").size(11.5).color(MUTED));
        ui.add_space(2.0);
        let has_sb = self.project.storyboard.is_some();
        let items = [
            (
                Screen::Subject,
                "Sujet",
                true,
                !self.project.subject.is_empty(),
            ),
            (Screen::Storyboard, "Storyboard", has_sb, has_sb),
            (
                Screen::Generation,
                "Génération",
                !self.steps.is_empty(),
                self.last_output.is_some(),
            ),
            (
                Screen::Preview,
                "Aperçu et export",
                self.last_output.is_some(),
                false,
            ),
        ];
        for (n, (screen, label, enabled, done)) in items.into_iter().enumerate() {
            self.nav(ui, screen, Some(n + 1), label, enabled, done);
        }
        ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
            ui.add_space(4.0);
            ui.label(
                RichText::new(format!("Version {}", env!("CARGO_PKG_VERSION")))
                    .size(12.0)
                    .color(MUTED),
            );
            self.nav(ui, Screen::Settings, None, "Réglages", true, false);
        });
    }

    fn nav(
        &mut self,
        ui: &mut egui::Ui,
        screen: Screen,
        number: Option<usize>,
        label: &str,
        enabled: bool,
        done: bool,
    ) {
        let active = self.screen == screen;
        let sense = if enabled {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        };
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 42.0), sense);
        let p = ui.painter();
        if active {
            p.rect_filled(rect, 10.0, blue().gamma_multiply(0.22));
            p.rect_filled(
                egui::Rect::from_min_size(rect.min, Vec2::new(3.0, rect.height())),
                2.0,
                blue(),
            );
        } else if resp.hovered() && enabled {
            p.rect_filled(rect, 10.0, Color32::from_white_alpha(8));
        }
        let c = egui::pos2(rect.min.x + 26.0, rect.center().y);
        let (fill, mark) = match (number, done) {
            (None, _) => (Color32::TRANSPARENT, "⚙".to_owned()),
            (Some(_), true) if !active => (OK, "✓".to_owned()),
            (Some(n), _) => (
                if active { blue() } else { Color32::TRANSPARENT },
                n.to_string(),
            ),
        };
        p.circle(
            c,
            12.0,
            fill,
            Stroke::new(
                1.0_f32,
                if active || done {
                    Color32::TRANSPARENT
                } else {
                    BORDER
                },
            ),
        );
        let text_color = if active {
            Color32::WHITE
        } else if enabled {
            TEXT2
        } else {
            MUTED
        };
        p.text(
            c,
            egui::Align2::CENTER_CENTER,
            mark,
            egui::FontId::proportional(13.0),
            text_color,
        );
        p.text(
            egui::pos2(rect.min.x + 50.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            egui::FontId::proportional(15.0),
            text_color,
        );
        if resp.clicked() {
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
            ui.vertical(|ui| {
                ui.label(RichText::new("PROJET").size(11.0).color(MUTED));
                ui.add(
                    egui::Label::new(
                        RichText::new(name)
                            .font(title_font(18.0))
                            .color(Color32::WHITE),
                    )
                    .truncate(),
                );
            });
            ui.add_space(8.0);
            chip(ui, self.export_format.name(), blue());
            let (state, color) = match (
                &self.busy,
                &self.error,
                &self.project.storyboard,
                &self.last_output,
            ) {
                (Some(_), _, _, _) => ("En cours", cyan()),
                (_, Some(_), _, _) => ("Erreur", ERR),
                (_, _, _, Some(_)) => ("Vidéo prête", OK),
                (_, _, Some(_), _) => ("Storyboard prêt", light_blue()),
                _ => ("Brouillon", MUTED),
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
            let dot = |ui: &mut egui::Ui, ok: bool, text: &str| {
                ui.label(
                    RichText::new(text)
                        .size(13.0)
                        .color(if ok { TEXT2 } else { MUTED }),
                );
                ui.label(
                    RichText::new("●")
                        .size(10.0)
                        .color(if ok { OK } else { ERR }),
                );
            };
            let voice = if self.voice_test {
                "Voix de test"
            } else {
                "ElevenLabs"
            };
            dot(
                ui,
                self.voice_test || self.keys[1] != KeySource::Missing,
                voice,
            );
            ui.add_space(8.0);
            dot(ui, self.claude_ready(), self.ai_name());
            ui.add_space(8.0);
            dot(ui, self.ffmpeg_ok, "FFmpeg");
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                if let Some(b) = &self.busy {
                    ui.spinner();
                    ui.label(RichText::new(b).size(13.0).color(cyan()));
                } else {
                    ui.add(
                        egui::Label::new(RichText::new(&self.status).size(13.0).color(TEXT2))
                            .truncate(),
                    );
                }
            });
        });
    }

    fn error_banner(&mut self, ui: &mut egui::Ui) {
        let Some(e) = self.error.clone() else { return };
        egui::Frame::default()
            .fill(ERR.gamma_multiply(0.18))
            .stroke(Stroke::new(1.0_f32, ERR))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(egui::Margin::symmetric(16, 12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new("⚠").color(ERR).size(18.0));
                    ui.add(egui::Label::new(RichText::new(e).color(Color32::WHITE)).wrap());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Fermer").clicked() {
                            self.error = None;
                        }
                    });
                });
            });
        ui.add_space(14.0);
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
        page_header(ui, "Nouvelle vidéo", "Décrivez le sujet : Claude Opus écrit le scénario et le storyboard, vous relisez tout avant l'export.");
        let right_w = 380.0;
        let left_w = (ui.available_width() - right_w - 20.0).max(380.0);
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(left_w);
                    section(ui, "Sujet de la vidéo", |ui| {
                        ui.label(caption("Une ou deux phrases suffisent : de quoi parle la vidéo, pour qui, avec quel message."));
                        let r = ui.add(
                            egui::TextEdit::multiline(&mut self.project.subject)
                                .desired_rows(8)
                                .desired_width(f32::INFINITY)
                                .margin(egui::Margin::same(12))
                                .hint_text("Ex. : expliquez en 45 secondes pourquoi un collaborateur IA ne doit rien envoyer sans validation humaine."),
                        );
                        if r.lost_focus() {
                            self.save();
                        }
                        let chars = self.project.subject.chars().count();
                        ui.label(caption(format!("{chars} caractères")));
                    });
                    section(ui, "Documents de référence (facultatif)", |ui| {
                        ui.label(caption("Fichiers texte (.txt, .md) transmis à Claude comme données : glissez-les sur la fenêtre ou indiquez leur chemin."));
                        ui.horizontal(|ui| {
                            ui.add(input(&mut self.doc_path).hint_text("Chemin du fichier").desired_width((ui.available_width() - 110.0).max(120.0)));
                            if ui.button("Ajouter").clicked() {
                                let p = PathBuf::from(self.doc_path.trim());
                                self.add_document(&p);
                            }
                        });
                        let mut remove = None;
                        for (i, (name, text)) in self.project.documents.iter().enumerate() {
                            ui.horizontal(|ui| {
                                ui.label(format!("📄 {name}"));
                                ui.label(caption(format!("{} caractères", text.chars().count())));
                                if ui.small_button("Retirer").clicked() {
                                    remove = Some(i);
                                }
                            });
                        }
                        if let Some(i) = remove {
                            self.project.documents.remove(i);
                            self.save();
                        }
                    });
                    let projects = Project::list(&self.data_dir);
                    if !projects.is_empty() {
                        section(ui, "Projets récents", |ui| {
                            for p in projects.into_iter().take(8) {
                                let name = p.storyboard.as_ref().map(|s| s.title.clone()).unwrap_or_else(|| p.subject.chars().take(70).collect());
                                let name = if name.is_empty() { "Sans titre".to_owned() } else { name };
                                let format = p.storyboard.as_ref().map(|s| s.format).or(p.format).unwrap_or(Format::Vertical);
                                ui.horizontal(|ui| {
                                    if ui.link(name).clicked() {
                                        self.export_format = format;
                                        self.screen = if p.storyboard.is_some() { Screen::Storyboard } else { Screen::Subject };
                                        self.project = p.clone();
                                        self.last_output = None;
                                        self.selected = None;
                                    }
                                    ui.label(caption(format.name()));
                                });
                            }
                        });
                    }
                });
                ui.add_space(20.0);
                ui.vertical(|ui| {
                    ui.set_width(right_w);
                    section(ui, "Format", |ui| {
                        ui.horizontal(|ui| {
                            for (f, label, sub, size) in [
                                (Format::Vertical, "Vertical 9:16", "Shorts, Reels, TikTok", Vec2::new(30.0, 52.0)),
                                (Format::Horizontal, "Horizontal 16:9", "YouTube, site web", Vec2::new(56.0, 32.0)),
                            ] {
                                let selected = self.project.format == Some(f);
                                let fr = egui::Frame::default()
                                    .fill(if selected { blue().gamma_multiply(0.22) } else { NIGHT })
                                    .stroke(Stroke::new(if selected { 2.0_f32 } else { 1.0 }, if selected { blue() } else { BORDER }))
                                    .corner_radius(CornerRadius::same(12))
                                    .inner_margin(12.0);
                                let r = fr.show(ui, |ui| {
                                    ui.set_width(138.0);
                                    ui.vertical_centered(|ui| {
                                        let (rect, _) = ui.allocate_exact_size(Vec2::new(80.0, 58.0), egui::Sense::hover());
                                        let color = if selected { Color32::WHITE } else { light_blue() };
                                        ui.painter().rect_stroke(egui::Rect::from_center_size(rect.center(), size), 5.0, Stroke::new(2.0_f32, color), egui::StrokeKind::Inside);
                                        ui.label(RichText::new(label).strong().color(Color32::WHITE));
                                        ui.label(caption(sub));
                                    });
                                });
                                if r.response.interact(egui::Sense::click()).clicked() {
                                    self.project.format = Some(f);
                                    self.project.target_duration_s = if f == Format::Vertical { 45 } else { 120 };
                                    self.export_format = f;
                                }
                            }
                        });
                    });
                    section(ui, "Durée cible", |ui| {
                        ui.add(egui::Slider::new(&mut self.project.target_duration_s, 20..=180).suffix(" s"));
                        ui.label(caption(format!("Environ {} caractères de narration.", self.project.target_duration_s * 14)));
                    });
                    section(ui, "Génération", |ui| {
                        egui::Grid::new("gen_info").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                            let model = match self.cfg.claude.connection {
                                Connection::Codex if self.cfg.claude.codex_model.is_empty() => "modèle par défaut de Codex".to_owned(),
                                Connection::Codex => self.cfg.claude.codex_model.clone(),
                                _ => self.cfg.claude.model.clone(),
                            };
                            kv(ui, "Scénario", format!("{} ({model})", self.ai_name()));
                            kv(ui, "Voix", if self.voice_test { "Voix de test hors ligne".to_owned() } else { "ElevenLabs".to_owned() });
                        });
                        ui.add_space(6.0);
                        let ready = self.claude_ready();
                        let can = ready && !self.project.subject.trim().is_empty() && self.busy.is_none();
                        let hint = if ready { "Saisissez d'abord un sujet." } else { self.claude_hint() };
                        if primary_wide(ui, can, "Générer le storyboard").on_disabled_hover_text(hint).clicked() {
                            self.generate_storyboard(ctx);
                        }
                        if self.busy.is_some() && secondary_wide(ui, "Annuler la demande").clicked() {
                            self.busy = None;
                            self.status = "Demande abandonnée (la réponse sera ignorée).".into();
                            let (tx, rx) = channel();
                            self.tx = tx;
                            self.rx = rx;
                        }
                        let cost = match self.cfg.claude.connection {
                            Connection::Api => "Appel facturé sur la clé API (1 requête, 2 corrections au plus).",
                            Connection::ClaudeCode => "Utilise la connexion de Claude Code (abonnement ou compte configuré).",
                            Connection::Codex => "Utilise la connexion de Codex (abonnement ChatGPT ou compte configuré).",
                        };
                        ui.label(caption(cost));
                    });
                    section(ui, "Démo gratuite", |ui| {
                        ui.label(caption("Storyboard et voix de test fournis : aucun appel, aucune clé."));
                        if secondary_wide(ui, "Charger la démo hors ligne").clicked() {
                            self.project = Project::new();
                            self.project.subject = "Démo : rien ne part sans votre validation.".into();
                            self.project.storyboard = Some(demo::storyboard());
                            self.project.target_duration_s = 18;
                            self.voice_test = true;
                            self.export_format = Format::Vertical;
                            self.save();
                            self.screen = Screen::Storyboard;
                        }
                    });
                });
            });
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
        let mut comp = Composition::estimate(sb.clone(), self.export_format);
        comp.marks = self.marks.clone();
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
        let mut comp = Composition::estimate(sb.clone(), self.export_format);
        comp.marks = self.marks.clone();
        ui.label(RichText::new("STORYBOARD").size(11.5).color(MUTED));
        changed |= ui
            .add(
                input(&mut sb.title)
                    .font(title_font(26.0))
                    .frame(false)
                    .desired_width(ui.available_width().min(760.0)),
            )
            .on_hover_text("Cliquez pour renommer")
            .changed();
        ui.label(RichText::new(&sb.summary).color(TEXT2));
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            chip(ui, &format!("{} scènes", sb.scenes.len()), light_blue());
            chip(ui, &format!("≈ {:.0} s", comp.duration()), light_blue());
            if let Some(target) = sb.target_duration_s {
                chip(ui, &format!("cible {target:.0} s"), MUTED);
                if comp.duration() > target * 1.15 {
                    chip(ui, "durée > cible + 15 %", WARN);
                }
            }
        });
        ui.add_space(10.0);
        let errors = validate::check_storyboard(&sb).err().unwrap_or_default();
        if !errors.is_empty() {
            egui::Frame::default()
                .fill(ERR.gamma_multiply(0.15))
                .stroke(Stroke::new(1.0_f32, ERR))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(12.0)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    for e in &errors {
                        ui.label(RichText::new(format!("✗ {e}")).color(Color32::WHITE));
                    }
                });
            ui.add_space(10.0);
        }

        egui::TopBottomPanel::bottom("sb_footer").frame(egui::Frame::default().fill(NIGHT2).stroke(Stroke::new(1.0_f32, BORDER)).corner_radius(CornerRadius::same(14)).inner_margin(egui::Margin::symmetric(16, 12))).show_inside(ui, |ui| {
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

        if let Some(i) = self.selected.filter(|&i| i < sb.scenes.len()) {
            egui::SidePanel::right("edit")
                .exact_width(400.0)
                .frame(
                    egui::Frame::default()
                        .fill(NIGHT2)
                        .stroke(Stroke::new(1.0_f32, BORDER))
                        .corner_radius(CornerRadius::same(16))
                        .inner_margin(18.0),
                )
                .show_inside(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .show(ui, |ui| changed |= self.scene_editor(ui, ctx, &mut sb, i));
                });
        }

        let mut budget = 2;
        let mut action: Option<(usize, &str)> = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.with_layout(
                egui::Layout::left_to_right(egui::Align::Min).with_main_wrap(true),
                |ui| {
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
                                        if selected { blue() } else { BORDER },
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
                                            chip(ui, &format!("{}", i + 1), blue());
                                            chip(
                                                ui,
                                                &format!("{dur:.1} s").replace('.', ","),
                                                TEXT2,
                                            );
                                            chip(ui, s.purpose.name(), light_blue());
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
                                            if ui
                                                .small_button("↑")
                                                .on_hover_text("Monter")
                                                .clicked()
                                            {
                                                action = Some((i, "up"));
                                            }
                                            if ui
                                                .small_button("↓")
                                                .on_hover_text("Descendre")
                                                .clicked()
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
                                            if ui
                                                .small_button("🗑")
                                                .on_hover_text("Supprimer")
                                                .clicked()
                                            {
                                                action = Some((i, "del"));
                                            }
                                        });
                                    });
                            },
                        );
                    }
                },
            );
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
            .add(input(&mut ost).char_limit(60).desired_width(f32::INFINITY))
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
                        input(&mut t)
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
        let key_ok = self.claude_ready() && self.busy.is_none();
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
        page_header(ui, "Génération", "Voix, calage, rendu des images et assemblage. Les voix déjà générées restent en cache.");
        let left_w = 340.0;
        let mid_w = 380.0;
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(left_w);
                section(ui, "Étapes", |ui| {
                    for (step, state) in &self.steps {
                        let (icon, color) = match state {
                            StepState::Waiting => ("○", MUTED),
                            StepState::Running => ("●", cyan()),
                            StepState::Done => ("✓", OK),
                            StepState::Failed => ("✗", ERR),
                        };
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(icon).color(color).strong());
                            ui.label(RichText::new(step.label()).color(
                                if *state == StepState::Waiting {
                                    TEXT2
                                } else {
                                    Color32::WHITE
                                },
                            ));
                        });
                    }
                    let (done, total) = self.frames;
                    if total > 0 {
                        ui.add_space(6.0);
                        ui.add(
                            egui::ProgressBar::new(done as f32 / total as f32)
                                .text(format!("Images {done} / {total}"))
                                .fill(blue())
                                .corner_radius(CornerRadius::same(8)),
                        );
                    }
                    ui.add_space(8.0);
                    if self.busy.is_some() {
                        if secondary_wide(ui, "Annuler").clicked() {
                            self.cancel.store(true, Ordering::Relaxed);
                        }
                    } else if self.steps.iter().any(|s| s.1 == StepState::Failed) {
                        if primary_wide(ui, true, "Reprendre").clicked() {
                            self.start_generation(ctx);
                        }
                    } else if self.last_output.is_some()
                        && primary_wide(ui, true, "Voir l'aperçu").clicked()
                    {
                        self.screen = Screen::Preview;
                    }
                });
            });
            ui.add_space(16.0);
            ui.vertical(|ui| {
                ui.set_width(mid_w);
                section(ui, "Image en cours", |ui| match &self.live {
                    Some(t) => {
                        let size = t.size_vec2();
                        let scale = (ui.available_width() / size.x).min(520.0 / size.y);
                        ui.add(
                            egui::Image::new(t)
                                .fit_to_exact_size(size * scale)
                                .corner_radius(10),
                        );
                    }
                    None => {
                        ui.label(caption("L'aperçu apparaît dès les premières images."));
                    }
                });
            });
            ui.add_space(16.0);
            ui.vertical(|ui| {
                section(ui, "Journal", |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(520.0)
                        .stick_to_bottom(true)
                        .show(ui, |ui| {
                            for l in &self.log {
                                ui.label(
                                    RichText::new(l)
                                        .monospace()
                                        .color(if l.starts_with("Échec") { ERR } else { TEXT2 }),
                                );
                            }
                        });
                });
            });
        });
    }

    fn preview_screen(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let Some(out) = &self.last_output else {
            page_header(ui, "Aperçu et export", "Aucune vidéo pour l'instant.");
            return;
        };
        let (mp4, srt, probe) = (out.mp4.clone(), out.srt.clone(), out.probe.clone());
        page_header(ui, "Aperçu et export", "La vidéo est prête. L'application n'envoie rien : publiez vous-même le MP4 et le fichier .srt.");
        egui::ScrollArea::vertical().show(ui, |ui| {
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(440.0);
                section(ui, "Vidéo", |ui| {
                    if self.preview.is_none() {
                        self.preview = self.snapshot(ctx, &mp4);
                    }
                    if let Some(t) = &self.preview {
                        let size = t.size_vec2();
                        let scale = (ui.available_width() / size.x).min(560.0 / size.y);
                        ui.vertical_centered(|ui| {
                            ui.add(egui::Image::new(t).fit_to_exact_size(size * scale).corner_radius(10));
                        });
                    }
                    let r = ui.add(egui::Slider::new(&mut self.preview_t, 0.0..=probe.duration.max(0.1)).suffix(" s").text("position"));
                    if r.drag_stopped() || (r.changed() && !r.dragged()) {
                        self.preview = self.snapshot(ctx, &mp4);
                    }
                    ui.label(caption("Image extraite du MP4 final. Pour le son, ouvrez la vidéo dans le lecteur du système."));
                });
            });
            ui.add_space(20.0);
            ui.vertical(|ui| {
                section(ui, "Fiche vidéo", |ui| {
                    egui::Grid::new("fiche").num_columns(2).spacing([18.0, 8.0]).show(ui, |ui| {
                        kv(ui, "Fichier", mp4.file_name().unwrap_or_default().to_string_lossy());
                        kv(ui, "Durée", format!("{:.1} s", probe.duration).replace('.', ","));
                        kv(ui, "Image", format!("{} × {}", probe.width, probe.height));
                        kv(ui, "Codecs", format!("{} + {}", probe.video_codec, probe.audio_codec));
                        if let Ok(m) = std::fs::metadata(&mp4) {
                            kv(ui, "Taille", format!("{:.1} Mo", m.len() as f64 / 1_048_576.0).replace('.', ","));
                        }
                        if let Some(sb) = &self.project.storyboard {
                            kv(ui, "Scènes", sb.scenes.len().to_string());
                        }
                        kv(ui, "Voix", if self.voice_test { "test hors ligne".to_owned() } else { format!("ElevenLabs ({})", self.cfg.elevenlabs.voice_id) });
                        kv(ui, "Claude", format!("{} jetons en entrée, {} en sortie", self.project.claude_input_tokens, self.project.claude_output_tokens));
                        kv(ui, "ElevenLabs", format!("{} caractères", self.project.elevenlabs_chars));
                        kv(ui, "Sous-titres", srt.file_name().unwrap_or_default().to_string_lossy());
                    });
                });
                section(ui, "Actions", |ui| {
                    if primary_wide(ui, true, "Ouvrir dans le lecteur du système").clicked() {
                        open_path(&mp4);
                    }
                    if secondary_wide(ui, "Ouvrir le dossier").clicked() {
                        open_path(mp4.parent().unwrap_or(std::path::Path::new(".")));
                    }
                    if secondary_wide(ui, "Enregistrer cette image comme couverture").clicked() {
                        let cover = mp4.with_extension("cover.png");
                        match Ff::locate(&self.cfg.paths).and_then(|ff| ff.snapshot(&mp4, self.preview_t, &cover)) {
                            Ok(()) => self.status = format!("Couverture : {}", cover.display()),
                            Err(e) => self.error = Some(e.to_string()),
                        }
                    }
                    if secondary_wide(ui, "Modifier le storyboard").clicked() {
                        self.screen = Screen::Storyboard;
                    }
                });
            });
        });
        });
    }

    fn snapshot(&mut self, ctx: &egui::Context, mp4: &std::path::Path) -> Option<TextureHandle> {
        // In the user's own data folder, not the shared temp directory (another user could plant a link there).
        let dir = self.data_dir.join("cache");
        std::fs::create_dir_all(&dir).ok()?;
        let png = dir.join("apercu.png");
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

    fn key_row(&mut self, ui: &mut egui::Ui, k: usize, kind: KeyKind) {
        let (src, color) = match self.keys[k] {
            KeySource::Env => ("variable d'environnement", OK),
            KeySource::Keyring => ("trousseau du système", OK),
            KeySource::Missing => ("absente", ERR),
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new(kind.label()).strong());
            ui.label(RichText::new("●").size(10.0).color(color));
            ui.label(caption(format!("Clé : {src}")));
        });
        ui.horizontal(|ui| {
            ui.add(
                input(&mut self.key_input[k])
                    .password(true)
                    .hint_text("Coller la clé")
                    .desired_width(280.0),
            );
            if ui.button("Enregistrer").clicked() && !self.key_input[k].trim().is_empty() {
                match secrets::save_key(kind, &self.key_input[k]) {
                    Ok(()) => self.status = format!("Clé {} enregistrée.", kind.label()),
                    Err(e) => self.error = Some(e.to_string()),
                }
                self.key_input[k].clear();
                self.refresh_status();
            }
            if ui.button("Supprimer").clicked() {
                if let Err(e) = secrets::delete_key(kind) {
                    self.error = Some(e.to_string());
                }
                self.refresh_status();
            }
        });
    }

    fn settings_screen(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let dropped_svg = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .find(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg")))
        });
        if let Some(p) = dropped_svg {
            self.cfg.brand.logo_svg = p.display().to_string();
        }
        ui.horizontal(|ui| {
            ui.vertical(|ui| page_header(ui, "Réglages", "Les clés restent dans le trousseau du système ; elles ne sont jamais affichées ni écrites dans un fichier."));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                if primary(ui, true, "Enregistrer les réglages").clicked() {
                    match self.cfg.save() {
                        Ok(()) => self.status = "Réglages enregistrés.".into(),
                        Err(e) => self.error = Some(e.to_string()),
                    }
                    self.refresh_status();
                    self.apply_brand(ctx);
                }
            });
        });
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.set_max_width(880.0);
            section(ui, "Marque et entreprise", |ui| {
                ui.label(caption("Tout ce qui identifie l'entreprise : nom, logo, texte sur la tenue du personnage, faits autorisés pour l'IA et prompt système. Laisser un texte vide reprend la version d'origine."));
                egui::Grid::new("brand_grid").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                    ui.label("Nom de l'entreprise");
                    ui.add(input(&mut self.cfg.brand.company_name).desired_width(360.0));
                    ui.end_row();
                    ui.label("Nom du logiciel");
                    ui.add(input(&mut self.cfg.brand.product_name).desired_width(360.0));
                    ui.end_row();
                    ui.label("Texte sur la tenue");
                    ui.add(input(&mut self.cfg.brand.uniform_text).char_limit(24).desired_width(360.0));
                    ui.end_row();
                    ui.label("Logo (fichier SVG)");
                    ui.horizontal(|ui| {
                        ui.add(input(&mut self.cfg.brand.logo_svg).hint_text("vide = logo d'origine").desired_width(300.0));
                        ui.add(egui::Image::new(&self.logo).fit_to_exact_size(Vec2::splat(34.0)));
                    });
                    ui.end_row();
                });
                ui.label(caption("Glissez un fichier .svg sur la fenêtre pour le choisir comme logo. Logo, texte et couleurs s'appliquent à l'enregistrement."));
                ui.add_space(6.0);
                ui.label(RichText::new("Couleurs et tenue").strong());
                egui::Grid::new("colours_grid").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                    let b = &mut self.cfg.brand;
                    colour_row(ui, "Couleur principale (boutons, pastilles, décors)", &mut b.color_primary);
                    colour_row(ui, "Couleur d'accent (mot en cours des sous-titres)", &mut b.color_accent);
                    colour_row(ui, "Veste du personnage", &mut b.uniform_jacket);
                    colour_row(ui, "Bandes et poignets", &mut b.uniform_trim);
                    colour_row(ui, "Pantalon", &mut b.uniform_pants);
                    colour_row(ui, "Chaussures", &mut b.uniform_shoes);
                });
                if ui.small_button("Rétablir les couleurs Tobin IA").clicked() {
                    let d = studio_core::config::Brand::default();
                    let b = &mut self.cfg.brand;
                    (b.color_primary, b.color_accent) = (d.color_primary, d.color_accent);
                    (b.uniform_jacket, b.uniform_trim, b.uniform_pants, b.uniform_shoes) = (d.uniform_jacket, d.uniform_trim, d.uniform_pants, d.uniform_shoes);
                }
                let defaults = [
                    ("Faits autorisés pour l'IA", "facts", studio_core::BRAND_FACTS),
                    ("Prompt système (envoyé à chaque appel)", "system", studio_core::claude::SYSTEM_PROMPT),
                ];
                for (label, which, default) in defaults {
                    ui.add_space(6.0);
                    ui.label(RichText::new(label).strong());
                    let field = if which == "facts" { &mut self.cfg.brand.facts } else { &mut self.cfg.brand.system_prompt };
                    ui.horizontal(|ui| {
                        if field.is_empty() {
                            ui.label(caption("Version d'origine utilisée."));
                            if ui.small_button("Personnaliser").clicked() {
                                *field = default.to_owned();
                            }
                        } else if ui.small_button("Rétablir la version d'origine").clicked() {
                            field.clear();
                        }
                    });
                    if !field.is_empty() {
                        ui.add(egui::TextEdit::multiline(field).desired_rows(8).desired_width(f32::INFINITY).margin(egui::Margin::same(10)));
                    }
                }
            });
            section(ui, "Connexion à l'IA", |ui| {
                let before = self.cfg.claude.connection;
                ui.radio_value(&mut self.cfg.claude.connection, Connection::Api, "Clé API Anthropic (Claude, facturée à l'usage)");
                ui.radio_value(&mut self.cfg.claude.connection, Connection::ClaudeCode, "Claude Code : commande « claude » et sa connexion (par exemple un abonnement Claude)");
                ui.radio_value(&mut self.cfg.claude.connection, Connection::Codex, "Codex : commande « codex » et sa connexion (par exemple un abonnement ChatGPT)");
                if self.cfg.claude.connection != before {
                    self.refresh_status();
                }
                ui.add_space(6.0);
                let (cmd, path) = match self.cfg.claude.connection {
                    Connection::Api => {
                        self.key_row(ui, 0, KeyKind::Anthropic);
                        ("", None)
                    }
                    Connection::ClaudeCode => ("claude", Some(&mut self.cfg.claude.cli_path)),
                    Connection::Codex => ("codex", Some(&mut self.cfg.claude.codex_path)),
                };
                if let Some(path) = path {
                    let mut detect = false;
                    ui.horizontal(|ui| {
                        ui.label(format!("Chemin de « {cmd} »"));
                        ui.add(input(path).hint_text("vide = détection automatique").desired_width(320.0));
                        detect = ui.button("Détecter").clicked();
                    });
                    if detect {
                        self.refresh_status();
                    }
                    match &self.cli {
                        Some(Ok(p)) => ui.label(RichText::new(format!("✓ Commande trouvée : {}", p.display())).color(OK)),
                        Some(Err(e)) => ui.label(RichText::new(e).color(ERR)),
                        None => ui.label(""),
                    };
                    let login = if cmd == "codex" { "codex login" } else { "claude" };
                    ui.label(caption(format!("Installez l'outil, puis lancez « {login} » une fois dans un terminal pour vous connecter. L'application lui transmet le prompt système, les faits de l'entreprise et le sujet, puis valide le JSON comme avec l'API.")));
                }
                ui.add_space(6.0);
                egui::Grid::new("claude_grid").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                    if self.cfg.claude.connection == Connection::Codex {
                        ui.label("Modèle Codex");
                        ui.add(input(&mut self.cfg.claude.codex_model).hint_text("vide = modèle par défaut de Codex"));
                    } else {
                        ui.label("Modèle Claude");
                        ui.add(input(&mut self.cfg.claude.model));
                    }
                    ui.end_row();
                    if self.cfg.claude.connection == Connection::Api {
                        ui.label("Effort");
                        egui::ComboBox::from_id_salt("effort").selected_text(&self.cfg.claude.effort).show_ui(ui, |ui| {
                            for e in ["low", "medium", "high", "xhigh", "max"] {
                                ui.selectable_value(&mut self.cfg.claude.effort, e.to_owned(), e);
                            }
                        });
                        ui.end_row();
                    }
                });
                ui.label(caption("Aucun repli automatique vers un autre modèle : en cas de refus ou d'erreur, l'application l'affiche."));
            });
            section(ui, "Voix ElevenLabs", |ui| {
                ui.checkbox(&mut self.voice_test, "Voix de test hors ligne (aucun appel ElevenLabs)");
                self.key_row(ui, 1, KeyKind::ElevenLabs);
                egui::Grid::new("voice_grid").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                    ui.label("Identifiant de voix");
                    ui.add(input(&mut self.cfg.elevenlabs.voice_id));
                    ui.end_row();
                    ui.label("Modèle");
                    ui.add(input(&mut self.cfg.elevenlabs.model_id));
                    ui.end_row();
                });
                ui.label(caption("Une voix existante et autorisée sur votre compte. L'application ne crée ni ne clone aucune voix."));
                let can = self.keys[1] != KeySource::Missing && self.busy.is_none();
                if ui.add_enabled(can, egui::Button::new("Lister mes voix (gratuit)")).clicked() {
                    match secrets::get_key(KeyKind::ElevenLabs).and_then(|k| ElevenLabs::new(&self.cfg.elevenlabs, k)) {
                        Ok(el) => self.spawn("Lecture des voix ElevenLabs…", ctx, move |tx, _| {
                            let _ = tx.send(Msg::Voices(el.list_voices()));
                        }),
                        Err(e) => self.fail(e),
                    }
                }
                for (id, name) in self.voices.clone() {
                    if ui.selectable_label(self.cfg.elevenlabs.voice_id == id, format!("{name}  ·  {id}")).clicked() {
                        self.cfg.elevenlabs.voice_id = id;
                        self.voice_test = false;
                    }
                }
                ui.add_space(6.0);
                ui.label(RichText::new("Prononciations").strong());
                let mut remove = None;
                for (k, v) in &self.cfg.pronunciations {
                    ui.horizontal(|ui| {
                        ui.label(format!("« {k} » se dit « {v} »"));
                        if ui.small_button("Retirer").clicked() {
                            remove = Some(k.clone());
                        }
                    });
                }
                if let Some(k) = remove {
                    self.cfg.pronunciations.remove(&k);
                }
                ui.horizontal(|ui| {
                    ui.add(input(&mut self.new_pron.0).hint_text("mot écrit").desired_width(140.0));
                    ui.add(input(&mut self.new_pron.1).hint_text("se prononce").desired_width(180.0));
                    if ui.button("Ajouter").clicked() && !self.new_pron.0.is_empty() {
                        let (k, v) = std::mem::take(&mut self.new_pron);
                        self.cfg.pronunciations.insert(k, v);
                    }
                });
            });
            section(ui, "Vidéo et dossiers", |ui| {
                ui.checkbox(&mut self.cfg.video.subtitles_burned_in, "Sous-titres incrustés dans l'image (le .srt est toujours exporté)");
                ui.checkbox(&mut self.cfg.video.loudnorm, "Normaliser le volume");
                egui::Grid::new("paths_grid").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                    ui.label("FFmpeg");
                    ui.add(input(&mut self.cfg.paths.ffmpeg).hint_text("vide = version incluse ou PATH").desired_width(360.0));
                    ui.end_row();
                    ui.label("FFprobe");
                    ui.add(input(&mut self.cfg.paths.ffprobe).hint_text("vide = version incluse ou PATH").desired_width(360.0));
                    ui.end_row();
                    kv(ui, "Projets et cache", self.data_dir.display().to_string());
                    if let Some(p) = Config::path() {
                        kv(ui, "Configuration", p.display().to_string());
                    }
                });
            });
            section(ui, "Personnage ou mascotte", |ui| {
                ui.label(caption("Créez votre propre personnage : copiez le prompt, collez-le dans ChatGPT ou Gemini, répondez à ses questions sur l'entreprise et la mascotte, puis collez ici la fiche JSON qu'il vous donne. Le personnage reste animé (poses, expressions, lèvres)."));
                ui.horizontal(|ui| {
                    if primary(ui, true, "Copier le prompt pour ChatGPT ou Gemini").clicked() {
                        ctx.copy_text(studio_core::CHARACTER_PROMPT.to_owned());
                        self.status = "Prompt copié : collez-le dans ChatGPT ou Gemini.".into();
                    }
                    if ui.button("Rétablir le personnage Tobin IA").clicked() {
                        self.cfg.brand.character = Default::default();
                        let d = studio_core::config::Brand::default();
                        let b = &mut self.cfg.brand;
                        (b.uniform_jacket, b.uniform_trim, b.uniform_pants, b.uniform_shoes) = (d.uniform_jacket, d.uniform_trim, d.uniform_pants, d.uniform_shoes);
                        self.apply_brand(ctx);
                    }
                });
                egui::CollapsingHeader::new("Voir le prompt").show(ui, |ui| {
                    ui.label(RichText::new(studio_core::CHARACTER_PROMPT).monospace().color(TEXT2));
                });
                ui.add(
                    egui::TextEdit::multiline(&mut self.character_sheet)
                        .desired_rows(6)
                        .desired_width(f32::INFINITY)
                        .margin(egui::Margin::same(10))
                        .hint_text("Collez ici la fiche JSON donnée par ChatGPT ou Gemini"),
                );
                let can = !self.character_sheet.trim().is_empty();
                if ui.add_enabled(can, egui::Button::new("Appliquer la fiche")).clicked() {
                    match studio_core::config::CharacterSheet::parse(&self.character_sheet) {
                        Ok(sheet) => {
                            sheet.apply(&mut self.cfg.brand);
                            self.apply_brand(ctx);
                            self.character_sheet.clear();
                            self.status = "Personnage appliqué : vérifiez l'aperçu, puis « Enregistrer les réglages ».".into();
                        }
                        Err(e) => self.error = Some(format!("Fiche du personnage refusée : {e}")),
                    }
                }
                ui.add_space(6.0);
                if self.sheet.is_none() {
                    if let Ok(rgba) = raster::render(&studio_render::rig::sheet_svg(&self.marks), 770, 600) {
                        self.sheet = Some(texture(ctx, "sheet", 770, 600, &rgba));
                    }
                }
                if let Some(t) = &self.sheet {
                    let w = ui.available_width().min(770.0);
                    ui.add(egui::Image::new(t).fit_to_exact_size(Vec2::new(w, w * 600.0 / 770.0)).corner_radius(10));
                }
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
            .exact_width(240.0)
            .resizable(false)
            .frame(
                egui::Frame::default()
                    .fill(NIGHT2)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .inner_margin(egui::Margin::symmetric(14, 18)),
            )
            .show(ctx, |ui| self.sidebar(ui));
        egui::TopBottomPanel::top("top")
            .exact_height(68.0)
            .frame(
                egui::Frame::default()
                    .fill(NIGHT)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .inner_margin(egui::Margin::symmetric(28, 10)),
            )
            .show(ctx, |ui| self.top_bar(ui));
        egui::TopBottomPanel::bottom("status")
            .exact_height(34.0)
            .frame(
                egui::Frame::default()
                    .fill(NIGHT2)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .inner_margin(egui::Margin::symmetric(20, 6)),
            )
            .show(ctx, |ui| self.status_bar(ui));
        egui::CentralPanel::default()
            .frame(
                egui::Frame::default()
                    .fill(NIGHT)
                    .inner_margin(egui::Margin::symmetric(28, 22)),
            )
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
