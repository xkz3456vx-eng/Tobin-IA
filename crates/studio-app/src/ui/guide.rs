//! Guided setup. Choosing an option never starts a generation.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Guide {
    Overview,
    Script,
    Voice,
}

fn script_issue(cfg: &Config, key: KeySource, installed: bool) -> Option<&'static str> {
    let c = &cfg.claude;
    if c.connection == Connection::Codex {
        return Some("Codex ne donne pas accès à Claude Opus. Choisissez un accès Claude.");
    }
    if !c.model.starts_with("claude-opus-")
        && c.model != "opus"
        && !c.model.starts_with("claude-3-opus-")
    {
        return Some("Choisissez un modèle Claude Opus dans les options avancées du guide.");
    }
    if cfg.brand.system_prompt() != studio_core::claude::SYSTEM_PROMPT {
        return Some("Rétablissez les consignes d’origine dans les réglages de marque.");
    }
    match c.connection {
        Connection::Api if key == KeySource::Missing => {
            Some("Ajoutez la clé fournie par Anthropic pour écrire votre scénario.")
        }
        Connection::ClaudeCode if !installed => {
            Some("Claude Code est introuvable sur cet ordinateur.")
        }
        _ => None,
    }
}

fn voice_issue(offline: bool, key: KeySource, id: &str) -> Option<&'static str> {
    if offline {
        None
    } else if key == KeySource::Missing {
        Some("Ajoutez votre clé ElevenLabs ou choisissez le mode hors ligne.")
    } else if id.trim().is_empty() {
        Some("Choisissez une voix dans votre compte ElevenLabs.")
    } else {
        None
    }
}

impl App {
    pub(super) fn open_guide(&mut self, tab: Guide) {
        if self.screen != Screen::Guide {
            self.return_screen = self.screen;
        }
        self.guide = tab;
        self.screen = Screen::Guide;
    }

