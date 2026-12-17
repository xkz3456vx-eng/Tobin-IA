//! Instagram professional account statistics, read-only (Instagram API with Instagram Login).
//! Meta forbids keeping the app secret in an installed app, so there is no OAuth code exchange
//! here: the user pastes the 60-day token generated in the Meta App Dashboard, kept in the
//! keychain and renewed by `ig_refresh_token`, which needs no secret. Nothing is published.
use crate::secrets::{get_key, redact, save_key, ExposeSecret, KeyKind, SecretString};
use crate::stats::{Platform, Series};
use crate::youtube::{date, today};
use crate::{Result, StudioError};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const FOLLOWERS: &str = "Abonnés (relevés)";
const REACH: &str = "Comptes touchés";
const PERMS: &str = "instagram_business_manage_insights";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct InstagramCfg {
    /// Graph API version, e.g. "v27.0".
    pub api_version: String,
}

impl Default for InstagramCfg {
    fn default() -> Self {
        Self {
            api_version: "v27.0".into(),
        }
    }
}

/// GET on the Meta Graph API with the token as a query parameter (Meta's documented form).
pub(crate) fn graph_get(
    service: &'static str,
    permissions: &str,
    url: &str,
    query: &[(&str, &str)],
    token: &SecretString,
) -> Result<Value> {
    let mut req = crate::claude::http_agent(url, 60).get(url);
    for (k, v) in query {
        req = req.query(k, v);
    }
    match req.query("access_token", token.expose_secret()).call() {
        Ok(r) => r.into_json().map_err(|e| StudioError::Network {
            service,
            message: e.to_string(),
        }),
        Err(ureq::Error::Status(status, r)) => {
            let v: Value = r.into_json().unwrap_or(Value::Null);
            let code = v["error"]["code"].as_i64().unwrap_or(0);
            let message = match code {
                190 => {
                    "jeton expiré ou retiré : générez-en un nouveau dans le tableau de bord Meta."
                        .into()
                }
                10 | 200 => format!("permission manquante : le jeton doit inclure {permissions}."),
                _ => redact(
                    v["error"]["message"].as_str().unwrap_or("erreur inconnue"),
                    token,
                )
                .chars()
                .take(300)
                .collect(),
            };
            Err(StudioError::Api {
                service,
                status,
                message,
            })
        }
        // ureq errors include the URL, hence the token: always redacted.
        Err(e) => Err(StudioError::Network {
            service,
            message: redact(&e.to_string(), token),
        }),
    }
}

/// `host/vNN.N`; the version goes into the URL path, so only digits and dots are accepted.
pub(crate) fn graph_base(host: &str, version: &str) -> Result<String> {
    let v = version.trim();
    if !(v.starts_with('v')
        && (2..=8).contains(&v.len())
        && v[1..].bytes().all(|c| c.is_ascii_digit() || c == b'.'))
    {
        return Err(StudioError::Config(
            "Version de l’API Meta invalide (par exemple v27.0).".into(),
        ));
    }
    Ok(format!("{}/{v}", host.trim_end_matches('/')))
}

impl InstagramCfg {
    fn base(&self, host: &str) -> Result<String> {
        graph_base(host, &self.api_version)
    }

    /// Renews the token if possible, then reads the follower count and 30 days of reach.
    /// `previous` is the current follower series, extended with today's count.
    pub fn fetch(&self, previous: Option<&Series>) -> Result<Vec<Series>> {
        let token = get_key(KeyKind::Instagram)?;
        let (series, renewed) =
            self.fetch_with("https://graph.instagram.com", &token, previous, today())?;
        if let Some(t) = renewed {
            save_key(KeyKind::Instagram, t.expose_secret())?;
        }
        Ok(series)
    }

