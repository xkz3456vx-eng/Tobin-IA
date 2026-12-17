//! Facebook Page statistics, read-only (Graph API Page Insights).
//! As for Instagram, no app secret in the installed app: the user pastes a Page access token
//! obtained from a long-lived User token, which Meta documents as having no expiry date.
use crate::instagram::{graph_base, graph_get};
use crate::secrets::{get_key, KeyKind, SecretString};
use crate::stats::{Platform, Series};
use crate::youtube::{date, today};
use crate::{Result, StudioError};
use serde::{Deserialize, Serialize};

const PERMS: &str = "read_insights et pages_read_engagement";
/// Metrics still valid in December 2026 (impressions and fans were removed in 2025).
const METRICS: &[(&str, &str)] = &[
    ("page_follows", "Abonnés"),
    ("page_media_view", "Vues du contenu"),
    ("page_post_engagements", "Interactions"),
    ("page_views_total", "Visites de la Page"),
];

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct FacebookCfg {
    /// Graph API version, e.g. "v27.0".
    pub api_version: String,
}

impl Default for FacebookCfg {
    fn default() -> Self {
        Self {
            api_version: "v27.0".into(),
        }
    }
}

impl FacebookCfg {
    /// The last 89 days of the Page (Meta allows up to 90 days per request).
    pub fn fetch(&self) -> Result<Vec<Series>> {
        let token = get_key(KeyKind::Facebook)?;
        self.fetch_with("https://graph.facebook.com", &token, today())
    }

    fn fetch_with(&self, host: &str, token: &SecretString, today: i64) -> Result<Vec<Series>> {
        let base = graph_base(host, &self.api_version)?;
        let page = graph_get(
            "Facebook",
            PERMS,
            &format!("{base}/me"),
            &[("fields", "id,name")],
            token,
        )?;
        let id = page["id"]
            .as_str()
            .filter(|id| !id.is_empty() && id.bytes().all(|c| c.is_ascii_digit()))
            .ok_or(StudioError::Api {
                service: "Facebook",
                status: 200,
                message:
                    "jeton de Page attendu : récupérez le jeton de la Page, pas celui du compte."
                        .into(),
            })?
            .to_owned();
        let names: Vec<&str> = METRICS.iter().map(|m| m.0).collect();
        let v = graph_get(
            "Facebook",
            PERMS,
            &format!("{base}/{id}/insights"),
            &[
                ("metric", &names.join(",")),
                ("period", "day"),
                ("since", &date(today - 89)),
                ("until", &date(today)),
            ],
            token,
        )?;
        let data = v["data"].as_array().cloned().unwrap_or_default();
        let series: Vec<Series> = METRICS
            .iter()
            .filter_map(|(name, label)| {
                let d = data
                    .iter()
                    .find(|d| d["name"] == *name && d["period"] == "day")?;
                let points = d["values"].as_array()?;
                Some(Series {
                    platform: Platform::Facebook,
                    metric: (*label).to_owned(),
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
                })
            })
            .filter(|s| s.values.len() >= 2)
            .collect();
        if series.is_empty() {
            return Err(StudioError::Config(
                "Facebook n’a renvoyé aucune donnée exploitable pour cette Page.".into(),
            ));
        }
        Ok(series)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock;

    #[test]
    fn reads_page_metrics_over_89_days() {
        let m = mock::serve(vec![
            (200, r#"{"id":"104000000000001","name":"Menuiserie Blagnac"}"#.into()),
            (200, r#"{"data":[
              {"name":"page_follows","period":"day","values":[{"value":410,"end_time":"2026-12-15T08:00:00+0000"},{"value":412,"end_time":"2026-12-16T08:00:00+0000"}]},
              {"name":"page_media_view","period":"day","values":[{"value":900,"end_time":"2026-12-15T08:00:00+0000"},{"value":1100,"end_time":"2026-12-16T08:00:00+0000"}]}]}"#.into()),
        ]);
        let s = FacebookCfg::default()
            .fetch_with(&m.url, &SecretString::from("EAApage".to_owned()), 20_804)
            .unwrap();
        assert_eq!(s.len(), 2);
        assert_eq!(
            (s[0].metric.as_str(), s[0].values.clone()),
            ("Abonnés", vec![410.0, 412.0])
        );
        assert_eq!(s[1].labels, vec!["2026-12-15", "2026-12-16"]);
        let req = m.requests.lock().unwrap();
        let q = &req[1].head;
        assert!(q.contains("/v27.0/104000000000001/insights?") && q.contains("since=2026-09-19"));
        assert!(q.contains("metric=page_follows%2Cpage_media_view"));
    }

    #[test]
    fn missing_permission_is_explained_without_the_token() {
        let m = mock::serve(vec![(
            403,
            r#"{"error":{"message":"(#10) EAApage lacks permission","code":10}}"#.into(),
        )]);
        let e = FacebookCfg::default()
            .fetch_with(&m.url, &SecretString::from("EAApage".to_owned()), 20_804)
            .unwrap_err()
            .to_string();
        assert!(e.contains("read_insights") && !e.contains("EAApage"));
    }
}
