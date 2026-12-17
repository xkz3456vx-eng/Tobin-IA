//! Social-media statistics imported from the CSV exports each network provides
//! (Meta Business Suite, YouTube Studio, TikTok Studio, X Analytics). No account connection.
use crate::{Result, StudioError};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Platform {
    Instagram,
    Facebook,
    X,
    TikTok,
    YouTube,
}

impl Platform {
    pub const ALL: &'static [Platform] = &[
        Platform::Instagram,
        Platform::Facebook,
        Platform::X,
        Platform::TikTok,
        Platform::YouTube,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Platform::Instagram => "Instagram",
            Platform::Facebook => "Facebook",
            Platform::X => "X",
            Platform::TikTok => "TikTok",
            Platform::YouTube => "YouTube",
        }
    }
}

/// One metric over time, e.g. Instagram followers per day.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Series {
    pub platform: Platform,
    pub metric: String,
    /// Row labels (usually dates), as written in the export.
    pub labels: Vec<String>,
    pub values: Vec<f64>,
}

const MAX_BYTES: usize = 20 * 1024 * 1024;
const MAX_ROWS: usize = 100_000;

fn split(line: &str, sep: char) -> Vec<String> {
    let (mut out, mut cur, mut quoted) = (Vec::new(), String::new(), false);
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                cur.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            c if c == sep && !quoted => out.push(std::mem::take(&mut cur).trim().to_owned()),
            c => cur.push(c),
        }
    }
    out.push(cur.trim().to_owned());
    out
}

fn number(cell: &str, sep: char) -> Option<f64> {
    let mut s: String = cell
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '\u{a0}' && *c != '\u{202f}' && *c != '%')
        .collect();
    if sep != ',' && !s.contains('.') {
        s = s.replace(',', "."); // French decimal comma
    } else {
        s = s.replace(',', ""); // thousands separator
    }
    s.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// Reads a CSV export: the first line with several fields is the header, every mostly
/// numeric column becomes a series, the first other column gives the labels.
// shortcut: no multi-line quoted cells; upgrade to the `csv` crate if an export needs them.
pub fn parse_csv(platform: Platform, text: &str) -> Result<Vec<Series>> {
    if text.len() > MAX_BYTES {
        return Err(StudioError::Config(
            "Fichier CSV trop volumineux (20 Mo au plus).".into(),
        ));
    }
    let text = text.trim_start_matches('\u{feff}');
    let lines: Vec<&str> = text
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with("sep="))
        .take(MAX_ROWS + 1)
        .collect();
    let sep = [',', ';', '\t']
        .into_iter()
        .max_by_key(|&c| lines.first().map_or(0, |l| l.matches(c).count()))
        .unwrap_or(',');
    let Some(h) = lines.iter().position(|l| split(l, sep).len() >= 2) else {
        return Err(StudioError::Config(
            "Aucune colonne trouvée dans ce fichier CSV.".into(),
        ));
    };
    let header = split(lines[h], sep);
    let rows: Vec<Vec<String>> = lines[h + 1..].iter().map(|l| split(l, sep)).collect();
    fn cell(r: &[String], c: usize) -> &str {
        r.get(c).map(String::as_str).unwrap_or("")
    }
    let numeric: Vec<bool> = (0..header.len())
        .map(|c| {
            let filled = rows.iter().filter(|r| !cell(r, c).is_empty()).count();
            let nums = rows
                .iter()
                .filter(|r| number(cell(r, c), sep).is_some())
                .count();
            filled > 0 && nums * 5 >= filled * 4
        })
        .collect();
    let label_col = numeric.iter().position(|n| !n);
    let series: Vec<Series> = (0..header.len())
        .filter(|&c| numeric[c])
        .map(|c| {
            let kept: Vec<(usize, f64)> = rows
                .iter()
                .enumerate()
                .filter_map(|(i, r)| number(cell(r, c), sep).map(|v| (i, v)))
                .collect();
            Series {
                platform,
                metric: if header[c].is_empty() {
                    format!("Colonne {}", c + 1)
                } else {
                    header[c].clone()
                },
                labels: kept
                    .iter()
                    .map(|&(i, _)| {
                        label_col
                            .map_or_else(|| (i + 1).to_string(), |l| cell(&rows[i], l).to_owned())
                    })
                    .collect(),
                values: kept.iter().map(|&(_, v)| v).collect(),
            }
        })
        .filter(|s| s.values.len() >= 2)
        .collect();
    if series.is_empty() {
        return Err(StudioError::Config(
            "Aucune colonne de chiffres exploitable (au moins deux valeurs) dans ce fichier CSV."
                .into(),
        ));
    }
    Ok(series)
}

