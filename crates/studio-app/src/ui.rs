//! Desktop interface (eframe/egui), in French. Heavy work runs on background threads.
mod assistant;
mod design;
mod guide;
mod home;
mod labels;
mod mic;
mod mistral;
mod stats;
mod wan;
use design::{tabs, tool_title, Icon, MINT, VIOLET};
use eframe::egui::{self, Color32, CornerRadius, RichText, Stroke, TextureHandle, Vec2};
use guide::Guide;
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

// Light, white-first palette: the brand colour is kept for accents only.
const NIGHT: Color32 = Color32::from_rgb(0xF5, 0xF6, 0xF8); // canvas
const NIGHT2: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF); // cards, sidebar, header
const BORDER: Color32 = Color32::from_rgb(0xE4, 0xE7, 0xEC);
const TEXT: Color32 = Color32::from_rgb(0x10, 0x18, 0x28);
const MUTED: Color32 = Color32::from_rgb(0x8A, 0x93, 0xA3);
const INPUT: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
const HOVER: Color32 = Color32::from_rgb(0xF2, 0xF4, 0xF7);
const TEXT2: Color32 = Color32::from_rgb(0x47, 0x54, 0x67);
const OK: Color32 = Color32::from_rgb(0x07, 0x94, 0x55);
const WARN: Color32 = Color32::from_rgb(0xB5, 0x47, 0x08);
const ERR: Color32 = Color32::from_rgb(0xD9, 0x2D, 0x20);

// Brand colours of the interface (Réglages → Marque); Tobin IA blues by default.
static PRIMARY: AtomicU32 = AtomicU32::new(0x0040FF);
static ACCENT: AtomicU32 = AtomicU32::new(0x00D4FF);

fn rgb32(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

fn blue() -> Color32 {
    match PRIMARY.load(Ordering::Relaxed) {
        0x0040FF => rgb32(0x2F5BEA),
        color => rgb32(color),
    }
}

/// Accent for text, links and active items on a white background.
fn light_blue() -> Color32 {
    match PRIMARY.load(Ordering::Relaxed) {
        0x0040FF => rgb32(0x2448C8),
        _ => blue().lerp_to_gamma(Color32::BLACK, 0.18),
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
    Home,
    Subject,
    Storyboard,
    Generation,
    Preview,
    Settings,
    Guide,
    Stats,
    Assistant,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum SettingsTab {
    General,
    Wan,
    Brand,
    Character,
    Video,
    Mistral,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Narrator {
    Offline,
    Eleven,
    Local,
}

impl Narrator {
    fn load(cfg: &Config) -> Self {
        if cfg.elevenlabs.offline {
            Self::Offline
        } else if cfg.local_voice.enabled {
            Self::Local
        } else if cfg.elevenlabs.voice_id.trim().is_empty() {
            Self::Offline
        } else {
            Self::Eleven
        }
    }
}

enum Msg {
    Storyboard(Result<(Storyboard, Usage)>),
    /// Index, scene as it was when the request left, and Claude's answer.
    Scene(usize, Box<Scene>, Result<(Scene, Usage)>),
    Pipeline(Event),
    Port(u16, bool),
    Finished(Result<Output>),
    Voices(Result<Vec<(String, String)>>),
    Forecast(
        studio_core::stats::Platform,
        String,
        Result<studio_core::mistral::Forecast>,
    ),
    /// Network name and the series read from it.
    Social(&'static str, Result<Vec<studio_core::stats::Series>>),
    /// The question and the assistant's answer.
    Assistant(String, Result<String>),
    Transcript(Result<String>),
    Character(Result<(studio_core::config::CharacterSheet, Usage)>),
    Logos(Result<Vec<Vec<u8>>>),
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
    awaiting_script: bool,
    cancel: Arc<AtomicBool>,
    ffmpeg_ok: bool,
    guide: Guide,
    return_screen: Screen,
    settings_tab: SettingsTab,
    cover: Option<TextureHandle>,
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
    key_input: [String; 12],
    voices: Vec<(String, String)>,
    narrator: Narrator,
    new_pron: (String, String),
    /// Character sheet pasted from ChatGPT or Gemini.
    character_sheet: String,
    /// Free description of the mascot, sent to Claude Haiku.
    mascot_desc: String,
    /// Face photo the mascot is drawn from, and the consent of the person photographed.
    mascot_photo: String,
    photo_ok: bool,
    /// What the client wants for the logo, then the proposals saved in `<data_dir>/logos`.
    logo_desc: String,
    logo_props: Vec<(PathBuf, TextureHandle)>,
    logo: TextureHandle,
    sheet: Option<TextureHandle>,
    /// Cached so the OS keychain is not read on every frame.
    keys: [KeySource; 12],
    cli: Option<std::result::Result<PathBuf, String>>,
    /// Company logo and uniform text (Réglages → Marque).
    marks: Marks,
    // Statistics dashboard
    stats: Vec<studio_core::stats::Series>,
    stats_platform: studio_core::stats::Platform,
    stats_path: String,
    forecasts: stats::Forecasts,
    // Assistant
    brain: studio_core::assistant::Brain,
    question: String,
    audio_path: String,
    /// Live microphone capture for the assistant (dropping it stops the microphone).
    recording: Option<mic::Recording>,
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
    ctx.set_theme(egui::ThemePreference::Light);
    ctx.style_mut_of(egui::Theme::Light, |s| {
        let v = &mut s.visuals;
        v.panel_fill = NIGHT;
        v.window_fill = NIGHT2;
        v.extreme_bg_color = INPUT;
        v.faint_bg_color = NIGHT2;
        v.selection.bg_fill = blue().gamma_multiply(0.25);
        v.selection.stroke = Stroke::new(1.0_f32, TEXT);
        v.hyperlink_color = light_blue();
        v.slider_trailing_fill = true;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT);
        v.widgets.inactive.weak_bg_fill = NIGHT2;
        v.widgets.inactive.bg_fill = rgb32(0xE4E7EC); // slider rails, checkbox and radio backgrounds
        v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
        v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, rgb32(0xD0D5DD));
        v.widgets.hovered.weak_bg_fill = HOVER;
        v.widgets.hovered.bg_fill = HOVER;
        v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT);
        v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, blue());
        v.widgets.active.weak_bg_fill = rgb32(0xE8EEFD);
        v.widgets.active.bg_fill = blue();
        v.widgets.active.fg_stroke = Stroke::new(1.0_f32, TEXT);
        v.widgets.active.bg_stroke = Stroke::new(1.0_f32, blue());
        v.widgets.open.weak_bg_fill = HOVER;
        for w in [
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.noninteractive,
            &mut v.widgets.open,
        ] {
            w.corner_radius = CornerRadius::same(8);
            w.expansion = 0.0;
        }
        v.window_corner_radius = CornerRadius::same(16);
        v.window_shadow = egui::epaint::Shadow {
            offset: [0, 4],
            blur: 16,
            spread: 0,
            color: Color32::from_black_alpha(18),
        };
        v.popup_shadow = v.window_shadow;
        s.spacing.item_spacing = Vec2::new(12.0, 10.0);
        s.spacing.button_padding = Vec2::new(14.0, 8.0);
        s.spacing.interact_size = Vec2::new(40.0, 34.0);
        s.spacing.icon_width = 20.0;
        s.spacing.icon_width_inner = 12.0;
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
    ui.label(RichText::new(text).font(title_font(size)).color(TEXT));
}

fn caption(text: impl Into<String>) -> RichText {
    RichText::new(text).size(14.0).color(TEXT2)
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
            .min_size(Vec2::new(0.0, 40.0)),
    )
}

fn primary_wide(ui: &mut egui::Ui, enabled: bool, text: &str) -> egui::Response {
    let w = ui.available_width();
    ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(text).color(Color32::WHITE).strong())
            .fill(blue())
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
        title(ui, heading, 19.0);
        ui.add_space(4.0);
        add(ui)
    });
    ui.add_space(14.0);
    r
}

