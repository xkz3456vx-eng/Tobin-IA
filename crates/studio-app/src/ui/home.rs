//! Studio home and subject editor.
use super::*;
use studio_render::rig::{self, CharState};

impl App {
    pub(super) fn subject_screen(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if !self.project.wan {
            let dropped = ctx.input(|i| i.raw.dropped_files.clone());
            for path in dropped.iter().filter_map(|file| file.path.as_ref()) {
                self.screen = Screen::Subject;
                self.add_document(path);
            }
        }
        let home = self.screen == Screen::Home;
        egui::ScrollArea::vertical()
            .id_salt(("start", home))
            .show(ui, |ui| {
                if home {
                    self.welcome(ui);
                    ui.add_space(16.0);
                    self.shortcuts(ui);
                    ui.add_space(16.0);
                    self.recent_projects(ui);
                } else {
                    title(ui, "Votre projet", 28.0);
                    ui.add_space(6.0);
                    let mut wan = self.project.wan;
                    ui.add_enabled_ui(
                        self.busy.is_none() && self.project.storyboard.is_none(),
                        |ui| {
                            tabs(
                                ui,
                                &mut wan,
                                &[(false, "Animation 2D"), (true, "Vidéo Wan 2.2")],
                            );
                        },
                    );
                    if wan != self.project.wan {
                        self.project.wan = wan;
                        self.last_output = None;
                        self.steps.clear();
                        self.save();
                    }
                    if self.project.storyboard.is_some() {
                        ui.label(caption("Pour passer à Wan 2.2, ouvrez un nouveau projet."));
                    }
                    if wan {
                        self.wan_panel(ui, ctx);
                    } else {
                        self.project_panel(ui, ctx);
                    }
                }
            });
    }

