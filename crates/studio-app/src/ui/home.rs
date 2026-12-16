//! First screen, shared by new projects and saved drafts.
use super::*;

impl App {
    pub(super) fn subject_screen(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        for path in dropped.iter().filter_map(|file| file.path.as_ref()) {
            self.show_demo = false;
            self.add_document(path);
        }
        egui::ScrollArea::vertical().id_salt("home").show(ui, |ui| {
            ui.set_max_width(ui.available_width().min(1080.0));
            title(ui, "Comment voulez-vous commencer ?", 28.0);
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.show_demo, true, "Essayer la démo");
                ui.selectable_value(&mut self.show_demo, false, "Créer ma vidéo");
                if ui.link("Besoin d’aide ?").clicked() {
                    self.open_guide(Guide::Overview);
                }
            });
            ui.add_space(10.0);
            if self.show_demo {
                self.demo_panel(ui, ctx);
            } else {
                self.project_panel(ui, ctx);
            }
            ui.add_space(14.0);
            self.recent_projects(ui);
        });
    }

    fn demo_panel(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let sb = demo::storyboard();
        card(ui, |ui| {
            let width = ui.available_width();
            let still_width =
                ((width - 20.0) / 3.0).min(if width >= 725.0 { width * 0.145 } else { 110.0 });
            let preview = |ui: &mut egui::Ui, app: &mut Self| {
                let mut budget = 3;
                ui.horizontal(|ui| {
                    for i in 0..sb.scenes.len() {
                        if let Some(t) = app.thumb(ctx, &sb, i, Format::Vertical, &mut budget) {
                            ui.add(
                                egui::Image::new(&t)
                                    .fit_to_exact_size(Vec2::new(
                                        still_width,
                                        still_width * 16.0 / 9.0,
                                    ))
                                    .corner_radius(10),
                            );
                        }
                    }
                });
            };
            let details = |ui: &mut egui::Ui, app: &mut Self| {
                ui.vertical(|ui| {
                    chip(ui, "Gratuit · sans compte", OK);
                    title(ui, &sb.title, 22.0);
                    ui.label("Découvrez le studio avec une courte vidéo. Les trois scènes et la voix sont déjà prêtes.");
                    ui.label(caption("Vous pourrez modifier les scènes avant de créer le fichier vidéo sur votre ordinateur."));
                    ui.add_space(6.0);
                    if primary(ui, app.busy.is_none(), "Ouvrir les 3 scènes").clicked() {
                        if !app.project.subject.is_empty() || !app.project.documents.is_empty() || app.project.storyboard.is_some() {
                            if let Err(e) = app.project.save(&app.data_dir) {
                                app.fail(e);
                                return;
                            }
                        }
                        let mut project = Project::new();
                        project.subject = sb.summary.clone();
                        project.target_duration_s = 18;
                        project.storyboard = Some(sb.clone());
                        app.open_project(project);
                        app.voice_test = true;
                        app.save();
                    }
                });
            };
            if width >= 725.0 {
                ui.horizontal_top(|ui| {
                    preview(ui, self);
                    ui.add_space(12.0);
                    details(ui, self);
                });
            } else {
                preview(ui, self);
                details(ui, self);
            }
        });
        ui.add_space(16.0);
        title(ui, "De l’idée à la vidéo", 20.0);
        let steps = [
            (
                "1   Décrire",
                "Expliquez votre idée en quelques mots. Claude prépare les scènes.",
            ),
            (
                "2   Relire",
                "Modifiez vos scènes et choisissez une voix si besoin.",
            ),
            (
                "3   Exporter",
                "Retrouvez la vidéo et les sous-titres dans votre dossier de projet.",
            ),
        ];
        if ui.available_width() >= 700.0 {
            ui.columns(3, |cols| {
                for (col, (heading, hint)) in cols.iter_mut().zip(steps) {
                    card(col, |ui| {
                        ui.set_min_height(82.0);
                        title(ui, heading, 17.0);
                        ui.label(caption(hint));
                    });
                }
            });
        } else {
            for (heading, hint) in steps {
                title(ui, heading, 17.0);
                ui.label(caption(hint));
            }
        }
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
                title(ui, "Scénario", 18.0);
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
                title(ui, "Voix off · au choix", 18.0);
                ui.label(app.voice_issue().unwrap_or(if app.voice_test {
                    "Hors ligne, votre texte reste silencieux."
                } else {
                    "ElevenLabs lit votre texte en utilisant vos crédits."
                }));
                if secondary_wide(ui, "Choisir la voix").clicked() {
                    app.open_guide(Guide::Voice);
                }
            });
        };
        if ui.available_width() >= 775.0 {
            let left = ui.available_width() - 360.0;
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
        self.project = project;
        self.show_demo = false;
        self.last_output = None;
        self.steps.clear();
        self.demand.clear();
        self.selected = None;
        self.doc_path.clear();
    }

    fn recent_projects(&mut self, ui: &mut egui::Ui) {
        let projects = Project::list(&self.data_dir);
        if projects.is_empty() {
            return;
        }
        section(ui, "Projets récents", |ui| {
            for p in projects.into_iter().take(8) {
                let name = p
                    .storyboard
                    .as_ref()
                    .map(|s| s.title.clone())
                    .unwrap_or_else(|| p.subject.chars().take(70).collect());
                let name = if name.is_empty() {
                    "Sans titre".to_owned()
                } else {
                    name
                };
                if ui
                    .add_enabled(self.busy.is_none(), egui::Link::new(name))
                    .clicked()
                {
                    self.open_project(p);
                }
            }
        });
    }
}
