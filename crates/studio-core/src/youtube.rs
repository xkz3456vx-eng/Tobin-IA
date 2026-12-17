//! YouTube Analytics, read-only. OAuth 2.0 for desktop apps: the browser signs in, Google
//! redirects to a one-shot listener on 127.0.0.1, PKCE (S256) protects the code exchange.
//! The refresh token and the client secret live in the OS keychain only. Nothing is published.
use crate::secrets::{get_key, redact, save_key, ExposeSecret, KeyKind, SecretString};
use crate::stats::{Platform, Series};
use crate::{Result, StudioError};
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Read-only scopes; `youtube.readonly` is required by reports.query since 2025.
const SCOPES: &str = "https://www.googleapis.com/auth/yt-analytics.readonly https://www.googleapis.com/auth/youtube.readonly";
const METRICS: &[(&str, &str)] = &[
    ("views", "Vues"),
    ("estimatedMinutesWatched", "Minutes regardées"),
    ("subscribersGained", "Abonnés gagnés"),
    ("subscribersLost", "Abonnés perdus"),
    ("likes", "J’aime"),
];

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct YouTubeCfg {
    /// OAuth client ID of a "Desktop app" client (Google Cloud console). Not a secret.
    pub client_id: String,
}

/// Google endpoints (replaced by a local mock in tests).
pub struct Endpoints {
    pub auth: String,
    pub token: String,
    pub reports: String,
}

impl Default for Endpoints {
    fn default() -> Self {
        Self {
            auth: "https://accounts.google.com/o/oauth2/v2/auth".into(),
            token: "https://oauth2.googleapis.com/token".into(),
            reports: "https://youtubeanalytics.googleapis.com/v2/reports".into(),
        }
    }
}

pub(crate) fn random(n: usize) -> Result<String> {
    let mut b = vec![0u8; n];
    getrandom::getrandom(&mut b)
        .map_err(|e| StudioError::Config(format!("générateur aléatoire indisponible : {e}")))?;
    Ok(B64.encode(b))
}

/// `YYYY-MM-DD` for a number of days since 1970-01-01 (proleptic Gregorian calendar).
pub(crate) fn date(days: i64) -> String {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

pub(crate) fn today() -> i64 {
    (SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        / 86_400) as i64
}

/// Reads the redirect's request line. `None` = not the callback (e.g. /favicon.ico).
pub(crate) fn callback(request_line: &str, state: &str) -> Option<Result<String>> {
    let path = request_line.split_whitespace().nth(1)?;
    let url = url::Url::parse(&format!("http://127.0.0.1{path}")).ok()?;
    let get = |k: &str| {
        url.query_pairs()
            .find(|(n, _)| n == k)
            .map(|(_, v)| v.into_owned())
    };
    if get("error").is_some() {
        return Some(Err(StudioError::Config(
            "Autorisation refusée dans le navigateur.".into(),
        )));
    }
    let code = get("code")?;
    if get("state").as_deref() != Some(state) {
        return Some(Err(StudioError::Config(
            "Réponse d’autorisation inattendue (état différent). Recommencez la connexion.".into(),
        )));
    }
    Some(Ok(code))
}

pub(crate) fn wait_code(
    listener: &TcpListener,
    state: &str,
    cancel: &AtomicBool,
) -> Result<String> {
    listener.set_nonblocking(true)?;
    let deadline = Instant::now() + Duration::from_secs(300);
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(StudioError::Cancelled);
        }
        if Instant::now() > deadline {
            return Err(StudioError::Config(
                "Connexion abandonnée : aucune réponse du navigateur en 5 minutes.".into(),
            ));
        }
        let mut stream = match listener.accept() {
            Ok((s, _)) => s,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(200));
                continue;
            }
            Err(e) => return Err(e.into()),
        };
        stream.set_nonblocking(false)?;
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;
        let mut line = String::new();
        let _ = BufReader::new((&stream).take(8192)).read_line(&mut line);
        let result = callback(&line, state);
        let (status, body) = match &result {
            Some(Ok(_)) => (
                "200 OK",
                "Connexion réussie. Vous pouvez fermer cet onglet et revenir à Tobin IA.",
            ),
            Some(Err(_)) => (
                "400 Bad Request",
                "La connexion a échoué. Revenez à Tobin IA pour le détail.",
            ),
            None => ("404 Not Found", ""),
        };
        let page = format!("<!doctype html><meta charset=\"utf-8\"><title>Tobin IA</title><p style=\"font:18px sans-serif;margin:3em\">{body}</p>");
        let _ = write!(stream, "HTTP/1.1 {status}\r\ncontent-type: text/html; charset=utf-8\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{page}", page.len());
        if let Some(r) = result {
            return r;
        }
    }
}

