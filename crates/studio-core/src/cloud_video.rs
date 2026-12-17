//! Realistic shot from a text description: the user chooses the engine (decision of 17/12/2026).
//! - Wan 2.2 on this computer (ComfyUI, free), see `local.rs`;
//! - Google: Veo left the Gemini API on 22/10/2026; its official replacement there is
//!   `gemini-omni-1.2-flash` (Interactions API). Flow has no API: a clip made in Flow is imported;
//! - Grok Imagine (xAI), asynchronous request then download;
//! - an MP4 made elsewhere (Flow, Grok app…), imported as is.
//!
//! Only the shot description is sent. Paid engines run only after the cost acknowledgement.
use crate::model::Format;
use crate::secrets::{get_key, redact, ExposeSecret, KeyKind, SecretString};
use crate::{Result, StudioError};
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const MAX_VIDEO: u64 = 500 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Engine {
    #[default]
    Wan,
    Google,
    Grok,
    Import,
}

impl Engine {
    pub const ALL: &'static [Engine] = &[Engine::Wan, Engine::Google, Engine::Grok, Engine::Import];
    pub fn name(self) -> &'static str {
        match self {
            Engine::Wan => "Wan 2.2 (sur cet ordinateur, gratuit)",
            Engine::Google => "Google Gemini Omni, remplaçant de Veo (payant)",
            Engine::Grok => "Grok Imagine (payant)",
            Engine::Import => "Importer un MP4 (Flow, Grok…)",
        }
    }
    pub fn paid(self) -> bool {
        matches!(self, Engine::Google | Engine::Grok)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct RealisticCfg {
    pub engine: Engine,
    pub google_model: String,
    pub grok_model: String,
    /// Grok: "480p", "720p" or "1080p".
    pub grok_resolution: String,
    /// Grok: 1 to 15 seconds.
    pub duration_s: u32,
    /// MP4 created elsewhere, for `Engine::Import`.
    pub import_path: String,
    /// The user accepted the per-second billing of the chosen paid engine.
    pub accept_costs: bool,
    pub timeout_s: u64,
}

impl Default for RealisticCfg {
    fn default() -> Self {
        Self {
            engine: Engine::Wan,
            google_model: "gemini-omni-1.2-flash".into(),
            grok_model: "grok-imagine-video-1.5-lite".into(),
            grok_resolution: "720p".into(),
            duration_s: 6,
            import_path: String::new(),
            accept_costs: false,
            timeout_s: 900,
        }
    }
}

fn aspect(format: Format) -> &'static str {
    match format {
        Format::Vertical => "9:16",
        Format::Horizontal => "16:9",
    }
}

fn api_error(service: &'static str, status: u16, body: &str, key: &SecretString) -> StudioError {
    let message = match status {
        401 | 403 => "clé refusée ou sans accès à ce modèle.".into(),
        402 | 429 => "crédits épuisés ou limite atteinte chez le fournisseur.".into(),
        404 => "modèle introuvable : vérifiez son nom dans les réglages.".into(),
        _ => redact(body, key).chars().take(300).collect(),
    };
    StudioError::Api {
        service,
        status,
        message,
    }
}

fn wait(cancel: &AtomicBool, deadline: Instant, service: &'static str) -> Result<()> {
    if cancel.load(Ordering::Relaxed) {
        return Err(StudioError::Cancelled);
    }
    if Instant::now() > deadline {
        return Err(StudioError::Network {
            service,
            message: "le plan n’est pas arrivé à temps. Vérifiez votre compte avant de relancer : une relance serait facturée à nouveau.".into(),
        });
    }
    std::thread::sleep(Duration::from_secs(5));
    Ok(())
}

fn read_json(r: ureq::Response) -> Result<Value> {
    let mut buf = Vec::new();
    r.into_reader().take(MAX_VIDEO).read_to_end(&mut buf)?;
    Ok(serde_json::from_slice(&buf).unwrap_or(Value::Null))
}

