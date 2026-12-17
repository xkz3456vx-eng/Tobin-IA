//! ElevenLabs client: text-to-speech with timestamps and voice listing. Audio only.
//! The app never creates, clones or edits voices.
// ureq::Error is large; it is converted to StudioError inside this module.
#![allow(clippy::result_large_err)]
use crate::config::ElevenCfg;
use crate::model::VoiceStyle;
use crate::secrets::{redact, ExposeSecret, SecretString};
use crate::text::Alignment;
use crate::{Result, StudioError};
use base64::Engine;
use serde_json::{json, Value};
use std::time::Duration;

pub struct ElevenLabs {
    pub(crate) cfg: ElevenCfg,
    key: SecretString,
    agent: ureq::Agent,
}

#[derive(Debug)]
pub struct Tts {
    pub audio: Vec<u8>,
    pub alignment: Option<Alignment>,
}

/// `style_voix` → ElevenLabs `voice_settings` (to be tuned by ear).
pub fn voice_settings(style: VoiceStyle) -> Value {
    let (stability, style_v) = match style {
        VoiceStyle::Neutre => (0.6, 0.1),
        VoiceStyle::Serieux => (0.7, 0.05),
        VoiceStyle::Complice => (0.5, 0.3),
        VoiceStyle::Ironique => (0.45, 0.35),
        VoiceStyle::Enjoue => (0.35, 0.45),
        VoiceStyle::Surpris => (0.3, 0.5),
    };
    json!({ "stability": stability, "similarity_boost": 0.8, "style": style_v, "use_speaker_boost": true })
}

impl ElevenLabs {
    pub fn new(cfg: &ElevenCfg, key: SecretString) -> Result<Self> {
        let agent = crate::claude::http_agent(&cfg.base_url, cfg.timeout_s);
        Ok(Self {
            cfg: cfg.clone(),
            key,
            agent,
        })
    }

    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.cfg.base_url.trim_end_matches('/'))
    }

    fn send(
        &self,
        req: impl Fn() -> std::result::Result<ureq::Response, ureq::Error>,
    ) -> Result<Value> {
        let mut delays = [1u64, 3, 9].into_iter();
        loop {
            let (status, text) = match req() {
                Ok(r) => {
                    return r.into_json().map_err(|e| StudioError::Network {
                        service: "ElevenLabs",
                        message: e.to_string(),
                    })
                }
                Err(ureq::Error::Status(code, r)) => (code, r.into_string().unwrap_or_default()),
                Err(e) => (0, redact(&e.to_string(), &self.key)),
            };
            let retryable = status == 0 || status == 429 || status >= 500;
            match delays.next() {
                Some(d) if retryable => std::thread::sleep(Duration::from_secs(d)),
                _ => return Err(api_error(status, &redact(&text, &self.key))),
            }
        }
    }

    pub fn tts(&self, text: &str, style: VoiceStyle, previous: &str, next: &str) -> Result<Tts> {
        if self.cfg.voice_id.trim().is_empty() {
            return Err(StudioError::Config(
                "Choisissez une voix dans Réglages → Paramètres voix → Ouvrir le guide de la voix."
                    .into(),
            ));
        }
        let mut body = json!({ "text": text, "model_id": self.cfg.model_id, "voice_settings": voice_settings(style) });
        if !previous.is_empty() {
            body["previous_text"] = previous.into();
        }
        if !next.is_empty() {
            body["next_text"] = next.into();
        }
        let url = self.url(&format!(
            "/v1/text-to-speech/{}/with-timestamps",
            self.cfg.voice_id.trim()
        ));
        let v = self.send(|| {
            self.agent
                .post(&url)
                .query("output_format", &self.cfg.output_format)
                .set("xi-api-key", self.key.expose_secret())
                .send_json(body.clone())
        })?;
        let audio = base64::engine::general_purpose::STANDARD
            .decode(v["audio_base64"].as_str().unwrap_or_default())
            .map_err(|e| StudioError::Api {
                service: "ElevenLabs",
                status: 200,
                message: format!("audio illisible : {e}"),
            })?;
        if audio.is_empty() {
            return Err(StudioError::Api {
                service: "ElevenLabs",
                status: 200,
                message: "audio vide".into(),
            });
        }
        let alignment = serde_json::from_value::<Alignment>(v["alignment"].clone())
            .ok()
            .filter(Alignment::is_consistent);
        Ok(Tts { audio, alignment })
    }

    /// (voice_id, name) of the voices available to this account.
    pub fn list_voices(&self) -> Result<Vec<(String, String)>> {
        let url = self.url("/v1/voices");
        let v = self.send(|| {
            self.agent
                .get(&url)
                .set("xi-api-key", self.key.expose_secret())
                .call()
        })?;
        Ok(v["voices"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|x| {
                Some((
                    x["voice_id"].as_str()?.to_owned(),
                    x["name"].as_str().unwrap_or("?").to_owned(),
                ))
            })
            .collect())
    }
}

