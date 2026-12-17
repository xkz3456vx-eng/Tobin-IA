//! Optional loopback-only services. No keys, proxies or redirects.
use crate::{model::Format, Result, StudioError};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub(crate) fn agent(seconds: u64) -> ureq::Agent {
    ureq::AgentBuilder::new()
        .try_proxy_from_env(false)
        .redirects(0)
        .timeout(Duration::from_secs(seconds))
        .build()
}

fn response(
    service: &'static str,
    r: std::result::Result<ureq::Response, ureq::Error>,
) -> Result<ureq::Response> {
    match r {
        Ok(r) if r.status() == 200 => Ok(r),
        Ok(_) | Err(ureq::Error::Status(_, _)) => Err(StudioError::Network {
            service,
            message:
                "Demande refusée. Vérifiez le modèle, la version du serveur et les paramètres."
                    .into(),
        }),
        Err(_) => Err(StudioError::Network {
            service,
            message: "Vérifiez que le serveur local est lancé et que le port est correct.".into(),
        }),
    }
}

fn bytes(r: ureq::Response, limit: u64) -> Result<Vec<u8>> {
    let mut buf = Vec::new();
    r.into_reader().take(limit + 1).read_to_end(&mut buf)?;
    if buf.len() as u64 > limit {
        return Err(StudioError::Render(
            "Réponse locale trop volumineuse.".into(),
        ));
    }
    Ok(buf)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Speech {
    pub enabled: bool,
    pub port: u16,
    pub path: String,
    pub model: String,
    pub voice: String,
}

impl Default for Speech {
    fn default() -> Self {
        Self {
            enabled: false,
            port: 8000,
            path: "/v1/audio/speech".into(),
            model: String::new(),
            voice: String::new(),
        }
    }
}

impl Speech {
    pub(crate) fn path_valid(&self) -> bool {
        self.path.starts_with('/')
            && !self.path.starts_with("//")
            && self.path.len() >= 2
            && self
                .path
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"/_-.".contains(&c))
    }

    pub fn issue(&self) -> Option<&'static str> {
        if self.port == 0 || !self.path_valid() {
            Some("Vérifiez le port et le chemin du serveur vocal. N’insérez ni adresse complète ni clé.")
        } else if self.model.trim().is_empty() || self.voice.trim().is_empty() {
            Some("Dans Paramètres voix, indiquez le modèle et une voix existante du serveur local.")
        } else {
            None
        }
    }

    pub(crate) fn speak(&self, text: &str) -> Result<Vec<u8>> {
        if let Some(reason) = self.issue() {
            return Err(StudioError::Config(reason.into()));
        }
        let url = format!("http://127.0.0.1:{}{}", self.port, self.path);
        let r = agent(180).post(&url).send_json(json!({
            "input":text,"model":self.model.trim(),"voice":self.voice.trim(),"response_format":"wav"
        }));
        let audio = bytes(response("Serveur vocal", r)?, 64 * 1024 * 1024)?;
        if audio.len() <= 44 || &audio[..4] != b"RIFF" || &audio[8..12] != b"WAVE" {
            return Err(StudioError::Render(
                "Le serveur vocal doit renvoyer du son au format WAV.".into(),
            ));
        }
        Ok(audio)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Comfy {
    pub port: u16,
}

impl Default for Comfy {
    fn default() -> Self {
        Self { port: 8188 }
    }
}

// Standard ComfyUI Wan 2.2 TI2V 5B workflow in text-only mode.
// https://github.com/Comfy-Org/workflow_templates/blob/main/templates/video_wan2_2_5B_ti2v.json
fn workflow(text: &str, format: Format) -> Value {
    let (w, h) = match format {
        Format::Vertical => (704, 1280),
        Format::Horizontal => (1280, 704),
    };
    let seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_micros() as u64;
    json!({
        "37":{"class_type":"UNETLoader","inputs":{"unet_name":"wan2.2_ti2v_5B_fp16.safetensors","weight_dtype":"default"}},
        "38":{"class_type":"CLIPLoader","inputs":{"clip_name":"umt5_xxl_fp8_e4m3fn_scaled.safetensors","type":"wan"}},
        "39":{"class_type":"VAELoader","inputs":{"vae_name":"wan2.2_vae.safetensors"}},
        "6":{"class_type":"CLIPTextEncode","inputs":{"text":text,"clip":["38",0]}},
        "7":{"class_type":"CLIPTextEncode","inputs":{"text":"blurry, distorted, watermark, static","clip":["38",0]}},
        "48":{"class_type":"ModelSamplingSD3","inputs":{"model":["37",0],"shift":8}},
        "55":{"class_type":"Wan22ImageToVideoLatent","inputs":{"vae":["39",0],"width":w,"height":h,"length":121,"batch_size":1}},
        "3":{"class_type":"KSampler","inputs":{"model":["48",0],"positive":["6",0],"negative":["7",0],"latent_image":["55",0],"seed":seed,"steps":20,"cfg":5,"sampler_name":"uni_pc","scheduler":"simple","denoise":1}},
        "8":{"class_type":"VAEDecode","inputs":{"samples":["3",0],"vae":["39",0]}},
        "57":{"class_type":"CreateVideo","inputs":{"images":["8",0],"fps":24}},
        "58":{"class_type":"SaveVideo","inputs":{"video":["57",0],"filename_prefix":"video/Tobin","format":"mp4","codec":"h264"}}
    })
}

fn comfy_json(r: std::result::Result<ureq::Response, ureq::Error>) -> Result<Value> {
    serde_json::from_slice(&bytes(response("ComfyUI", r)?, 4 * 1024 * 1024)?)
        .map_err(|_| StudioError::Render("Réponse de ComfyUI illisible.".into()))
}

impl Comfy {
    pub fn generate(&self, text: &str, format: Format, cancel: &AtomicBool) -> Result<Vec<u8>> {
        let check = || {
            if cancel.load(Ordering::Relaxed) {
                Err(StudioError::Cancelled)
            } else {
                Ok(())
            }
        };
        check()?;
        if self.port == 0 || text.trim().is_empty() {
            return Err(StudioError::Config(
                "Indiquez le port de ComfyUI et décrivez votre plan.".into(),
            ));
        }
        let client = agent(30);
        let base = format!("http://127.0.0.1:{}", self.port);
        let queued = comfy_json(
            client
                .post(&format!("{base}/prompt"))
                .send_json(json!({"prompt":workflow(text,format)})),
        )?;
        let id = queued["prompt_id"]
            .as_str()
            .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
            .ok_or_else(|| StudioError::Render("ComfyUI n’a pas confirmé le lancement.".into()))?;
        let start = Instant::now();
        loop {
            check()?;
            let history = comfy_json(client.get(&format!("{base}/history/{id}")).call())?;
            if let Some(job) = history.get(id) {
                if job["status"]["status_str"] == "error" {
                    return Err(StudioError::Render("Échec du rendu Wan 2.2. Vérifiez les modèles et la mémoire disponible dans ComfyUI.".into()));
                }
                let output = &job["outputs"]["58"];
                let file = ["images", "videos", "gifs"]
                    .iter()
                    .map(|&kind| &output[kind][0])
                    .find(|f| {
                        f["type"] == "output"
                            && f["filename"].as_str().is_some_and(|s| s.ends_with(".mp4"))
                    })
                    .ok_or_else(|| {
                        StudioError::Render("ComfyUI n’a renvoyé aucun film MP4.".into())
                    })?;
                check()?;
                let r = client
                    .get(&format!("{base}/view"))
                    .query("type", "output")
                    .query("filename", file["filename"].as_str().unwrap_or_default())
                    .query("subfolder", file["subfolder"].as_str().unwrap_or_default())
                    .call();
                let data = bytes(response("ComfyUI", r)?, 256 * 1024 * 1024)?;
                if data.get(4..8) != Some(b"ftyp") {
                    return Err(StudioError::Render("Vidéo MP4 illisible.".into()));
                }
                check()?;
                return Ok(data);
            }
            if start.elapsed() > Duration::from_secs(3600) {
                return Err(StudioError::Render(
                    "Délai dépassé. Vérifiez la file de ComfyUI avant de relancer.".into(),
                ));
            }
            for _ in 0..15 {
                check()?;
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        mock,
        voice::{silent_wav, Voice},
    };
    #[test]
    fn speech_accepts_only_a_local_path() {
        for path in [
            "https://service.invalid/tts",
            "//other",
            "/tts?param=1",
            "/tts#fragment",
            "/tts\\other",
        ] {
            let speech = Speech {
                path: path.into(),
                ..Speech::default()
            };
            assert!(!speech.path_valid());
        }
        assert!(Speech::default().path_valid());
    }

    #[test]
    fn speech_uses_the_selected_voice_and_requests_wav() {
        let wav = silent_wav(0.5);
        let m = mock::binary(vec![(200, wav.clone()), (200, b"invalid".to_vec())]);
        let s = Speech {
            port: m.url.rsplit(':').next().unwrap().parse().unwrap(),
            model: "fr".into(),
            voice: "Camille".into(),
            ..Speech::default()
        };
        assert_eq!(s.speak("Bonjour").unwrap(), wav);
        assert!(s.speak("Bonjour").is_err());
        let requests = m.requests.lock().unwrap();
        assert!(requests[0].head.starts_with("POST /v1/audio/speech "));
        assert_eq!(
            serde_json::from_str::<Value>(&requests[0].body).unwrap(),
            json!({"input":"Bonjour","model":"fr","voice":"Camille","response_format":"wav"})
        );
        let key = |s| Voice::Local(s).cache_key("Bonjour", crate::model::VoiceStyle::Neutre);
        assert_ne!(
            key(s.clone()),
            key(Speech {
                voice: "Autre".into(),
                ..s
            })
        );
    }

    #[test]
    fn wan_queues_text_and_downloads_its_own_output() {
        let m=mock::serve(vec![(200,json!({"prompt_id":"t-1"}).to_string()),
        (200,json!({"t-1":{"outputs":{"58":{"images":[{"type":"output","filename":"film.mp4","subfolder":"video"}]}}}}).to_string()),(200,"0000ftypisom".into())]);
        let c = Comfy {
            port: m.url.rsplit(':').next().unwrap().parse().unwrap(),
        };
        assert_eq!(
            c.generate("Un train", Format::Vertical, &AtomicBool::new(false))
                .unwrap(),
            b"0000ftypisom"
        );
        let req = m.requests.lock().unwrap();
        let body: Value = serde_json::from_str(&req[0].body).unwrap();
        assert_eq!(body["prompt"]["6"]["inputs"]["text"], "Un train");
        assert_eq!(body["prompt"]["55"]["inputs"]["width"], 704);
        assert!(req[0].head.starts_with("POST /prompt "));
        assert!(req[1].head.starts_with("GET /history/t-1 "));
        assert!(req[2].head.contains("filename=film.mp4"));
        assert!(req[2].head.contains("subfolder=video"));
    }

    #[test]
    fn wan_cancel_and_failure_do_not_resubmit() {
        let m = mock::serve(vec![
            (200, json!({"prompt_id":"job"}).to_string()),
            (
                200,
                json!({"job":{"status":{"status_str":"error"}}}).to_string(),
            ),
        ]);
        let c = Comfy {
            port: m.url.rsplit(':').next().unwrap().parse().unwrap(),
        };
        assert!(matches!(
            c.generate("Plan", Format::Horizontal, &AtomicBool::new(true)),
            Err(StudioError::Cancelled)
        ));
        assert!(c
            .generate("Plan", Format::Horizontal, &AtomicBool::new(false))
            .is_err());
        assert_eq!(m.requests.lock().unwrap().len(), 2);
    }
}
