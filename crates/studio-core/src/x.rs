//! X account statistics, read-only. OAuth 2.0 with PKCE as a public "Native App" client:
//! no client secret exists. X requires an exact callback URL, so the loopback port is fixed
//! (configurable). The X API is billed per use: every refresh is a paid call, made only after
//! the user ticked the cost acknowledgement.
use crate::secrets::{get_key, redact, save_key, ExposeSecret, KeyKind, SecretString};
use crate::stats::{record, Platform, Series};
use crate::youtube::{date, random, today, wait_code};
use crate::{Result, StudioError};
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::net::TcpListener;
use std::sync::atomic::AtomicBool;

/// Read-only scopes; `offline.access` is needed for a refresh token.
const SCOPES: &str = "tweet.read users.read offline.access";
pub const FOLLOWERS: &str = "Abonnés (relevés)";
pub const POSTS: &str = "Posts publiés (relevés)";
pub const IMPRESSIONS: &str = "Impressions des 20 derniers posts (relevés)";
/// One user read ($0.010) plus 20 owned posts ($0.001 each), per X's pricing of 12/2026.
pub const COST_PER_REFRESH: &str = "environ 0,03 $";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct XCfg {
    /// Client ID of the user's X "Native App" (developer console). Not a secret.
    pub client_id: String,
    /// Fixed loopback port, registered as http://127.0.0.1:<port>/callback.
    pub port: u16,
    /// The user accepted that each refresh is billed by X.
    pub accept_costs: bool,
}

impl Default for XCfg {
    fn default() -> Self {
        Self {
            client_id: String::new(),
            port: 8765,
            accept_costs: false,
        }
    }
}

pub struct Endpoints {
    pub auth: String,
    pub api: String,
}

impl Default for Endpoints {
    fn default() -> Self {
        Self {
            auth: "https://x.com/i/oauth2/authorize".into(),
            api: "https://api.x.com".into(),
        }
    }
}

fn error(status: u16, body: &str, hide: &[&SecretString]) -> StudioError {
    let v: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let message = match (status, v["error"].as_str()) {
        (_, Some("invalid_request" | "invalid_grant")) => {
            "autorisation expirée ou retirée : reconnectez X.".into()
        }
        (402, _) => "crédits X épuisés : rechargez-les dans la console développeur de X.".into(),
        (429, _) => "limite de requêtes X atteinte : réessayez plus tard.".into(),
        (401, _) => "accès refusé : reconnectez X.".into(),
        _ => {
            let mut t: String = body.chars().take(300).collect();
            for s in hide {
                t = redact(&t, s);
            }
            t
        }
    };
    StudioError::Api {
        service: "X",
        status,
        message,
    }
}

fn token(
    ep: &Endpoints,
    form: &[(&str, &str)],
    hide: &[&SecretString],
) -> Result<(SecretString, SecretString)> {
    let url = format!("{}/2/oauth2/token", ep.api);
    let body = match crate::claude::http_agent(&url, 60)
        .post(&url)
        .send_form(form)
    {
        Ok(r) => r.into_string()?,
        Err(ureq::Error::Status(status, r)) => {
            return Err(error(status, &r.into_string().unwrap_or_default(), hide))
        }
        Err(e) => {
            let mut m = e.to_string();
            for s in hide {
                m = redact(&m, s);
            }
            return Err(StudioError::Network {
                service: "X",
                message: m,
            });
        }
    };
    let v: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
    match (v["access_token"].as_str(), v["refresh_token"].as_str()) {
        (Some(a), Some(r)) => Ok((
            SecretString::from(a.to_owned()),
            SecretString::from(r.to_owned()),
        )),
        _ => Err(error(200, &body, hide)),
    }
}

fn get(url: &str, query: &[(&str, &str)], access: &SecretString) -> Result<Value> {
    let mut req = crate::claude::http_agent(url, 60).get(url);
    for (k, v) in query {
        req = req.query(k, v);
    }
    match req
        .set(
            "Authorization",
            &format!("Bearer {}", access.expose_secret()),
        )
        .call()
    {
        Ok(r) => Ok(r.into_json()?),
        Err(ureq::Error::Status(status, r)) => Err(error(
            status,
            &r.into_string().unwrap_or_default(),
            &[access],
        )),
        Err(e) => Err(StudioError::Network {
            service: "X",
            message: redact(&e.to_string(), access),
        }),
    }
}