fn api_error(status: u16, body: &str) -> StudioError {
    let service = "ElevenLabs";
    if status == 402 || body.contains("quota_exceeded") {
        return StudioError::Quota(service);
    }
    let v: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let detail = v["detail"]["message"]
        .as_str()
        .or(v["detail"].as_str())
        .map(str::to_owned)
        .unwrap_or_else(|| body.chars().take(300).collect());
    match status {
        0 => StudioError::Network {
            service,
            message: detail,
        },
        401 => StudioError::Api {
            service,
            status,
            message: "clé API refusée : vérifiez-la dans Réglages → Paramètres voix → Ouvrir le guide de la voix.".into(),
        },
        404 => StudioError::Api {
            service,
            status,
            message: format!("voix introuvable : vérifiez l'identifiant de voix ({detail})."),
        },
        422 => StudioError::Api {
            service,
            status,
            message: format!("texte refusé : {detail}"),
        },
        _ => StudioError::Api {
            service,
            status,
            message: detail,
        },
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::mock;

    pub(crate) fn client(url: &str) -> ElevenLabs {
        let cfg = ElevenCfg {
            base_url: url.into(),
            voice_id: "voice123".into(),
            ..Default::default()
        };
        ElevenLabs::new(&cfg, SecretString::from("sk-test-DO-NOT-LOG".to_owned())).unwrap()
    }

    pub(crate) fn ok_body() -> String {
        json!({
            "audio_base64": base64::engine::general_purpose::STANDARD.encode(b"ID3fake-mp3"),
            "alignment": {"characters": ["O", "k"], "character_start_times_seconds": [0.0, 0.2], "character_end_times_seconds": [0.2, 0.4]}
        })
        .to_string()
    }

    #[test]
    fn decodes_audio_and_alignment() {
        let m = mock::serve(vec![(200, ok_body())]);
        let t = client(&m.url)
            .tts("Ok", VoiceStyle::Enjoue, "avant", "")
            .unwrap();
        assert_eq!(t.audio, b"ID3fake-mp3");
        assert_eq!(t.alignment.unwrap().characters, vec!["O", "k"]);
        let r = &m.requests.lock().unwrap()[0];
        assert!(r.head.starts_with(
            "POST /v1/text-to-speech/voice123/with-timestamps?output_format=mp3_44100_128"
        ));
        let body: Value = serde_json::from_str(&r.body).unwrap();
        assert_eq!(body["previous_text"], "avant");
        assert!(body.get("next_text").is_none());
    }

    #[test]
    fn errors_are_mapped_and_429_is_retried() {
        let m = mock::serve(vec![(
            401,
            r#"{"detail":{"message":"bad key sk-test-DO-NOT-LOG"}}"#.into(),
        )]);
        let e = client(&m.url)
            .tts("x", VoiceStyle::Neutre, "", "")
            .unwrap_err()
            .to_string();
        assert!(e.contains("clé API refusée") && !e.contains("DO-NOT-LOG"));
        let m = mock::serve(vec![(402, "{}".into())]);
        assert!(matches!(
            client(&m.url).tts("x", VoiceStyle::Neutre, "", ""),
            Err(StudioError::Quota(_))
        ));
        let m = mock::serve(vec![(429, "{}".into()), (200, ok_body())]);
        assert!(client(&m.url).tts("x", VoiceStyle::Neutre, "", "").is_ok());
    }
}