    fn welcome(&mut self, ui: &mut egui::Ui) {
        let width = ui.available_width();
        let compact = width < 750.0;
        let height = (width * 0.29).clamp(235.0, 310.0);
        let rect = egui::Rect::from_min_size(ui.next_widget_position(), Vec2::new(width, height));
        if self.cover.is_none() {
            let state = CharState {
                angles: rig::base_angles(Pose::Wave),
                expression: Expression::Happy,
                mouth: None,
                blink: false,
                body_dy: 0.0,
                lift: 0.0,
                legs: 0.0,
                flip: false,
            };
            let svg = include_str!("cover.svg").replace(
                r#"<g id="presenter"/>"#,
                &rig::character_svg(&state, &self.marks),
            );
            if let Ok(pixels) = raster::render(&svg, 2240, 576) {
                self.cover = Some(texture(ui.ctx(), "cover", 2240, 576, &pixels));
            }
        }
        if let Some(cover) = &self.cover {
            // Anchor the artwork on the right, with a quiet area behind the text.
            let fraction = (width / height * 288.0 / 1120.0).min(1.0);
            let uv = if compact {
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(0.48, 1.0))
            } else {
                egui::Rect::from_min_max(egui::pos2(1.0 - fraction, 0.0), egui::pos2(1.0, 1.0))
            };
            egui::Image::new(cover)
                .uv(uv)
                .corner_radius(18)
                .paint_at(ui, rect);
        } else {
            ui.painter().rect_filled(rect, 18.0, NIGHT2);
        }
        ui.allocate_ui_with_layout(rect.size(), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.set_min_size(rect.size());
            let pad = if compact { 22 } else { 32 };
            egui::Frame::NONE.inner_margin(egui::Margin::symmetric(pad, 0)).show(ui, |ui| {
                ui.set_width(if compact { width - 44.0 } else { (width * 0.49 - 38.0).min(490.0) });
                ui.spacing_mut().item_spacing.y = 9.0;
                ui.add_space((height - 180.0) / 2.0);
                title(ui, "Votre idée en vidéo", if width < 840.0 { 32.0 } else { 38.0 });
                ui.label(RichText::new("Créez une animation 2D avec votre personnage ou décrivez un plan vidéo à Wan 2.2.").size(16.0).color(rgb32(0xdce6ff)));
                ui.add_space(10.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().button_padding.x = 14.0;
                    let ink = rgb32(0x182862);
                    let create = egui::Button::image_and_text(Icon::Plus.image(ui, 18.0, ink), RichText::new("Créer ma vidéo").font(title_font(15.0)).color(ink))
                        .fill(Color32::WHITE).min_size(Vec2::new(0.0, 43.0));
                    if ui.add(create).clicked() {
                        self.screen = Screen::Subject;
                    }
                    let demo = egui::Button::image_and_text(Icon::Play.image(ui, 16.0, Color32::WHITE), RichText::new("Essayer la démo").color(Color32::WHITE))
                        .fill(Color32::from_white_alpha(20)).min_size(Vec2::new(0.0, 43.0));
                    if ui.add_enabled(self.busy.is_none(), demo).clicked() {
                        self.open_demo();
                    }
                });
                ui.label(RichText::new("Démo gratuite, sans compte").size(13.0).color(rgb32(0xc8d7ff)));
            });
        });
    }

    pub(super) fn open_demo(&mut self) {
        if !self.project.subject.is_empty()
            || !self.project.clip_description.is_empty()
            || !self.project.clip_narration.is_empty()
            || !self.project.documents.is_empty()
            || self.project.storyboard.is_some()
        {
            if let Err(e) = self.project.save(&self.data_dir) {
                self.fail(e);
                return;
            }
        }
        let sb = demo::storyboard();
        let mut project = Project::new();
        project.subject = sb.summary.clone();
        project.target_duration_s = 18;
        project.storyboard = Some(sb);
        self.open_project(project);
        self.narrator = Narrator::Offline;
        self.save();
    }

    fn shortcuts(&mut self, ui: &mut egui::Ui) {
        title(ui, "Accès rapides", 21.0);
        ui.add_space(2.0);
        let options = [
            (
                Icon::Edit,
                "Scénario",
                "Configurer l’écriture",
                light_blue(),
                Some(Guide::Script),
            ),
            (
                Icon::Voice,
                "Paramètres voix",
                "Choisir la narration",
                MINT,
                Some(Guide::Voice),
            ),
            (
                Icon::Palette,
                "Identité visuelle",
                "Logo et couleurs",
                VIOLET,
                None,
            ),
        ];
        let wide = ui.available_width() >= 750.0;
        let mut item = |ui: &mut egui::Ui, i: usize| {
            let (icon, label, detail, color, guide) = options[i];
            let (rect, r) = ui.allocate_exact_size(
                Vec2::new(ui.available_width(), if wide { 100.0 } else { 72.0 }),
                egui::Sense::click(),
            );
            r.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::WidgetType::Button,
                    true,
                    format!("{label} · {detail}"),
                )
            });
            let p = ui.painter();
            let hot = r.hovered() || r.has_focus();
            p.rect_filled(rect, 14.0, if hot { HOVER } else { NIGHT2 });
            p.rect_stroke(
                rect,
                14.0,
                Stroke::new(1.0_f32, if hot { color } else { BORDER }),
                egui::StrokeKind::Inside,
            );
            let center = rect.left_center() + Vec2::new(36.0, 0.0);
            p.rect_filled(
                egui::Rect::from_center_size(center, Vec2::splat(40.0)),
                11.0,
                color.gamma_multiply(0.13),
            );
            icon.paint(ui, center, 22.0, color);
            let start = rect.left_center() + Vec2::new(70.0, 0.0);
            p.text(
                start - Vec2::new(0.0, 11.0),
                egui::Align2::LEFT_CENTER,
                label,
                title_font(16.0),
                TEXT,
            );
            p.text(
                start + Vec2::new(0.0, 12.0),
                egui::Align2::LEFT_CENTER,
                detail,
                egui::FontId::proportional(13.5),
                TEXT2,
            );
            if rect.width() > 248.0 {
                Icon::Arrow.paint(
                    ui,
                    rect.right_center() - Vec2::new(23.0, 0.0),
                    17.0,
                    if hot { color } else { MUTED },
                );
            }
            if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                if let Some(tab) = guide {
                    self.open_guide(tab);
                } else {
                    self.settings_tab = SettingsTab::Brand;
                    self.screen = Screen::Settings;
                }
            }
        };
        if wide {
            ui.columns(3, |cols| {
                for (i, col) in cols.iter_mut().enumerate() {
                    item(col, i);
                }
            });
        } else {
            for i in 0..options.len() {
                item(ui, i);
            }
        }
    }

    fn recent_projects(&mut self, ui: &mut egui::Ui) {
        let projects = Project::list(&self.data_dir);
        title(ui, "Projets récents", 21.0);
        ui.add_space(2.0);
        card(ui, |ui| {
            if projects.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    ui.add(Icon::Folder.image(ui, 24.0, MUTED));
                    ui.label(caption(
                        "Vos projets apparaîtront ici dès leur premier enregistrement.",
                    ));
                    if ui.link("Voir le guide").clicked() {
                        self.open_guide(Guide::Overview);
                    }
                });
            }
            for (i, project) in projects.into_iter().take(8).enumerate() {
                if i > 0 {
                    ui.separator();
                }
                let sb = project.storyboard.as_ref();
                let name = if project.wan {
                    project.clip_description.trim()
                } else {
                    sb.map(|s| s.title.as_str())
                        .unwrap_or(&project.subject)
                        .trim()
                };
                let format = sb
                    .map(|s| s.format)
                    .or(project.format)
                    .unwrap_or(Format::Vertical);
                let subtitle = sb.map_or_else(
                    || {
                        if project.wan {
                            "Wan 2.2".to_owned()
                        } else {
                            "Brouillon".to_owned()
                        }
                    },
                    |s| format!("{} scènes", s.scenes.len()),
                );
                let label = if name.is_empty() { "Sans titre" } else { name };
                let mut open = false;
                ui.horizontal(|ui| {
                    ui.add(Icon::Film.image(ui, 20.0, light_blue()));
                    let max = (ui.available_width() - 190.0).max(64.0);
                    ui.allocate_ui(Vec2::new(max, 34.0), |ui| {
                        open = ui
                            .add_enabled(
                                self.busy.is_none(),
                                egui::Button::new(RichText::new(label).color(TEXT))
                                    .frame(false)
                                    .truncate(),
                            )
                            .clicked();
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(caption(format!("{}    ·    {}", subtitle, format.name())));
                    });
                });
                if open {
                    self.open_project(project);
                }
            }
        });
    }

    fn project_panel(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let subject = |ui: &mut egui::Ui, app: &mut Self| {
            card(ui, |ui| {
                let label =
                    ui.label(RichText::new("De quoi parle votre vidéo ?").font(title_font(19.0)));
                ui.label(caption("Précisez le public et l’idée à retenir."));
                let r = ui.add(egui::TextEdit::multiline(&mut app.project.subject)
                    .desired_rows(5).desired_width(f32::INFINITY).margin(egui::Margin::same(12))
                    .hint_text("Par exemple, explique aux nouveaux clients comment prendre un rendez-vous en ligne."))
                    .labelled_by(label.id);
                if r.lost_focus() {
                    app.save();
                }
                app.documents(ui);
                ui.separator();
                title(ui, "Format et durée", 17.0);
                ui.horizontal_wrapped(|ui| {
                    for (format, name) in [
                        (Format::Vertical, "Vertical · téléphone"),
                        (Format::Horizontal, "Horizontal · écran large"),
                    ] {
                        if ui
                            .radio_value(&mut app.project.format, Some(format), name)
                            .changed()
                        {
                            app.export_format = format;
                            app.save();
                        }
                    }
                });
                ui.spacing_mut().slider_width = (ui.available_width() - 150.0).clamp(70.0, 250.0);
                let r = ui.add(
                    egui::Slider::new(&mut app.project.target_duration_s, 20..=180)
                        .suffix(" s")
                        .text("Durée"),
                );
                if r.drag_stopped() || r.lost_focus() || (r.changed() && !r.dragged()) {
                    app.save();
                }
            });
        };
        let choices = |ui: &mut egui::Ui, app: &mut Self| {
            card(ui, |ui| {
                tool_title(ui, Icon::Edit, "Scénario", light_blue());
                if !app.claude_ready() {
                    ui.label("Claude écrit vos scènes à partir de votre idée. Le guide vous aide à choisir une connexion.");
                    if primary_wide(ui, true, "Choisir mon accès à Claude").clicked() {
                        app.open_guide(Guide::Script);
                    }
                } else {
                    ui.label(match app.cfg.claude.connection {
                        Connection::Api => {
                            "Claude Opus · facturé à l’usage, jusqu’à deux corrections en plus."
                        }
                        _ => "Claude Opus · selon votre forfait Claude Code.",
                    });
                    if ui.link("Changer de connexion").clicked() {
                        app.open_guide(Guide::Script);
                    }
                    ui.label(caption("Claude recevra votre sujet et les documents joints. Vous pourrez relire toutes les scènes."));
                    let has_subject = !app.project.subject.trim().is_empty();
                    if !has_subject {
                        ui.label("Écrivez votre idée pour continuer.");
                    }
                    if primary_wide(
                        ui,
                        has_subject && app.busy.is_none(),
                        "Demander mon scénario",
                    )
                    .clicked()
                    {
                        app.generate_storyboard(ctx);
                    }
                    if app.awaiting_script && secondary_wide(ui, "Ignorer la réponse").clicked() {
                        app.awaiting_script = false;
                        app.busy = None;
                        app.status =
                            "Réponse ignorée. La demande envoyée peut être facturée.".into();
                        (app.tx, app.rx) = channel();
                    }
                }
                ui.separator();
                tool_title(ui, Icon::Voice, "Voix off · au choix", MINT);
                ui.label(
                    app.voice_issue()
                        .unwrap_or(if app.narrator == Narrator::Local {
                            "Le texte sera lu par votre serveur vocal local."
                        } else if app.narrator == Narrator::Offline {
                            "Hors ligne, votre texte reste silencieux."
                        } else {
                            "ElevenLabs lit votre texte en utilisant vos crédits."
                        }),
                );
                if secondary_wide(ui, "Paramètres voix").clicked() {
                    app.open_guide(Guide::Voice);
                }
            });
        };
        if ui.available_width() >= 775.0 {
            let left = ui.available_width() - 362.0;
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(left);
                    subject(ui, self);
                });
                ui.vertical(|ui| choices(ui, self));
            });
        } else {
            subject(ui, self);
            choices(ui, self);
        }
    }

    pub(super) fn open_project(&mut self, project: Project) {
        self.export_format = project
            .storyboard
            .as_ref()
            .map(|s| s.format)
            .or(project.format)
            .unwrap_or(Format::Vertical);
        self.screen = if project.storyboard.is_some() {
            Screen::Storyboard
        } else {
            Screen::Subject
        };
        self.narrator = Narrator::load(&self.cfg);
        self.project = project;

        self.last_output = None;
        self.steps.clear();
        self.demand.clear();
        self.selected = None;
        self.doc_path.clear();
    }
}