impl XCfg {
    fn id(&self) -> Result<&str> {
        let id = self.client_id.trim();
        if id.is_empty()
            || !id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-_:".contains(&c))
        {
            return Err(StudioError::Config(
                "Indiquez l’identifiant du client OAuth 2.0 de votre application X (type « Native App »).".into(),
            ));
        }
        if self.port < 1024 {
            return Err(StudioError::Config(
                "Port de retour X : choisissez un nombre entre 1024 et 65535.".into(),
            ));
        }
        Ok(id)
    }

    fn redirect(&self) -> String {
        format!("http://127.0.0.1:{}/callback", self.port)
    }

    /// Opens the X sign-in page with `open`, waits for the redirect, keeps the refresh token.
    /// Signing in is free; only data reads are billed.
    pub fn connect(&self, open: impl Fn(&str), cancel: &AtomicBool) -> Result<()> {
        let refresh = self.connect_with(&Endpoints::default(), open, cancel)?;
        save_key(KeyKind::X, refresh.expose_secret())
    }

    fn connect_with(
        &self,
        ep: &Endpoints,
        open: impl Fn(&str),
        cancel: &AtomicBool,
    ) -> Result<SecretString> {
        let id = self.id()?;
        let listener = TcpListener::bind(("127.0.0.1", self.port)).map_err(|e| {
            StudioError::Config(format!(
                "Le port {} est déjà utilisé ({e}). Choisissez-en un autre ici et dans l’application X.",
                self.port
            ))
        })?;
        let redirect = self.redirect();
        let verifier = random(48)?;
        let state = random(16)?;
        let challenge = B64.encode(Sha256::digest(verifier.as_bytes()));
        let url = url::Url::parse_with_params(
            &ep.auth,
            [
                ("response_type", "code"),
                ("client_id", id),
                ("redirect_uri", &redirect),
                ("scope", SCOPES),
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
                ("code", &code),
                ("grant_type", "authorization_code"),
                ("client_id", id),
                ("redirect_uri", &redirect),
                ("code_verifier", &verifier),
            ],
            &[],
        )?;
        Ok(refresh)
    }

    /// Paid call (see `COST_PER_REFRESH`): followers, post count and impressions of the
    /// 20 latest posts, appended as today's points to the `previous` X series.
    pub fn fetch(&self, previous: &[Series]) -> Result<Vec<Series>> {
        if !self.accept_costs {
            return Err(StudioError::Config(
                "Cochez d’abord l’acceptation des coûts de l’API X.".into(),
            ));
        }
        let refresh = get_key(KeyKind::X)?;
        let (series, rotated) =
            self.fetch_with(&Endpoints::default(), &refresh, previous, today())?;
        save_key(KeyKind::X, rotated.expose_secret())?;
        Ok(series)
    }