impl RealisticCfg {
    /// Cost shown before a paid generation (rates checked on 17/12/2026).
    pub fn cost_hint(&self) -> String {
        match self.engine {
            Engine::Google => {
                "environ 0,07 $ par seconde de vidéo en 720p (facturé par Google)".into()
            }
            Engine::Grok => {
                let per_s = match (self.grok_model.trim(), self.grok_resolution.trim()) {
                    ("grok-imagine-video-1.5-lite", "480p") => 0.02,
                    ("grok-imagine-video-1.5-lite", "1080p") => 0.14,
                    ("grok-imagine-video-1.5-lite", _) => 0.03,
                    ("grok-imagine-video-1.5", "480p") => 0.08,
                    ("grok-imagine-video-1.5", "1080p") => 0.25,
                    ("grok-imagine-video-1.5", _) => 0.14,
                    _ => return "tarif du modèle choisi : voir la grille de xAI".into(),
                };
                format!(
                    "environ {:.2} $ pour {} s (facturé par xAI)",
                    per_s * self.duration_s as f64,
                    self.duration_s
                )
                .replace('.', ",")
            }
            _ => "gratuit".into(),
        }
    }

    /// The clip for the chosen engine other than Wan (handled by `local::Comfy`).
    pub fn generate(&self, prompt: &str, format: Format, cancel: &AtomicBool) -> Result<Vec<u8>> {
        if self.engine.paid() && !self.accept_costs {
            return Err(StudioError::Config(
                "Cochez d’abord l’acceptation du coût de la génération.".into(),
            ));
        }
        match self.engine {
            Engine::Google => self.google(
                "https://generativelanguage.googleapis.com",
                &get_key(KeyKind::Gemini)?,
                prompt,
                format,
                cancel,
            ),
            Engine::Grok => self.grok(
                "https://api.x.ai",
                &get_key(KeyKind::Xai)?,
                prompt,
                format,
                cancel,
            ),
            Engine::Import => {
                let path = self.import_path.trim();
                let bytes = std::fs::read(path).map_err(|e| {
                    StudioError::Config(format!("vidéo « {path} » illisible : {e}"))
                })?;
                if bytes.len() as u64 > MAX_VIDEO {
                    return Err(StudioError::Config(
                        "Vidéo trop volumineuse (500 Mo au plus).".into(),
                    ));
                }
                Ok(bytes)
            }
            Engine::Wan => Err(StudioError::Config("Wan passe par ComfyUI.".into())),
        }
    }

    fn google(
        &self,
        base: &str,
        key: &SecretString,
        prompt: &str,
        format: Format,
        cancel: &AtomicBool,
    ) -> Result<Vec<u8>> {
        let agent = crate::claude::http_agent(base, self.timeout_s);
        let deadline = Instant::now() + Duration::from_secs(self.timeout_s);
        let send = |r: std::result::Result<ureq::Response, ureq::Error>| match r {
            Ok(r) => read_json(r),
            Err(ureq::Error::Status(s, r)) => Err(api_error(
                "Google",
                s,
                &r.into_string().unwrap_or_default(),
                key,
            )),
            Err(e) => Err(StudioError::Network {
                service: "Google",
                message: redact(&e.to_string(), key),
            }),
        };
        // The key goes in a header, never in the URL (URLs end up in error messages).
        let mut v = send(
            agent
                .post(&format!("{base}/v1beta/interactions"))
                .set("x-goog-api-key", key.expose_secret())
                .send_json(json!({
                    "model": self.google_model.trim(),
                    "input": prompt,
                    "response_format": {"type": "video", "aspect_ratio": aspect(format)}
                })),
        )?;
        loop {
            match v["status"].as_str() {
                Some("completed") | None => break,
                Some("failed" | "cancelled") => {
                    return Err(StudioError::Api {
                        service: "Google",
                        status: 200,
                        message: "la génération a échoué (contenu refusé ou erreur du service)."
                            .into(),
                    })
                }
                Some(_) => {
                    // shortcut: polling path inferred from the Interactions API; adjust if Google documents another one.
                    let id = v["id"].as_str().unwrap_or_default().to_owned();
                    if id.is_empty()
                        || !id
                            .bytes()
                            .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
                    {
                        break;
                    }
                    wait(cancel, deadline, "Google")?;
                    v = send(
                        agent
                            .get(&format!("{base}/v1beta/interactions/{id}"))
                            .set("x-goog-api-key", key.expose_secret())
                            .call(),
                    )?;
                }
            }
        }
        let data = v["steps"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|s| s["content"].as_array().cloned().unwrap_or_default())
            .find(|c| c["type"] == "video")
            .and_then(|c| c["data"].as_str().map(str::to_owned))
            .ok_or(StudioError::Api {
                service: "Google",
                status: 200,
                message: "aucune vidéo dans la réponse.".into(),
            })?;
        base64::engine::general_purpose::STANDARD
            .decode(data.trim())
            .map_err(|e| StudioError::Api {
                service: "Google",
                status: 200,
                message: format!("vidéo illisible ({e})."),
            })
    }

