//! Réglages Mistral : Voxtral (parler à l’assistant) et Timestral (prévisions). Désactivés par défaut.
use super::*;
use studio_core::mistral::VoxtralMode;

impl App {
    pub(super) fn mistral_settings(&mut self, ui: &mut egui::Ui) {
        section(ui, "Parler à l’assistant avec Voxtral", |ui| {
            ui.label(caption(
                "Voxtral transcrit ce que vous dites. Il ne crée ni ne clone aucune voix.",
            ));
            let v = &mut self.cfg.voxtral;
            ui.horizontal_wrapped(|ui| {
                ui.radio_value(&mut v.mode, VoxtralMode::Off, "Désactivé");
                ui.radio_value(&mut v.mode, VoxtralMode::Api, "API Mistral (facturée)");
                ui.radio_value(
                    &mut v.mode,
                    VoxtralMode::Local,
                    "Serveur sur cet ordinateur",
                );
            });
            egui::Grid::new("voxtral_grid")
                .num_columns(2)
                .spacing([12.0, 8.0])
                .show(ui, |ui| {
                    match v.mode {
                        VoxtralMode::Api => {
                            ui.label("Modèle");
                            ui.add(input(&mut v.api_model).desired_width(300.0));
                            ui.end_row();
                        }
                        VoxtralMode::Local => {
                            ui.label("Port local");
                            ui.add(egui::DragValue::new(&mut v.local_port).range(1..=65535));
                            ui.end_row();
                            ui.label("Modèle");
                            ui.add(input(&mut v.local_model).desired_width(300.0));
                            ui.end_row();
                        }
                        VoxtralMode::Off => {}
                    }
                    if v.mode != VoxtralMode::Off {
                        ui.label("Langue");
                        ui.add(
                            input(&mut v.language)
                                .hint_text("fr, vide = automatique")
                                .desired_width(160.0),
                        );
                        ui.end_row();
                    }
                });
            match self.cfg.voxtral.mode {
                VoxtralMode::Api => {
                    ui.label(caption("Chaque transcription est facturée par Mistral à la minute d’audio. Créez une clé dans la console Mistral, rubrique API Keys."));
                    self.key_row(ui, 2, KeyKind::Mistral);
                }
                VoxtralMode::Local => {
                    ui.label(caption(
                        "Exemple avec vLLM (carte graphique d’environ 10 Go recommandée) :",
                    ));
                    ui.monospace("vllm serve mistralai/Voxtral-Mini-3B-2507 --tokenizer_mode mistral --config_format mistral --load_format mistral");
                }
                VoxtralMode::Off => {}
            }
        });
        section(ui, "Prévisions avec Timestral", |ui| {
            ui.label(caption("Timestral prévoit l’évolution d’une série de chiffres (abonnés, vues…) sur cet ordinateur, sans carte graphique. Il faut Python 3.10 ou plus récent."));
            ui.monospace("pip install git+https://github.com/mistralai/timestral.git");
            let t = &mut self.cfg.timestral;
            egui::Grid::new("timestral_grid")
                .num_columns(2)
                .spacing([12.0, 8.0])
                .show(ui, |ui| {
                    ui.label("Python");
                    ui.add(
                        input(&mut t.python)
                            .hint_text("vide = python3")
                            .desired_width(300.0),
                    );
                    ui.end_row();
                    ui.label("Modèle");
                    ui.add(input(&mut t.model).desired_width(300.0));
                    ui.end_row();
                });
            ui.checkbox(
                &mut t.offline,
                "Hors ligne : utiliser seulement le modèle déjà téléchargé",
            );
            ui.label(caption(
                "Essai en ligne de commande : tobin-studio prevoir chiffres.csv --horizon 7",
            ));
        });
    }
}