    pub(super) fn script_issue(&self) -> Option<&'static str> {
        script_issue(&self.cfg, self.keys[0], matches!(self.cli, Some(Ok(_))))
    }

    pub(super) fn voice_issue(&self) -> Option<&'static str> {
        voice_issue(self.voice_test, self.keys[1], &self.cfg.elevenlabs.voice_id)
    }

    pub(super) fn guide_screen(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.horizontal_wrapped(|ui| {
            title(ui, "Guide de démarrage", 28.0);
            let back = if self.return_screen == Screen::Settings {
                "Retour aux réglages"
            } else {
                "Retour au projet"
            };
            if ui.button(back).clicked() {
                self.screen = self.return_screen;
            }
        });
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.guide, Guide::Overview, "Premiers pas");
            ui.selectable_value(&mut self.guide, Guide::Script, "1. Écrire le scénario");
            ui.selectable_value(&mut self.guide, Guide::Voice, "2. Paramètres voix");
        });
        ui.add_space(8.0);
        if self.guide != Guide::Script || self.cfg.claude.connection != Connection::Api {
            self.key_input[0].clear();
        }
        if self.guide != Guide::Voice || self.voice_test {
            self.key_input[1].clear();
        }
        if self.guide != Guide::Overview {
            egui::TopBottomPanel::bottom("guide_actions").frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(0,8))).show_inside(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if primary(ui, self.busy.is_none() && self.key_input.iter().all(String::is_empty), "Enregistrer et revenir").clicked() {
                        self.cfg.elevenlabs.offline = self.voice_test;
                        match self.cfg.save() {
                            Ok(()) => {
                                self.refresh_status();
                                self.status = "Préférences enregistrées.".into();
                                self.screen = self.return_screen;
                            }
                            Err(e) => self.fail(e),
                        }
                    }
                    if self.guide == Guide::Script && ui.button("Paramètres voix").clicked() {
                        self.guide = Guide::Voice;
                    }
                });
                if self.key_input.iter().any(|key| !key.is_empty()) {
                    ui.colored_label(WARN, "Enregistrez la clé dans le trousseau ou videz le champ avant de continuer.");
                } else {
                    ui.label(caption("Vos choix s’appliquent tout de suite. Enregistrez-les pour les retrouver au prochain démarrage."));
                }
            });
        }
        egui::ScrollArea::vertical().id_salt(self.guide).show(ui, |ui| {
            ui.set_max_width(ui.available_width().min(840.0));
            match self.guide {
                Guide::Overview => {
                    section(ui, "Vous voulez simplement essayer ?", |ui| {
                        ui.label("Depuis l’accueil, choisissez « Essayer la démo », puis « Ouvrir les 3 scènes ». Le texte et la voix sont déjà fournis.");
                        ui.label("Relisez les scènes et cliquez sur « Créer la vidéo hors ligne ». Vous retrouverez la vidéo et ses sous-titres dans « Aperçu et export ».");
                        if primary(ui, self.busy.is_none(), "Découvrir la démo").clicked() {
                            self.show_demo = true;
                            self.screen = Screen::Subject;
                        }
                    });
                    section(ui, "Pour créer votre propre vidéo", |ui| {
                        ui.label("1. Claude Opus transforme votre idée en scènes. Choisissez comment y accéder, puis décrivez votre sujet en une ou deux phrases.");
                        ui.label("2. Relisez le texte de chaque scène. Pour le faire lire à voix haute, choisissez une voix existante chez ElevenLabs. Vous pouvez aussi garder une vidéo silencieuse.");
                        ui.label("3. Créez la vidéo et ouvrez son dossier. Vous y trouverez le film (.mp4) et les sous-titres (.srt).");
                        if primary(ui, true, "Choisir mon accès à Claude").clicked() {
                            self.show_demo = false;
                            self.guide = Guide::Script;
                        }
                    });
                    ui.label(caption("Au clavier, utilisez Tab et Maj + Tab pour vous déplacer, puis Entrée ou Espace pour choisir. Ctrl + + et Ctrl + − changent la taille de l’interface (Commande sur Mac)."));
                }
                Guide::Script => self.script_guide(ui),
                Guide::Voice => self.voice_guide(ui, ctx),
            }
        });
    }

    fn script_guide(&mut self, ui: &mut egui::Ui) {
        section(ui, "Comment accéder à Claude Opus ?", |ui| {
            ui.label("Claude écrit les scènes à partir de votre sujet. Choisissez un seul moyen de connexion.");
            let before = self.cfg.claude.connection;
            ui.radio_value(
                &mut self.cfg.claude.connection,
                Connection::Api,
                "Avec une clé personnelle fournie par Anthropic",
            );
            ui.radio_value(
                &mut self.cfg.claude.connection,
                Connection::ClaudeCode,
                "Avec Claude Code installé sur cet ordinateur",
            );
            if self.cfg.claude.connection != before {
                self.refresh_status();
            }
            ui.collapsing("J’utilise ChatGPT ou Codex", |ui| {
                ui.label("Codex est un outil d’OpenAI. Votre compte ChatGPT ne donne pas accès à Claude Opus. Vous pouvez essayer la démo sans compte ou choisir un accès Claude ci-dessus.");
            });
            ui.separator();
            match self.cfg.claude.connection {
                Connection::Api => {
                    ui.label("Ouvrez « API Keys » chez Anthropic. Créez une clé pour autoriser le studio à utiliser votre compte, puis collez-la ici.");
                    ui.hyperlink_to(
                        "Ouvrir la console Anthropic",
                        "https://platform.claude.com/settings/keys",
                    );
                    self.key_row(ui, 0, KeyKind::Anthropic);
                    ui.label(caption("Anthropic facture chaque demande à l’usage, séparément de l’abonnement au site Claude."));
                }
                Connection::ClaudeCode => {
                    ui.label("Claude Code est un programme à installer. Connectez-vous une première fois en lançant « claude » dans le terminal. Votre compte doit inclure Opus.");
                    ui.hyperlink_to(
                        "Voir les étapes d’installation",
                        "https://code.claude.com/docs/fr/quickstart",
                    );
                    if ui.button("Rechercher Claude Code").clicked() {
                        self.refresh_status();
                    }
                    ui.label(caption("La détection vérifie l’installation. L’accès à votre compte sera vérifié lors de votre demande, selon votre forfait."));
                }
                Connection::Codex => {}
            }
            if let Some(reason) = self.script_issue() {
                ui.colored_label(WARN, reason);
            } else {
                ui.colored_label(
                    OK,
                    if self.cfg.claude.connection == Connection::Api {
                        "Clé enregistrée"
                    } else {
                        "Claude Code détecté"
                    },
                );
            }
            ui.collapsing("Options avancées du scénario", |ui| {
                if self.cfg.claude.connection == Connection::ClaudeCode {
                    let label = ui.label("Emplacement de Claude Code");
                    if ui
                        .add(
                            input(&mut self.cfg.claude.cli_path).hint_text("Détection automatique"),
                        )
                        .labelled_by(label.id)
                        .changed()
                    {
                        self.cli = None;
                    }
                }
                let label = ui.label("Modèle Claude Opus");
                ui.add(input(&mut self.cfg.claude.model))
                    .labelled_by(label.id);
                if self.cfg.claude.connection == Connection::Api {
                    egui::ComboBox::from_label("Effort de réflexion")
                        .selected_text(&self.cfg.claude.effort)
                        .show_ui(ui, |ui| {
                            for value in ["low", "medium", "high", "xhigh", "max"] {
                                ui.selectable_value(
                                    &mut self.cfg.claude.effort,
                                    value.to_owned(),
                                    value,
                                );
                            }
                        });
                }
            });
        });
    }

    fn voice_guide(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        section(ui, "Qui lira votre texte ?", |ui| {
            ui.radio_value(
                &mut self.voice_test,
                true,
                "Hors ligne · gratuit, sans compte",
            );
            ui.radio_value(
                &mut self.voice_test,
                false,
                "Avec une voix de mon compte ElevenLabs",
            );
            ui.separator();
            if self.voice_test {
                ui.label("Les scènes de démonstration utilisent des enregistrements fournis. Si vous changez leur texte ou écrivez le vôtre, ces passages seront silencieux.");
                ui.label("Les sous-titres sont toujours fournis avec la vidéo.");
                return;
            }
            ui.label("ElevenLabs lit le texte de vos scènes. La création de la voix off utilise les crédits de votre compte.");
            ui.label("1. Dans votre compte, ouvrez « Developers » puis « API Keys ». Copiez votre clé et enregistrez-la ici.");
            ui.hyperlink_to(
                "Ouvrir ElevenLabs",
                "https://elevenlabs.io/app/developers/api-keys",
            );
            self.key_row(ui, 1, KeyKind::ElevenLabs);
            ui.label("2. Affichez les voix de votre compte et choisissez une voix que vous avez le droit d’utiliser.");
            let can = self.keys[1] != KeySource::Missing && self.busy.is_none();
            if ui
                .add_enabled(can, egui::Button::new("Afficher mes voix"))
                .clicked()
            {
                match secrets::get_key(KeyKind::ElevenLabs)
                    .and_then(|k| ElevenLabs::new(&self.cfg.elevenlabs, k))
                {
                    Ok(el) => self.spawn("Lecture de la liste des voix…", ctx, move |tx, _| {
                        let _ = tx.send(Msg::Voices(el.list_voices()));
                    }),
                    Err(e) => self.fail(e),
                }
            }
            let voice = &mut self.cfg.elevenlabs.voice_id;
            if !self.voices.is_empty() {
                let name = self
                    .voices
                    .iter()
                    .find(|(id, _)| id == voice)
                    .map(|(_, name)| name.as_str())
                    .unwrap_or("Choisir une voix");
                egui::ComboBox::from_label("Voix de narration")
                    .selected_text(name)
                    .show_ui(ui, |ui| {
                        for (id, name) in &self.voices {
                            ui.selectable_value(voice, id.clone(), name);
                        }
                    });
            }
            ui.collapsing("Options avancées de la voix", |ui| {
                let label = ui.label("Identifiant de la voix");
                ui.add(input(voice)).labelled_by(label.id);
                let label = ui.label("Modèle de narration");
                ui.add(input(&mut self.cfg.elevenlabs.model_id))
                    .labelled_by(label.id);
            });
            if let Some(reason) = self.voice_issue() {
                ui.colored_label(WARN, reason);
            } else {
                ui.colored_label(OK, "Voix sélectionnée");
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn narration_needs_both_a_key_and_a_voice_only_when_online() {
        assert!(voice_issue(true, KeySource::Missing, "").is_none());
        assert!(voice_issue(false, KeySource::Missing, "voix").is_some());
        assert!(voice_issue(false, KeySource::Keyring, "  ").is_some());
        assert!(voice_issue(false, KeySource::Env, "voix").is_none());
    }

    #[test]
    fn script_selector_checks_the_chosen_connection_only() {
        let mut cfg = Config::default();
        assert!(script_issue(&cfg, KeySource::Missing, true).is_some());
        assert!(script_issue(&cfg, KeySource::Env, false).is_none());
        cfg.claude.connection = Connection::ClaudeCode;
        assert!(script_issue(&cfg, KeySource::Env, false).is_some());
        assert!(script_issue(&cfg, KeySource::Missing, true).is_none());
        cfg.claude.connection = Connection::Codex;
        assert!(script_issue(&cfg, KeySource::Env, true).is_some());
    }

    #[test]
    fn legacy_settings_require_explicit_correction() {
        let mut cfg = Config::default();
        cfg.brand.system_prompt = "Anciennes consignes".into();
        assert!(script_issue(&cfg, KeySource::Keyring, false).is_some());
        cfg.brand.system_prompt.clear();
        cfg.claude.model = "claude-sonnet-4".into();
        assert!(script_issue(&cfg, KeySource::Keyring, false).is_some());
    }
}