/// Appends today's value to a snapshot series (one point per day, the latest reading wins).
pub fn record(
    previous: Option<&Series>,
    platform: Platform,
    metric: &str,
    day: String,
    value: f64,
) -> Series {
    let mut s = previous.cloned().unwrap_or(Series {
        platform,
        metric: metric.to_owned(),
        labels: Vec::new(),
        values: Vec::new(),
    });
    if s.labels.last() == Some(&day) {
        s.labels.pop();
        s.values.pop();
    }
    s.labels.push(day);
    s.values.push(value);
    s
}

/// One line per series for the assistant: period, last value, change, minimum and maximum.
pub fn summary(all: &[Series]) -> String {
    all.iter()
        .filter_map(|s| {
            let (first, last) = (*s.values.first()?, *s.values.last()?);
            let (lo, hi) = s.values.iter().fold((f64::MAX, f64::MIN), |(a, b), &v| (a.min(v), b.max(v)));
            Some(format!(
                "{} · {} : {} relevés du {} au {}, dernière valeur {last}, évolution {:+}, minimum {lo}, maximum {hi}",
                s.platform.name(),
                s.metric,
                s.values.len(),
                s.labels.first().map_or("?", String::as_str),
                s.labels.last().map_or("?", String::as_str),
                last - first
            ))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Adds the new series, replacing those with the same network and metric.
pub fn merge(all: &mut Vec<Series>, new: Vec<Series>) {
    all.retain(|s| {
        !new.iter()
            .any(|n| n.platform == s.platform && n.metric == s.metric)
    });
    all.extend(new);
}

pub fn load(data_dir: &Path) -> Vec<Series> {
    std::fs::read(data_dir.join("stats.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

pub fn save(data_dir: &Path, all: &[Series]) -> Result<()> {
    std::fs::create_dir_all(data_dir)?;
    let tmp = data_dir.join("stats.json.part");
    std::fs::write(&tmp, serde_json::to_vec_pretty(all).expect("serialisable"))?;
    std::fs::rename(tmp, data_dir.join("stats.json"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_meta_and_french_exports() {
        let meta = "\u{feff}sep=,\n\"Date\",\"Abonnés Instagram\",\"Couverture\"\n\"2026-12-01\",\"1 200\",\"3,456\"\n\"2026-12-02\",\"1 215\",\"4,001\"\n";
        let s = parse_csv(Platform::Instagram, meta).unwrap();
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].metric, "Abonnés Instagram");
        assert_eq!(s[0].values, vec![1200.0, 1215.0]);
        assert_eq!(s[1].values, vec![3456.0, 4001.0]);
        assert_eq!(s[0].labels, vec!["2026-12-01", "2026-12-02"]);

        let fr = "Jour;Vues;Taux\n01/12/2026;10;2,5 %\n02/12/2026;;3,0 %\n03/12/2026;14;3,5 %\n";
        let s = parse_csv(Platform::YouTube, fr).unwrap();
        assert_eq!(s[0].values, vec![10.0, 14.0]);
        assert_eq!(s[0].labels, vec!["01/12/2026", "03/12/2026"]);
        assert_eq!(s[1].values, vec![2.5, 3.0, 3.5]);
        assert!(parse_csv(Platform::X, "a,b\nx,y\n").is_err());
    }

    #[test]
    fn merge_replaces_the_same_metric_and_save_round_trips() {
        let mk = |p, m: &str, v: f64| Series {
            platform: p,
            metric: m.into(),
            labels: vec!["1".into()],
            values: vec![v],
        };
        let mut all = vec![
            mk(Platform::X, "Vues", 1.0),
            mk(Platform::TikTok, "Vues", 2.0),
        ];
        merge(&mut all, vec![mk(Platform::X, "Vues", 3.0)]);
        assert_eq!(
            all,
            vec![
                mk(Platform::TikTok, "Vues", 2.0),
                mk(Platform::X, "Vues", 3.0)
            ]
        );
        let dir = std::env::temp_dir().join(format!("tobin-stats-{}", std::process::id()));
        save(&dir, &all).unwrap();
        assert_eq!(load(&dir), all);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