fn token(ep: &Endpoints, form: &[(&str, &str)], secret: &SecretString) -> Result<Value> {
    let agent = crate::claude::http_agent(&ep.token, 60);
    match agent.post(&ep.token).send_form(form) {
        Ok(r) => r.into_json().map_err(|e| StudioError::Network {
            service: "YouTube",
            message: e.to_string(),
        }),
        Err(ureq::Error::Status(status, r)) => {
            let text = redact(&r.into_string().unwrap_or_default(), secret);
            let message = if text.contains("invalid_grant") {
                "autorisation expirée ou retirée : reconnectez YouTube.".into()
            } else if text.contains("invalid_client") {
                "identifiant ou secret du client OAuth refusé.".into()
            } else {
                text.chars().take(300).collect()
            };
            Err(StudioError::Api {
                service: "YouTube",
                status,
                message,
            })
        }
        Err(e) => Err(StudioError::Network {
            service: "YouTube",
            message: redact(&e.to_string(), secret),
        }),
    }
}

impl YouTubeCfg {
    fn client_id(&self) -> Result<&str> {
        let id = self.client_id.trim();
        if id.is_empty()
            || !id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
        {
            return Err(StudioError::Config(
                "Indiquez l’identifiant du client OAuth Google (type « Application de bureau »)."
                    .into(),
            ));
        }
        Ok(id)
    }

    /// Opens the Google sign-in page with `open`, waits for the redirect, keeps the refresh token.
    pub fn connect(&self, open: impl Fn(&str), cancel: &AtomicBool) -> Result<()> {
        let secret = get_key(KeyKind::GoogleClientSecret)?;
        let refresh = self.connect_with(&Endpoints::default(), &secret, open, cancel)?;
        save_key(KeyKind::YouTube, refresh.expose_secret())
    }

    fn connect_with(
        &self,
        ep: &Endpoints,
        secret: &SecretString,
        open: impl Fn(&str),
        cancel: &AtomicBool,
    ) -> Result<SecretString> {
        let id = self.client_id()?;
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        let redirect = format!("http://127.0.0.1:{}", listener.local_addr()?.port());
        let verifier = random(48)?;
        let state = random(16)?;
        let challenge = B64.encode(Sha256::digest(verifier.as_bytes()));
        let url = url::Url::parse_with_params(
            &ep.auth,
            [
                ("client_id", id),
                ("redirect_uri", &redirect),
                ("response_type", "code"),
                ("scope", SCOPES),
                ("code_challenge", &challenge),
                ("code_challenge_method", "S256"),
                ("state", &state),
                ("access_type", "offline"),
                ("prompt", "consent"),
            ],
        )
        .map_err(|e| StudioError::Config(e.to_string()))?;
        open(url.as_str());
        let code = wait_code(&listener, &state, cancel)?;
        let v = token(
            ep,
            &[
                ("code", &code),
                ("client_id", id),
                ("client_secret", secret.expose_secret()),
                ("redirect_uri", &redirect),
                ("grant_type", "authorization_code"),
                ("code_verifier", &verifier),
            ],
            secret,
        )?;
        v["refresh_token"]
            .as_str()
            .map(|t| SecretString::from(t.to_owned()))
            .ok_or(StudioError::Api {
                service: "YouTube",
                status: 200,
                message: "Google n’a pas fourni d’autorisation durable. Recommencez la connexion."
                    .into(),
            })
    }

