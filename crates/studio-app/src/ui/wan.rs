//! Text-to-video is separate from the 2D screenplay and its documents.
use super::*;

impl App {
    pub(super) fn port(&mut self, ui: &mut egui::Ui, video: bool) {
        ui.horizontal_wrapped(|ui| {
            let label = ui.label("Port local");
            let port = if video {
                &mut self.cfg.comfy.port
            } else {
                &mut self.cfg.local_voice.port
            };
            ui.add(egui::DragValue::new(port).range(1..=65535))
                .labelled_by(label.id);
            let port = *port;
            ui.label(caption(format!("http://127.0.0.1:{port}")));
            if ui
                .add_enabled(
                    self.busy.is_none(),
                    egui::Button::new("Vérifier la connexion"),
                )
                .on_hover_text(
                    "Vérifie si le port répond, sans envoyer de texte ni lancer de génération.",
                )
                .clicked()
            {
                self.spawn("Vérification du port local…", ui.ctx(), move |tx, _| {
                    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
                    let open = std::net::TcpStream::connect_timeout(
                        &addr,
                        std::time::Duration::from_secs(2),
                    )
                    .is_ok();
                    let _ = tx.send(Msg::Port(port, open));
                });
            }
        });
    }

    pub(super) fn wan_settings(&mut self, ui: &mut egui::Ui) {
        section(ui, "Connecter Wan 2.2 avec ComfyUI", |ui| {
            ui.label("1. Lancez ComfyUI sur cet ordinateur. Ce logiciel fait les calculs pour transformer votre description en vidéo. Une carte graphique adaptée est recommandée.");
            ui.hyperlink_to(
                "Guide officiel de Wan 2.2 pour ComfyUI",
                "https://docs.comfy.org/tutorials/video/wan/wan2_2",
            );
            ui.label("2. Dans les modèles de ComfyUI, choisissez Wan 2.2 TI2V 5B. Installez les trois fichiers demandés puis redémarrez ComfyUI.");
            ui.collapsing("Voir les fichiers à installer", |ui| {
                ui.monospace("diffusion_models/wan2.2_ti2v_5B_fp16.safetensors");
                ui.monospace("text_encoders/umt5_xxl_fp8_e4m3fn_scaled.safetensors");
                ui.monospace("vae/wan2.2_vae.safetensors");
            });
            ui.label("3. Vérifiez le nombre à la fin de l’adresse de ComfyUI. Si vous voyez 8188, vous pouvez garder le réglage proposé.");
            self.port(ui, true);
            ui.label("4. Enregistrez les réglages, puis choisissez « Vidéo Wan 2.2 » dans Sujet. Le studio envoie la description à ComfyUI et récupère le film sur cet ordinateur.");
            if self.project.storyboard.is_none()
                && primary(ui, self.busy.is_none(), "Décrire mon plan").clicked()
            {
                self.project.wan = true;
                self.screen = Screen::Subject;
            }
        });
    }