    fn fetch_with(
        &self,
        ep: &Endpoints,
        refresh: &SecretString,
        previous: &[Series],
        today: i64,
    ) -> Result<(Vec<Series>, SecretString)> {
        let id = self.id()?;
        let (access, rotated) = token(
            ep,
            &[
                ("refresh_token", refresh.expose_secret()),
                ("grant_type", "refresh_token"),
                ("client_id", id),
            ],
            &[refresh],
        )?;
        let me = get(
            &format!("{}/2/users/me", ep.api),
            &[("user.fields", "public_metrics")],
            &access,
        )?;
        let user = me["data"]["id"]
            .as_str()
            .filter(|u| !u.is_empty() && u.bytes().all(|c| c.is_ascii_digit()))
            .ok_or(StudioError::Api {
                service: "X",
                status: 200,
                message: "compte introuvable.".into(),
            })?
            .to_owned();
        let m = &me["data"]["public_metrics"];
        let day = date(today);
        let prev = |name: &str| {
            previous
                .iter()
                .find(|s| s.platform == Platform::X && s.metric == name)
        };
        let mut out = Vec::new();
        if let Some(n) = m["followers_count"].as_f64() {
            out.push(record(
                prev(FOLLOWERS),
                Platform::X,
                FOLLOWERS,
                day.clone(),
                n,
            ));
        }
        // `tweet_count` is the former name of `post_count`.
        if let Some(n) = m["post_count"].as_f64().or(m["tweet_count"].as_f64()) {
            out.push(record(prev(POSTS), Platform::X, POSTS, day.clone(), n));
        }
        let posts = get(
            &format!("{}/2/users/{user}/tweets", ep.api),
            &[("max_results", "20"), ("tweet.fields", "public_metrics")],
            &access,
        )?;
        if let Some(list) = posts["data"].as_array() {
            let views: f64 = list
                .iter()
                .filter_map(|p| p["public_metrics"]["impression_count"].as_f64())
                .sum();
            out.push(record(
                prev(IMPRESSIONS),
                Platform::X,
                IMPRESSIONS,
                day,
                views,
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

    #[test]
    fn public_client_flow_with_rotation_and_snapshots() {
        let m = mock::serve(vec![
            (200, r#"{"token_type":"bearer","access_token":"xa1","refresh_token":"xr1","scope":"tweet.read users.read offline.access"}"#.into()),
            (200, r#"{"access_token":"xa2","refresh_token":"xr2"}"#.into()),
            (200, r#"{"data":{"id":"2244994945","username":"artisan","public_metrics":{"followers_count":240,"following_count":80,"post_count":31,"like_count":5}}}"#.into()),
            (200, r#"{"data":[{"id":"1","public_metrics":{"impression_count":900}},{"id":"2","public_metrics":{"impression_count":350}}],"meta":{"result_count":2}}"#.into()),
        ]);
        let ep = Endpoints {
            auth: "https://x.com/i/oauth2/authorize".into(),
            api: m.url.clone(),
        };
        // Port 0 cannot be registered at X; tests pick a free port instead.
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let cfg = XCfg {
            client_id: "M1M5R3BMVy13QmpScXkzTUt5OE46MTpjaQ".into(),
            port,
            accept_costs: true,
        };
        let browser = |url: &str| {
            let u = url::Url::parse(url).unwrap();
            let q = |k: &str| {
                u.query_pairs()
                    .find(|(n, _)| n == k)
                    .unwrap()
                    .1
                    .into_owned()
            };
            assert_eq!(q("scope"), SCOPES);
            assert_eq!(
                q("redirect_uri"),
                format!("http://127.0.0.1:{port}/callback")
            );
            let state = q("state");
            std::thread::spawn(move || {
                let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
                write!(s, "GET /callback?state={state}&code=xcode HTTP/1.1\r\n\r\n").unwrap();
                let _ = s.read_to_string(&mut String::new());
            });
        };
        let refresh = cfg
            .connect_with(&ep, browser, &AtomicBool::new(false))
            .unwrap();
        assert_eq!(refresh.expose_secret(), "xr1");
        let (s, rotated) = cfg.fetch_with(&ep, &refresh, &[], 20_804).unwrap();
        assert_eq!(rotated.expose_secret(), "xr2");
        assert_eq!(
            (s[0].metric.as_str(), s[0].values.clone()),
            (FOLLOWERS, vec![240.0])
        );
        assert_eq!(s[1].values, vec![31.0]);
        assert_eq!(
            (s[2].metric.as_str(), s[2].values.clone()),
            (IMPRESSIONS, vec![1250.0])
        );

        let req = m.requests.lock().unwrap();
        assert!(!req[0].body.contains("client_secret") && req[0].body.contains("code_verifier="));
        assert!(
            req[1].body.contains("grant_type=refresh_token")
                && req[1].body.contains("refresh_token=xr1")
        );
        assert!(req[3]
            .head
            .starts_with("GET /2/users/2244994945/tweets?max_results=20"));
    }

    #[test]
    fn costs_must_be_accepted_and_errors_hide_tokens() {
        let e = XCfg::default().fetch(&[]).unwrap_err().to_string();
        assert!(e.contains("acceptation des coûts"));
        let m = mock::serve(vec![(402, r#"{"title":"CreditsDepleted xr-old"}"#.into())]);
        let ep = Endpoints {
            api: m.url.clone(),
            ..Default::default()
        };
        let cfg = XCfg {
            client_id: "abc".into(),
            ..Default::default()
        };
        let e = cfg
            .fetch_with(&ep, &SecretString::from("xr-old".to_owned()), &[], 20_804)
            .unwrap_err()
            .to_string();
        assert!(e.contains("crédits X épuisés") && !e.contains("xr-old"));
    }
}
