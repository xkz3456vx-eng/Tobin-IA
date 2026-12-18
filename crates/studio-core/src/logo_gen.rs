//! Logo proposals drawn by Grok Imagine (xAI), decided by the user on 18/12/2026 (« Faire les
//! deux »). Billed per image by xAI: nothing is sent without the cost acknowledgement. Only the
//! company name and the user's description leave the computer.
use crate::secrets::{get_key, redact, ExposeSecret, KeyKind, SecretString};
use crate::{Result, StudioError};
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::Read;

pub const LOGO_IMAGE_PROMPT: &str = include_str!("../../../prompts/logo-image.md");
const MAX_IMAGE: u64 = 20 * 1024 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct LogoGenCfg {
    pub model: String,
    /// Number of proposals per request (1 to 4).
    pub count: u32,
    /// The user accepted the per-image billing by xAI.
    pub accept_costs: bool,
}

impl Default for LogoGenCfg {
    fn default() -> Self {
        Self {
            model: "grok-imagine-image".into(),
            count: 3,
            accept_costs: false,
        }
    }
}

impl LogoGenCfg {
    /// Cost shown before the request (xAI rates checked on 18/12/2026).
    pub fn cost_hint(&self) -> String {
        let per = match self.model.trim() {
            "grok-imagine-image" => 0.02,
            "grok-imagine-image-2.0" => 0.04,
            _ => return "tarif du modèle choisi : voir la grille de xAI".into(),
        };
        format!(
            "environ {:.2} $ pour {} propositions (facturé par xAI)",
            per * self.count as f64,
            self.count
        )
        .replace('.', ",")
    }

    pub fn generate(&self, company: &str, description: &str) -> Result<Vec<Vec<u8>>> {
        if !self.accept_costs {
            return Err(StudioError::Config(
                "Cochez d’abord l’acceptation du coût de la génération.".into(),
            ));
        }
        self.generate_with(
            "https://api.x.ai",
            &get_key(KeyKind::Xai)?,
            company,
            description,
        )
    }

    fn generate_with(
        &self,
        base: &str,
        key: &SecretString,
        company: &str,
        description: &str,
    ) -> Result<Vec<Vec<u8>>> {
        if description.trim().is_empty() {
            return Err(StudioError::Config(
                "Décrivez d’abord le logo souhaité.".into(),
            ));
        }
        let prompt = format!(
            "{LOGO_IMAGE_PROMPT}\nNom de l'entreprise : {}\nDemande du client : {}",
            company.trim(),
            description.trim()
        );
        let url = format!("{base}/v1/images/generations");
        // No automatic retry: a second attempt would be billed again.
        let res = crate::claude::http_agent(&url, 180)
            .post(&url)
            .set("Authorization", &format!("Bearer {}", key.expose_secret()))
            .send_json(json!({
                "model": self.model.trim(),
                "prompt": prompt,
                "n": self.count.clamp(1, 4),
                "aspect_ratio": "1:1",
                "response_format": "b64_json",
            }));
        let r = match res {
            Ok(r) => r,
            Err(ureq::Error::Status(status, r)) => {
                let body = redact(&r.into_string().unwrap_or_default(), key);
                return Err(StudioError::Api {
                    service: "Grok",
                    status,
                    message: match status {
                        401 | 403 => "clé xAI refusée.".into(),
                        402 | 429 => "crédits épuisés ou limite atteinte chez xAI.".into(),
                        404 => "modèle introuvable : vérifiez son nom.".into(),
                        _ => body.chars().take(300).collect(),
                    },
                });
            }
            Err(e) => {
                return Err(StudioError::Network {
                    service: "Grok",
                    message: redact(&e.to_string(), key),
                })
            }
        };
        let mut buf = Vec::new();
        r.into_reader().take(MAX_IMAGE * 4).read_to_end(&mut buf)?;
        let v: Value = serde_json::from_slice(&buf).unwrap_or(Value::Null);
        let images: Vec<Vec<u8>> = v["data"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|d| d["b64_json"].as_str())
            .filter_map(|b| {
                base64::engine::general_purpose::STANDARD
                    .decode(b.trim())
                    .ok()
            })
            // Only real PNG or JPEG files reach the brand settings.
            .filter(|b| crate::config::image_mime(b).is_some() && b.len() as u64 <= MAX_IMAGE)
            .collect();
        if images.is_empty() {
            return Err(StudioError::Api {
                service: "Grok",
                status: 200,
                message: "aucune image utilisable dans la réponse (contenu refusé ?).".into(),
            });
        }
        Ok(images)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock;

    #[test]
    fn logos_need_the_cost_acknowledgement_and_come_back_as_images() {
        let refused = LogoGenCfg::default().generate("Maguer", "menuiserie");
        assert!(matches!(refused, Err(StudioError::Config(_))));

        let png = base64::engine::general_purpose::STANDARD.encode([0x89, b'P', b'N', b'G', 1]);
        let bad = base64::engine::general_purpose::STANDARD.encode(b"<html>");
        let m = mock::serve(vec![(
            200,
            json!({"data": [{"b64_json": png}, {"b64_json": bad}]}).to_string(),
        )]);
        let cfg = LogoGenCfg {
            accept_costs: true,
            ..Default::default()
        };
        let key = SecretString::from("xai-secret".to_owned());
        let out = cfg
            .generate_with(&m.url, &key, "Menuiserie Maguer", "volets roulants, bleu")
            .unwrap();
        assert_eq!(out.len(), 1, "the non-image answer is dropped");
        let r = m.requests.lock().unwrap()[0].clone();
        let body: Value = serde_json::from_str(&r.body).unwrap();
        assert_eq!(body["n"], 3);
        assert_eq!(body["response_format"], "b64_json");
        assert!(body["prompt"]
            .as_str()
            .unwrap()
            .contains("Menuiserie Maguer"));
        assert_eq!(
            cfg.cost_hint(),
            "environ 0,06 $ pour 3 propositions (facturé par xAI)"
        );

        let m = mock::serve(vec![(401, r#"{"error":"bad key xai-secret"}"#.into())]);
        let err = cfg
            .generate_with(&m.url, &key, "A", "b")
            .unwrap_err()
            .to_string();
        assert!(!err.contains("xai-secret"), "{err}");
    }
}
