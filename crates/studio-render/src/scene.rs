//! Scene compiler: storyboard + timing → one SVG per frame. Layers, back to front:
//! background, Tobin IA logo watermark, props, character, on-screen text; then subtitles and the
//! corner badge over the whole frame. Claude only describes scenes: every shape is drawn here.
use crate::rig::{self, CharState, Marks};
use std::f64::consts::{PI, TAU};
use std::fmt::Write;
use studio_core::model::*;
use studio_core::text::{captions, viseme, words, Alignment, Caption};
use studio_core::timeline::{self, SceneTiming};

pub fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The company logo (any SVG, as a `data:` URL) fitted in a square box, aspect ratio kept.
pub fn logo(href: &str, x: f64, y: f64, width: f64, opacity: f64) -> String {
    format!(
        r#"<image x="{x:.1}" y="{y:.1}" width="{width:.1}" height="{width:.1}" opacity="{opacity}" href="{href}"/>"#
    )
}

/// Stand-alone square SVG document showing the logo (window icon, packaging icon).
pub fn logo_document(href: &str, size: u32) -> String {
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{size}" height="{size}">{}</svg>"#,
        logo(href, 0.0, 0.0, size as f64, 1.0)
    )
}

fn wrap_text(text: &str, max: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for w in text.split_whitespace() {
        match lines.last_mut() {
            Some(l) if l.chars().count() + 1 + w.chars().count() <= max => {
                l.push(' ');
                l.push_str(w);
            }
            _ => lines.push(w.to_owned()),
        }
    }
    lines
}

