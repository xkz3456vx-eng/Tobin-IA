//! Tableau de bord des statistiques : exports CSV des réseaux et prévisions Timestral.
use super::*;
use studio_core::mistral::Forecast;
use studio_core::stats::{self, Platform, Series};

/// Prévision Timestral affichée pour chaque série (réseau, indicateur).
pub(super) type Forecasts = HashMap<(Platform, String), Forecast>;

const HORIZON: usize = 7;

fn fmt(v: f64) -> String {
    if v.fract().abs() < 1e-9 && v.abs() < 1e15 {
        format!("{v:.0}")
    } else {
        format!("{v:.2}").replace('.', ",")
    }
}

/// Courbe des valeurs, prolongée par la prévision (médiane et bande 10–90 %).
fn chart(ui: &mut egui::Ui, s: &Series, f: Option<&Forecast>) {
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 120.0), egui::Sense::hover());
    let n = s.values.len() + f.map_or(0, |f| f.median.len());
    let all = s
        .values
        .iter()
        .chain(f.into_iter().flat_map(|f| f.low.iter().chain(&f.high)));
    let (lo, hi) = all.fold((f64::MAX, f64::MIN), |(a, b), &v| (a.min(v), b.max(v)));
    let span = if hi > lo { hi - lo } else { 1.0 };
    let pt = |i: usize, v: f64| {
        egui::pos2(
            rect.left() + rect.width() * i as f32 / (n.max(2) - 1) as f32,
            rect.bottom() - rect.height() * ((v - lo) / span) as f32,
        )
    };
    let p = ui.painter();
    p.rect_filled(rect, 8.0, NIGHT);
    let line: Vec<_> = s
        .values
        .iter()
        .enumerate()
        .map(|(i, &v)| pt(i, v))
        .collect();
    p.add(egui::Shape::line(line, Stroke::new(2.0_f32, light_blue())));
    if let Some(f) = f {
        let start = s.values.len() - 1;
        let last = *s.values.last().unwrap_or(&0.0);
        for (k, (l, h)) in f.low.iter().zip(&f.high).enumerate() {
            p.line_segment(
                [pt(start + k + 1, *l), pt(start + k + 1, *h)],
                Stroke::new(6.0_f32, MINT.gamma_multiply(0.25)),
            );
        }
        let fc: Vec<_> = std::iter::once(pt(start, last))
            .chain(
                f.median
                    .iter()
                    .enumerate()
                    .map(|(k, &v)| pt(start + k + 1, v)),
            )
            .collect();
        p.add(egui::Shape::dashed_line(
            &fc,
            Stroke::new(2.0_f32, MINT),
            6.0,
            4.0,
        ));
    }
    resp.on_hover_text(format!("Minimum {} · maximum {}", fmt(lo), fmt(hi)));
}

