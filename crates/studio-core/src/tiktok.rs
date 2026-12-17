//! TikTok account statistics, read-only (Login Kit for Desktop + Display API).
//! Loopback redirect on 127.0.0.1 and PKCE (hex-encoded SHA-256, as TikTok requires).
//! The client secret is the user's own (their TikTok app), kept in the OS keychain, never in
//! the distributed binary. Refresh tokens rotate: each refresh stores the new one.
use crate::secrets::{get_key, redact, save_key, ExposeSecret, KeyKind, SecretString};
use crate::stats::{record, Platform, Series};
use crate::youtube::{date, random, today, wait_code};
use crate::{Result, StudioError};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::net::TcpListener;
use std::sync::atomic::AtomicBool;

const SCOPES: &str = "user.info.basic,user.info.stats,video.list";
/// Account counters read at each refresh, then kept as daily snapshots.
const COUNTERS: &[(&str, &str)] = &[
    ("follower_count", "Abonnés (relevés)"),
    ("likes_count", "J’aime reçus (relevés)"),
    ("video_count", "Vidéos publiées (relevés)"),
];
pub const RECENT_VIEWS: &str = "Vues des 20 dernières vidéos (relevés)";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TikTokCfg {
    /// Client key of the user's TikTok app (developers.tiktok.com). Not a secret.
    pub client_key: String,
}

pub struct Endpoints {
    pub auth: String,
    pub api: String,
}