fn chip(ui: &mut egui::Ui, text: &str, color: Color32) {
    egui::Frame::default()
        .fill(color.gamma_multiply(0.10))
        .stroke(Stroke::new(1.0_f32, color.gamma_multiply(0.45)))
        .corner_radius(CornerRadius::same(255))
        .inner_margin(egui::Margin::symmetric(10, 3))
        .show(ui, |ui| {
            let ink = color.lerp_to_gamma(Color32::BLACK, 0.35);
            ui.add(egui::Label::new(RichText::new(text).size(12.5).color(ink)).extend());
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
        let narrator = Narrator::load(&cfg);
        let mut app = Self {
            data_dir: cfg.data_dir(),
            cfg,
            project: Project::new(),
            screen: Screen::Home,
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
            awaiting_script: false,
            cancel: Arc::new(AtomicBool::new(false)),
            ffmpeg_ok,
            guide: Guide::Overview,
            return_screen: Screen::Subject,
            settings_tab: SettingsTab::General,
            cover: None,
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
            narrator,
            new_pron: Default::default(),
            character_sheet: String::new(),
            mascot_desc: String::new(),
            mascot_photo: String::new(),
            photo_ok: false,
            logo_desc: String::new(),
            logo_props: Vec::new(),
            logo: texture(&cc.egui_ctx, "logo", w, h, &rgba),
            sheet: None,
            keys: [KeySource::Missing; 12],
            cli: None,
            marks,
            stats: Vec::new(),
            stats_platform: studio_core::stats::Platform::Instagram,
            stats_path: String::new(),
            forecasts: Default::default(),
            brain: Default::default(),
            question: String::new(),
            audio_path: String::new(),
            recording: None,
        };
        app.stats = studio_core::stats::load(&app.data_dir);
        app.brain = studio_core::assistant::Brain::load(&app.data_dir);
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
        if let Some(reason) = self.script_issue() {
            return Err(StudioError::Config(reason.into()));
        }
        Claude::from_config(&self.cfg)
    }

    fn handle(&mut self, msg: Msg, ctx: &egui::Context) {
        match msg {
            Msg::Forecast(platform, metric, r) => {
                self.busy = None;
                match r {
                    Ok(f) => {
                        self.status = format!(
                            "Prévision Timestral prête : {} · {metric}.",
                            platform.name()
                        );
                        self.forecasts.insert((platform, metric), f);
                    }
                    Err(e) => self.fail(e),
                }
            }
            Msg::Assistant(question, r) => {
                self.busy = None;
                match r {
                    Ok(answer) => {
                        self.brain.record(
                            &question,
                            &answer,
                            &studio_core::assistant::today_label(),
                        );
                        if let Err(e) = self.brain.save(&self.data_dir) {
                            self.error = Some(e.to_string());
                        }
                        self.status = "Réponse de l’assistant reçue.".into();
                    }
                    Err(e) => {
                        // Nothing is lost: the question goes back into the input field.
                        if self.question.trim().is_empty() {
                            self.question = question;
                        }
                        self.fail(e);
                    }
                }
            }
            Msg::Logos(r) => {
                self.busy = None;
                match r.and_then(|images| self.save_logos(ctx, images)) {
                    Ok(n) => {
                        self.status =
                            format!("{n} propositions de logo : choisissez celle à utiliser.")
                    }
                    Err(e) => self.fail(e),
                }
            }
            Msg::Character(r) => {
                self.busy = None;
                match r {
                    Ok((sheet, usage)) => {
                        self.project.add_usage(usage);
                        sheet.apply(&mut self.cfg.brand);
                        self.apply_brand(ctx);
                        self.status = "Mascotte créée par Claude Haiku : vérifiez l’aperçu, puis « Enregistrer les réglages ».".into();
                    }
                    Err(e) => self.fail(e),
                }
            }
            Msg::Transcript(r) => {
                self.busy = None;
                match r {
                    Ok(text) => {
                        if !self.question.trim().is_empty() {
                            self.question.push(' ');
                        }
                        self.question.push_str(&text);
                        self.audio_path.clear();
                        self.status = "Transcription Voxtral ajoutée à la question.".into();
                    }
                    Err(e) => self.fail(e),
                }
            }
            Msg::Social(source, r) => {
                self.busy = None;
                self.refresh_status();
                match r {
                    Ok(new) => self.add_stats(new, source),
                    Err(e) => self.fail(e),
                }
            }
            Msg::Port(port, open) => {
                self.busy = None;
                if open {
                    self.status = format!(
                        "Connexion locale établie sur le port {port}. Modèles non vérifiés."
                    );
                } else {
                    self.error=Some(format!("Aucune réponse sur le port {port}. Lancez le logiciel et vérifiez le port indiqué."));
                }
            }
            Msg::Storyboard(r) => {
                self.awaiting_script = false;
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
            Msg::Scene(i, original, r) => {
                self.busy = None;
                match r {
                    Ok((scene, usage)) => {
                        self.project.add_usage(usage);
                        let slot = self
                            .project
                            .storyboard
                            .as_mut()
                            .and_then(|sb| sb.scenes.get_mut(i))
                            .filter(|s| **s == *original);
                        // The scene list may have changed while Claude was answering.
                        let Some(slot) = slot else {
                            self.save();
                            self.status = format!(
                                "Réponse du réalisateur ignorée : la scène {} a été modifiée, déplacée ou supprimée pendant la demande.",
                                i + 1
                            );
                            return;
                        };
                        let old = std::mem::replace(slot, scene);
                        self.project.undo.push((i, old));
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

    fn voice(&self) -> Result<Voice> {
        if let Some(reason) = self.voice_issue() {
            return Err(StudioError::Config(reason.into()));
        }
        match self.narrator {
            Narrator::Offline => Ok(Voice::Test),
            Narrator::Local => Ok(Voice::Local(self.cfg.local_voice.clone())),
            Narrator::Eleven => Ok(Voice::ElevenLabs(ElevenLabs::new(
                &self.cfg.elevenlabs,
                secrets::get_key(KeyKind::ElevenLabs)?,
            )?)),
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
        let voice = match self.voice() {
            Ok(v) => v,
            Err(e) => return self.fail(e),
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
        let Some(original) = sb.scenes.get(i).cloned().map(Box::new) else {
            return;
        };
        self.spawn("Claude modifie la scène…", ctx, move |tx, _| {
            let _ = tx.send(Msg::Scene(
                i,
                original,
                claude.modify_scene(&sb, i, &demand),
            ));
        });
    }

    // ---------- screens ----------

    fn refresh_status(&mut self) {
        self.keys = [
            secrets::key_source(KeyKind::Anthropic),
            secrets::key_source(KeyKind::ElevenLabs),
            secrets::key_source(KeyKind::Mistral),
            secrets::key_source(KeyKind::GoogleClientSecret),
            secrets::key_source(KeyKind::YouTube),
            secrets::key_source(KeyKind::Instagram),
            secrets::key_source(KeyKind::Facebook),
            secrets::key_source(KeyKind::TikTokSecret),
            secrets::key_source(KeyKind::TikTok),
            secrets::key_source(KeyKind::X),
            secrets::key_source(KeyKind::Gemini),
            secrets::key_source(KeyKind::Xai),
        ];
        let c = &self.cfg.claude;
        self.cli = match c.connection {
            Connection::ClaudeCode => {
                Some(find_cli(&c.cli_path, "claude").map_err(|e| e.to_string()))
            }
            Connection::Api | Connection::Codex => None,
        };
        self.ffmpeg_ok = Ff::locate(&self.cfg.paths).is_ok();
    }

    fn claude_ready(&self) -> bool {
        self.script_issue().is_none()
    }

    /// Saves the logo proposals in `<data_dir>/logos` and prepares their thumbnails.
    fn save_logos(&mut self, ctx: &egui::Context, images: Vec<Vec<u8>>) -> Result<usize> {
        let dir = self.data_dir.join("logos");
        std::fs::create_dir_all(&dir)?;
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        self.logo_props.clear();
        for (i, bytes) in images.iter().enumerate() {
            let ext = match studio_core::config::image_mime(bytes) {
                Some("image/png") => "png",
                _ => "jpg",
            };
            let path = dir.join(format!("logo-{stamp}-{}.{ext}", i + 1));
            std::fs::write(&path, bytes)?;
            // Same validation and data URI as an imported logo.
            let brand = studio_core::config::Brand {
                logo_svg: path.display().to_string(),
                ..Default::default()
            };
            let (w, h, rgba) = rgba_icon(&logo_document(&brand.logo_href()?, 160), 160);
            let tex = texture(ctx, &format!("logo-prop-{i}"), w, h, &rgba);
            self.logo_props.push((path, tex));
        }
        Ok(self.logo_props.len())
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
        self.cover = None;
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(
            self.cfg.brand.product_name.clone(),
        ));
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.add_space(3.0);
            ui.add(egui::Image::new(&self.logo).fit_to_exact_size(Vec2::splat(38.0)));
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.add(
                    egui::Label::new(
                        RichText::new(&self.cfg.brand.company_name)
                            .font(title_font(20.0))
                            .color(TEXT),
                    )
                    .truncate(),
                );
                ui.label(RichText::new("Studio vidéo").size(13.0).color(TEXT2));
            });
        });
        ui.add_space(26.0);
        ui.spacing_mut().item_spacing.y = 5.0;
        self.nav(ui, Screen::Home, Icon::Home, "Accueil", true);
        ui.add_space(18.0);
        ui.horizontal(|ui| {
            ui.add_space(9.0);
            ui.label(
                RichText::new("CRÉATION")
                    .font(title_font(11.5))
                    .color(MUTED),
            );
        });
        ui.add_space(4.0);
        self.nav(ui, Screen::Subject, Icon::Edit, "Sujet", true);
        self.nav(
            ui,
            Screen::Storyboard,
            Icon::Scenes,
            "Scènes",
            self.project.storyboard.is_some() && !self.project.wan,
        );
        self.nav(
            ui,
            Screen::Generation,
            Icon::Film,
            "Génération",
            !self.steps.is_empty(),
        );
        self.nav(
            ui,
            Screen::Preview,
            Icon::Export,
            "Aperçu et export",
            self.last_output.is_some(),
        );
        ui.add_space(18.0);
        ui.horizontal(|ui| {
            ui.add_space(9.0);
            ui.label(
                RichText::new("MARKETING")
                    .font(title_font(11.5))
                    .color(MUTED),
            );
        });
        ui.add_space(4.0);
        self.nav(ui, Screen::Stats, Icon::Chart, "Statistiques", true);
        self.nav(ui, Screen::Assistant, Icon::Chat, "Assistant", true);
        ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
            self.nav(ui, Screen::Settings, Icon::Settings, "Réglages", true);
            self.nav(ui, Screen::Guide, Icon::Guide, "Guide", true);
            ui.add_space(6.0);
            ui.separator();
        });
    }

    fn nav(&mut self, ui: &mut egui::Ui, screen: Screen, icon: Icon, label: &str, enabled: bool) {
        let active = self.screen == screen;
        let sense = if enabled {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        };
        let (rect, r) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 43.0), sense);
        r.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, enabled, active, label)
        });
        let p = ui.painter();
        if active {
            p.rect_filled(rect, 9.0, blue().gamma_multiply(0.23));
        } else if r.hovered() && enabled {
            p.rect_filled(rect, 9.0, HOVER);
        }
        if r.has_focus() {
            p.rect_stroke(
                rect,
                9.0,
                Stroke::new(2.0_f32, light_blue()),
                egui::StrokeKind::Inside,
            );
        }
        let color = if active {
            light_blue()
        } else if enabled {
            TEXT
        } else {
            MUTED
        };
        icon.paint(ui, rect.left_center() + Vec2::new(22.0, 0.0), 19.0, color);
        p.text(
            rect.left_center() + Vec2::new(43.0, 0.0),
            egui::Align2::LEFT_CENTER,
            label,
            if active {
                title_font(15.0)
            } else {
                egui::FontId::proportional(14.5)
            },
            color,
        );
        if !enabled {
            Icon::Lock.paint(ui, rect.right_center() - Vec2::new(13.0, 0.0), 13.0, MUTED);
            r.on_hover_text(match screen {
                Screen::Storyboard => "Ouvrez la démo ou préparez un scénario.",
                Screen::Generation => "Lancez la création depuis vos scènes.",
                _ => "L’aperçu sera disponible une fois la vidéo créée.",
            });
        } else if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            if screen == Screen::Guide {
                self.open_guide(Guide::Overview);
            } else {
                if screen == Screen::Settings && self.screen != screen {
                    self.settings_tab = SettingsTab::General;
                }
                self.screen = screen;
            }
        }
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_centered(|ui| {
            let page = match self.screen {
                Screen::Home => "Accueil",
                Screen::Subject => "Sujet",
                Screen::Storyboard => "Scènes",
                Screen::Generation => "Génération",
                Screen::Preview => "Aperçu et export",
                Screen::Settings => "Réglages",
                Screen::Guide => "Guide de démarrage",
                Screen::Stats => "Statistiques",
                Screen::Assistant => "Assistant",
            };
            let project = self.project.storyboard.as_ref();
            let name = if self.project.wan {
                "Vidéo réaliste"
            } else {
                project.map(|s| s.title.as_str()).unwrap_or("Studio vidéo")
            };
            let max = (ui.available_width() - 540.0).clamp(95.0, 295.0);
            ui.add_sized(
                [
                    max.min(ui.fonts(|f| {
                        f.layout_no_wrap(name.into(), egui::FontId::proportional(14.0), TEXT2)
                            .size()
                            .x
                            + 2.0
                    })),
                    22.0,
                ],
                egui::Label::new(RichText::new(name).color(TEXT2).size(14.0)).truncate(),
            );
            ui.label(RichText::new("/").color(MUTED));
            ui.label(RichText::new(page).font(title_font(15.0)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.screen == Screen::Home
                    && self.project.storyboard.is_none()
                    && self.project.subject.is_empty()
                    && self.project.clip_description.is_empty()
                {
                    if ui
                        .add(egui::Button::image_and_text(
                            Icon::Guide.image(ui, 17.0, TEXT2),
                            "Guide de démarrage",
                        ))
                        .clicked()
                    {
                        self.open_guide(Guide::Overview);
                    }
                } else {
                    if ui
                        .add_enabled(
                            self.busy.is_none(),
                            egui::Button::image_and_text(
                                Icon::Plus.image(ui, 17.0, Color32::WHITE),
                                RichText::new("Nouveau projet").color(Color32::WHITE),
                            )
                            .fill(blue()),
                        )
                        .clicked()
                    {
                        self.open_project(Project::new());
                    }
                    if ui.available_width() > 188.0
                        && ui
                            .add(egui::Button::image_and_text(
                                Icon::Folder.image(ui, 17.0, TEXT2),
                                "Dossier du projet",
                            ))
                            .clicked()
                    {
                        let dir = self.project.dir(&self.data_dir);
                        let _ = std::fs::create_dir_all(&dir);
                        open_path(&dir);
                    }
                }
            });
        });
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let (label, color) = if self.ffmpeg_ok {
                ("Export disponible", OK)
            } else {
                ("Export indisponible", WARN)
            };
            ui.label(RichText::new(label).size(12.5).color(TEXT2));
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(8.0), egui::Sense::hover());
            ui.painter().circle_filled(rect.center(), 3.5, color);
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                if let Some(b) = &self.busy {
                    ui.add(egui::Spinner::new().size(14.0));
                    ui.label(RichText::new(b).size(13.0).color(light_blue()));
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
                    ui.add(egui::Label::new(RichText::new(e).color(TEXT)).wrap());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Fermer").clicked() {
                            self.error = None;
                        }
                    });
                });
            });
        ui.add_space(14.0);
    }

    fn documents(&mut self, ui: &mut egui::Ui) {
        egui::CollapsingHeader::new(format!("Documents joints ({})", self.project.documents.len()))
            .default_open(!self.project.documents.is_empty())
            .show(ui, |ui| {
                        ui.label(caption("Déposez un fichier texte (.txt ou .md) dans cette fenêtre. Claude le recevra avec votre sujet."));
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
                                ui.label(name);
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
        self.awaiting_script = true;
        self.spawn("Claude prépare vos scènes…", ctx, move |tx, _| {
            let _ = tx.send(Msg::Storyboard(claude.generate(&req)));
        });
    }

    fn thumb(
        &mut self,
        ctx: &egui::Context,
        sb: &Storyboard,
        i: usize,
        format: Format,
        budget: &mut u32,
    ) -> Option<TextureHandle> {
        let prev_pose = i
            .checked_sub(1)
            .map(|k| sb.scenes[k].character.pose.name())
            .unwrap_or("");
        let key = hash_of(
            &sb.scenes[i],
            &format!("{}{prev_pose}{}", format.name(), sb.title),
        );
        if let Some(t) = self.thumbs.get(&key) {
            return Some(t.clone());
        }
        if *budget == 0 {
            ctx.request_repaint();
            return None;
        }
        *budget -= 1;
        let mut comp = Composition::estimate(sb.clone(), format);
        comp.marks = self.marks.clone();
        let (w, h) = if format == Format::Vertical {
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
                        ui.label(RichText::new(format!("✗ {e}")).color(TEXT));
                    }
                });
            ui.add_space(10.0);
        }

        egui::TopBottomPanel::bottom("sb_footer").frame(egui::Frame::default().fill(NIGHT2).stroke(Stroke::new(1.0_f32, BORDER)).corner_radius(CornerRadius::same(14)).inner_margin(egui::Margin::symmetric(16, 12))).show_inside(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label("Format");
                combo(ui, "export_format", &mut self.export_format, Format::ALL, Format::name);
                if ui.button("Paramètres voix").clicked() { self.open_guide(Guide::Voice); }
                let can = errors.is_empty() && self.busy.is_none() && self.ffmpeg_ok && self.voice_issue().is_none();
                let label = match self.narrator {Narrator::Offline =>"Créer la vidéo hors ligne", Narrator::Local=>"Créer avec la voix locale", Narrator::Eleven=>"Créer avec ElevenLabs · payant" };
                let r = primary(ui, can, label);
                if r.clicked() {
                    self.project.storyboard = Some(sb.clone());
                    self.save();
                    self.start_generation(ctx);
                }
                if ui.button("Sauver les scènes (.json)").clicked() {
                    let path = self.project.dir(&self.data_dir).join("storyboard.json");
                    match std::fs::create_dir_all(path.parent().unwrap()).and_then(|_| std::fs::write(&path, serde_json::to_vec_pretty(&sb).unwrap())) {
                        Ok(()) => self.status = format!("Storyboard exporté : {}", path.display()),
                        Err(e) => self.error = Some(e.to_string()),
                    }
                }
            });
            if !self.ffmpeg_ok {
                ui.colored_label(WARN, "Export indisponible. Vérifiez FFmpeg dans Réglages, puis Vidéo et dossiers.");
            } else if let Some(reason) = self.voice_issue() {
                ui.colored_label(WARN, reason);
            } else if self.narrator==Narrator::Local {
                ui.label(caption("Seul le texte à lire est envoyé au serveur vocal local. Les sous-titres sont calés sur la durée du son."));
            } else if self.narrator==Narrator::Offline {
                ui.label(caption("Gratuit · les textes de la démo ont une voix enregistrée. Les nouveaux textes restent silencieux."));
            } else {
                let chars: usize = sb.scenes.iter().map(|s| s.narration.chars().count()).sum();
                ui.label(caption(format!("ElevenLabs · environ {chars} caractères. Les enregistrements déjà disponibles sont réutilisés.")));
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
                        let tex = self.thumb(ctx, &sb, i, self.export_format, &mut budget);
                        let s = &sb.scenes[i];
                        let dur = comp.timings[i].dur;
                        let selected = self.selected == Some(i);
                        ui.allocate_ui_with_layout(
                            Vec2::new(290.0, 420.0),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                egui::Frame::default()
                                    .fill(NIGHT2)
                                    .stroke(Stroke::new(
                                        if selected { 2.0_f32 } else { 1.0 },
                                        if selected { blue() } else { BORDER },
                                    ))
                                    .corner_radius(CornerRadius::same(16))
                                    .inner_margin(16.0)
                                    .show(ui, |ui| {
                                        ui.set_width(256.0);
                                        let size = if self.export_format == Format::Vertical {
                                            Vec2::new(108.0, 192.0)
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
                                            title(
                                                ui,
                                                &format!(
                                                    "{:02}   {}",
                                                    i + 1,
                                                    labels::purpose(s.purpose)
                                                ),
                                                16.0,
                                            );
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    ui.label(caption(
                                                        format!("{dur:.1} s").replace('.', ","),
                                                    ));
                                                },
                                            );
                                        });
                                        let narr: String = s.narration.chars().take(120).collect();
                                        ui.label(
                                            RichText::new(if narr.len() < s.narration.len() {
                                                format!("{narr}…")
                                            } else {
                                                narr
                                            })
                                            .color(TEXT),
                                        );
                                        ui.add(
                                            egui::Label::new(caption(format!(
                                                "{}  ·  {}  ·  {}",
                                                labels::preset(s.background.preset),
                                                labels::pose(s.character.pose),
                                                labels::expression(s.character.expression)
                                            )))
                                            .truncate(),
                                        );
                                        ui.horizontal(|ui| {
                                            if ui.button("Modifier").clicked() {
                                                action = Some((i, "edit"));
                                            }
                                            ui.menu_button("Actions", |ui| {
                                                for (name, cmd, enabled) in [
                                                    ("Monter", "up", i > 0),
                                                    ("Descendre", "down", i + 1 < sb.scenes.len()),
                                                    ("Dupliquer", "dup", sb.scenes.len() < 40),
                                                    ("Supprimer", "del", sb.scenes.len() > 3),
                                                ] {
                                                    if ui
                                                        .add_enabled(
                                                            enabled,
                                                            egui::Button::new(name),
                                                        )
                                                        .clicked()
                                                    {
                                                        action = Some((i, cmd));
                                                        ui.close_menu();
                                                    }
                                                }
                                            });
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
            title(ui, &format!("Scène {}", i + 1), 18.0);
            if ui.small_button("Fermer").clicked() {
                self.selected = None;
            }
        });
        let s = &mut sb.scenes[i];
        let narration = ui.label("Narration (texte lu par la voix)");
        c |= ui
            .add(
                egui::TextEdit::multiline(&mut s.narration)
                    .desired_rows(5)
                    .desired_width(f32::INFINITY),
            )
            .labelled_by(narration.id)
            .changed();
        let overlay = ui.label("Texte à l’écran (60 caractères maximum)");
        let mut ost = s.on_screen_text.clone().unwrap_or_default();
        if ui
            .add(input(&mut ost).char_limit(60).desired_width(f32::INFINITY))
            .labelled_by(overlay.id)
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
                        labels::preset,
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
                c |= combo(ui, "pose", &mut s.character.pose, Pose::ALL, labels::pose);
                ui.end_row();
                ui.label("Expression");
                c |= combo(
                    ui,
                    "expr",
                    &mut s.character.expression,
                    Expression::ALL,
                    labels::expression,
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
                    labels::transition,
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
            ui.horizontal_wrapped(|ui| {
                c |= combo(
                    ui,
                    &format!("prop{j}"),
                    &mut p.kind,
                    PropType::ALL,
                    labels::prop,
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
                if ui.small_button("Retirer").clicked() {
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
            ui.horizontal_wrapped(|ui| {
                ui.label(format!(
                    "{} → {} ({:.0} %–{:.0} %)",
                    labels::movement(a.kind),
                    labels::target(a.target()),
                    a.start * 100.0,
                    a.end * 100.0
                ));
                if ui.small_button("Retirer").clicked() {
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
        if !self.claude_ready()
            && ui
                .link("Configurer Claude pour cette modification")
                .clicked()
        {
            self.open_guide(Guide::Script);
        }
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
        page_header(ui, "Création de la vidéo", "Vous pouvez suivre l’avancement ici. La vidéo s’ouvrira dans l’aperçu dès qu’elle sera prête.");
        egui::ScrollArea::vertical()
            .id_salt("progress")
            .show(ui, |ui| {
                ui.columns(2, |cols| {
                    let ui = &mut cols[0];
                    section(ui, "Étapes", |ui| {
                        for (step, state) in &self.steps {
                            let (icon, color) = match state {
                                StepState::Waiting => ("○", MUTED),
                                StepState::Running => ("●", blue()),
                                StepState::Done => ("✓", OK),
                                StepState::Failed => ("✗", ERR),
                            };
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(icon).color(color).strong());
                                let label = match step {
                                    Step::Validation => "Vérifier les scènes",
                                    Step::Voice => "Préparer la voix",
                                    Step::Narration => "Synchroniser le son et le texte",
                                    Step::Frames if self.project.wan => "Créer le plan vidéo",
                                    Step::Frames => "Assembler les images",
                                    Step::Check => "Vérifier la vidéo",
                                };
                                ui.label(RichText::new(label).color(
                                    if *state == StepState::Waiting {
                                        TEXT2
                                    } else {
                                        TEXT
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
                            if self.project.wan {
                                if secondary_wide(ui,"Revenir au plan Wan").clicked(){self.screen=Screen::Subject;}
                            } else if primary_wide(ui,self.voice_issue().is_none(),match self.narrator{
                                Narrator::Offline=>"Reprendre hors ligne",
                                Narrator::Local=>"Reprendre avec la voix locale",
                                Narrator::Eleven=>"Reprendre · ElevenLabs payant",
                            }).clicked(){self.start_generation(ctx);}
                        } else if self.last_output.is_some()
                            && primary_wide(ui, true, "Voir l'aperçu").clicked()
                        {
                            self.screen = Screen::Preview;
                        }
                    });
                    ui.collapsing("Détails techniques", |ui| {
                        egui::ScrollArea::vertical()
                            .max_height(220.0)
                            .stick_to_bottom(true)
                            .show(ui, |ui| {
                                for line in &self.log {
                                    ui.label(caption(line));
                                }
                            });
                    });
                    let ui = &mut cols[1];
                    section(ui, "Image en cours", |ui| match &self.live {
                        Some(t) => {
                            let size = t.size_vec2();
                            let scale = (ui.available_width() / size.x).min(410.0 / size.y);
                            ui.add(
                                egui::Image::new(t)
                                    .fit_to_exact_size(size * scale)
                                    .corner_radius(10),
                            );
                        }
                        None => {
                            ui.label(caption(if self.project.wan {"L’aperçu apparaît à la fin du calcul. Annuler arrête l’attente dans le studio. Pour arrêter le calcul, utilisez la file de ComfyUI."}else{"L’aperçu apparaît dès les premières images."}));
                        }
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
        page_header(
            ui,
            "Aperçu et export",
            if srt.exists() {
                "Votre vidéo et ses sous-titres sont enregistrés sur cet ordinateur."
            } else {
                "Votre vidéo est enregistrée sur cet ordinateur."
            },
        );
        egui::ScrollArea::vertical().show(ui, |ui| {
        ui.columns(2, |cols| {
            let ui = &mut cols[0];
                section(ui, "Vidéo", |ui| {
                    if self.preview.is_none() {
                        self.preview = self.snapshot(ctx, &mp4);
                    }
                    if let Some(t) = &self.preview {
                        let size = t.size_vec2();
                        let scale = (ui.available_width() / size.x).min(385.0 / size.y);
                        ui.vertical_centered(|ui| {
                            ui.add(egui::Image::new(t).fit_to_exact_size(size * scale).corner_radius(10));
                        });
                    }
                    ui.spacing_mut().slider_width = (ui.available_width() - 150.0).clamp(60.0, 220.0);
                    let r = ui.add(egui::Slider::new(&mut self.preview_t, 0.0..=probe.duration.max(0.1)).suffix(" s").text("position"));
                    if r.drag_stopped() || (r.changed() && !r.dragged()) {
                        self.preview = self.snapshot(ctx, &mp4);
                    }
                    ui.label(caption("Image extraite du MP4 final. Pour le son, ouvrez la vidéo dans le lecteur du système."));
                });
            let ui = &mut cols[1];
                section(ui, "Actions", |ui| {
                    if primary_wide(ui, true, "Lire la vidéo").clicked() {
                        open_path(&mp4);
                    }
                    if secondary_wide(ui, "Ouvrir le dossier").clicked() {
                        open_path(mp4.parent().unwrap_or(std::path::Path::new(".")));
                    }
                    if secondary_wide(ui, "Enregistrer la couverture").clicked() {
                        let cover = mp4.with_extension("cover.png");
                        match Ff::locate(&self.cfg.paths).and_then(|ff| ff.snapshot(&mp4, self.preview_t, &cover)) {
                            Ok(()) => self.status = format!("Couverture : {}", cover.display()),
                            Err(e) => self.error = Some(e.to_string()),
                        }
                    }
                    if self.project.wan {
                        if secondary_wide(ui, "Modifier mon plan").clicked(){self.screen=Screen::Subject;}
                    } else if secondary_wide(ui, "Modifier les scènes").clicked() {
                        self.screen = Screen::Storyboard;
                    }
                });
                section(ui, "Votre vidéo", |ui| {
                    ui.label(format!("{:.1} s · {} × {} pixels", probe.duration, probe.width, probe.height).replace('.', ","));
                    for file in [&mp4, &srt].into_iter().filter(|p|p.exists()) {
                        ui.add(egui::Label::new(file.file_name().unwrap_or_default().to_string_lossy()).wrap());
                    }
                    ui.collapsing("Détails techniques et consommation", |ui| {
                        ui.label(if probe.audio_codec.is_empty(){format!("{} · sans son",probe.video_codec)}else{format!("{} + {}", probe.video_codec, probe.audio_codec)});
                        if let Ok(m) = std::fs::metadata(&mp4) {
                            ui.label(format!("{:.1} Mo", m.len() as f64 / 1_048_576.0).replace('.', ","));
                        }
                        if let Some(sb) = &self.project.storyboard {
                            ui.label(format!("{} scènes", sb.scenes.len()));
                        }
                        ui.label(format!("Claude · {} jetons en entrée, {} en sortie", self.project.claude_input_tokens, self.project.claude_output_tokens));
                        ui.label(format!("ElevenLabs · {} caractères", self.project.elevenlabs_chars));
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
        if self.keys[k] == KeySource::Env {
            ui.label(caption("Une clé est déjà fournie par cet ordinateur."));
            return;
        }
        let label = ui.label("Clé privée · conservée dans le trousseau de cet ordinateur");
        ui.horizontal_wrapped(|ui| {
            ui.add(
                input(&mut self.key_input[k])
                    .password(true)
                    .hint_text("Coller la clé")
                    .desired_width(270.0),
            )
            .labelled_by(label.id);
            if ui
                .add_enabled(
                    self.busy.is_none() && !self.key_input[k].trim().is_empty(),
                    egui::Button::new("Enregistrer la clé"),
                )
                .clicked()
            {
                match secrets::save_key(kind, &self.key_input[k]) {
                    Ok(()) => self.status = format!("Clé {} enregistrée.", kind.label()),
                    Err(e) => self.error = Some(e.to_string()),
                }
                self.key_input[k].clear();
                if k == 1 {
                    self.voices.clear();
                }
                self.refresh_status();
            }
            if self.keys[k] == KeySource::Keyring
                && ui
                    .add_enabled(self.busy.is_none(), egui::Button::new("Supprimer la clé"))
                    .clicked()
            {
                if let Err(e) = secrets::delete_key(kind) {
                    self.error = Some(e.to_string());
                } else if k == 1 {
                    self.voices.clear();
                }
                self.refresh_status();
            }
        });
    }

    fn settings_screen(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let dropped_logo = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .find(|p| {
                    p.extension().and_then(|e| e.to_str()).is_some_and(|e| {
                        ["svg", "png", "jpg", "jpeg"].contains(&e.to_ascii_lowercase().as_str())
                    })
                })
        });
        if let Some(p) = dropped_logo {
            let image = p
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("svg"));
            if self.settings_tab == SettingsTab::Character && !image {
                self.mascot_photo = p.display().to_string();
            } else {
                self.settings_tab = SettingsTab::Brand;
                self.cfg.brand.logo_svg = p.display().to_string();
            }
        }
        ui.horizontal(|ui| {
            title(ui, "Réglages", 28.0);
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
        ui.add_space(12.0);
        tabs(
            ui,
            &mut self.settings_tab,
            &[
                (SettingsTab::General, "Scénario et voix"),
                (SettingsTab::Wan, "Wan 2.2"),
                (SettingsTab::Brand, "Identité visuelle"),
                (SettingsTab::Character, "Personnage"),
                (SettingsTab::Video, "Vidéo et dossiers"),
                (SettingsTab::Mistral, "Mistral"),
            ],
        );
        egui::ScrollArea::vertical()
            .id_salt(self.settings_tab)
            .show(ui, |ui| match self.settings_tab {
                SettingsTab::General => self.general_settings(ui),
                SettingsTab::Wan => self.wan_settings(ui),
                SettingsTab::Brand => self.brand_settings(ui),
                SettingsTab::Video => self.video_settings(ui),
                SettingsTab::Character => self.character_settings(ui, ctx),
                SettingsTab::Mistral => self.mistral_settings(ui),
            });
    }

    fn general_settings(&mut self, ui: &mut egui::Ui) {
        let options = [
            (Icon::Edit, "Scénario", light_blue(), "Claude Opus transforme votre idée en scènes. Utilisez une clé personnelle Anthropic ou connectez-vous avec Claude Code si vous l’avez déjà installé.", "Ouvrir le guide du scénario", Guide::Script),
            (Icon::Voice, "Paramètres voix", MINT, "Créez une vidéo sans voix, choisissez une voix ElevenLabs avec vos crédits ou connectez un serveur vocal sur votre ordinateur. Le guide explique chaque option.", "Ouvrir le guide de la voix", Guide::Voice),
        ];
        let wide = ui.available_width() >= 730.0;
        let mut option = |ui: &mut egui::Ui, i: usize| {
            let (icon, label, tint, hint, action, tab) = options[i];
            card(ui, |ui| {
                ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                    tool_title(ui, icon, label, tint);
                    let text = ui.label(RichText::new(hint).color(TEXT2));
                    if wide {
                        ui.add_space((68.0 - text.rect.height()).max(0.0));
                    }
                    let state = match tab {
                        Guide::Script if self.claude_ready() => "Accès Claude configuré",
                        Guide::Script => "Accès à configurer",
                        _ => match self.narrator {
                            Narrator::Offline => "Mode hors ligne",
                            Narrator::Local => "Serveur vocal local",
                            Narrator::Eleven => "Voix ElevenLabs",
                        },
                    };
                    ui.horizontal(|ui| chip(ui, state, tint));
                    if secondary_wide(ui, action).clicked() {
                        self.open_guide(tab);
                    }
                });
            });
        };
        if wide {
            ui.columns(2, |cols| {
                option(&mut cols[0], 0);
                option(&mut cols[1], 1);
            });
        } else {
            option(ui, 0);
            option(ui, 1);
        }
        ui.add_space(8.0);
        section(ui, "Prononciations", |ui| {
            ui.label(caption("Si la voix prononce mal un mot, indiquez son orthographe puis la façon de le lire. Par exemple, saisissez « n8n » puis « n huit n » et cliquez sur « Ajouter »."));
            let mut remove = None;
            for (k, v) in &self.cfg.pronunciations {
                ui.horizontal_wrapped(|ui| {
                    ui.label(format!("« {k} » se dit « {v} »"));
                    if ui.small_button("Retirer").clicked() {
                        remove = Some(k.clone());
                    }
                });
            }
            if let Some(k) = remove {
                self.cfg.pronunciations.remove(&k);
            }
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    input(&mut self.new_pron.0)
                        .hint_text("mot écrit")
                        .desired_width(140.0),
                );
                ui.add(
                    input(&mut self.new_pron.1)
                        .hint_text("se prononce")
                        .desired_width(180.0),
                );
                if ui.button("Ajouter").clicked() && !self.new_pron.0.is_empty() {
                    let (k, v) = std::mem::take(&mut self.new_pron);
                    self.cfg.pronunciations.insert(k, v);
                }
            });
        });
    }

    fn brand_settings(&mut self, ui: &mut egui::Ui) {
        section(ui, "Marque et entreprise", |ui| {
            ui.label(caption("Personnalisez votre nom, votre logo, les couleurs de la vidéo et la tenue du personnage."));
            egui::Grid::new("brand_grid")
                .num_columns(2)
                .spacing([12.0, 8.0])
                .show(ui, |ui| {
                    ui.label("Nom de l'entreprise");
                    ui.add(input(&mut self.cfg.brand.company_name).desired_width(360.0));
                    ui.end_row();
                    ui.label("Nom du logiciel");
                    ui.add(input(&mut self.cfg.brand.product_name).desired_width(360.0));
                    ui.end_row();
                    ui.label("Texte sur la tenue");
                    ui.add(
                        input(&mut self.cfg.brand.uniform_text)
                            .char_limit(24)
                            .desired_width(360.0),
                    );
                    ui.end_row();
                    ui.label("Logo (SVG, PNG ou JPEG)");
                    ui.horizontal(|ui| {
                        ui.add(
                            input(&mut self.cfg.brand.logo_svg)
                                .hint_text("vide = logo d'origine")
                                .desired_width(300.0),
                        );
                        ui.add(egui::Image::new(&self.logo).fit_to_exact_size(Vec2::splat(34.0)));
                    });
                    ui.end_row();
                });
            ui.label(caption("Glissez un fichier SVG, PNG ou JPEG sur la fenêtre pour le choisir comme logo. Un PNG à fond transparent donne le meilleur rendu. Logo, texte et couleurs s'appliquent à l'enregistrement."));
            ui.add_space(6.0);
            let label = ui.label(
                RichText::new("Pas encore de logo ? Faites-le dessiner par Grok Imagine").strong(),
            );
            ui.add(
                egui::TextEdit::multiline(&mut self.logo_desc)
                    .desired_rows(2)
                    .desired_width(f32::INFINITY)
                    .margin(egui::Margin::same(10))
                    .hint_text("Activité, style et couleurs. Par exemple : menuiserie et volets roulants à Blagnac, sérieux et chaleureux, bleu marine et orange."),
            )
            .labelled_by(label.id);
            ui.label(caption(format!(
                "Seuls le nom de l’entreprise et cette description sont envoyés à xAI. Coût : {}.",
                self.cfg.logo_gen.cost_hint()
            )));
            ui.checkbox(
                &mut self.cfg.logo_gen.accept_costs,
                "J’accepte que cette génération soit facturée par xAI",
            );
            self.key_row(ui, 11, KeyKind::Xai);
            let can = self.busy.is_none()
                && self.cfg.logo_gen.accept_costs
                && !self.logo_desc.trim().is_empty();
            if primary(ui, can, "Proposer des logos").clicked() {
                let (gen, company, desc) = (
                    self.cfg.logo_gen.clone(),
                    self.cfg.brand.company_name.clone(),
                    self.logo_desc.clone(),
                );
                let ctx = ui.ctx().clone();
                self.spawn("Grok Imagine dessine les logos…", &ctx, move |tx, _| {
                    let _ = tx.send(Msg::Logos(gen.generate(&company, &desc)));
                });
            }
            let mut chosen = None;
            ui.horizontal_wrapped(|ui| {
                for (path, tex) in &self.logo_props {
                    ui.vertical(|ui| {
                        ui.add(egui::Image::new(tex).fit_to_exact_size(Vec2::splat(120.0)));
                        if ui.button("Utiliser ce logo").clicked() {
                            chosen = Some(path.clone());
                        }
                    });
                }
            });
            if let Some(p) = chosen {
                self.cfg.brand.logo_svg = p.display().to_string();
                let ctx = ui.ctx().clone();
                self.apply_brand(&ctx);
                self.status =
                    "Logo choisi : cliquez sur « Enregistrer les réglages » pour le garder.".into();
            }
            egui::CollapsingHeader::new("Autre méthode : créez-le avec ChatGPT ou Gemini").show(ui, |ui| {
                ui.label("1. Copiez le prompt, collez-le dans ChatGPT ou Gemini et répondez à ses questions.");
                ui.label("2. Choisissez une des trois pistes proposées : il dessine le logo en PNG à fond transparent.");
                ui.label("3. Téléchargez l’image et glissez-la sur cette fenêtre. Reportez ensuite les deux couleurs et le texte de tenue qu’il vous donne.");
                ui.label(caption("Le logo est créé dans ChatGPT ou Gemini, selon leurs conditions d’utilisation. Le studio ne génère aucune image."));
                if primary(ui, true, "Copier le prompt du logo").clicked() {
                    ui.ctx().copy_text(studio_core::LOGO_PROMPT.to_owned());
                    self.status = "Prompt du logo copié : collez-le dans ChatGPT ou Gemini.".into();
                }
                egui::CollapsingHeader::new("Voir le prompt du logo").show(ui, |ui| {
                    ui.label(RichText::new(studio_core::LOGO_PROMPT).monospace().color(TEXT2));
                });
            });
            ui.add_space(6.0);
            ui.label(RichText::new("Couleurs et tenue").strong());
            egui::Grid::new("colours_grid")
                .num_columns(2)
                .spacing([12.0, 8.0])
                .show(ui, |ui| {
                    let b = &mut self.cfg.brand;
                    colour_row(
                        ui,
                        "Couleur principale (boutons, pastilles, décors)",
                        &mut b.color_primary,
                    );
                    colour_row(
                        ui,
                        "Couleur d'accent (mot en cours des sous-titres)",
                        &mut b.color_accent,
                    );
                    colour_row(ui, "Veste du personnage", &mut b.uniform_jacket);
                    colour_row(ui, "Bandes et poignets", &mut b.uniform_trim);
                    colour_row(ui, "Pantalon", &mut b.uniform_pants);
                    colour_row(ui, "Chaussures", &mut b.uniform_shoes);
                });
            if ui.small_button("Rétablir les couleurs Tobin IA").clicked() {
                let d = studio_core::config::Brand::default();
                let b = &mut self.cfg.brand;
                (b.color_primary, b.color_accent) = (d.color_primary, d.color_accent);
                (
                    b.uniform_jacket,
                    b.uniform_trim,
                    b.uniform_pants,
                    b.uniform_shoes,
                ) = (
                    d.uniform_jacket,
                    d.uniform_trim,
                    d.uniform_pants,
                    d.uniform_shoes,
                );
            }
            ui.collapsing("Informations sur l’entreprise pour le scénario", |ui| {
                let facts = &mut self.cfg.brand.facts;
                if facts.is_empty() {
                    if ui.button("Personnaliser les informations").clicked() {
                        *facts = studio_core::BRAND_FACTS.to_owned();
                    }
                } else {
                    ui.add(
                        egui::TextEdit::multiline(facts)
                            .desired_rows(8)
                            .desired_width(f32::INFINITY)
                            .margin(egui::Margin::same(10)),
                    );
                    if ui.button("Rétablir les informations d’origine").clicked() {
                        facts.clear();
                    }
                }
            });
            if self.cfg.brand.system_prompt() != studio_core::claude::SYSTEM_PROMPT {
                ui.label("Les anciennes consignes personnalisées empêchent la création de scènes avec Claude Opus.");
                if ui.button("Rétablir les consignes d’origine").clicked() {
                    self.cfg.brand.system_prompt.clear();
                }
            }
        });
    }

    fn video_settings(&mut self, ui: &mut egui::Ui) {
        section(ui, "Vidéo et dossiers", |ui| {
            ui.checkbox(
                &mut self.cfg.video.subtitles_burned_in,
                "Sous-titres incrustés dans l'image (le .srt est toujours exporté)",
            );
            ui.checkbox(&mut self.cfg.video.loudnorm, "Normaliser le volume");
            egui::Grid::new("paths_grid")
                .num_columns(2)
                .spacing([12.0, 8.0])
                .show(ui, |ui| {
                    ui.label("FFmpeg");
                    ui.add(
                        input(&mut self.cfg.paths.ffmpeg)
                            .hint_text("vide = version incluse ou PATH")
                            .desired_width(360.0),
                    );
                    ui.end_row();
                    ui.label("FFprobe");
                    ui.add(
                        input(&mut self.cfg.paths.ffprobe)
                            .hint_text("vide = version incluse ou PATH")
                            .desired_width(360.0),
                    );
                    ui.end_row();
                    kv(ui, "Projets et cache", self.data_dir.display().to_string());
                    if let Some(p) = Config::path() {
                        kv(ui, "Configuration", p.display().to_string());
                    }
                });
        });
    }

    fn character_settings(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        section(ui, "Personnage ou mascotte", |ui| {
            let label =
                ui.label(RichText::new("Décrivez votre mascotte, Claude Haiku la crée").strong());
            ui.add(
                egui::TextEdit::multiline(&mut self.mascot_desc)
                    .desired_rows(3)
                    .desired_width(f32::INFINITY)
                    .margin(egui::Margin::same(10))
                    .hint_text("Par exemple : artisan menuisier à Blagnac, la cinquantaine, barbe courte grise, lunettes, veste orange et pantalon gris, ton chaleureux."),
            )
            .labelled_by(label.id);
            ui.add_space(4.0);
            let label =
                ui.label(RichText::new("Ou partez d’une photo du visage (facultatif)").strong());
            ui.horizontal(|ui| {
                ui.add(
                    input(&mut self.mascot_photo)
                        .hint_text("chemin d’une photo JPEG ou PNG, ou glissez-la sur la fenêtre")
                        .desired_width(420.0),
                )
                .labelled_by(label.id);
                if !self.mascot_photo.is_empty() && ui.button("Retirer").clicked() {
                    self.mascot_photo.clear();
                }
            });
            let photo = !self.mascot_photo.trim().is_empty();
            if photo {
                ui.label(caption("La photo est envoyée à Anthropic (Claude Haiku) pour choisir la peau, la coiffure, la barbe, les lunettes et les couleurs. Le studio ne la copie pas. La mascotte reste un dessin stylisé, pas un portrait. 5 Mo au plus."));
                ui.checkbox(
                    &mut self.photo_ok,
                    "La personne photographiée est d’accord pour cet envoi",
                );
            }
            ui.horizontal_wrapped(|ui| {
                let can = self.busy.is_none()
                    && (!self.mascot_desc.trim().is_empty() || photo)
                    && (!photo || self.photo_ok);
                if primary(ui, can, "Créer la mascotte avec Claude Haiku").clicked() {
                    let desc = self.mascot_desc.clone();
                    let path = self.mascot_photo.trim().to_owned();
                    match Claude::from_config(&self.cfg) {
                        Ok(c) => self.spawn("Claude Haiku dessine la fiche de la mascotte…", ctx, move |tx, _| {
                            let r = if path.is_empty() {
                                c.character(&desc, None)
                            } else {
                                std::fs::read(&path)
                                    .map_err(|e| studio_core::StudioError::Config(format!("photo « {path} » illisible : {e}")))
                                    .and_then(|bytes| c.character(&desc, Some(&bytes)))
                            };
                            let _ = tx.send(Msg::Character(r));
                        }),
                        Err(e) => self.fail(e),
                    }
                }
                ui.label(caption(format!("Modèle {} · accès choisi dans Scénario (clé Anthropic facturée à l’usage, ou Claude Code)", self.cfg.claude.character_model)));
            });
            ui.add_space(8.0);
            ui.label(caption("Autre méthode : copiez le prompt, collez-le dans ChatGPT ou Gemini, répondez à ses questions, puis collez ici la fiche JSON qu'il vous donne. Le personnage reste animé (poses, expressions, lèvres)."));
            ui.horizontal_wrapped(|ui| {
                if ui
                    .button("Copier le prompt pour ChatGPT ou Gemini")
                    .clicked()
                {
                    ctx.copy_text(studio_core::CHARACTER_PROMPT.to_owned());
                    self.status = "Prompt copié : collez-le dans ChatGPT ou Gemini.".into();
                }
                if ui.button("Rétablir le personnage Tobin IA").clicked() {
                    self.cfg.brand.character = Default::default();
                    let d = studio_core::config::Brand::default();
                    let b = &mut self.cfg.brand;
                    (
                        b.uniform_jacket,
                        b.uniform_trim,
                        b.uniform_pants,
                        b.uniform_shoes,
                    ) = (
                        d.uniform_jacket,
                        d.uniform_trim,
                        d.uniform_pants,
                        d.uniform_shoes,
                    );
                    self.apply_brand(ctx);
                }
            });
            egui::CollapsingHeader::new("Voir le prompt").show(ui, |ui| {
                ui.label(
                    RichText::new(studio_core::CHARACTER_PROMPT)
                        .monospace()
                        .color(TEXT2),
                );
            });
            ui.add(
                egui::TextEdit::multiline(&mut self.character_sheet)
                    .desired_rows(6)
                    .desired_width(f32::INFINITY)
                    .margin(egui::Margin::same(10))
                    .hint_text("Collez ici la fiche JSON donnée par ChatGPT ou Gemini"),
            );
            let can = !self.character_sheet.trim().is_empty();
            if ui
                .add_enabled(can, egui::Button::new("Appliquer la fiche"))
                .clicked()
            {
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
                if let Ok(rgba) =
                    raster::render(&studio_render::rig::sheet_svg(&self.marks), 770, 600)
                {
                    self.sheet = Some(texture(ctx, "sheet", 770, 600, &rgba));
                }
            }
            if let Some(t) = &self.sheet {
                let w = ui.available_width().min(770.0);
                ui.add(
                    egui::Image::new(t)
                        .fit_to_exact_size(Vec2::new(w, w * 600.0 / 770.0))
                        .corner_radius(10),
                );
            }
        });
    }
}

impl eframe::App for App {
    // The 1 px gaps between panels show the clear colour: keep it light like the canvas.
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        NIGHT.to_normalized_gamma_f32()
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        while let Ok(msg) = self.rx.try_recv() {
            self.handle(msg, ctx);
        }
        if self.busy.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
        egui::SidePanel::left("nav")
            .show_separator_line(false)
            .exact_width(223.0)
            .resizable(false)
            .frame(
                egui::Frame::default()
                    .fill(NIGHT2)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .inner_margin(egui::Margin::symmetric(14, 18)),
            )
            .show(ctx, |ui| self.sidebar(ui));
        egui::TopBottomPanel::top("top")
            .show_separator_line(false)
            .exact_height(64.0)
            .frame(
                egui::Frame::default()
                    .fill(NIGHT2)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .inner_margin(egui::Margin::symmetric(28, 10)),
            )
            .show(ctx, |ui| self.top_bar(ui));
        egui::TopBottomPanel::bottom("status")
            .show_separator_line(false)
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
                if self.screen != Screen::Guide {
                    self.key_input.iter_mut().for_each(String::clear);
                }
                match self.screen {
                    Screen::Home | Screen::Subject => self.subject_screen(ui, ctx),
                    Screen::Storyboard => self.storyboard_screen(ui, ctx),
                    Screen::Generation => self.generation_screen(ui, ctx),
                    Screen::Preview => self.preview_screen(ui, ctx),
                    Screen::Settings => self.settings_screen(ui, ctx),
                    Screen::Guide => self.guide_screen(ui, ctx),
                    Screen::Assistant => {
                        egui::ScrollArea::vertical()
                            .id_salt("assistant")
                            .stick_to_bottom(true)
                            .show(ui, |ui| self.assistant_screen(ui, ctx));
                    }
                    Screen::Stats => {
                        egui::ScrollArea::vertical()
                            .id_salt("stats")
                            .show(ui, |ui| self.stats_screen(ui, ctx));
                    }
                }
            });
    }
}