    pub(super) fn wan_panel(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let prompt = |ui: &mut egui::Ui, app: &mut Self| {
            card(ui, |ui| {
                let label = ui.label(RichText::new("Que voit la caméra ?").font(title_font(19.0)));
                ui.label(caption(
                    "Décrivez le décor, la lumière et le mouvement en une ou deux phrases.",
                ));
                if ui.add(egui::TextEdit::multiline(&mut app.project.clip_description)
                    .desired_rows(5).desired_width(f32::INFINITY).margin(egui::Margin::same(12))
                    .hint_text("Au lever du soleil, la caméra survole un lac de montagne et suit une barque rouge.")).labelled_by(label.id).lost_focus(){app.save();}
                ui.horizontal_wrapped(|ui| {
                    for (format, label) in [
                        (Format::Vertical, "Vertical · téléphone"),
                        (Format::Horizontal, "Horizontal · écran large"),
                    ] {
                        if ui
                            .radio_value(&mut app.project.format, Some(format), label)
                            .changed()
                        {
                            app.export_format = format;
                            app.save();
                        }
                    }
                });
                ui.separator();
                let label =
                    ui.label(RichText::new("Voix off · facultative").font(title_font(17.0)));
                ui.label(caption("Laissez vide pour un film silencieux. Si la phrase dépasse cinq secondes, la dernière image reste à l’écran jusqu’à la fin de la voix."));
                if ui
                    .add(
                        egui::TextEdit::multiline(&mut app.project.clip_narration)
                            .char_limit(180)
                            .desired_rows(2)
                            .desired_width(f32::INFINITY)
                            .hint_text("Le texte à lire…"),
                    )
                    .labelled_by(label.id)
                    .lost_focus()
                {
                    app.save();
                }
                if ui.link("Paramètres voix").clicked() {
                    app.open_guide(Guide::Voice);
                }
            });
        };
        let create = |ui: &mut egui::Ui, app: &mut Self| {
            card(ui, |ui| {
                use studio_core::cloud_video::Engine;
                tool_title(ui, Icon::Film, "Vidéo réaliste", VIOLET);
                let r = &mut app.cfg.realistic;
                let mut changed = combo(
                    ui,
                    "realistic_engine",
                    &mut r.engine,
                    Engine::ALL,
                    Engine::name,
                );
                match r.engine {
                    Engine::Wan => {
                        ui.label("Un plan d’environ 5 secondes, à 24 images par seconde.");
                        ui.label(caption("Seule la description du plan est envoyée à ComfyUI sur cet ordinateur. Le calcul peut prendre plusieurs minutes."));
                        if secondary_wide(ui, "Configurer ComfyUI").clicked() {
                            app.settings_tab = SettingsTab::Wan;
                            app.screen = Screen::Settings;
                        }
                    }
                    Engine::Google => {
                        ui.label(caption("Veo n’est plus proposé dans l’API Gemini depuis le 22 octobre 2026 : Google le remplace par Gemini Omni Flash. Pour utiliser Veo lui-même, créez le plan dans Flow puis choisissez « Importer un MP4 »."));
                        ui.label(caption(
                            "Seule la description du plan est envoyée à Google.",
                        ));
                    }
                    Engine::Grok => {
                        ui.horizontal_wrapped(|ui| {
                            ui.label("Résolution");
                            for res in ["480p", "720p", "1080p"] {
                                if ui.radio(r.grok_resolution == res, res).clicked() {
                                    r.grok_resolution = res.into();
                                    changed = true;
                                }
                            }
                            ui.label("Durée");
                            changed |= ui
                                .add(
                                    egui::DragValue::new(&mut r.duration_s)
                                        .range(1..=15)
                                        .suffix(" s"),
                                )
                                .changed();
                        });
                        ui.label(caption("Seule la description du plan est envoyée à xAI."));
                    }
                    Engine::Import => {
                        ui.label(caption("Créez le plan dans Flow (Veo), dans l’application Grok ou ailleurs, téléchargez le MP4 puis indiquez son chemin. Le studio ajoute la voix et les sous-titres."));
                        changed |= ui
                            .add(
                                input(&mut r.import_path)
                                    .hint_text("Chemin du fichier .mp4")
                                    .desired_width(f32::INFINITY),
                            )
                            .lost_focus();
                    }
                }
                if r.engine.paid() {
                    ui.label(RichText::new(format!("Coût estimé : {}", r.cost_hint())).color(WARN));
                    changed |= ui
                        .checkbox(
                            &mut r.accept_costs,
                            "J’accepte ce coût pour chaque génération lancée",
                        )
                        .changed();
                }
                let engine = r.engine;
                match engine {
                    Engine::Google => app.key_row(ui, 10, KeyKind::Gemini),
                    Engine::Grok => app.key_row(ui, 11, KeyKind::Xai),
                    _ => {}
                }
                if changed {
                    if let Err(e) = app.cfg.save() {
                        app.error = Some(e.to_string());
                    }
                }
                ui.separator();
                let spoken = !app.project.clip_narration.trim().is_empty();
                let issue = if !app.ffmpeg_ok {
                    Some("Vérifiez FFmpeg dans Vidéo et dossiers.")
                } else if engine != Engine::Import && app.project.clip_description.trim().is_empty()
                {
                    Some("Décrivez le plan pour continuer.")
                } else if engine == Engine::Import
                    && app.cfg.realistic.import_path.trim().is_empty()
                {
                    Some("Indiquez le fichier MP4 à importer.")
                } else if engine.paid() && !app.cfg.realistic.accept_costs {
                    Some("Acceptez le coût pour lancer la génération.")
                } else if (engine == Engine::Google && app.keys[10] == KeySource::Missing)
                    || (engine == Engine::Grok && app.keys[11] == KeySource::Missing)
                {
                    Some("Enregistrez la clé du service.")
                } else if spoken && app.narrator == Narrator::Offline {
                    Some("Choisissez une voix dans Paramètres voix ou videz le texte à lire.")
                } else if spoken {
                    app.voice_issue()
                } else {
                    None
                };
                if let Some(reason) = issue {
                    ui.colored_label(WARN, reason);
                }
                let label = if !spoken {
                    "Créer le plan sans voix"
                } else if app.narrator == Narrator::Eleven {
                    "Créer · ElevenLabs payant"
                } else {
                    "Créer avec la voix locale"
                };
                if primary_wide(ui, issue.is_none() && app.busy.is_none(), label).clicked() {
                    app.start_wan(ctx);
                }
            });
        };
        if ui.available_width() >= 775.0 {
            let width = ui.available_width() - 362.0;
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(width);
                    prompt(ui, self);
                });
                ui.vertical(|ui| create(ui, self));
            });
        } else {
            prompt(ui, self);
            create(ui, self);
        }
    }

    fn start_wan(&mut self, ctx: &egui::Context) {
        let spoken = !self.project.clip_narration.trim().is_empty();
        let voice = if spoken {
            match self.voice() {
                Ok(v) => v,
                Err(e) => return self.fail(e),
            }
        } else {
            Voice::Test
        };
        if let Err(e) = self.project.save(&self.data_dir) {
            return self.fail(e);
        }
        let (project, cfg, root) = (
            self.project.clone(),
            self.cfg.clone(),
            self.data_dir.clone(),
        );
        self.steps = vec![(Step::Frames, StepState::Waiting)];
        if spoken {
            self.steps.push((Step::Voice, StepState::Waiting));
        }
        self.steps.push((Step::Check, StepState::Waiting));
        self.frames = (0, 0);
        self.log.clear();
        self.live = None;
        self.screen = Screen::Generation;
        self.spawn("Création du plan vidéo…", ctx, move |tx, cancel| {
            let r =
                studio_render::clip::produce(&project, &cfg, &voice, &root, &cancel, &mut |e| {
                    let _ = tx.send(Msg::Pipeline(e));
                });
            let _ = tx.send(Msg::Finished(r));
        });
    }
}
