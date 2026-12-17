//! Mistral AI, both optional and off by default.
//! - Voxtral: transcribes what the user says to the assistant (speech to text only, no voice
//!   synthesis or cloning). Mistral API (key MISTRAL_API_KEY, billed) or a local
//!   OpenAI-compatible server such as vLLM on 127.0.0.1 (no key).
//! - Timestral: probabilistic time-series forecasts (e.g. follower counts). Open weights only,
//!   run locally by the bundled Python script; no public Mistral API endpoint was found (12/2026).
use crate::secrets::{get_key, redact, ExposeSecret, KeyKind, SecretString};
use crate::{Result, StudioError};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant};

const TIMESTRAL_SCRIPT: &str = include_str!("../../../scripts/timestral_forecast.py");
const MAX_AUDIO: usize = 100 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoxtralMode {
    #[default]
    Off,
    /// Mistral API, billed per audio minute.
    Api,
    /// OpenAI-compatible server on this computer (e.g. `vllm serve mistralai/Voxtral-Mini-3B-2507`).
    Local,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Voxtral {
    pub mode: VoxtralMode,
    pub api_model: String,
    pub base_url: String,
    pub local_port: u16,
    pub local_model: String,
    /// Two-letter language code (empty = automatic detection).
    pub language: String,
    pub timeout_s: u64,
}

impl Default for Voxtral {
    fn default() -> Self {
        Self {
            mode: VoxtralMode::Off,
            api_model: "voxtral-mini-transcribe-3".into(),
            base_url: "https://api.mistral.ai".into(),
            local_port: 8000,
            local_model: "mistralai/Voxtral-Mini-3B-2507".into(),
            language: "fr".into(),
            timeout_s: 180,
        }
    }
}

fn multipart(boundary: &str, fields: &[(&str, &str)], file_name: &str, audio: &[u8]) -> Vec<u8> {
    let mut b = Vec::with_capacity(audio.len() + 512);
    for (name, value) in fields {
        let _ = write!(
            b,
            "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
        );
    }
    let _ = write!(
        b,
        "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{file_name}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
    );
    b.extend_from_slice(audio);
    let _ = write!(b, "\r\n--{boundary}--\r\n");
    b
}

impl Voxtral {
    /// Speech to text. With `VoxtralMode::Api` this is a billed call: only on explicit user action.
    pub fn transcribe(&self, audio: &[u8], file_name: &str) -> Result<String> {
        let key = match self.mode {
            VoxtralMode::Api => Some(get_key(KeyKind::Mistral)?),
            _ => None,
        };
        self.transcribe_with(audio, file_name, key)
    }

    fn transcribe_with(
        &self,
        audio: &[u8],
        file_name: &str,
        key: Option<SecretString>,
    ) -> Result<String> {
        let (url, model, agent) = match self.mode {
            VoxtralMode::Off => {
                return Err(StudioError::Config(
                    "Voxtral est désactivé : choisissez l’API Mistral ou un serveur local dans Réglages → Mistral.".into(),
                ))
            }
            VoxtralMode::Api => (
                format!(
                    "{}/v1/audio/transcriptions",
                    self.base_url.trim().trim_end_matches('/')
                ),
                self.api_model.trim(),
                crate::claude::http_agent(self.base_url.trim(), self.timeout_s),
            ),
            VoxtralMode::Local => {
                if self.local_port == 0 {
                    return Err(StudioError::Config("Indiquez le port du serveur Voxtral local.".into()));
                }
                (
                    format!("http://127.0.0.1:{}/v1/audio/transcriptions", self.local_port),
                    self.local_model.trim(),
                    crate::local::agent(self.timeout_s),
                )
            }
        };
        if model.is_empty() {
            return Err(StudioError::Config("Indiquez le modèle Voxtral.".into()));
        }
        let lang = self.language.trim();
        if !(lang.is_empty() || (lang.len() == 2 && lang.bytes().all(|c| c.is_ascii_lowercase()))) {
            return Err(StudioError::Config(
                "Langue Voxtral : code à deux lettres, par exemple « fr », ou vide.".into(),
            ));
        }
        if audio.is_empty() || audio.len() > MAX_AUDIO {
            return Err(StudioError::Config(
                "Fichier audio vide ou trop volumineux (100 Mo au plus).".into(),
            ));
        }
        // Only a sanitised extension is kept: the name goes into a multipart header.
        let ext: String = Path::new(file_name)
            .extension()
            .and_then(|e| e.to_str())
            .filter(|e| (1..=5).contains(&e.len()) && e.bytes().all(|c| c.is_ascii_alphanumeric()))
            .unwrap_or("wav")
            .to_ascii_lowercase();
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let mut boundary = format!("tobin{nanos:x}");
        while audio
            .windows(boundary.len())
            .any(|w| w == boundary.as_bytes())
        {
            boundary.push('x');
        }
        let mut fields = vec![("model", model)];
        if !lang.is_empty() {
            fields.push(("language", lang));
        }
        let body = multipart(&boundary, &fields, &format!("audio.{ext}"), audio);
        let mut req = agent.post(&url).set(
            "Content-Type",
            &format!("multipart/form-data; boundary={boundary}"),
        );
        if let Some(k) = &key {
            req = req.set("Authorization", &format!("Bearer {}", k.expose_secret()));
        }
        let hide = |t: &str| match &key {
            Some(k) => redact(t, k),
            None => t.to_owned(),
        };
        // No automatic retry: a second attempt would be billed again.
        match req.send_bytes(&body) {
            Ok(r) => {
                let mut buf = Vec::new();
                r.into_reader()
                    .take(8 * 1024 * 1024)
                    .read_to_end(&mut buf)?;
                let v: Value = serde_json::from_slice(&buf).unwrap_or(Value::Null);
                v["text"]
                    .as_str()
                    .map(|t| t.trim().to_owned())
                    .ok_or(StudioError::Api {
                        service: "Voxtral",
                        status: 200,
                        message: "réponse sans texte transcrit.".into(),
                    })
            }
            Err(ureq::Error::Status(status, r)) => {
                let text: String = hide(&r.into_string().unwrap_or_default())
                    .chars()
                    .take(300)
                    .collect();
                Err(match status {
                    401 | 403 => StudioError::Api {
                        service: "Voxtral",
                        status,
                        message: "clé Mistral refusée ou sans accès à ce modèle.".into(),
                    },
                    402 => StudioError::Quota("Mistral"),
                    _ => StudioError::Api {
                        service: "Voxtral",
                        status,
                        message: text,
                    },
                })
            }
            Err(e) => Err(StudioError::Network {
                service: "Voxtral",
                message: if self.mode == VoxtralMode::Local {
                    "Vérifiez que le serveur Voxtral local est lancé et que le port est correct."
                        .into()
                } else {
                    hide(&e.to_string())
                },
            }),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Timestral {
    /// Python interpreter with Timestral installed (empty = python3, or python on Windows).
    pub python: String,
    /// Hugging Face repo id or local folder (config.json + model.safetensors).
    pub model: String,
    /// Uses only the local Hugging Face cache (no download).
    pub offline: bool,
    pub timeout_s: u64,
}

impl Default for Timestral {
    fn default() -> Self {
        Self {
            python: String::new(),
            model: "mistralai/Timestral-28M".into(),
            offline: false,
            timeout_s: 600,
        }
    }
}

/// Forecast for each future step: median and the 10 % / 90 % quantiles.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Forecast {
    pub median: Vec<f64>,
    pub low: Vec<f64>,
    pub high: Vec<f64>,
}

impl Timestral {
    pub fn forecast(&self, series: &[f64], horizon: usize) -> Result<Forecast> {
        if series.iter().filter(|v| v.is_finite()).count() < 3 {
            return Err(StudioError::Config(
                "Il faut au moins 3 valeurs pour une prévision.".into(),
            ));
        }
        if !(1..=1024).contains(&horizon) {
            return Err(StudioError::Config(
                "Horizon de prévision : entre 1 et 1024 pas.".into(),
            ));
        }
        if self.model.trim().is_empty() {
            return Err(StudioError::Config("Indiquez le modèle Timestral.".into()));
        }
        // Timestral keeps at most the 32 768 most recent steps.
        let series = &series[series.len().saturating_sub(32_768)..];
        let python = match self.python.trim() {
            "" if cfg!(windows) => "python",
            "" => "python3",
            p => p,
        };
        let request = json!({"model": self.model.trim(), "series": series, "horizon": horizon, "offline": self.offline});
        let mut child = crate::command(python)
            .args(["-I", "-c", TIMESTRAL_SCRIPT])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| StudioError::Config(format!("Python introuvable ({python}) : {e}")))?;
        let mut stdin = child.stdin.take().expect("piped");
        let input = request.to_string();
        std::thread::spawn(move || stdin.write_all(input.as_bytes()));
        // Read both pipes in threads so a chatty stderr cannot block the child.
        let read = |mut p: Box<dyn Read + Send>| {
            std::thread::spawn(move || {
                let mut b = Vec::new();
                let _ = p.by_ref().take(16 * 1024 * 1024).read_to_end(&mut b);
                b
            })
        };
        let out = read(Box::new(child.stdout.take().expect("piped")));
        let err = read(Box::new(child.stderr.take().expect("piped")));
        let deadline = Instant::now() + Duration::from_secs(self.timeout_s.max(1));
        let status = loop {
            if let Some(s) = child.try_wait()? {
                break s;
            }
            if Instant::now() > deadline {
                let _ = child.kill();
                let _ = child.wait();
                return Err(StudioError::Render(
                    "Timestral n’a pas répondu à temps.".into(),
                ));
            }
            std::thread::sleep(Duration::from_millis(100));
        };
        let (out, err) = (
            out.join().unwrap_or_default(),
            err.join().unwrap_or_default(),
        );
        if !status.success() {
            let msg = String::from_utf8_lossy(&err);
            let last = msg
                .lines()
                .rev()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("erreur inconnue");
            return Err(StudioError::Render(format!(
                "Timestral : {last} Installation : pip install git+https://github.com/mistralai/timestral.git"
            )));
        }
        let f: Forecast = serde_json::from_slice(&out)
            .map_err(|e| StudioError::Render(format!("Timestral : réponse illisible ({e}).")))?;
        let ok = |v: &Vec<f64>| v.len() == horizon && v.iter().all(|x| x.is_finite());
        if !(ok(&f.median) && ok(&f.low) && ok(&f.high)) {
            return Err(StudioError::Render(
                "Timestral : prévision incomplète.".into(),
            ));
        }
        Ok(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock;

    fn port(url: &str) -> u16 {
        url.rsplit(':').next().unwrap().parse().unwrap()
    }

    #[test]
    fn api_transcription_sends_model_language_and_key() {
        let m = mock::serve(vec![(
            200,
            r#"{"model":"x","text":"  Bonjour Tobin  "}"#.into(),
        )]);
        let v = Voxtral {
            mode: VoxtralMode::Api,
            base_url: m.url.clone(),
            ..Default::default()
        };
        let key = SecretString::from("sk-mistral-test".to_owned());
        let text = v
            .transcribe_with(b"RIFFfake-audio", "../note\"vocale.MP3", Some(key))
            .unwrap();
        assert_eq!(text, "Bonjour Tobin");
        let r = &m.requests.lock().unwrap()[0];
        let head = r.head.to_ascii_lowercase();
        assert!(head.starts_with("post /v1/audio/transcriptions"));
        assert!(head.contains("authorization: bearer sk-mistral-test"));
        assert!(r
            .body
            .contains("name=\"model\"\r\n\r\nvoxtral-mini-transcribe-3\r\n"));
        assert!(r.body.contains("name=\"language\"\r\n\r\nfr\r\n"));
        assert!(r.body.contains("filename=\"audio.mp3\"") && r.body.contains("RIFFfake-audio"));
    }

    #[test]
    fn local_transcription_has_no_key_and_refused_key_is_not_retried() {
        let m = mock::serve(vec![(200, r#"{"text":"salut"}"#.into())]);
        let v = Voxtral {
            mode: VoxtralMode::Local,
            local_port: port(&m.url),
            ..Default::default()
        };
        assert_eq!(v.transcribe_with(b"abc", "a.wav", None).unwrap(), "salut");
        let r = &m.requests.lock().unwrap()[0];
        assert!(!r.head.to_ascii_lowercase().contains("authorization"));
        assert!(r.body.contains("mistralai/Voxtral-Mini-3B-2507"));

        let m = mock::serve(vec![(401, r#"{"message":"bad sk-mistral-test"}"#.into())]);
        let v = Voxtral {
            mode: VoxtralMode::Api,
            base_url: m.url.clone(),
            ..Default::default()
        };
        let e = v
            .transcribe_with(
                b"abc",
                "a.wav",
                Some(SecretString::from("sk-mistral-test".to_owned())),
            )
            .unwrap_err()
            .to_string();
        assert!(e.contains("401") && !e.contains("sk-mistral-test"));
        assert_eq!(m.requests.lock().unwrap().len(), 1);
        let off = Voxtral::default().transcribe_with(b"abc", "a.wav", None);
        assert!(matches!(off, Err(StudioError::Config(_))));
    }

    #[cfg(unix)]
    fn fake_python(dir: &Path, json: &str) -> String {
        use std::os::unix::fs::PermissionsExt;
        let p = dir.join("python");
        std::fs::write(&p, format!("#!/bin/sh\ncat >/dev/null\necho '{json}'\n")).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p.display().to_string()
    }

    #[cfg(unix)]
    #[test]
    fn timestral_reads_the_script_output_and_checks_it() {
        let dir = std::env::temp_dir().join(format!("tobin-timestral-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let t = Timestral {
            python: fake_python(&dir, r#"{"median":[4,5],"low":[3,4],"high":[5,6]}"#),
            ..Default::default()
        };
        let f = t.forecast(&[1.0, 2.0, 3.0, f64::NAN], 2).unwrap();
        assert_eq!(f.median, vec![4.0, 5.0]);
        assert!(
            t.forecast(&[1.0, 2.0, 3.0], 3).is_err(),
            "wrong length refused"
        );
        assert!(t.forecast(&[1.0, 2.0], 2).is_err(), "too few values");
        assert!(t.forecast(&[1.0, 2.0, 3.0], 0).is_err(), "empty horizon");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