impl App {
    pub(super) fn add_stats(&mut self, new: Vec<Series>, source: &str) {
        if new.is_empty() {
            self.status = format!("{source} connecté.");
            return;
        }
        let names: Vec<String> = new.iter().map(|s| s.metric.clone()).collect();
        for s in &new {
            self.forecasts.remove(&(s.platform, s.metric.clone()));
        }
        stats::merge(&mut self.stats, new);
        match stats::save(&self.data_dir, &self.stats) {
            Ok(()) => self.status = format!("{source} : {} mis à jour.", names.join(", ")),
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    fn import_stats(&mut self, path: &std::path::Path) {
        let r = std::fs::read_to_string(path)
            .map_err(StudioError::from)
            .and_then(|t| stats::parse_csv(self.stats_platform, &t));
        match r {
            Ok(new) => {
                self.add_stats(new, self.stats_platform.name());
                self.stats_path.clear();
            }
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    fn youtube_section(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        section(ui, "YouTube : connexion directe (lecture seule)", |ui| {
            ui.label(caption("Le studio lit les statistiques de votre chaîne sans rien publier. Une seule préparation est nécessaire dans la console Google Cloud :"));
            ui.collapsing("Préparer l’accès Google (environ 10 minutes, gratuit)", |ui| {
                ui.label("1. Créez un projet, puis activez « YouTube Analytics API » et « YouTube Data API v3 ».");
                ui.label("2. Dans « Écran de consentement OAuth », choisissez « Externe » et ajoutez votre adresse comme utilisateur test.");
                ui.label("3. Dans « Identifiants », créez un « ID client OAuth » de type « Application de bureau ».");
                ui.label("4. Copiez l’ID client ci-dessous et enregistrez le secret du client dans le trousseau.");
                ui.hyperlink_to("Ouvrir la console Google Cloud", "https://console.cloud.google.com/apis/credentials");
            });
            ui.horizontal_wrapped(|ui| {
                let label = ui.label("ID client");
                if ui
                    .add(
                        input(&mut self.cfg.youtube.client_id)
                            .hint_text("…apps.googleusercontent.com")
                            .desired_width(380.0),
                    )
                    .labelled_by(label.id)
                    .lost_focus()
                {
                    if let Err(e) = self.cfg.save() {
                        self.error = Some(e.to_string());
                    }
                }
            });
            self.key_row(ui, 3, KeyKind::GoogleClientSecret);
            let connected = self.keys[4] != KeySource::Missing;
            ui.label(caption(if connected {
                "Chaîne connectée."
            } else {
                "Chaîne non connectée."
            }));
            let ready = self.busy.is_none()
                && !self.cfg.youtube.client_id.trim().is_empty()
                && self.keys[3] != KeySource::Missing;
            ui.horizontal_wrapped(|ui| {
                if primary(
                    ui,
                    ready,
                    if connected {
                        "Reconnecter YouTube"
                    } else {
                        "Connecter YouTube"
                    },
                )
                .on_hover_text("Ouvre la page de connexion Google dans votre navigateur.")
                .clicked()
                {
                    let yt = self.cfg.youtube.clone();
                    self.spawn(
                        "Connexion à YouTube dans le navigateur…",
                        ctx,
                        move |tx, cancel| {
                            let open = |url: &str| open_path(std::path::Path::new(url));
                            let r = yt.connect(open, &cancel).and_then(|()| yt.fetch(90));
                            let _ = tx.send(Msg::Social("YouTube", r));
                        },
                    );
                }
                if ui
                    .add_enabled(
                        ready && connected,
                        egui::Button::new("Actualiser (90 derniers jours)"),
                    )
                    .clicked()
                {
                    let yt = self.cfg.youtube.clone();
                    self.spawn("Lecture des statistiques YouTube…", ctx, move |tx, _| {
                        let _ = tx.send(Msg::Social("YouTube", yt.fetch(90)));
                    });
                }
                if connected
                    && ui
                        .add_enabled(self.busy.is_none(), egui::Button::new("Déconnecter"))
                        .clicked()
                {
                    if let Err(e) = secrets::delete_key(KeyKind::YouTube) {
                        self.error = Some(e.to_string());
                    }
                    self.refresh_status();
                }
            });
        });
    }

    fn instagram_section(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        section(ui, "Instagram : connexion directe (lecture seule)", |ui| {
            ui.label(caption("Pour un compte professionnel (entreprise ou créateur). Le studio lit le nombre d’abonnés et les comptes touchés sur 30 jours, sans rien publier."));
            ui.collapsing("Obtenir le jeton Instagram (environ 10 minutes, gratuit)", |ui| {
                ui.label("1. Sur developers.facebook.com, créez une application de type « Entreprise » et ajoutez le produit Instagram.");
                ui.label("2. Ouvrez « Configuration de l’API avec la connexion professionnelle Instagram » et ajoutez votre compte.");
                ui.label("3. Cliquez sur « Générer un jeton » à côté du compte et acceptez les autorisations de base et de statistiques.");
                ui.label("4. Collez le jeton ci-dessous. Valable 60 jours, il est renouvelé à chaque actualisation.");
                ui.hyperlink_to("Ouvrir le tableau de bord Meta", "https://developers.facebook.com/apps/");
            });
            self.key_row(ui, 5, KeyKind::Instagram);
            let ready = self.busy.is_none() && self.keys[5] != KeySource::Missing;
            if primary(ui, ready, "Actualiser Instagram").clicked() {
                let (cfg, previous) = (
                    self.cfg.instagram.clone(),
                    self.stats
                        .iter()
                        .find(|s| {
                            s.platform == Platform::Instagram
                                && s.metric == studio_core::instagram::FOLLOWERS
                        })
                        .cloned(),
                );
                self.spawn(
                    "Lecture des statistiques Instagram…",
                    ctx,
                    move |tx, _| {
                        let r = cfg.fetch(previous.as_ref());
                        let _ = tx.send(Msg::Social("Instagram", r));
                    },
                );
            }
            ui.label(caption("Le nombre d’abonnés est relevé à chaque actualisation : la courbe se construit au fil des jours."));
        });
    }

    fn facebook_section(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        section(ui, "Facebook : connexion directe (lecture seule)", |ui| {
            ui.label(caption("Pour une Page que vous administrez. Le studio lit les abonnés, les vues du contenu, les interactions et les visites sur 90 jours, sans rien publier."));
            ui.collapsing("Obtenir un jeton de Page sans expiration (environ 10 minutes, gratuit)", |ui| {
                ui.label("1. Sur developers.facebook.com, créez une application de type « Entreprise ».");
                ui.label("2. Dans l’Explorateur de l’API Graph, choisissez l’application et ajoutez pages_show_list, pages_read_engagement et read_insights, puis générez un jeton.");
                ui.label("3. Dans l’outil de débogage des jetons, cliquez sur « Prolonger le jeton d’accès ».");
                ui.label("4. Revenez dans l’Explorateur avec ce jeton prolongé, interrogez me/accounts et copiez le champ access_token de votre Page.");
                ui.horizontal_wrapped(|ui| {
                    ui.hyperlink_to("Explorateur de l’API Graph", "https://developers.facebook.com/tools/explorer/");
                    ui.hyperlink_to("Outil de débogage des jetons", "https://developers.facebook.com/tools/debug/accesstoken/");
                });
            });
            self.key_row(ui, 6, KeyKind::Facebook);
            let ready = self.busy.is_none() && self.keys[6] != KeySource::Missing;
            if primary(ui, ready, "Actualiser Facebook").clicked() {
                let cfg = self.cfg.facebook.clone();
                self.spawn("Lecture des statistiques Facebook…", ctx, move |tx, _| {
                    let _ = tx.send(Msg::Social("Facebook", cfg.fetch()));
                });
            }
        });
    }

    fn tiktok_section(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        section(ui, "TikTok : connexion directe (lecture seule)", |ui| {
            ui.label(caption("Le studio relève les abonnés, les j’aime reçus, le nombre de vidéos et les vues des 20 dernières vidéos à chaque actualisation, sans rien publier."));
            ui.collapsing("Préparer l’accès TikTok (application gratuite, validation par TikTok)", |ui| {
                ui.label("1. Sur developers.tiktok.com, créez une application et ajoutez les produits Login Kit (plateforme Bureau) et Display API.");
                ui.label("2. Dans Login Kit, enregistrez l’adresse de retour http://127.0.0.1:*/callback/ et demandez user.info.basic, user.info.stats et video.list.");
                ui.label("3. Pour essayer tout de suite, utilisez le mode Sandbox et ajoutez votre compte comme utilisateur cible. Pour vos clients, soumettez l’application à la validation de TikTok.");
                ui.label("4. Copiez la clé du client ci-dessous et enregistrez le secret du client dans le trousseau.");
                ui.monospace("http://127.0.0.1:*/callback/");
                ui.hyperlink_to("Ouvrir TikTok for Developers", "https://developers.tiktok.com/apps/");
            });
            ui.horizontal_wrapped(|ui| {
                let label = ui.label("Clé du client");
                if ui
                    .add(input(&mut self.cfg.tiktok.client_key).desired_width(320.0))
                    .labelled_by(label.id)
                    .lost_focus()
                {
                    if let Err(e) = self.cfg.save() {
                        self.error = Some(e.to_string());
                    }
                }
            });
            self.key_row(ui, 7, KeyKind::TikTokSecret);
            let connected = self.keys[8] != KeySource::Missing;
            ui.label(caption(if connected {
                "Compte connecté."
            } else {
                "Compte non connecté."
            }));
            let ready = self.busy.is_none()
                && !self.cfg.tiktok.client_key.trim().is_empty()
                && self.keys[7] != KeySource::Missing;
            let previous: Vec<Series> = self
                .stats
                .iter()
                .filter(|s| s.platform == Platform::TikTok)
                .cloned()
                .collect();
            ui.horizontal_wrapped(|ui| {
                if primary(
                    ui,
                    ready,
                    if connected {
                        "Reconnecter TikTok"
                    } else {
                        "Connecter TikTok"
                    },
                )
                .on_hover_text("Ouvre la page de connexion TikTok dans votre navigateur.")
                .clicked()
                {
                    let (tt, previous) = (self.cfg.tiktok.clone(), previous.clone());
                    self.spawn(
                        "Connexion à TikTok dans le navigateur…",
                        ctx,
                        move |tx, cancel| {
                            let open = |url: &str| open_path(std::path::Path::new(url));
                            let r = tt.connect(open, &cancel).and_then(|()| tt.fetch(&previous));
                            let _ = tx.send(Msg::Social("TikTok", r));
                        },
                    );
                }
                if ui
                    .add_enabled(ready && connected, egui::Button::new("Actualiser TikTok"))
                    .clicked()
                {
                    let tt = self.cfg.tiktok.clone();
                    self.spawn("Lecture des statistiques TikTok…", ctx, move |tx, _| {
                        let _ = tx.send(Msg::Social("TikTok", tt.fetch(&previous)));
                    });
                }
                if connected
                    && ui
                        .add_enabled(self.busy.is_none(), egui::Button::new("Déconnecter"))
                        .clicked()
                {
                    if let Err(e) = secrets::delete_key(KeyKind::TikTok) {
                        self.error = Some(e.to_string());
                    }
                    self.refresh_status();
                }
            });
        });
    }

    fn x_section(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        use studio_core::x::COST_PER_REFRESH;
        section(ui, "X : connexion directe (lecture seule, payante)", |ui| {
            ui.label(caption(format!("Le studio relève les abonnés, le nombre de posts et les impressions des 20 derniers posts. L’API X est facturée à l’usage par X : {COST_PER_REFRESH} par actualisation, prélevés sur vos crédits X. La connexion elle-même est gratuite.")));
            ui.collapsing("Préparer l’accès X (environ 10 minutes)", |ui| {
                ui.label("1. Sur console.x.com, créez une application et activez OAuth 2.0 avec le type « Native App » (aucun secret).");
                ui.label("2. Déclarez exactement cette adresse de retour, avec le même port que ci-dessous :");
                ui.monospace(format!("http://127.0.0.1:{}/callback", self.cfg.x.port));
                ui.label("3. Achetez des crédits et fixez une limite de dépense dans la console X.");
                ui.label("4. Copiez l’identifiant du client OAuth 2.0 ci-dessous.");
                ui.hyperlink_to("Ouvrir la console X", "https://console.x.com/");
            });
            let mut changed = false;
            egui::Grid::new("x_grid")
                .num_columns(2)
                .spacing([12.0, 8.0])
                .show(ui, |ui| {
                    ui.label("ID client");
                    changed |= ui
                        .add(input(&mut self.cfg.x.client_id).desired_width(320.0))
                        .lost_focus();
                    ui.end_row();
                    ui.label("Port de retour");
                    changed |= ui
                        .add(egui::DragValue::new(&mut self.cfg.x.port).range(1024..=65535))
                        .changed();
                    ui.end_row();
                });
            changed |= ui
                .checkbox(&mut self.cfg.x.accept_costs, format!("J’accepte que chaque actualisation soit facturée par X ({COST_PER_REFRESH})"))
                .changed();
            if changed {
                if let Err(e) = self.cfg.save() {
                    self.error = Some(e.to_string());
                }
            }
            let connected = self.keys[9] != KeySource::Missing;
            ui.label(caption(if connected {
                "Compte connecté."
            } else {
                "Compte non connecté."
            }));
            let ready = self.busy.is_none() && !self.cfg.x.client_id.trim().is_empty();
            let previous: Vec<Series> = self
                .stats
                .iter()
                .filter(|s| s.platform == Platform::X)
                .cloned()
                .collect();
            ui.horizontal_wrapped(|ui| {
                if primary(
                    ui,
                    ready,
                    if connected {
                        "Reconnecter X"
                    } else {
                        "Connecter X"
                    },
                )
                .on_hover_text("Ouvre la page de connexion X dans votre navigateur. Gratuit.")
                .clicked()
                {
                    let x = self.cfg.x.clone();
                    self.spawn(
                        "Connexion à X dans le navigateur…",
                        ctx,
                        move |tx, cancel| {
                            let r = x
                                .connect(|url: &str| open_path(std::path::Path::new(url)), &cancel)
                                .map(|()| Vec::new());
                            let _ = tx.send(Msg::Social("X", r));
                        },
                    );
                }
                if ui
                    .add_enabled(
                        ready && connected && self.cfg.x.accept_costs,
                        egui::Button::new(format!("Actualiser X ({COST_PER_REFRESH})")),
                    )
                    .clicked()
                {
                    let x = self.cfg.x.clone();
                    self.spawn("Lecture des statistiques X…", ctx, move |tx, _| {
                        let _ = tx.send(Msg::Social("X", x.fetch(&previous)));
                    });
                }
                if connected
                    && ui
                        .add_enabled(self.busy.is_none(), egui::Button::new("Déconnecter"))
                        .clicked()
                {
                    if let Err(e) = secrets::delete_key(KeyKind::X) {
                        self.error = Some(e.to_string());
                    }
                    self.refresh_status();
                }
            });
        });
    }

    pub(super) fn stats_screen(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let dropped = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .find(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("csv")))
        });
        if let Some(p) = dropped {
            self.import_stats(&p);
        }
        section(ui, "Importer des statistiques", |ui| {
            ui.label(caption("Exportez vos statistiques au format CSV depuis Meta Business Suite (Instagram, Facebook), YouTube Studio, TikTok Studio ou X Analytics. Choisissez le réseau, puis glissez le fichier ici ou indiquez son chemin. Rien n’est envoyé en ligne."));
            ui.horizontal_wrapped(|ui| {
                ui.label("Réseau");
                combo(
                    ui,
                    "stats_platform",
                    &mut self.stats_platform,
                    Platform::ALL,
                    Platform::name,
                );
                ui.add(
                    input(&mut self.stats_path)
                        .hint_text("Chemin du fichier .csv")
                        .desired_width(320.0),
                );
                let path = PathBuf::from(self.stats_path.trim());
                if primary(ui, !self.stats_path.trim().is_empty(), "Importer").clicked() {
                    self.import_stats(&path);
                }
            });
        });
        if self.stats.is_empty() {
            card(ui, |ui| {
                ui.label("Aucune statistique pour l’instant. Importez un export CSV ou connectez un réseau ci-dessous.");
            });
            ui.add_space(14.0);
        }
        let mut remove = None;
        let mut forecast = None;
        for &platform in Platform::ALL {
            let list: Vec<(usize, &Series)> = self
                .stats
                .iter()
                .enumerate()
                .filter(|(_, s)| s.platform == platform)
                .collect();
            if list.is_empty() {
                continue;
            }
            section(ui, platform.name(), |ui| {
                for (i, s) in list {
                    let (first, last) = (s.values[0], *s.values.last().unwrap_or(&0.0));
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(&s.metric).strong());
                        ui.label(caption(format!(
                            "{} → {} · {} ({}{} sur {} relevés)",
                            s.labels.first().map_or("", String::as_str),
                            s.labels.last().map_or("", String::as_str),
                            fmt(last),
                            if last >= first { "+" } else { "" },
                            fmt(last - first),
                            s.values.len()
                        )));
                    });
                    let f = self.forecasts.get(&(s.platform, s.metric.clone()));
                    chart(ui, s, f);
                    if let Some(f) = f {
                        ui.label(caption(format!(
                            "Prévision Timestral à {HORIZON} pas : {} (entre {} et {} dans 80 % des cas).",
                            fmt(*f.median.last().unwrap_or(&0.0)),
                            fmt(*f.low.last().unwrap_or(&0.0)),
                            fmt(*f.high.last().unwrap_or(&0.0))
                        )));
                    }
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(
                                self.busy.is_none() && s.values.len() >= 3,
                                egui::Button::new("Prévoir avec Timestral"),
                            )
                            .on_hover_text("Calcul local sur cet ordinateur (Réglages → Mistral).")
                            .clicked()
                        {
                            forecast = Some(i);
                        }
                        if ui.button("Retirer").clicked() {
                            remove = Some(i);
                        }
                    });
                    ui.add_space(10.0);
                }
            });
        }
        if let Some(i) = forecast {
            let (s, t) = (self.stats[i].clone(), self.cfg.timestral.clone());
            self.spawn("Timestral calcule la prévision…", ctx, move |tx, _| {
                let r = t.forecast(&s.values, HORIZON);
                let _ = tx.send(Msg::Forecast(s.platform, s.metric, r));
            });
        }
        if let Some(i) = remove {
            let s = self.stats.remove(i);
            self.forecasts.remove(&(s.platform, s.metric));
            if let Err(e) = stats::save(&self.data_dir, &self.stats) {
                self.error = Some(e.to_string());
            }
        }
        // Account connections come after the figures: they are set up once, read every day.
        title(ui, "Connecter les réseaux", 21.0);
        ui.add_space(8.0);
        self.youtube_section(ui, ctx);
        self.instagram_section(ui, ctx);
        self.facebook_section(ui, ctx);
        self.tiktok_section(ui, ctx);
        self.x_section(ui, ctx);
    }
}