    fn fetch_with(
        &self,
        host: &str,
        token: &SecretString,
        previous: Option<&Series>,
        today: i64,
    ) -> Result<(Vec<Series>, Option<SecretString>)> {
        let base = self.base(host)?;
        // shortcut: renewal is refused for tokens under 24 h old; the current token is then kept.
        let renewed = graph_get(
            "Instagram",
            PERMS,
            &format!("{}/refresh_access_token", host.trim_end_matches('/')),
            &[("grant_type", "ig_refresh_token")],
            token,
        )
        .ok()
        .and_then(|v| {
            v["access_token"]
                .as_str()
                .map(|t| SecretString::from(t.to_owned()))
        });
        let token = renewed.as_ref().unwrap_or(token);
        let me = graph_get(
            "Instagram",
            PERMS,
            &format!("{base}/me"),
            &[("fields", "user_id,username,followers_count")],
            token,
        )?;
        let user = me["user_id"]
            .as_str()
            .map(str::to_owned)
            .or_else(|| me["user_id"].as_u64().map(|n| n.to_string()))
            .filter(|id| !id.is_empty() && id.bytes().all(|c| c.is_ascii_digit()))
            .ok_or(StudioError::Api {
                service: "Instagram",
                status: 200,
                message: "compte introuvable : un compte professionnel (entreprise ou créateur) est nécessaire.".into(),
            })?;
        let mut out = Vec::new();
        let mut followers = previous.cloned().unwrap_or(Series {
            platform: Platform::Instagram,
            metric: FOLLOWERS.into(),
            labels: Vec::new(),
            values: Vec::new(),
        });
        if let Some(n) = me["followers_count"].as_f64() {
            let day = date(today);
            if followers.labels.last() == Some(&day) {
                followers.values.pop();
                followers.labels.pop();
            }
            followers.labels.push(day);
            followers.values.push(n);
            out.push(followers);
        }
        let until = today * 86_400;
        let since = until - 30 * 86_400;
        let v = graph_get(
            "Instagram",
            PERMS,
            &format!("{base}/{user}/insights"),
            &[
                ("metric", "reach"),
                ("period", "day"),
                ("metric_type", "time_series"),
                ("since", &since.to_string()),
                ("until", &until.to_string()),
            ],
            token,
        )?;
        let points = v["data"][0]["values"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        if points.len() >= 2 {
            out.push(Series {
                platform: Platform::Instagram,
                metric: REACH.into(),
                labels: points
                    .iter()
                    .map(|p| {
                        p["end_time"]
                            .as_str()
                            .unwrap_or("")
                            .chars()
                            .take(10)
                            .collect()
                    })
                    .collect(),
                values: points
                    .iter()
                    .map(|p| p["value"].as_f64().unwrap_or(0.0))
                    .collect(),
            });
        }
        Ok((out, renewed))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock;

    #[test]
    fn renews_the_token_and_reads_followers_and_reach() {
        let m = mock::serve(vec![
            (
                200,
                r#"{"access_token":"IGnew","token_type":"bearer","expires_in":5184000}"#.into(),
            ),
            (
                200,
                r#"{"user_id":"17841400000000000","username":"artisan","followers_count":1368}"#
                    .into(),
            ),
            (
                200,
                r#"{"data":[{"name":"reach","period":"day","values":[
                {"value":120,"end_time":"2026-12-15T08:00:00+0000"},
                {"value":150,"end_time":"2026-12-16T08:00:00+0000"}]}]}"#
                    .into(),
            ),
        ]);
        let previous = Series {
            platform: Platform::Instagram,
            metric: FOLLOWERS.into(),
            labels: vec!["2026-12-16".into()],
            values: vec![1360.0],
        };
        let token = SecretString::from("IGold".to_owned());
        let (s, renewed) = InstagramCfg::default()
            .fetch_with(&m.url, &token, Some(&previous), 20_804)
            .unwrap();
        assert_eq!(renewed.unwrap().expose_secret(), "IGnew");
        assert_eq!(s[0].labels, vec!["2026-12-16", "2026-12-17"]);
        assert_eq!(s[0].values, vec![1360.0, 1368.0]);
        assert_eq!(s[1].metric, REACH);
        assert_eq!(s[1].labels, vec!["2026-12-15", "2026-12-16"]);
        let req = m.requests.lock().unwrap();
        assert!(
            req[0].head.contains("grant_type=ig_refresh_token")
                && req[0].head.contains("access_token=IGold")
        );
        assert!(req[1].head.contains("/v27.0/me?") && req[1].head.contains("access_token=IGnew"));
        assert!(
            req[2].head.contains("/v27.0/17841400000000000/insights?")
                && req[2].head.contains("metric_type=time_series")
        );
    }

    #[test]
    fn expired_token_is_explained_without_leaking_it() {
        let err = r#"{"error":{"message":"Invalid OAuth access token IGold","code":190}}"#;
        let m = mock::serve(vec![(400, err.into()), (400, err.into())]);
        let e = InstagramCfg::default()
            .fetch_with(
                &m.url,
                &SecretString::from("IGold".to_owned()),
                None,
                20_804,
            )
            .unwrap_err()
            .to_string();
        assert!(e.contains("tableau de bord Meta") && !e.contains("IGold"));
        let bad = InstagramCfg {
            api_version: "../x".into(),
        };
        assert!(bad.base("https://graph.instagram.com").is_err());
    }
}
