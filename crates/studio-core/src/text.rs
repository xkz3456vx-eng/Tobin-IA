//! Narration clean-up, word timing from the ElevenLabs alignment, captions, SRT and visemes.
use crate::model::{Expression, Format};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Character alignment, same shape as ElevenLabs' `alignment` object.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Alignment {
    pub characters: Vec<String>,
    pub character_start_times_seconds: Vec<f64>,
    pub character_end_times_seconds: Vec<f64>,
}

impl Alignment {
    pub fn is_consistent(&self) -> bool {
        let n = self.characters.len();
        n > 0
            && self.character_start_times_seconds.len() == n
            && self.character_end_times_seconds.len() == n
    }

    /// Fallback: spreads the characters evenly over the audio duration.
    pub fn proportional(text: &str, duration: f64) -> Self {
        let chars: Vec<String> = text.chars().map(String::from).collect();
        let step = duration / chars.len().max(1) as f64;
        Self {
            character_start_times_seconds: (0..chars.len()).map(|i| i as f64 * step).collect(),
            character_end_times_seconds: (1..=chars.len()).map(|i| i as f64 * step).collect(),
            characters: chars,
        }
    }
}

/// Text sent to the voice: no emoji, brackets, URLs; pronunciation dictionary applied.
pub fn clean_narration(text: &str, pronunciations: &BTreeMap<String, String>) -> String {
    let mut out = String::new();
    let mut depth = 0u32;
    for word in text.split_whitespace() {
        if word.starts_with("http://") || word.starts_with("https://") || word.starts_with("www.") {
            continue;
        }
        let mut w = String::new();
        for c in word.chars() {
            match c {
                '(' | '[' => depth += 1,
                ')' | ']' => depth = depth.saturating_sub(1),
                _ if depth > 0 => {}
                '…' => w.push_str("..."),
                c if c.is_alphanumeric() || " .,;:!?'’«»\"-–—%€$&+/@#*".contains(c) => {
                    w.push(c)
                }
                _ => {}
            }
        }
        if !w.is_empty() {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(&w);
        }
    }
    for (from, to) in pronunciations {
        out = replace_word(&out, from, to);
    }
    out
}

fn replace_word(text: &str, from: &str, to: &str) -> String {
    if from.is_empty() {
        return text.to_owned();
    }
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find(from) {
        let before = rest[..i].chars().last();
        let after = rest[i + from.len()..].chars().next();
        let bounded =
            !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric);
        out.push_str(&rest[..i]);
        out.push_str(if bounded { to } else { from });
        rest = &rest[i + from.len()..];
    }
    out.push_str(rest);
    out
}

#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    pub start: f64,
    pub end: f64,
}

/// Words with their times, shifted by `offset` (scene start in the video).
pub fn words(al: &Alignment, offset: f64) -> Vec<Word> {
    let mut words = Vec::new();
    let mut cur: Option<Word> = None;
    for (i, c) in al.characters.iter().enumerate() {
        let (s, e) = (
            al.character_start_times_seconds[i] + offset,
            al.character_end_times_seconds[i] + offset,
        );
        if c.trim().is_empty() {
            words.extend(cur.take());
        } else if let Some(w) = cur.as_mut() {
            w.text.push_str(c);
            w.end = e;
        } else {
            cur = Some(Word {
                text: c.clone(),
                start: s,
                end: e,
            });
        }
    }
    words.extend(cur);
    words
}

#[derive(Clone, Debug, PartialEq)]
pub struct Caption {
    pub start: f64,
    pub end: f64,
    pub words: Vec<Word>,
    /// Word counts per line (1 or 2 lines).
    pub lines: Vec<usize>,
}

fn wrap(words: &[Word], max_chars: usize) -> Vec<usize> {
    let mut lines = vec![0usize];
    let mut len = 0;
    for w in words {
        let n = w.text.chars().count();
        if len > 0 && len + 1 + n > max_chars {
            lines.push(0);
            len = 0;
        }
        len += if len > 0 { n + 1 } else { n };
        *lines.last_mut().unwrap() += 1;
    }
    lines
}