fn text_lines(lines: &[String], x: f64, y: f64, size: f64, fill: &str, family: &str) -> String {
    let lh = size * 1.2;
    let y0 = y - lh * (lines.len() as f64 - 1.0) / 2.0 + size * 0.35;
    lines
        .iter()
        .enumerate()
        .map(|(i, l)| format!(r#"<text x="{x:.1}" y="{:.1}" text-anchor="middle" font-family="{family}" font-weight="700" font-size="{size:.1}" fill="{fill}">{}</text>"#, y0 + i as f64 * lh, esc(l)))
        .collect()
}

/// Deterministic pseudo-random numbers in [0, 1).
fn rng(seed: u64) -> impl FnMut() -> f64 {
    let mut s = seed;
    move || {
        s = s
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (s >> 33) as f64 / (1u64 << 31) as f64
    }
}

fn background(bg: &Background, w: f64, h: f64, p: &str) -> String {
    let dark = bg.variant == Variant::Sombre;
    let pick = |light: &'static str, darkc: &'static str| if dark { darkc } else { light };
    let mut s = String::new();
    let rect = |s: &mut String, x: f64, y: f64, rw: f64, rh: f64, rx: f64, fill: &str| {
        let _ = write!(
            s,
            r#"<rect x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" rx="{:.1}" fill="{fill}"/>"#,
            x * w,
            y * h,
            rw * w,
            rh * h,
            rx * w
        );
    };
    let grad = |s: &mut String, id: &str, a: &str, b: &str| {
        let _ = write!(
            s,
            r#"<defs><linearGradient id="{p}{id}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{a}"/><stop offset="1" stop-color="{b}"/></linearGradient></defs><rect width="{w}" height="{h}" fill="url(#{p}{id})"/>"#
        );
    };
    match bg.preset {
        Preset::BureauIa => {
            rect(&mut s, 0.0, 0.0, 1.0, 1.0, 0.0, pick("#EEF2FD", "#0B1433"));
            rect(
                &mut s,
                0.06,
                0.12,
                0.3,
                0.2,
                0.01,
                pick("#CBD5F5", "#1B2A66"),
            );
            rect(
                &mut s,
                0.075,
                0.13,
                0.27,
                0.18,
                0.005,
                pick("#AECFFF", "#071033"),
            );
            rect(
                &mut s,
                0.205,
                0.13,
                0.01,
                0.18,
                0.0,
                pick("#CBD5F5", "#1B2A66"),
            );
            rect(
                &mut s,
                0.0,
                0.78,
                1.0,
                0.22,
                0.0,
                pick("#CBD5F5", "#071033"),
            );
            rect(
                &mut s,
                0.0,
                0.775,
                1.0,
                0.01,
                0.0,
                pick("#A9B4D0", "#1B2A66"),
            );
            rect(
                &mut s,
                0.58,
                0.6,
                0.4,
                0.022,
                0.006,
                pick("#9AA8D8", "#1B2A66"),
            );
            rect(
                &mut s,
                0.6,
                0.622,
                0.02,
                0.16,
                0.0,
                pick("#9AA8D8", "#1B2A66"),
            );
            rect(
                &mut s,
                0.94,
                0.622,
                0.02,
                0.16,
                0.0,
                pick("#9AA8D8", "#1B2A66"),
            );
            rect(&mut s, 0.7, 0.47, 0.2, 0.12, 0.01, "#1A1A2E");
            rect(&mut s, 0.71, 0.48, 0.18, 0.1, 0.006, "#2A6DFF");
            rect(&mut s, 0.785, 0.59, 0.03, 0.012, 0.0, "#1A1A2E");
            let _ = write!(
                s,
                r##"<circle cx="{:.1}" cy="{:.1}" r="{:.1}" fill="#00D4FF" opacity="0.18"/>"##,
                0.8 * w,
                0.53 * h,
                0.16 * w
            );
            rect(&mut s, 0.07, 0.68, 0.08, 0.1, 0.01, "#E8A33D");
            for (dx, dy, r) in [(0.0, -0.03, 0.05), (-0.035, -0.0, 0.04), (0.035, 0.0, 0.04)] {
                let _ = write!(
                    s,
                    r##"<circle cx="{:.1}" cy="{:.1}" r="{:.1}" fill="#3C8C52"/>"##,
                    (0.11 + dx) * w,
                    (0.66 + dy) * h,
                    r * w
                );
            }
        }
        Preset::SalleFormation => {
            rect(&mut s, 0.0, 0.0, 1.0, 1.0, 0.0, pick("#E8EEFF", "#0B1433"));
            rect(
                &mut s,
                0.06,
                0.13,
                0.5,
                0.22,
                0.01,
                pick("#FFFFFF", "#1B2A66"),
            );
            for i in 0..4 {
                rect(
                    &mut s,
                    0.1,
                    0.17 + i as f64 * 0.04,
                    0.3 - i as f64 * 0.05,
                    0.008,
                    0.004,
                    pick("#A9B4D0", "#7A9CFF"),
                );
            }
            rect(&mut s, 0.64, 0.1, 0.3, 0.2, 0.0, pick("#F5F7FF", "#071033"));
            rect(&mut s, 0.64, 0.09, 0.3, 0.012, 0.0, "#718096");
            rect(&mut s, 0.0, 0.8, 1.0, 0.2, 0.0, pick("#CBD5F5", "#071033"));
            for i in 0..3 {
                let x = 0.08 + i as f64 * 0.32;
                rect(&mut s, x, 0.84, 0.2, 0.03, 0.01, "#0040FF");
                rect(&mut s, x, 0.77, 0.04, 0.09, 0.01, "#001E9E");
            }
        }
        Preset::EcranCode => {
            rect(&mut s, 0.0, 0.0, 1.0, 1.0, 0.0, pick("#EEF2FD", "#030716"));
            let step = 60.0;
            let grid = pick("#CBD5F5", "#1B2A66");
            let mut x = 0.0;
            while x < w {
                let _ = write!(
                    s,
                    r#"<rect x="{x}" y="0" width="1.5" height="{h}" fill="{grid}"/>"#
                );
                x += step;
            }
            let mut y = 0.0;
            while y < h {
                let _ = write!(
                    s,
                    r#"<rect x="0" y="{y}" width="{w}" height="1.5" fill="{grid}"/>"#
                );
                y += step;
            }
            let mut r = rng(7);
            for (x, y, ww, hh) in [
                (0.05, 0.08, 0.5, 0.2),
                (0.5, 0.3, 0.45, 0.18),
                (0.08, 0.52, 0.4, 0.16),
            ] {
                rect(&mut s, x, y, ww, hh, 0.012, pick("#FFFFFF", "#071033"));
                rect(&mut s, x, y, ww, 0.025, 0.012, pick("#CBD5F5", "#1B2A66"));
                for (i, c) in ["#E5484D", "#E8A33D", "#3C8C52"].iter().enumerate() {
                    let _ = write!(
                        s,
                        r#"<circle cx="{:.1}" cy="{:.1}" r="{:.1}" fill="{c}"/>"#,
                        (x + 0.02 + i as f64 * 0.025) * w,
                        (y + 0.0125) * h,
                        0.007 * w
                    );
                }
                let mut ly = y + 0.045;
                while ly < y + hh - 0.02 {
                    let indent = (r() * 3.0).floor() * 0.03;
                    let len = 0.08 + r() * (ww - 0.15 - indent);
                    rect(
                        &mut s,
                        x + 0.03 + indent,
                        ly,
                        len,
                        0.009,
                        0.004,
                        if r() > 0.6 { "#00D4FF" } else { "#7A9CFF" },
                    );
                    ly += 0.022;
                }
            }
        }
        Preset::ReseauNeuronal => {
            grad(
                &mut s,
                "bg",
                pick("#EEF2FD", "#030716"),
                pick("#D6E0FB", "#071033"),
            );
            let mut r = rng(42);
            let nodes: Vec<(f64, f64, f64)> = (0..34)
                .map(|_| (r() * w, r() * h, 4.0 + r() * 10.0))
                .collect();
            for (i, a) in nodes.iter().enumerate() {
                for b in &nodes[i + 1..] {
                    let d = ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt();
                    if d < 0.3 * w {
                        let _ = write!(
                            s,
                            r##"<line x1="{:.1}" y1="{:.1}" x2="{:.1}" y2="{:.1}" stroke="#2A6DFF" stroke-width="2" opacity="{:.2}"/>"##,
                            a.0,
                            a.1,
                            b.0,
                            b.1,
                            0.5 * (1.0 - d / (0.3 * w))
                        );
                    }
                }
            }
            for (i, (x, y, rad)) in nodes.iter().enumerate() {
                let c = if i % 3 == 0 { "#00D4FF" } else { "#2A6DFF" };
                let _ = write!(
                    s,
                    r#"<circle cx="{x:.1}" cy="{y:.1}" r="{:.1}" fill="{c}" opacity="0.18"/><circle cx="{x:.1}" cy="{y:.1}" r="{rad:.1}" fill="{c}"/>"#,
                    rad * 3.0
                );
            }
        }
        Preset::PlateauStudio => {
            grad(
                &mut s,
                "bg",
                pick("#2A6DFF", "#0040FF"),
                pick("#0040FF", "#001E9E"),
            );
            for i in 0..4 {
                let x = (-0.2 + i as f64 * 0.35) * w;
                let _ = write!(
                    s,
                    r##"<polygon points="{:.1},0 {:.1},0 {:.1},{h} {:.1},{h}" fill="#FFFFFF" opacity="0.07"/>"##,
                    x,
                    x + 0.12 * w,
                    x + 0.45 * w,
                    x + 0.3 * w
                );
            }
            let _ = write!(
                s,
                r##"<ellipse cx="{:.1}" cy="{:.1}" rx="{:.1}" ry="{:.1}" fill="#001E9E" opacity="0.6"/><ellipse cx="{:.1}" cy="{:.1}" rx="{:.1}" ry="{:.1}" fill="#AECFFF" opacity="0.15"/>"##,
                0.5 * w,
                0.9 * h,
                0.8 * w,
                0.14 * h,
                0.5 * w,
                0.85 * h,
                0.4 * w,
                0.03 * h
            );
        }
        Preset::ToitsRose => {
            grad(
                &mut s,
                "sky",
                pick("#BFD7FF", "#071033"),
                pick("#FDE7D9", "#3B2A5A"),
            );
            let _ = write!(
                s,
                r#"<circle cx="{:.1}" cy="{:.1}" r="{:.1}" fill="{}"/>"#,
                0.78 * w,
                0.14 * h,
                0.07 * w.min(h) * 1.6,
                pick("#FFD54A", "#F5F7FF")
            );
            let mut r = rng(3);
            for (row, base, col) in [(0, 0.66, "#C46F59"), (1, 0.74, "#D9826B")] {
                let mut x = -0.05 * w;
                while x < w {
                    let bw = (0.12 + r() * 0.12) * w;
                    let top = (base - 0.04 - r() * 0.06) * h;
                    let _ = write!(
                        s,
                        r#"<polygon points="{:.1},{:.1} {:.1},{:.1} {:.1},{:.1} {:.1},{h} {:.1},{h}" fill="{col}"/>"#,
                        x,
                        top + 0.03 * h,
                        x + bw / 2.0,
                        top,
                        x + bw,
                        top + 0.03 * h,
                        x + bw,
                        x
                    );
                    if row == 1 {
                        rect(
                            &mut s,
                            (x + bw * 0.3) / w,
                            (top + 0.06 * h) / h,
                            0.025,
                            0.02,
                            0.0,
                            pick("#FDE7D9", "#E8A33D"),
                        );
                    }
                    x += bw * 0.92;
                }
            }
        }
        Preset::FondUni => {
            let c = bg
                .color
                .clone()
                .unwrap_or_else(|| pick("#EEF2FD", "#071033").to_owned());
            let _ = write!(s, r#"<rect width="{w}" height="{h}" fill="{}"/>"#, esc(&c));
        }
    }
    s
}

fn prop(kind: PropType, text: Option<&str>, color: Option<&str>, p: &str) -> String {
    let main = |d: &'static str| color.map(esc).unwrap_or_else(|| d.to_owned());
    let label = |max: usize, size: f64, y: f64| {
        text.map(|t| {
            text_lines(
                &wrap_text(t, max).into_iter().take(3).collect::<Vec<_>>(),
                0.0,
                y,
                size,
                "#1A1A2E",
                "Inter",
            )
        })
        .unwrap_or_default()
    };
    match kind {
        PropType::Laptop => format!(r##"<rect x="-80" y="-72" width="160" height="104" rx="10" fill="#1A1A2E"/><rect x="-70" y="-62" width="140" height="84" rx="4" fill="{}"/><path d="M-98 34 h196 l-14 20 h-168z" fill="#CBD5F5"/>"##, main("#2A6DFF")),
        PropType::Phone => format!(r##"<rect x="-42" y="-82" width="84" height="164" rx="16" fill="#1A1A2E"/><rect x="-34" y="-68" width="68" height="132" rx="6" fill="{}"/><circle cx="0" cy="72" r="5" fill="#718096"/>"##, main("#7A9CFF")),
        PropType::SpeechBubble => format!(r##"<path d="M-40 48 l-34 40 l60 -40z" fill="#fff" stroke="{c}" stroke-width="5"/><rect x="-110" y="-66" width="220" height="116" rx="28" fill="#fff" stroke="{c}" stroke-width="5"/><path d="M-38 45 h60" stroke="#fff" stroke-width="8"/>{}"##, label(16, 22.0, -8.0), c = main("#0040FF")),
        PropType::ThoughtBubble => format!(r##"<g fill="#fff" stroke="{c}" stroke-width="5"><circle cx="-60" cy="84" r="10"/><circle cx="-40" cy="62" r="16"/><ellipse cx="0" cy="-10" rx="115" ry="66"/></g>{}"##, label(16, 22.0, -10.0), c = main("#7A9CFF")),
        PropType::Arrow => format!(r##"<path d="M-95 -14 h120 v-28 l70 42 l-70 42 v-28 h-120z" fill="{}"/>"##, main("#00D4FF")),
        PropType::Checkmark => format!(r##"<circle r="80" fill="{}"/><path d="M-36 2 l24 26 l48 -54" stroke="#fff" stroke-width="18" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"##, main("#3C8C52")),
        PropType::Cross => format!(r##"<circle r="80" fill="{}"/><path d="M-30 -30 l60 60 M30 -30 l-60 60" stroke="#fff" stroke-width="18" stroke-linecap="round"/>"##, main("#E5484D")),
        PropType::Lightbulb => format!(r##"<g stroke="#FFD54A" stroke-width="8" stroke-linecap="round"><path d="M0 -98 v-14 M-70 -70 l-10 -10 M70 -70 l10 -10 M-92 -20 h-14 M92 -20 h14"/></g><circle cx="0" cy="-20" r="58" fill="{}"/><rect x="-26" y="34" width="52" height="22" rx="6" fill="#A9B4D0"/><rect x="-20" y="58" width="40" height="16" rx="6" fill="#718096"/>"##, main("#FFD54A")),
        PropType::Gear => {
            let teeth: String = (0..8).map(|i| format!(r#"<rect x="-14" y="-90" width="28" height="30" rx="4" transform="rotate({})"/>"#, i * 45)).collect();
            format!(r##"<g fill="{}">{teeth}<circle r="66"/></g><circle r="24" fill="#EEF2FD"/>"##, main("#718096"))
        }
        PropType::RobotHead => format!(r##"<path d="M0 -70 v-20" stroke="#718096" stroke-width="8"/><circle cx="0" cy="-96" r="10" fill="#00D4FF"/><rect x="-80" y="-70" width="160" height="130" rx="34" fill="{}"/><rect x="-60" y="-46" width="120" height="70" rx="22" fill="#1A1A2E"/><circle cx="-28" cy="-12" r="13" fill="#00D4FF"/><circle cx="28" cy="-12" r="13" fill="#00D4FF"/><path d="M-26 40 q26 14 52 0" stroke="#1A1A2E" stroke-width="7" fill="none" stroke-linecap="round"/><rect x="-96" y="-24" width="16" height="40" rx="6" fill="#718096"/><rect x="80" y="-24" width="16" height="40" rx="6" fill="#718096"/>"##, main("#CBD5F5")),
        PropType::ChartUp | PropType::ChartDown => {
            let up = kind == PropType::ChartUp;
            let bars: String = (0..4).map(|i| { let hgt = if up { 30.0 + i as f64 * 30.0 } else { 120.0 - i as f64 * 30.0 }; format!(r#"<rect x="{}" y="{}" width="30" height="{hgt}" rx="4"/>"#, -76 + i * 42, 80.0 - hgt) }).collect();
            let (line, c) = if up { ("M-70 30 L-20 0 L20 10 L80 -70", "#3C8C52") } else { ("M-70 -70 L-20 -40 L20 -50 L80 30", "#E5484D") };
            format!(r##"<path d="M-90 -90 v170 h180" stroke="#1A1A2E" stroke-width="6" fill="none"/><g fill="{}">{bars}</g><path d="{line}" stroke="{c}" stroke-width="10" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"##, main("#7A9CFF"))
        }
        PropType::Magnifier => format!(r##"<path d="M34 34 l56 56" stroke="#1A1A2E" stroke-width="22" stroke-linecap="round"/><circle cx="-14" cy="-14" r="62" fill="#AECFFF" fill-opacity="0.55" stroke="{}" stroke-width="14"/>"##, main("#1A1A2E")),
        PropType::Shield => format!(r##"<path d="M0 -92 l78 28 v40 q0 74 -78 112 q-78 -38 -78 -112 v-40z" fill="{}"/><path d="M-30 4 l22 24 l40 -46" stroke="#fff" stroke-width="16" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"##, main("#0040FF")),
        PropType::Envelope => format!(r##"<rect x="-96" y="-62" width="192" height="124" rx="12" fill="#fff" stroke="{c}" stroke-width="6"/><path d="M-90 -54 l90 64 l90 -64" stroke="{c}" stroke-width="6" fill="none" stroke-linejoin="round"/>"##, c = main("#0040FF")),
        PropType::Clock => format!(r##"<circle r="84" fill="#fff" stroke="{}" stroke-width="10"/><path d="M0 0 v-52 M0 0 l36 22" stroke="#1A1A2E" stroke-width="9" stroke-linecap="round"/><circle r="8" fill="#1A1A2E"/>"##, main("#0040FF")),
        PropType::EuroCoin => format!(r##"<circle r="82" fill="{}"/><circle r="64" fill="none" stroke="#fff" stroke-opacity="0.5" stroke-width="6"/><text x="0" y="34" text-anchor="middle" font-family="Space Grotesk" font-weight="700" font-size="96" fill="#fff">€</text>"##, main("#E8A33D")),
        PropType::Document => format!(r##"<path d="M-64 -86 h88 l40 40 v132 h-128z" fill="#fff" stroke="{c}" stroke-width="5"/><path d="M24 -86 v40 h40" fill="#CBD5F5"/><g fill="#A9B4D0"><rect x="-44" y="-40" width="70" height="9" rx="4"/><rect x="-44" y="-16" width="88" height="9" rx="4"/><rect x="-44" y="8" width="88" height="9" rx="4"/><rect x="-44" y="32" width="60" height="9" rx="4"/></g>"##, c = main("#A9B4D0")),
        PropType::Calendar => {
            let cells: String = (0..12).map(|i| format!(r#"<rect x="{}" y="{}" width="28" height="22" rx="4"/>"#, -66 + (i % 4) * 36, -22 + (i / 4) * 30)).collect();
            format!(r##"<rect x="-84" y="-80" width="168" height="164" rx="14" fill="#fff" stroke="#A9B4D0" stroke-width="4"/><rect x="-84" y="-80" width="168" height="44" rx="14" fill="{}"/><g fill="#CBD5F5">{cells}</g>"##, main("#E5484D"))
        }
        PropType::NewsCard => format!(r##"<rect x="-150" y="-95" width="300" height="190" rx="16" fill="#fff" stroke="#CBD5F5" stroke-width="4"/><rect x="-150" y="-95" width="300" height="36" rx="16" fill="{}"/><rect x="-150" y="-75" width="300" height="16" fill="{0}"/>{1}"##, main("#0040FF"), label(20, 24.0, 18.0)),
        PropType::Sparkles => {
            let star = |x: f64, y: f64, r: f64, c: &str| format!(r#"<path d="M{x} {} Q{x} {y} {} {y} Q{x} {y} {x} {} Q{x} {y} {} {y} Q{x} {y} {x} {}z" fill="{c}"/>"#, y - r, x + r, y + r, x - r, y - r);
            format!("{}{}{}", star(-30.0, -20.0, 60.0, &main("#00D4FF")), star(50.0, 40.0, 36.0, "#FFD54A"), star(60.0, -60.0, 24.0, "#AECFFF"))
        }
        PropType::TitleCard => String::new(), // drawn full-width by `title_card`
    }
    .replace("id=\"", &format!("id=\"{p}"))
}

#[derive(Clone, Copy, Debug)]
struct Fx {
    dx: f64,
    dy: f64,
    scale: f64,
    rot: f64,
    opacity: f64,
    reveal: f64,
}

fn ease(e: Option<Easing>, p: f64) -> f64 {
    match e.unwrap_or(Easing::EaseInOut) {
        Easing::Linear => p,
        Easing::EaseIn => p * p,
        Easing::EaseOut => 1.0 - (1.0 - p) * (1.0 - p),
        Easing::EaseInOut => p * p * (3.0 - 2.0 * p),
    }
}

fn effects(s: &Scene, target: Target, f: f64, w: f64, h: f64) -> Fx {
    let mut x = Fx {
        dx: 0.0,
        dy: 0.0,
        scale: 1.0,
        rot: 0.0,
        opacity: 1.0,
        reveal: 1.0,
    };
    for a in s.animations.iter().filter(|a| a.target() == Some(target)) {
        let p = ((f - a.start) / (a.end - a.start)).clamp(0.0, 1.0);
        let e = ease(a.easing, p);
        let during = f >= a.start && f <= a.end;
        let (ox, oy) = match a.direction.unwrap_or(Direction::Left) {
            Direction::Left => (-w, 0.0),
            Direction::Right => (w, 0.0),
            Direction::Top => (0.0, -h),
            Direction::Bottom => (0.0, h),
        };
        match a.kind {
            AnimType::FadeIn => x.opacity *= e,
            AnimType::FadeOut => x.opacity *= 1.0 - e,
            AnimType::SlideIn => {
                x.dx += ox * (1.0 - e);
                x.dy += oy * (1.0 - e);
            }
            AnimType::SlideOut => {
                x.dx += ox * e;
                x.dy += oy * e;
            }
            AnimType::Pop => {
                x.scale *= if p < 0.6 {
                    1.15 * p / 0.6
                } else {
                    1.15 - 0.15 * (p - 0.6) / 0.4
                }
            }
            AnimType::Bounce if during => x.dy -= (p * PI * 3.0).sin().abs() * 0.04 * h * (1.0 - p),
            AnimType::Shake if during => x.dx += (p * PI * 12.0).sin() * 0.012 * w,
            AnimType::Wiggle if during => x.rot += (p * PI * 6.0).sin() * 8.0,
            AnimType::KenBurns => x.scale *= 1.0 + 0.06 * e,
            AnimType::TypeOn | AnimType::DrawLine => x.reveal *= e,
            _ => {}
        }
    }
    x
}

fn apply(content: String, fx: Fx, ax: f64, ay: f64) -> String {
    if fx.opacity <= 0.001 || fx.scale.abs() <= 0.001 {
        return String::new();
    }
    if fx.dx == 0.0 && fx.dy == 0.0 && fx.scale == 1.0 && fx.rot == 0.0 && fx.opacity >= 1.0 {
        return content;
    }
    format!(
        r#"<g transform="translate({:.2},{:.2}) rotate({:.2}) scale({:.4}) translate({:.2},{:.2})" opacity="{:.3}">{content}</g>"#,
        ax + fx.dx,
        ay + fx.dy,
        fx.rot,
        fx.scale,
        -ax,
        -ay,
        fx.opacity.min(1.0)
    )
}

/// A storyboard laid out in time, ready to be drawn at any instant.
pub struct Composition {
    pub sb: Storyboard,
    pub format: Format,
    pub timings: Vec<SceneTiming>,
    pub aligns: Vec<Alignment>,
    pub captions: Vec<Caption>,
    pub subtitles: bool,
    /// Always true in production; the logo-detection test turns it off for comparison.
    pub watermark: bool,
    /// Company logo and uniform text.
    pub marks: Marks,
}

/// Replaces colours in one pass, so a colour just written is never replaced again.
pub fn recolor(svg: &str, map: &[(&str, String)]) -> String {
    let mut out = String::with_capacity(svg.len());
    let mut rest = svg;
    while let Some(i) = rest.find('#') {
        out.push_str(&rest[..i]);
        match rest
            .get(i..i + 7)
            .and_then(|c| map.iter().find(|(from, _)| from.eq_ignore_ascii_case(c)))
        {
            Some((_, to)) => {
                out.push_str(to);
                rest = &rest[i + 7..];
            }
            None => {
                out.push('#');
                rest = &rest[i + 1..];
            }
        }
    }
    out.push_str(rest);
    out
}

impl Composition {
    /// Brand palette on sets, props and text pills (the Tobin IA blues are the defaults).
    fn recolor(&self, svg: String) -> String {
        let m = &self.marks;
        if m.primary == "#0040FF" && m.accent == "#00D4FF" {
            return svg;
        }
        let p = &m.primary;
        let map = [
            ("#0040FF", p.clone()),
            (
                "#2A6DFF",
                rig::shade(p, "#0040FF", "#2A6DFF", rig::WHITE, 0.17),
            ),
            (
                "#001E9E",
                rig::shade(p, "#0040FF", "#001E9E", rig::BLACK, 0.4),
            ),
            (
                "#7A9CFF",
                rig::shade(p, "#0040FF", "#7A9CFF", rig::WHITE, 0.48),
            ),
            ("#00D4FF", m.accent.clone()),
        ];
        recolor(&svg, &map)
    }

    /// `audio`: duration and alignment of each scene's narration (alignment `None` = proportional fallback).
    pub fn new(
        sb: Storyboard,
        format: Format,
        audio: Vec<(f64, Option<Alignment>)>,
        subtitles: bool,
    ) -> Self {
        let durs: Vec<f64> = audio.iter().map(|a| a.0).collect();
        let timings = timeline::compute(&sb, &durs);
        let aligns: Vec<Alignment> = audio
            .into_iter()
            .zip(&sb.scenes)
            .map(|((d, al), s)| al.unwrap_or_else(|| Alignment::proportional(&s.narration, d)))
            .collect();
        let all_words: Vec<_> = aligns
            .iter()
            .zip(&timings)
            .flat_map(|(a, t)| words(a, t.start))
            .collect();
        let captions = captions(&all_words, format);
        Self {
            sb,
            format,
            timings,
            aligns,
            captions,
            subtitles,
            watermark: true,
            marks: Marks::default(),
        }
    }

    /// Layout before any audio exists (14 characters per second).
    pub fn estimate(sb: Storyboard, format: Format) -> Self {
        let audio = sb
            .scenes
            .iter()
            .map(|s| (timeline::estimate_audio_s(&s.narration), None))
            .collect();
        Self::new(sb, format, audio, true)
    }

    pub fn duration(&self) -> f64 {
        timeline::total(&self.timings)
    }

    fn size(&self) -> (f64, f64) {
        let (w, h) = self.format.size();
        (w as f64, h as f64)
    }

    fn scene_index(&self, t: f64) -> usize {
        self.timings
            .iter()
            .rposition(|tm| tm.start <= t)
            .unwrap_or(0)
    }

    fn scene_layer(&self, i: usize, local: f64, t: f64, p: &str) -> String {
        let (w, h) = self.size();
        let vertical = self.format == Format::Vertical;
        let s = &self.sb.scenes[i];
        let tm = self.timings[i];
        let f = (local / tm.dur).clamp(0.0, 1.0);
        let mut out = String::with_capacity(20_000);

        out.push_str(&apply(
            self.recolor(background(&s.background, w, h, p)),
            effects(s, Target::Background, f, w, h),
            w / 2.0,
            h / 2.0,
        ));

        let (lw, cy) = if vertical {
            (0.70 * w, 0.42 * h)
        } else {
            (0.38 * w, 0.42 * h)
        };
        let opacity = if s.background.variant == Variant::Sombre {
            0.18
        } else {
            0.12
        };
        let float = (TAU * t / 6.0).sin() * 6.0 * w.min(h) / 1080.0;
        if self.watermark {
            out.push_str(&logo(
                &self.marks.logo_href,
                (w - lw) / 2.0,
                cy - lw / 2.0 + float,
                lw,
                opacity,
            ));
        }

        let unit = w.min(h) / 1080.0;
        for (j, pr) in s.props.iter().enumerate() {
            let fx = effects(s, Target::Prop(j), f, w, h);
            let (px, py) = (pr.x * w, pr.y * h);
            let body = if pr.kind == PropType::TitleCard {
                let size = if vertical { 76.0 } else { 70.0 } * unit * pr.scale.min(1.5);
                let lines = wrap_text(
                    pr.text.as_deref().unwrap_or(&self.sb.title),
                    if vertical { 16 } else { 28 },
                );
                let ch = size * 1.2 * lines.len() as f64 + size * 1.4;
                let c = pr
                    .color
                    .as_deref()
                    .map(esc)
                    .unwrap_or_else(|| "#0040FF".into());
                format!(
                    r#"<rect x="{:.1}" y="{:.1}" width="{:.1}" height="{ch:.1}" rx="{:.1}" fill="{c}"/>{}"#,
                    px - 0.42 * w,
                    py - ch / 2.0,
                    0.84 * w,
                    32.0 * unit,
                    text_lines(&lines, px, py, size, "#FFFFFF", "Space Grotesk")
                )
            } else {
                let mut inner = prop(
                    pr.kind,
                    pr.text.as_deref(),
                    pr.color.as_deref(),
                    &format!("{p}p{j}-"),
                );
                if fx.reveal < 1.0 {
                    inner = format!(
                        r#"<g transform="translate(-100,0) scale({:.4},1) translate(100,0)">{inner}</g>"#,
                        fx.reveal.max(0.001)
                    );
                }
                format!(
                    r#"<g transform="translate({px:.1},{py:.1}) rotate({:.1}) scale({:.4})">{inner}</g>"#,
                    pr.rotation_deg.unwrap_or(0.0),
                    pr.scale * unit
                )
            };
            out.push_str(&apply(self.recolor(body), fx, px, py));
        }

        let c = &s.character;
        if c.visible {
            let prev = i
                .checked_sub(1)
                .map(|k| &self.sb.scenes[k].character)
                .filter(|pc| pc.visible)
                .map(|pc| pc.pose);
            let speaking = local < tm.audio_dur;
            let (angles, body_dy, lift, legs) = rig::pose_state(c.pose, prev, local, speaking);
            let st = CharState {
                angles,
                expression: c.expression,
                mouth: speaking.then(|| viseme(&self.aligns[i], local, c.expression)),
                blink: rig::blinking(t),
                body_dy,
                lift,
                legs,
                flip: c.flip,
            };
            let k = c.scale * if vertical { 0.55 } else { 0.75 } * h / 700.0;
            let (fx_, fy) = (c.x * w, c.y * h);
            let sx = if c.flip { -k } else { k };
            let body = format!(
                r#"<g transform="translate({fx_:.1},{fy:.1}) scale({sx:.4},{k:.4}) translate(-200,-690)">{}</g>"#,
                rig::character_svg(&st, &self.marks)
            );
            out.push_str(&apply(
                body,
                effects(s, Target::Character, f, w, h),
                fx_,
                fy,
            ));
        }

        if let Some(text) = s.on_screen_text.as_deref().filter(|t| !t.is_empty()) {
            let fx = effects(s, Target::Text, f, w, h);
            if fx.reveal <= 0.0 {
                return out; // nothing typed yet (type_on): no empty pill
            }
            let mut size = if vertical { 58.0 } else { 50.0 } * unit;
            let n = text.chars().count() as f64;
            size = size.min(0.86 * w / (n * 0.58 + 1.4));
            let width = n * size * 0.58 + size * 1.4;
            let y = if vertical { 0.17 * h } else { 0.12 * h };
            let shown: String = text.chars().take((fx.reveal * n).ceil() as usize).collect();
            let body = format!(
                r##"<rect x="{:.1}" y="{:.1}" width="{width:.1}" height="{:.1}" rx="{:.1}" fill="#0040FF"/><text x="{:.1}" y="{:.1}" text-anchor="middle" font-family="Space Grotesk" font-weight="700" font-size="{size:.1}" fill="#FFFFFF">{}</text>"##,
                (w - width) / 2.0,
                y - size * 0.95,
                size * 1.6,
                size * 0.5,
                w / 2.0,
                y + size * 0.33,
                esc(&shown)
            );
            out.push_str(&apply(
                self.recolor(body),
                Fx { reveal: 1.0, ..fx },
                w / 2.0,
                y,
            ));
        }
        out
    }

    fn subtitles_svg(&self, t: f64) -> String {
        let Some(c) = self.captions.iter().find(|c| c.start <= t && t < c.end) else {
            return String::new();
        };
        let (w, h) = self.size();
        let vertical = self.format == Format::Vertical;
        let size = if vertical { 64.0 } else { 48.0 };
        let cy = if vertical { 0.68 * h } else { 0.88 * h };
        let current = c.words.iter().rposition(|wd| wd.start <= t);
        let lh = size * 1.2;
        let mut y = cy - lh * (c.lines.len() as f64 - 1.0) / 2.0 + size * 0.35;
        let mut idx = 0;
        let mut out = String::new();
        for &n in &c.lines {
            let spans: String = c.words[idx..idx + n]
                .iter()
                .enumerate()
                .map(|(k, wd)| {
                    let fill = if Some(idx + k) == current {
                        self.marks.accent.as_str()
                    } else {
                        "#FFFFFF"
                    };
                    format!(
                        r#"<tspan fill="{fill}">{}{}</tspan>"#,
                        if k > 0 { " " } else { "" },
                        esc(&wd.text)
                    )
                })
                .collect();
            let plain: String = c.words[idx..idx + n]
                .iter()
                .map(|wd| esc(&wd.text))
                .collect::<Vec<_>>()
                .join(" ");
            let _ = write!(
                out,
                r##"<text x="{:.1}" y="{:.1}" text-anchor="middle" font-family="Space Grotesk" font-weight="700" font-size="{size}" fill="#000" opacity="0.35">{plain}</text>"##,
                w / 2.0,
                y + 6.0
            );
            let _ = write!(
                out,
                r##"<text x="{:.1}" y="{y:.1}" text-anchor="middle" font-family="Space Grotesk" font-weight="700" font-size="{size}" stroke="#030716" stroke-width="14" stroke-linejoin="round" paint-order="stroke">{spans}</text>"##,
                w / 2.0
            );
            y += lh;
            idx += n;
        }
        out
    }

    fn wrap_svg(&self, body: &str) -> String {
        let (w, h) = self.size();
        let badge_w = if self.format == Format::Vertical {
            0.09 * w
        } else {
            0.05 * w
        };
        let margin = 0.04 * w.min(h);
        format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}"><rect width="{w}" height="{h}" fill="#030716"/>{body}{}</svg>"##,
            logo(&self.marks.logo_href, margin, margin, badge_w, 1.0)
        )
    }

    /// Complete frame at `t` seconds.
    pub fn frame_svg(&self, t: f64) -> String {
        let (w, h) = self.size();
        let i = self.scene_index(t);
        let tm = self.timings[i];
        let local = t - tm.start;
        let mut body = self.scene_layer(i, local, t, "a");
        if i + 1 < self.timings.len() && tm.transition > 0.0 && local >= tm.dur - tm.transition {
            let p = ((local - (tm.dur - tm.transition)) / tm.transition).clamp(0.0, 1.0);
            let next = self.scene_layer(i + 1, 0.0, t, "b");
            body = match self.sb.scenes[i].transition.kind {
                TransitionType::Cut => body,
                TransitionType::Fade => format!(r#"{body}<g opacity="{p:.3}">{next}</g>"#),
                TransitionType::SlideLeft => format!(
                    r#"<g transform="translate({:.1},0)">{body}</g><g transform="translate({:.1},0)">{next}</g>"#,
                    -p * w,
                    (1.0 - p) * w
                ),
                TransitionType::SlideUp => format!(
                    r#"<g transform="translate(0,{:.1})">{body}</g><g transform="translate(0,{:.1})">{next}</g>"#,
                    -p * h,
                    (1.0 - p) * h
                ),
                TransitionType::ZoomThrough => {
                    let z = |s: f64| {
                        format!(
                            "translate({:.1},{:.1}) scale({s:.4}) translate({:.1},{:.1})",
                            w / 2.0,
                            h / 2.0,
                            -w / 2.0,
                            -h / 2.0
                        )
                    };
                    format!(
                        r#"<g transform="{}" opacity="{:.3}">{body}</g><g transform="{}" opacity="{p:.3}">{next}</g>"#,
                        z(1.0 + 0.5 * p),
                        1.0 - p,
                        z(0.8 + 0.2 * p)
                    )
                }
            };
        }
        if self.subtitles {
            body.push_str(&self.subtitles_svg(t));
        }
        self.wrap_svg(&body)
    }

    /// Still of scene `i` at 40 % of its length, without subtitles (storyboard thumbnails).
    pub fn scene_still_svg(&self, i: usize) -> String {
        let tm = self.timings[i];
        self.wrap_svg(&self.scene_layer(i, 0.4 * tm.dur, tm.start + 0.4 * tm.dur, "a"))
    }
}