impl Default for Endpoints {
    fn default() -> Self {
        Self {
            auth: "https://www.tiktok.com/v2/auth/authorize/".into(),
            api: "https://open.tiktokapis.com".into(),
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn api_error(status: u16, body: &str, hide: &[&SecretString]) -> StudioError {
    let v: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let code = v["error"]["code"]
        .as_str()
        .or(v["error"].as_str())
        .unwrap_or("");
    let message = match code {
        "invalid_grant" | "access_token_invalid" => {
            "autorisation expirée ou retirée : reconnectez TikTok.".into()
        }
        "invalid_client" => "clé ou secret du client TikTok refusé.".into(),
        "scope_not_authorized" => {
            "autorisation manquante : user.info.stats et video.list doivent être accordés.".into()
        }
        _ => {
            let mut t: String = body.chars().take(300).collect();
            for s in hide {
                t = redact(&t, s);
            }
            t
        }
    };
    StudioError::Api {
        service: "TikTok",
        status,
        message,
    }
}

fn token(
    ep: &Endpoints,
    form: &[(&str, &str)],
    hide: &[&SecretString],
) -> Result<(SecretString, SecretString)> {
    let url = format!("{}/v2/oauth/token/", ep.api);
    let body = match crate::claude::http_agent(&url, 60)
        .post(&url)
        .send_form(form)
    {
        Ok(r) => r.into_string()?,
        Err(ureq::Error::Status(status, r)) => {
            return Err(api_error(
                status,
                &r.into_string().unwrap_or_default(),
                hide,
            ))
        }
        Err(e) => {
            let mut m = e.to_string();
            for s in hide {
                m = redact(&m, s);
            }
            return Err(StudioError::Network {
                service: "TikTok",
                message: m,
            });
        }
    };
    let v: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
    // TikTok reports some failures with HTTP 200 and an `error` field.
    match (v["access_token"].as_str(), v["refresh_token"].as_str()) {
        (Some(a), Some(r)) => Ok((
            SecretString::from(a.to_owned()),
            SecretString::from(r.to_owned()),
        )),
        _ => Err(api_error(200, &body, hide)),
    }
}

fn call(req: ureq::Request, body: Option<Value>, access: &SecretString) -> Result<Value> {
    let req = req.set(
        "Authorization",
        &format!("Bearer {}", access.expose_secret()),
    );
    let r = match body {
        Some(b) => req.send_json(b),
        None => req.call(),
    };
    let v: Value = match r {
        Ok(r) => r.into_json()?,
        Err(ureq::Error::Status(status, r)) => {
            return Err(api_error(
                status,
                &r.into_string().unwrap_or_default(),
                &[access],
            ))
        }
        Err(e) => {
            return Err(StudioError::Network {
                service: "TikTok",
                message: redact(&e.to_string(), access),
            })
        }
    };
    match v["error"]["code"].as_str() {
        Some("ok") | None => Ok(v),
        Some(_) => Err(api_error(200, &v.to_string(), &[access])),
    }
}

impl TikTokCfg {
    fn key(&self) -> Result<&str> {
        let k = self.client_key.trim();
        if k.is_empty()
            || !k
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
        {
            return Err(StudioError::Config(
                "Indiquez la clé du client (Client key) de votre application TikTok.".into(),
            ));
        }
        Ok(k)
    }

    /// Opens the TikTok sign-in page with `open`, waits for the redirect, keeps the refresh token.
    pub fn connect(&self, open: impl Fn(&str), cancel: &AtomicBool) -> Result<()> {
        let secret = get_key(KeyKind::TikTokSecret)?;
        let refresh = self.connect_with(&Endpoints::default(), &secret, open, cancel)?;
        save_key(KeyKind::TikTok, refresh.expose_secret())
    }

    fn connect_with(
        &self,
        ep: &Endpoints,
        secret: &SecretString,
        open: impl Fn(&str),
        cancel: &AtomicBool,
    ) -> Result<SecretString> {
        let key = self.key()?;
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        // Registered in the TikTok app as http://127.0.0.1:*/callback/ (wildcard port).
        let redirect = format!(
            "http://127.0.0.1:{}/callback/",
            listener.local_addr()?.port()
        );
        let verifier = random(48)?;
        let state = random(16)?;
        let challenge = hex(&Sha256::digest(verifier.as_bytes()));
        let url = url::Url::parse_with_params(
            &ep.auth,
            [
                ("client_key", key),
                ("response_type", "code"),
                ("scope", SCOPES),
                ("redirect_uri", &redirect),
                ("state", &state),
                ("code_challenge", &challenge),
                ("code_challenge_method", "S256"),
            ],
        )
        .map_err(|e| StudioError::Config(e.to_string()))?;
        open(url.as_str());
        let code = wait_code(&listener, &state, cancel)?;
        let (_, refresh) = token(
            ep,
            &[
                ("client_key", key),
                ("client_secret", secret.expose_secret()),
                ("code", &code),
                ("grant_type", "authorization_code"),
                ("redirect_uri", &redirect),
                ("code_verifier", &verifier),
            ],
            &[secret],
        )?;
        Ok(refresh)
    }

    /// Reads the account counters and the views of the 20 latest videos, appended as
    /// today's points to the `previous` TikTok series.
    pub fn fetch(&self, previous: &[Series]) -> Result<Vec<Series>> {
        let secret = get_key(KeyKind::TikTokSecret)?;
        let refresh = get_key(KeyKind::TikTok)?;
        let (series, rotated) =
            self.fetch_with(&Endpoints::default(), &secret, &refresh, previous, today())?;
        save_key(KeyKind::TikTok, rotated.expose_secret())?;
        Ok(series)
    }

    fn fetch_with(
        &self,
        ep: &Endpoints,
        secret: &SecretString,
        refresh: &SecretString,
        previous: &[Series],
        today: i64,
    ) -> Result<(Vec<Series>, SecretString)> {
        let key = self.key()?;
        let (access, rotated) = token(
            ep,
            &[
                ("client_key", key),
                ("client_secret", secret.expose_secret()),
                ("grant_type", "refresh_token"),
                ("refresh_token", refresh.expose_secret()),
            ],
            &[secret, refresh],
        )?;
        let agent = crate::claude::http_agent(&ep.api, 60);
        let fields: Vec<&str> = COUNTERS.iter().map(|c| c.0).collect();
        let user = call(
            agent.get(&format!("{}/v2/user/info/", ep.api)).query(
                "fields",
                &format!("open_id,display_name,{}", fields.join(",")),
            ),
            None,
            &access,
        )?;
        let videos = call(
            agent
                .post(&format!("{}/v2/video/list/", ep.api))
                .query("fields", "id,view_count"),
            Some(json!({ "max_count": 20 })),
            &access,
        )?;
        let day = date(today);
        let prev = |m: &str| {
            previous
                .iter()
                .find(|s| s.platform == Platform::TikTok && s.metric == m)
        };
        let mut out: Vec<Series> = COUNTERS
            .iter()
            .filter_map(|(field, label)| {
                let v = user["data"]["user"][field].as_f64()?;
                Some(record(prev(label), Platform::TikTok, label, day.clone(), v))
            })
            .collect();
        if let Some(list) = videos["data"]["videos"].as_array() {
            let views: f64 = list.iter().filter_map(|v| v["view_count"].as_f64()).sum();
            out.push(record(
                prev(RECENT_VIEWS),
                Platform::TikTok,
                RECENT_VIEWS,
                day,
                views,
            ));
        }
        if out.is_empty() {
            return Err(StudioError::Config(
                "TikTok n’a renvoyé aucune statistique pour ce compte.".into(),
            ));
        }
        Ok((out, rotated))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock;
    use std::io::{Read, Write};

    fn cfg() -> TikTokCfg {
        TikTokCfg {
            client_key: "awtestkey123".into(),
        }
    }

    #[test]
    fn connection_refresh_rotation_and_snapshots() {
        let m = mock::serve(vec![
            (200, r#"{"access_token":"act.1","refresh_token":"rft.first","open_id":"o","expires_in":86400}"#.into()),
            (200, r#"{"access_token":"act.2","refresh_token":"rft.rotated","open_id":"o"}"#.into()),
            (200, r#"{"data":{"user":{"open_id":"o","display_name":"Artisan","follower_count":530,"likes_count":9100,"video_count":42}},"error":{"code":"ok","message":""}}"#.into()),
            (200, r#"{"data":{"videos":[{"id":"1","view_count":1200},{"id":"2","view_count":800}],"has_more":false},"error":{"code":"ok"}}"#.into()),
        ]);
        let ep = Endpoints {
            auth: "https://www.tiktok.com/v2/auth/authorize/".into(),
            api: m.url.clone(),
        };
        let secret = SecretString::from("tt-secret".to_owned());
        let browser = |url: &str| {
            let u = url::Url::parse(url).unwrap();
            let q = |k: &str| {
                u.query_pairs()
                    .find(|(n, _)| n == k)
                    .unwrap()
                    .1
                    .into_owned()
            };
            let challenge = q("code_challenge");
            assert!(challenge.len() == 64 && challenge.bytes().all(|c| c.is_ascii_hexdigit()));
            assert_eq!(q("scope"), SCOPES);
            let (redirect, state) = (q("redirect_uri"), q("state"));
            assert!(redirect.ends_with("/callback/"));
            std::thread::spawn(move || {
                let addr = redirect
                    .trim_start_matches("http://")
                    .trim_end_matches("/callback/");
                let mut s = std::net::TcpStream::connect(addr).unwrap();
                write!(
                    s,
                    "GET /callback/?code=c%2A0%21&state={state} HTTP/1.1\r\n\r\n"
                )
                .unwrap();
                let mut page = String::new();
                let _ = s.read_to_string(&mut page);
            });
        };
        let refresh = cfg()
            .connect_with(&ep, &secret, browser, &AtomicBool::new(false))
            .unwrap();
        assert_eq!(refresh.expose_secret(), "rft.first");

        let previous = vec![Series {
            platform: Platform::TikTok,
            metric: "Abonnés (relevés)".into(),
            labels: vec!["2026-12-16".into()],
            values: vec![520.0],
        }];
        let (s, rotated) = cfg()
            .fetch_with(&ep, &secret, &refresh, &previous, 20_804)
            .unwrap();
        assert_eq!(rotated.expose_secret(), "rft.rotated");
        assert_eq!(s[0].values, vec![520.0, 530.0]);
        assert_eq!(s[3].metric, RECENT_VIEWS);
        assert_eq!(s[3].values, vec![2000.0]);

        let req = m.requests.lock().unwrap();
        assert!(req[0].body.contains("code=c*0%21") && req[0].body.contains("code_verifier="));
        assert!(req[1].body.contains("grant_type=refresh_token"));
        assert!(req[2]
            .head
            .to_ascii_lowercase()
            .contains("authorization: bearer act.2"));
        assert!(req[3]
            .head
            .starts_with("POST /v2/video/list/?fields=id%2Cview_count"));
    }

    #[test]
    fn expired_refresh_token_is_explained_without_secrets() {
        let m = mock::serve(vec![(
            400,
            r#"{"error":"invalid_grant","error_description":"rft.old tt-secret"}"#.into(),
        )]);
        let ep = Endpoints {
            api: m.url.clone(),
            ..Default::default()
        };
        let e = cfg()
            .fetch_with(
                &ep,
                &SecretString::from("tt-secret".to_owned()),
                &SecretString::from("rft.old".to_owned()),
                &[],
                20_804,
            )
            .unwrap_err()
            .to_string();
        assert!(
            e.contains("reconnectez TikTok") && !e.contains("tt-secret") && !e.contains("rft.old")
        );
    }
}