    fn grok(
        &self,
        base: &str,
        key: &SecretString,
        prompt: &str,
        format: Format,
        cancel: &AtomicBool,
    ) -> Result<Vec<u8>> {
        if !(1..=15).contains(&self.duration_s) {
            return Err(StudioError::Config(
                "Durée Grok : de 1 à 15 secondes.".into(),
            ));
        }
        let agent = crate::claude::http_agent(base, 120);
        let deadline = Instant::now() + Duration::from_secs(self.timeout_s);
        let auth = format!("Bearer {}", key.expose_secret());
        let send = |r: std::result::Result<ureq::Response, ureq::Error>| match r {
            Ok(r) => read_json(r),
            Err(ureq::Error::Status(s, r)) => Err(api_error(
                "Grok",
                s,
                &r.into_string().unwrap_or_default(),
                key,
            )),
            Err(e) => Err(StudioError::Network {
                service: "Grok",
                message: redact(&e.to_string(), key),
            }),
        };
        let started = send(
            agent
                .post(&format!("{base}/v1/videos/generations"))
                .set("Authorization", &auth)
                .send_json(json!({
                    "model": self.grok_model.trim(),
                    "prompt": prompt,
                    "duration": self.duration_s,
                    "aspect_ratio": aspect(format),
                    "resolution": self.grok_resolution.trim(),
                })),
        )?;
        let id = started["request_id"]
            .as_str()
            .filter(|id| {
                !id.is_empty() && id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
            })
            .ok_or(StudioError::Api {
                service: "Grok",
                status: 200,
                message: "demande non acceptée.".into(),
            })?
            .to_owned();
        let url = loop {
            let v = send(
                agent
                    .get(&format!("{base}/v1/videos/{id}"))
                    .set("Authorization", &auth)
                    .call(),
            )?;
            match v["status"].as_str() {
                Some("done") => {
                    break v["video"]["url"].as_str().map(str::to_owned).ok_or(
                        StudioError::Api {
                            service: "Grok",
                            status: 200,
                            message: "vidéo terminée sans adresse de téléchargement.".into(),
                        },
                    )?
                }
                Some("failed" | "expired") => {
                    return Err(StudioError::Api {
                        service: "Grok",
                        status: 200,
                        message: "la génération a échoué (contenu refusé ou erreur du service)."
                            .into(),
                    })
                }
                _ => wait(cancel, deadline, "Grok")?,
            }
        };
        // The temporary URL is downloaded without the API key.
        let r = crate::claude::http_agent(&url, 300)
            .get(&url)
            .call()
            .map_err(|e| StudioError::Network {
                service: "Grok",
                message: format!(
                    "téléchargement impossible : {}",
                    redact(&e.to_string(), key)
                ),
            })?;
        let mut bytes = Vec::new();
        r.into_reader()
            .take(MAX_VIDEO + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_VIDEO {
            return Err(StudioError::Render("Vidéo trop volumineuse.".into()));
        }
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock;

    fn key() -> SecretString {
        SecretString::from("secret-key-123".to_owned())
    }

    #[test]
    fn google_sends_only_the_description_and_decodes_the_video() {
        let b64 = base64::engine::general_purpose::STANDARD.encode(b"FAKEMP4");
        let m = mock::serve(vec![
            (200, r#"{"id":"v1_abc","status":"in_progress"}"#.into()),
            (
                200,
                format!(
                    r#"{{"id":"v1_abc","status":"completed","steps":[{{"type":"user_input","content":[]}},{{"type":"model_output","content":[{{"type":"video","mime_type":"video/mp4","data":"{b64}"}}]}}]}}"#
                ),
            ),
        ]);
        let cfg = RealisticCfg {
            engine: Engine::Google,
            accept_costs: true,
            ..Default::default()
        };
        let video = cfg
            .google(
                &m.url,
                &key(),
                "Un atelier de menuiserie",
                Format::Vertical,
                &AtomicBool::new(false),
            )
            .unwrap();
        assert_eq!(video, b"FAKEMP4");
        let req = m.requests.lock().unwrap().clone();
        let body: Value = serde_json::from_str(&req[0].body).unwrap();
        assert_eq!(
            body,
            json!({"model":"gemini-omni-1.2-flash","input":"Un atelier de menuiserie","response_format":{"type":"video","aspect_ratio":"9:16"}})
        );
        assert!(
            req[0].head.starts_with("POST /v1beta/interactions HTTP"),
            "no key in the URL"
        );
        assert!(req[1].head.starts_with("GET /v1beta/interactions/v1_abc"));
    }

    #[test]
    fn grok_polls_then_downloads_without_the_key() {
        let file = mock::binary(vec![(200, b"GROKMP4".to_vec())]);
        let m = mock::serve(vec![
            (200, r#"{"request_id":"d97415a1-5796"}"#.into()),
            (200, r#"{"status":"pending"}"#.into()),
            (
                200,
                format!(
                    r#"{{"status":"done","video":{{"url":"{}/file.mp4","duration":6}}}}"#,
                    file.url
                ),
            ),
        ]);
        let cfg = RealisticCfg {
            engine: Engine::Grok,
            accept_costs: true,
            ..Default::default()
        };
        let video = cfg
            .grok(
                &m.url,
                &key(),
                "Serrurier au travail",
                Format::Horizontal,
                &AtomicBool::new(false),
            )
            .unwrap();
        assert_eq!(video, b"GROKMP4");
        let req = m.requests.lock().unwrap().clone();
        let body: Value = serde_json::from_str(&req[0].body).unwrap();
        assert_eq!(
            body,
            json!({"model":"grok-imagine-video-1.5-lite","prompt":"Serrurier au travail","duration":6,"aspect_ratio":"16:9","resolution":"720p"})
        );
        assert!(req[1].head.starts_with("GET /v1/videos/d97415a1-5796"));
        let dl = file.requests.lock().unwrap()[0].head.to_ascii_lowercase();
        assert!(dl.starts_with("get /file.mp4") && !dl.contains("authorization"));
    }

    #[test]
    fn paid_engines_need_the_cost_acknowledgement_and_hide_the_key() {
        let cfg = RealisticCfg {
            engine: Engine::Grok,
            ..Default::default()
        };
        let e = cfg
            .generate("x", Format::Vertical, &AtomicBool::new(false))
            .unwrap_err()
            .to_string();
        assert!(e.contains("acceptation du coût"));
        assert_eq!(cfg.cost_hint(), "environ 0,18 $ pour 6 s (facturé par xAI)");
        let m = mock::serve(vec![(401, r#"{"error":"bad key secret-key-123"}"#.into())]);
        let e = cfg
            .grok(
                &m.url,
                &key(),
                "x",
                Format::Vertical,
                &AtomicBool::new(false),
            )
            .unwrap_err()
            .to_string();
        assert!(e.contains("clé refusée") && !e.contains("secret-key-123"));
    }
}
