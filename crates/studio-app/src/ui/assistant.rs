//! Assistant marketing : conversation, mémoire visible et effaçable, dictée par fichier (Voxtral).
use super::*;
use studio_core::assistant::Provider;
use studio_core::mistral::VoxtralMode;

const AUDIO: &[&str] = &["wav", "mp3", "m4a", "ogg", "webm", "flac"];

impl App {
    fn forecasts_text(&self) -> String {
        self.forecasts
            .iter()
            .map(|((platform, metric), f)| {
                format!(
                    "{} · {metric} : dans {} pas, médiane {:.0} (entre {:.0} et {:.0} dans 80 % des cas)",
                    platform.name(),
                    f.median.len(),
                    f.median.last().unwrap_or(&0.0),
                    f.low.last().unwrap_or(&0.0),
                    f.high.last().unwrap_or(&0.0)
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn transcribe(&mut self, path: std::path::PathBuf, ctx: &egui::Context) {
        let v = self.cfg.voxtral.clone();
        self.spawn("Voxtral transcrit l’audio…", ctx, move |tx, _| {
            let r = std::fs::read(&path)
                .map_err(StudioError::from)
                .and_then(|audio| v.transcribe(&audio, &path.display().to_string()));
            let _ = tx.send(Msg::Transcript(r));
        });
    }

    fn microphone(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        match &self.recording {
            None => {
                if ui
                    .add_enabled(self.busy.is_none(), egui::Button::new("Parler au micro"))
                    .on_hover_text(
                        "Enregistre votre voix, puis Voxtral la transcrit dans la question.",
                    )
                    .clicked()
                {
                    match super::mic::Recording::start() {
                        Ok(r) => self.recording = Some(r),
                        Err(e) => self.error = Some(e),
                    }
                }
            }
            Some(r) => {
                let s = r.started.elapsed().as_secs();
                ui.label(
                    RichText::new(format!("Enregistrement en cours… {}:{:02}", s / 60, s % 60))
                        .color(ERR),
                );
                ctx.request_repaint_after(std::time::Duration::from_millis(250));
                if primary(ui, true, "Arrêter et transcrire").clicked() {
                    let wav = self
                        .recording
                        .take()
                        .map(super::mic::Recording::finish)
                        .unwrap_or_default();
                    let v = self.cfg.voxtral.clone();
                    self.spawn("Voxtral transcrit votre voix…", ctx, move |tx, _| {
                        let _ = tx.send(Msg::Transcript(v.transcribe(&wav, "micro.wav")));
                    });
                }
                if ui.button("Annuler").clicked() {
                    self.recording = None;
                }
            }
        }
    }

    pub(super) fn assistant_screen(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let dropped = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .find(|p| {
                    p.extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|e| AUDIO.contains(&e.to_ascii_lowercase().as_str()))
                })
        });
        if let (Some(p), true) = (
            dropped,
            self.busy.is_none() && self.cfg.voxtral.mode != VoxtralMode::Off,
        ) {
            self.transcribe(p, ctx);
        }

        section(ui, "Modèle de l’assistant", |ui| {
            let a = &mut self.cfg.assistant;
            let mut changed = combo(
                ui,
                "assistant_provider",
                &mut a.provider,
                Provider::ALL,
                Provider::name,
            );
            egui::Grid::new("assistant_grid")
                .num_columns(2)
                .spacing([12.0, 8.0])
                .show(ui, |ui| {
                    match a.provider {
                        Provider::Local => {
                            ui.label("Port local");
                            changed |= ui
                                .add(egui::DragValue::new(&mut a.local_port).range(1..=65535))
                                .changed();
                            ui.end_row();
                            ui.label("Modèle");
                            changed |= ui
                                .add(
                                    input(&mut a.local_model)
                                        .hint_text("par exemple mistral-small3.2")
                                        .desired_width(300.0),
                                )
                                .lost_focus();
                        }
                        Provider::Mistral => {
                            ui.label("Modèle");
                            changed |= ui
                                .add(input(&mut a.mistral_model).desired_width(300.0))
                                .lost_focus();
                        }
                        Provider::Claude | Provider::ClaudeCode => {
                            ui.label("Modèle");
                            changed |= ui
                                .add(input(&mut a.claude_model).desired_width(300.0))
                                .lost_focus();
                        }
                    }
                    ui.end_row();
                });
            if changed {
                if let Err(e) = self.cfg.save() {
                    self.error = Some(e.to_string());
                }
            }
            match self.cfg.assistant.provider {
                Provider::Local => {
                    ui.label(caption("Gratuit : un modèle ouvert tourne sur cet ordinateur (Ollama, LM Studio…) et rien ne quitte la machine. Exemple : ollama pull mistral-small3.2, puis indiquez ce nom."));
                }
                Provider::Mistral => {
                    ui.label(caption("Chaque question est facturée par Mistral. La question, la mémoire et le résumé des statistiques sont envoyés à Mistral."));
                    self.key_row(ui, 2, KeyKind::Mistral);
                }
                Provider::ClaudeCode => {
                    ui.label(caption("Passe par Claude Code et votre abonnement Claude, sans clé API. Lancez « claude » une fois dans un terminal pour vous connecter. La question, la mémoire et le résumé des statistiques sont envoyés à Anthropic."));
                }
                Provider::Claude => {
                    ui.label(caption("Chaque question est facturée par Anthropic. La question, la mémoire et le résumé des statistiques sont envoyés à Anthropic."));
                    self.key_row(ui, 0, KeyKind::Anthropic);
                }
            }
        });

        section(ui, "Mémoire de l’assistant", |ui| {
            ui.label(caption("L’assistant retient ici ce qu’il apprend sur votre activité. Chaque élément reste visible et peut être oublié."));
            if self.brain.facts.is_empty() {
                ui.label("Rien en mémoire pour l’instant.");
            }
            let mut forget = None;
            for (i, f) in self.brain.facts.iter().enumerate() {
                ui.horizontal_wrapped(|ui| {
                    if ui.small_button("Oublier").clicked() {
                        forget = Some(i);
                    }
                    ui.label(format!("{} ", f.text));
                    ui.label(caption(&f.date));
                });
            }
            let mut clear = false;
            if !self.brain.history.is_empty() && ui.button("Effacer la conversation").clicked() {
                clear = true;
            }
            if forget.is_some() || clear {
                if let Some(i) = forget {
                    self.brain.facts.remove(i);
                }
                if clear {
                    self.brain.history.clear();
                }
                if let Err(e) = self.brain.save(&self.data_dir) {
                    self.error = Some(e.to_string());
                }
            }
        });

        card(ui, |ui| {
            if self.brain.history.is_empty() {
                ui.label(caption("Posez une question sur vos statistiques, par exemple : « Quel réseau progresse le plus et que dois-je publier cette semaine ? » L’assistant reçoit le résumé de l’écran Statistiques et les prévisions déjà calculées."));
            }
            for t in &self.brain.history {
                let me = t.role == "user";
                ui.label(
                    RichText::new(if me { "Vous" } else { "Assistant" })
                        .strong()
                        .color(if me { TEXT } else { light_blue() }),
                );
                ui.add(egui::Label::new(&t.content).selectable(true));
                ui.add_space(8.0);
            }
        });
        ui.add_space(14.0);

        card(ui, |ui| {
            let label = ui.label("Votre question");
            ui.add(
                egui::TextEdit::multiline(&mut self.question)
                    .desired_rows(3)
                    .desired_width(f32::INFINITY)
                    .hint_text("Écrivez ou dictez votre question…"),
            )
            .labelled_by(label.id);
            ui.horizontal_wrapped(|ui| {
                let can = self.busy.is_none() && !self.question.trim().is_empty();
                if primary(ui, can, "Envoyer")
                    .on_hover_text(self.cfg.assistant.provider.name())
                    .clicked()
                {
                    let question = std::mem::take(&mut self.question);
                    let (cfg, brain, summary, forecasts) = (
                        self.cfg.assistant.clone(),
                        self.brain.clone(),
                        studio_core::stats::summary(&self.stats),
                        self.forecasts_text(),
                    );
                    self.spawn("L’assistant réfléchit…", ctx, move |tx, _| {
                        let r = cfg.ask(&brain, &summary, &forecasts, &question);
                        let _ = tx.send(Msg::Assistant(question, r));
                    });
                }
                ui.label(caption(self.cfg.assistant.provider.name()));
            });
            if self.cfg.voxtral.mode == VoxtralMode::Off {
                ui.label(caption(
                    "Pour dicter, activez Voxtral dans Réglages → Mistral.",
                ));
            } else {
                ui.horizontal_wrapped(|ui| self.microphone(ui, ctx));
                ui.horizontal_wrapped(|ui| {
                    ui.add(
                        input(&mut self.audio_path)
                            .hint_text("Fichier audio (wav, mp3, m4a…) ou glissez-le ici")
                            .desired_width(320.0),
                    );
                    let path = PathBuf::from(self.audio_path.trim());
                    if ui
                        .add_enabled(
                            self.busy.is_none() && !self.audio_path.trim().is_empty(),
                            egui::Button::new("Dicter avec Voxtral"),
                        )
                        .clicked()
                    {
                        self.transcribe(path, ctx);
                    }
                });
                if self.cfg.voxtral.mode == VoxtralMode::Api {
                    ui.label(caption(
                        "Transcription facturée par Mistral à la minute d’audio.",
                    ));
                }
            }
        });
    }
}