    /// Daily channel statistics for the last `days` days (free API, Google quota applies).
    pub fn fetch(&self, days: i64) -> Result<Vec<Series>> {
        let secret = get_key(KeyKind::GoogleClientSecret)?;
        let refresh = get_key(KeyKind::YouTube)?;
        self.fetch_with(&Endpoints::default(), &secret, &refresh, today(), days)
    }

    fn fetch_with(
        &self,
        ep: &Endpoints,
        secret: &SecretString,
        refresh: &SecretString,
        today: i64,
        days: i64,
    ) -> Result<Vec<Series>> {
        let id = self.client_id()?;
        let v = token(
            ep,
            &[
                ("client_id", id),
                ("client_secret", secret.expose_secret()),
                ("refresh_token", refresh.expose_secret()),
                ("grant_type", "refresh_token"),
            ],
            secret,
        )?;
        let access = SecretString::from(v["access_token"].as_str().unwrap_or_default().to_owned());
        let metrics: Vec<&str> = METRICS.iter().map(|m| m.0).collect();
        let r = crate::claude::http_agent(&ep.reports, 60)
            .get(&ep.reports)
            .query("ids", "channel==MINE")
            .query("startDate", &date(today - days))
            .query("endDate", &date(today))
            .query("metrics", &metrics.join(","))
            .query("dimensions", "day")
            .query("sort", "day")
            .set(
                "Authorization",
                &format!("Bearer {}", access.expose_secret()),
            )
            .call();
        let report: Value = match r {
            Ok(r) => r.into_json().map_err(|e| StudioError::Network {
                service: "YouTube",
                message: e.to_string(),
            })?,
            Err(ureq::Error::Status(status, r)) => {
                let text = redact(&r.into_string().unwrap_or_default(), &access);
                return Err(StudioError::Api {
                    service: "YouTube",
                    status,
                    message: if status == 403 {
                        "accès refusé : activez « YouTube Analytics API » et « YouTube Data API v3 » dans le projet Google Cloud.".into()
                    } else {
                        text.chars().take(300).collect()
                    },
                });
            }
            Err(e) => {
                return Err(StudioError::Network {
                    service: "YouTube",
                    message: redact(&e.to_string(), &access),
                })
            }
        };
        parse_report(&report)
    }
}