/// Groups of 3 to 5 words, at most 2 lines, cut preferably after punctuation.
pub fn captions(words: &[Word], format: Format) -> Vec<Caption> {
    let max_chars = if format == Format::Vertical { 18 } else { 32 };
    let mut groups: Vec<Vec<Word>> = Vec::new();
    let mut cur: Vec<Word> = Vec::new();
    for w in words {
        let mut trial = cur.clone();
        trial.push(w.clone());
        if !cur.is_empty() && (cur.len() >= 5 || wrap(&trial, max_chars).len() > 2) {
            groups.push(std::mem::take(&mut cur));
        }
        cur.push(w.clone());
        if cur.len() >= 3 && w.text.ends_with([',', '.', ';', ':', '?', '!']) {
            groups.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        groups.push(cur);
    }
    let mut caps: Vec<Caption> = groups
        .into_iter()
        .map(|g| Caption {
            start: g[0].start,
            end: (g.last().unwrap().end).max(g[0].start + 0.6),
            lines: wrap(&g, max_chars),
            words: g,
        })
        .collect();
    for i in 1..caps.len() {
        let next_start = caps[i].start;
        let prev = &mut caps[i - 1];
        if prev.end > next_start || next_start - prev.end < 0.3 {
            prev.end = next_start;
        }
    }
    caps
}

pub fn srt(caps: &[Caption]) -> String {
    fn ts(t: f64) -> String {
        let ms = (t.max(0.0) * 1000.0).round() as u64;
        format!(
            "{:02}:{:02}:{:02},{:03}",
            ms / 3_600_000,
            ms / 60_000 % 60,
            ms / 1000 % 60,
            ms % 1000
        )
    }
    let mut out = String::new();
    for (i, c) in caps.iter().enumerate() {
        let mut idx = 0;
        let lines: Vec<String> = c
            .lines
            .iter()
            .map(|&n| {
                let l = c.words[idx..idx + n]
                    .iter()
                    .map(|w| w.text.as_str())
                    .collect::<Vec<_>>()
                    .join(" ");
                idx += n;
                l
            })
            .collect();
        out.push_str(&format!(
            "{}\n{} --> {}\n{}\n\n",
            i + 1,
            ts(c.start),
            ts(c.end),
            lines.join("\n")
        ));
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mouth {
    Closed,
    Small,
    Wide,
    Round,
    OpenSmile,
}

/// Mouth shape at time `t` (seconds from the start of the scene audio), sampled at 12 fps.
pub fn viseme(al: &Alignment, t: f64, expr: Expression) -> Mouth {
    let t = (t * 12.0).floor() / 12.0;
    let i = al
        .character_start_times_seconds
        .partition_point(|&s| s <= t);
    if i == 0 || t >= al.character_end_times_seconds[i - 1] {
        return Mouth::Closed;
    }
    let c = al.characters[i - 1].to_lowercase();
    let m = match c.chars().next().unwrap_or(' ') {
        'a' | 'à' | 'â' => Mouth::Wide,
        'o' | 'ô' | 'u' | 'ù' | 'û' | 'ü' => Mouth::Round,
        'b' | 'p' | 'm' => Mouth::Closed,
        c if c.is_alphabetic() => Mouth::Small,
        _ => Mouth::Closed,
    };
    if m == Mouth::Wide && matches!(expr, Expression::Happy | Expression::Laughing) {
        Mouth::OpenSmile
    } else {
        m
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eleven_like() -> Alignment {
        Alignment::proportional(
            "Bonjour à tous, voici une vidéo très courte sur Tobin IA.",
            4.0,
        )
    }

    #[test]
    fn captions_are_increasing_and_cover_the_audio() {
        let ws = words(&eleven_like(), 10.0);
        let caps = captions(&ws, Format::Vertical);
        assert!(caps.len() >= 2);
        for w in caps.windows(2) {
            assert!(w[0].start < w[1].start && w[0].end <= w[1].start + 1e-9);
        }
        assert!((caps[0].start - 10.0).abs() < 1e-9);
        assert!((caps.last().unwrap().end - 14.0).abs() < 0.61);
        for c in &caps {
            assert!(c.words.len() <= 5 && c.lines.len() <= 2, "{c:?}");
        }
        assert!(srt(&caps).starts_with("1\n00:00:10,000 --> "));
    }

    #[test]
    fn proportional_fallback_is_consistent() {
        let al = Alignment::proportional("abc", 3.0);
        assert!(al.is_consistent());
        assert_eq!(al.character_end_times_seconds, vec![1.0, 2.0, 3.0]);
    }

    #[test]
    fn visemes_follow_letters() {
        let al = Alignment::proportional("ma", 2.0);
        assert_eq!(viseme(&al, 0.5, Expression::Neutral), Mouth::Closed);
        assert_eq!(viseme(&al, 1.5, Expression::Neutral), Mouth::Wide);
        assert_eq!(viseme(&al, 1.5, Expression::Happy), Mouth::OpenSmile);
        assert_eq!(viseme(&al, 2.5, Expression::Neutral), Mouth::Closed);
    }

    #[test]
    fn cleaning_removes_noise_and_applies_dictionary() {
        let mut p = BTreeMap::new();
        p.insert("n8n".to_owned(), "n huit n".to_owned());
        let out = clean_narration("Voici n8n 🚀 (en bref) https://x.fr ok…", &p);
        assert_eq!(out, "Voici n huit n ok...");
    }
}