fn parse_report(report: &Value) -> Result<Vec<Series>> {
    let headers: Vec<&str> = report["columnHeaders"]
        .as_array()
        .map(|h| h.iter().filter_map(|c| c["name"].as_str()).collect())
        .unwrap_or_default();
    let rows = report["rows"].as_array().cloned().unwrap_or_default();
    let day = headers.iter().position(|h| *h == "day");
    let series: Vec<Series> = METRICS
        .iter()
        .filter_map(|(name, label)| {
            let c = headers.iter().position(|h| h == name)?;
            Some(Series {
                platform: Platform::YouTube,
                metric: (*label).to_owned(),
                labels: rows
                    .iter()
                    .map(|r| day.and_then(|d| r[d].as_str()).unwrap_or("").to_owned())
                    .collect(),
                values: rows.iter().map(|r| r[c].as_f64().unwrap_or(0.0)).collect(),
            })
        })
        .filter(|s| s.values.len() >= 2)
        .collect();
    if series.is_empty() {
        return Err(StudioError::Config(
            "YouTube n’a renvoyé aucune donnée exploitable sur la période.".into(),
        ));
    }
    Ok(series)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock;

    #[test]
    fn dates_and_callback() {
        assert_eq!(date(0), "1970-01-01");
        assert_eq!(date(20_804), "2026-12-17");
        assert_eq!(date(11_016), "2000-02-29");
        let ok = callback("GET /?state=abc&code=4%2F0xyz&scope=x HTTP/1.1", "abc");
        assert_eq!(ok.unwrap().unwrap(), "4/0xyz");
        assert!(callback("GET /favicon.ico HTTP/1.1", "abc").is_none());
        assert!(callback("GET /?state=evil&code=1 HTTP/1.1", "abc")
            .unwrap()
            .is_err());
        assert!(callback("GET /?error=access_denied HTTP/1.1", "abc")
            .unwrap()
            .is_err());
    }

    fn cfg() -> YouTubeCfg {
        YouTubeCfg {
            client_id: "123-abc.apps.googleusercontent.com".into(),
        }
    }

    #[test]
    fn full_connection_with_pkce_and_report() {
        let m = mock::serve(vec![
            (200, r#"{"access_token":"at1","refresh_token":"rt-secret"}"#.into()),
            (200, r#"{"access_token":"at2"}"#.into()),
            (200, r#"{"columnHeaders":[{"name":"day"},{"name":"views"},{"name":"estimatedMinutesWatched"},{"name":"subscribersGained"},{"name":"subscribersLost"},{"name":"likes"}],
                     "rows":[["2026-12-15",10,30,1,0,2],["2026-12-16",14,41,2,1,3]]}"#.into()),
        ]);
        let ep = Endpoints {
            auth: "https://accounts.google.com/o/oauth2/v2/auth".into(),
            token: format!("{}/token", m.url),
            reports: format!("{}/v2/reports", m.url),
        };
        let secret = SecretString::from("GOCSPX-test".to_owned());
        // The "browser": follows the sign-in URL straight to the loopback redirect.
        let browser = |url: &str| {
            let u = url::Url::parse(url).unwrap();
            let q = |k: &str| {
                u.query_pairs()
                    .find(|(n, _)| n == k)
                    .unwrap()
                    .1
                    .into_owned()
            };
            assert_eq!(q("code_challenge_method"), "S256");
            assert!(q("scope").contains("yt-analytics.readonly"));
            let (redirect, state) = (q("redirect_uri"), q("state"));
            std::thread::spawn(move || {
                let addr = redirect.trim_start_matches("http://");
                let mut s = std::net::TcpStream::connect(addr).unwrap();
                write!(
                    s,
                    "GET /?state={state}&code=the-code HTTP/1.1\r\nHost: x\r\n\r\n"
                )
                .unwrap();
                let mut page = String::new();
                let _ = s.read_to_string(&mut page);
                assert!(page.starts_with("HTTP/1.1 200"));
            });
        };
        let refresh = cfg()
            .connect_with(&ep, &secret, browser, &AtomicBool::new(false))
            .unwrap();
        assert_eq!(refresh.expose_secret(), "rt-secret");
        let series = cfg()
            .fetch_with(&ep, &secret, &refresh, 20_804, 90)
            .unwrap();
        assert_eq!(series.len(), 5);
        assert_eq!(series[0].metric, "Vues");
        assert_eq!(series[0].values, vec![10.0, 14.0]);
        assert_eq!(series[0].labels, vec!["2026-12-15", "2026-12-16"]);

        let req = m.requests.lock().unwrap();
        assert!(
            req[0].body.contains("grant_type=authorization_code")
                && req[0].body.contains("code=the-code")
        );
        assert!(req[0].body.contains("code_verifier="));
        assert!(
            req[1].body.contains("grant_type=refresh_token")
                && req[1].body.contains("refresh_token=rt-secret")
        );
        let head = req[2].head.to_ascii_lowercase();
        assert!(head.contains("authorization: bearer at2"));
        assert!(head.contains("ids=channel%3d%3dmine") && head.contains("startdate=2026-09-18"));
    }

    #[test]
    fn expired_authorisation_is_explained_without_the_secret() {
        let m = mock::serve(vec![(
            400,
            r#"{"error":"invalid_grant","note":"GOCSPX-test"}"#.into(),
        )]);
        let ep = Endpoints {
            token: format!("{}/token", m.url),
            ..Default::default()
        };
        let secret = SecretString::from("GOCSPX-test".to_owned());
        let e = cfg()
            .fetch_with(
                &ep,
                &secret,
                &SecretString::from("rt".to_owned()),
                20_804,
                90,
            )
            .unwrap_err()
            .to_string();
        assert!(e.contains("reconnectez YouTube") && !e.contains("GOCSPX-test"));
    }
}
