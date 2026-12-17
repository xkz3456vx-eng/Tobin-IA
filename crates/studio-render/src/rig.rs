//! The Tobin IA character, built from `assets/character/rig_base.svg` (same shapes, colours and ids),
//! cut into articulated pieces. Coordinates are the rig's: viewBox 0 0 400 700, feet at (200, 690).
use std::f64::consts::TAU;
use studio_core::config::{BeardStyle, CharacterLook, HairStyle};
use studio_core::model::{Expression, Pose};
use studio_core::text::Mouth;

pub const RIG_REFERENCE: &str = include_str!("../../../assets/character/rig_base.svg");
const PUPIL: &str = "#2B1B10";
const MOUTH: &str = "#3A2214";

const BACK_SHOULDER: (f64, f64) = (92.0, 256.0);
const FRONT_SHOULDER: (f64, f64) = (308.0, 256.0);
const UPPER_ARM: f64 = 85.0;

/// Joint angles in degrees, SVG convention (positive = clockwise on screen). Back arm is on the
/// left of the drawing, front arm on the right: positive back / negative front moves an arm outward.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Angles {
    pub back: (f64, f64),
    pub front: (f64, f64),
    pub head: f64,
}

impl Angles {
    pub fn lerp(a: Angles, b: Angles, p: f64) -> Angles {
        let l = |x: f64, y: f64| x + (y - x) * p;
        Angles {
            back: (l(a.back.0, b.back.0), l(a.back.1, b.back.1)),
            front: (l(a.front.0, b.front.0), l(a.front.1, b.front.1)),
            head: l(a.head, b.head),
        }
    }
}

pub fn base_angles(pose: Pose) -> Angles {
    let a = |b0, b1, f0, f1, head| Angles {
        back: (b0, b1),
        front: (f0, f1),
        head,
    };
    match pose {
        Pose::Idle => a(10.0, 6.0, -10.0, -6.0, 0.0),
        Pose::Talk => a(10.0, 10.0, -35.0, -60.0, 0.0),
        Pose::PointLeft => a(95.0, 5.0, -10.0, -6.0, -4.0),
        Pose::PointRight => a(10.0, 6.0, -95.0, -5.0, 4.0),
        Pose::Celebrate => a(150.0, 20.0, -150.0, -20.0, 0.0),
        Pose::Shrug => a(40.0, 75.0, -40.0, -75.0, 6.0),
        Pose::Think => a(10.0, 8.0, 30.0, 122.0, 6.0),
        Pose::Present => a(40.0, 30.0, -60.0, -40.0, 0.0),
        Pose::Wave => a(10.0, 8.0, -110.0, -40.0, 0.0),
        Pose::WalkA | Pose::WalkB => a(25.0, 10.0, -25.0, -10.0, 0.0),
    }
}

/// Everything that moves in the character at one instant.
#[derive(Clone, Copy, Debug)]
pub struct CharState {
    pub angles: Angles,
    pub expression: Expression,
    /// Mouth while speaking; `None` = resting mouth of the expression.
    pub mouth: Option<Mouth>,
    pub blink: bool,
    /// Vertical offset of the upper body (breathing, bounce), rig units.
    pub body_dy: f64,
    /// Shoulder lift (shrug), rig units.
    pub lift: f64,
    /// Leg swing in degrees (walk).
    pub legs: f64,
    pub flip: bool,
}

/// Pose plus its procedural motion at `t` seconds into the scene.
pub fn pose_state(
    pose: Pose,
    prev: Option<Pose>,
    t: f64,
    speaking: bool,
) -> (Angles, f64, f64, f64) {
    let mut ang = base_angles(pose);
    if let Some(p) = prev.filter(|p| *p != pose && t < 0.2) {
        let x = t / 0.2;
        ang = Angles::lerp(base_angles(p), ang, x * x * (3.0 - 2.0 * x));
    }
    let mut body_dy = (TAU * 0.5 * t).sin() * 2.0;
    let (mut lift, mut legs) = (0.0, 0.0);
    match pose {
        Pose::Talk if speaking => ang.front.0 += (TAU * 2.0 * t).sin() * 8.0,
        Pose::Wave => ang.front.1 += (TAU * 3.0 * t).sin() * 25.0,
        Pose::Celebrate => body_dy -= (TAU * 1.5 * t).sin().abs() * 12.0,
        Pose::Shrug => lift = 10.0,
        Pose::WalkA | Pose::WalkB => {
            let phase = if ((t / 0.25) as i64 + (pose == Pose::WalkB) as i64) % 2 == 0 {
                1.0
            } else {
                -1.0
            };
            legs = 14.0 * phase;
            // Arms swing sideways but never across the "Tobin IA" lettering.
            ang.back.0 = 10.0 + 12.0 * phase;
            ang.front.0 = -10.0 + 12.0 * phase;
        }
        _ => {}
    }
    (ang, body_dy, lift, legs)
}

fn arm(pivot: (f64, f64), (a1, a2): (f64, f64), sleeve: &str, cuff: &str, skin: &str) -> String {
    format!(
        r#"<g transform="translate({:.2},{:.2}) rotate({a1:.2})"><rect x="-27" y="-24" width="54" height="116" rx="27" fill="{sleeve}"/><g transform="translate(0,{UPPER_ARM}) rotate({a2:.2})"><rect x="-23" y="-16" width="46" height="96" rx="23" fill="{sleeve}"/><rect x="-24" y="58" width="48" height="16" rx="6" fill="{cuff}"/><circle cx="0" cy="92" r="20" fill="{skin}"/></g></g>"#,
        pivot.0, pivot.1
    )
}

fn leg(x: f64, hip: f64, swing: f64, shoe: &str, m: &Marks) -> String {
    format!(
        r##"<g transform="rotate({swing:.2},{hip},470)"><rect x="{x}" y="470" width="62" height="190" rx="12" fill="{}"/><path d="{shoe}" fill="{}"/></g>"##,
        m.pants, m.shoes
    )
}

fn brows(e: Expression, color: &str) -> String {
    let (ldy, lrot, rdy, rrot) = match e {
        Expression::Neutral => (0.0, 0.0, 0.0, 0.0),
        Expression::Happy => (-5.0, 0.0, -5.0, 0.0),
        Expression::Surprised => (-14.0, 0.0, -14.0, 0.0),
        Expression::Thinking => (0.0, 0.0, -11.0, -6.0),
        Expression::Skeptical => (5.0, 10.0, -7.0, 0.0),
        Expression::Laughing => (-7.0, 0.0, -7.0, 0.0),
        Expression::Serious => (4.0, 12.0, 4.0, -12.0),
        Expression::Wink => (-4.0, 0.0, -2.0, 0.0),
    };
    format!(
        r#"<g id="brows"><path transform="translate(0,{ldy}) rotate({lrot},162,96)" d="M140 100 q22 -14 44 -2" stroke="{color}" stroke-width="7" stroke-linecap="round" fill="none"/><path transform="translate(0,{rdy}) rotate({rrot},238,96)" d="M216 98 q22 -12 44 2" stroke="{color}" stroke-width="7" stroke-linecap="round" fill="none"/></g>"#
    )
}

fn eye(cx: f64, e: Expression, closed: bool, blink: bool, iris: &str) -> String {
    if blink || closed {
        let d = if closed && !blink {
            format!("M{} 130 q19 -14 38 0", cx - 19.0)
        } else {
            format!("M{} 127 q19 6 38 0", cx - 19.0)
        };
        return format!(
            r#"<path d="{d}" stroke="{PUPIL}" stroke-width="5" stroke-linecap="round" fill="none"/>"#
        );
    }
    let (rx, ry, r, dx, dy) = match e {
        Expression::Surprised => (20.0, 17.0, 8.0, 0.0, 0.0),
        Expression::Happy => (19.0, 12.0, 9.0, 0.0, 0.0),
        Expression::Thinking => (19.0, 14.0, 9.0, 5.0, -5.0),
        Expression::Skeptical if cx < 200.0 => (19.0, 9.0, 8.0, -3.0, 0.0),
        Expression::Skeptical => (19.0, 14.0, 9.0, -3.0, 0.0),
        Expression::Serious => (19.0, 11.0, 9.0, 0.0, 0.0),
        _ => (19.0, 14.0, 9.0, 0.0, 0.0),
    };
    let (px, py) = (cx + dx, 126.0 + dy);
    format!(
        r##"<ellipse cx="{cx}" cy="126" rx="{rx}" ry="{ry}" fill="#fff"/><circle cx="{px}" cy="{py}" r="{r}" fill="{iris}"/><circle cx="{px}" cy="{py}" r="4" fill="{PUPIL}"/><circle cx="{}" cy="{}" r="2.2" fill="#fff"/>"##,
        px + 3.0,
        py - 4.0
    )
}

fn mouth(e: Expression, speaking: Option<Mouth>) -> String {
    let stroke = |d: &str| {
        format!(
            r#"<path d="{d}" stroke="{MOUTH}" stroke-width="5" fill="none" stroke-linecap="round"/>"#
        )
    };
    let fill = |d: &str| format!(r#"<path d="{d}" fill="{MOUTH}"/>"#);
    let ellipse = |rx: f64, ry: f64| {
        format!(r#"<ellipse cx="200" cy="190" rx="{rx}" ry="{ry}" fill="{MOUTH}"/>"#)
    };
    let (id, body) = match speaking {
        Some(Mouth::Small) => ("mouth_small", ellipse(14.0, 6.0)),
        Some(Mouth::Wide) => ("mouth_wide", ellipse(20.0, 12.0)),
        Some(Mouth::Round) => ("mouth_round", ellipse(10.0, 12.0)),
        Some(Mouth::OpenSmile) => ("mouth_open_smile", fill("M172 182 q28 30 56 0 z")),
        Some(Mouth::Closed) | None => (
            "mouth_closed",
            match e {
                Expression::Neutral => stroke("M176 188 q24 10 48 0"),
                Expression::Happy => stroke("M172 184 q28 20 56 0"),
                Expression::Surprised => ellipse(9.0, 11.0),
                Expression::Thinking => stroke("M184 190 q14 -4 26 2"),
                Expression::Skeptical => stroke("M178 192 q20 -10 44 -4"),
                Expression::Laughing => fill("M170 182 q30 34 60 0 z"),
                Expression::Serious => stroke("M180 190 h40"),
                Expression::Wink => stroke("M180 188 q22 12 44 -6"),
            },
        ),
    };
    format!(r#"<g id="{id}">{body}</g>"#)
}

/// Blends a `#RRGGBB` colour toward another one (t = 0 keeps it, 1 gives `to`).
pub fn mix(hex: &str, to: [u8; 3], t: f64) -> String {
    let c = studio_core::config::rgb(hex).unwrap_or([0, 0, 0]);
    let m = |a: u8, b: u8| (a as f64 + (b as f64 - a as f64) * t).round() as u8;
    format!(
        "#{:02X}{:02X}{:02X}",
        m(c[0], to[0]),
        m(c[1], to[1]),
        m(c[2], to[2])
    )
}

/// Shade derived from `hex`; the original Tobin IA palette keeps its exact hand-picked shade.
pub fn shade(hex: &str, tobin_base: &str, tobin_shade: &str, to: [u8; 3], t: f64) -> String {
    if hex.eq_ignore_ascii_case(tobin_base) {
        tobin_shade.to_owned()
    } else {
        mix(hex, to, t)
    }
}

pub const WHITE: [u8; 3] = [255, 255, 255];
pub const BLACK: [u8; 3] = [0, 0, 0];

/// Company marks: logo (as a `data:` URL, any SVG), text on the uniform, outfit and brand colours.
#[derive(Clone, Debug, PartialEq)]
pub struct Marks {
    pub uniform_text: String,
    pub logo_href: String,
    pub primary: String,
    pub accent: String,
    pub jacket: String,
    pub trim: String,
    pub pants: String,
    pub shoes: String,
    pub look: CharacterLook,
}

impl Marks {
    pub fn new(uniform_text: &str, logo_svg: &str) -> Self {
        use base64::Engine;
        let b64 = base64::engine::general_purpose::STANDARD.encode(logo_svg);
        let d = studio_core::config::Brand::default();
        Self {
            uniform_text: uniform_text.to_owned(),
            logo_href: format!("data:image/svg+xml;base64,{b64}"),
            primary: d.color_primary,
            accent: d.color_accent,
            jacket: d.uniform_jacket,
            trim: d.uniform_trim,
            pants: d.uniform_pants,
            shoes: d.uniform_shoes,
            look: d.character,
        }
    }

    /// Marks from the brand settings. Colours are validated: they end up inside SVG.
    pub fn from_brand(brand: &studio_core::config::Brand) -> studio_core::Result<Self> {
        let colour = |label: &str, v: &str| match studio_core::config::rgb(v.trim()) {
            Some(_) => Ok(v.trim().to_uppercase()),
            None => Err(studio_core::StudioError::Config(format!(
                "couleur « {label} » invalide : « {v} » (format attendu #RRGGBB)."
            ))),
        };
        Ok(Self {
            primary: colour("principale", &brand.color_primary)?,
            accent: colour("d'accent", &brand.color_accent)?,
            jacket: colour("veste", &brand.uniform_jacket)?,
            trim: colour("bandes de la tenue", &brand.uniform_trim)?,
            pants: colour("pantalon", &brand.uniform_pants)?,
            shoes: colour("chaussures", &brand.uniform_shoes)?,
            look: {
                let l = &brand.character;
                CharacterLook {
                    skin: colour("peau", &l.skin)?,
                    hair_color: colour("cheveux", &l.hair_color)?,
                    beard_color: colour("barbe", &l.beard_color)?,
                    brows_color: colour("sourcils", &l.brows_color)?,
                    eye_color: colour("yeux", &l.eye_color)?,
                    ..l.clone()
                }
            },
            logo_href: brand.logo_href()?,
            ..Self::new(&brand.uniform_text, "")
        })
    }
}

impl Default for Marks {
    fn default() -> Self {
        Self::new("Tobin IA", studio_core::DEFAULT_LOGO_SVG)
    }
}

/// Beard (Tobin IA's short beard by default), moustache only, or none.
fn beard(look: &CharacterLook) -> String {
    let c = &look.beard_color;
    let moustache = shade(c, "#7F5D3D", "#5A3A22", BLACK, 0.3);
    match look.beard {
        BeardStyle::None => String::new(),
        BeardStyle::Moustache => format!(
            r##"<g id="beard"><path d="M160 190 q40 -22 80 0 q-40 -8 -80 0z" fill="{c}"/></g>"##
        ),
        BeardStyle::Short => format!(
            r##"<g id="beard"><path d="M116 152 q4 84 84 90 q80 -6 84 -90 q-14 30 -42 34 q-38 -10 -84 0 q-28 -4 -42 -34z" fill="{c}" opacity="1"/><path d="M160 190 q40 -22 80 0 q-40 -8 -80 0z" fill="{moustache}"/></g>"##
        ),
    }
}

/// Long hair falls behind the head and shoulders.
fn hair_back(look: &CharacterLook) -> String {
    match look.hair_style {
        HairStyle::Long => format!(
            r##"<path id="hair_back" d="M104 120 q-14 110 6 166 h180 q20 -56 6 -166z" fill="{}"/>"##,
            look.hair_color
        ),
        _ => String::new(),
    }
}

/// Hair on top of the skull (short or long).
fn hair_front(look: &CharacterLook) -> String {
    match look.hair_style {
        HairStyle::None => String::new(),
        _ => format!(
            r##"<path id="hair" d="M104 132 q-8 -102 96 -102 q104 0 96 102 q-10 -44 -34 -60 q-62 -24 -124 0 q-24 16 -34 60z" fill="{}"/>"##,
            look.hair_color
        ),
    }
}

/// SVG of the character in rig coordinates.
pub fn character_svg(st: &CharState, marks: &Marks) -> String {
    let jacket = &marks.jacket;
    let trim = &marks.trim;
    let highlight = shade(jacket, "#0040FF", "#2A6DFF", WHITE, 0.17);
    let cuff = shade(trim, "#001E9E", "#00157A", BLACK, 0.3);
    let look = &marks.look;
    let skin = &look.skin;
    let skin_shade = shade(skin, "#F1C9A5", "#E6B88F", BLACK, 0.06);
    let nose = shade(skin, "#F1C9A5", "#C99872", BLACK, 0.18);
    let a = st.angles;
    let lift = st.lift;
    let marks_flip = if st.flip {
        r#" transform="translate(400,0) scale(-1,1)""#
    } else {
        ""
    };
    let e = st.expression;
    let mut s = String::with_capacity(6000);
    s.push_str(r##"<g id="shadow"><ellipse cx="200" cy="688" rx="130" ry="13" fill="#000" opacity="0.18"/></g>"##);
    s.push_str(r#"<g id="legs">"#);
    s.push_str(&leg(
        134.0,
        165.0,
        st.legs,
        "M122 655h76v26a8 8 0 0 1-8 8h-62a8 8 0 0 1-6-14z",
        marks,
    ));
    s.push_str(&leg(
        204.0,
        235.0,
        -st.legs,
        "M202 655h76v26a8 8 0 0 1-8 8h-62a8 8 0 0 1-6-14z",
        marks,
    ));
    s.push_str("</g>");
    s.push_str(&format!(
        r#"<g id="upper_body" transform="translate(0,{:.2})">"#,
        st.body_dy
    ));
    s.push_str(&format!(
        r#"<g id="arm_back">{}</g>"#,
        arm(
            (BACK_SHOULDER.0, BACK_SHOULDER.1 - lift),
            a.back,
            trim,
            &cuff,
            skin
        )
    ));
    s.push_str(&format!(
        r##"<g id="torso"><path d="M74 246 q126 -46 252 0 q14 4 12 24 l-14 210 h-248 l-14 -210 q-2 -20 12 -24z" fill="{jacket}"/><path d="M74 246 q126 -46 252 0 q14 4 12 24 l-2 30 q-136 -34 -272 0 l-2 -30 q-2 -20 12 -24z" fill="{highlight}" opacity="0.55"/><rect x="78" y="440" width="244" height="24" fill="{trim}"/><rect x="184" y="232" width="32" height="232" fill="{trim}" opacity="0.35"/><g id="uniform_marks"{marks_flip}><image x="124" y="284" width="32" height="32" href="{}"/><text id="uniform_text" x="200" y="370" text-anchor="middle" font-family="Space Grotesk" font-weight="700" font-size="{:.1}" fill="#FFFFFF">{}</text></g></g>"##,
        marks.logo_href,
        // Long company names shrink so they stay on the chest (≈ 220 px wide).
        (220.0 / (marks.uniform_text.chars().count().max(1) as f64 * 0.6)).min(34.0),
        crate::scene::esc(&marks.uniform_text)
    ));
    s.push_str(&format!(r#"<g id="neck"><rect x="164" y="204" width="72" height="46" rx="16" fill="{skin_shade}"/></g>"#));
    s.push_str(&format!(
        r#"<g id="head" transform="rotate({:.2},200,215)">"#,
        a.head
    ));
    s.push_str(&format!(
        r##"{}<g id="ears"><ellipse cx="108" cy="140" rx="15" ry="24" fill="{skin_shade}"/><ellipse cx="292" cy="140" rx="15" ry="24" fill="{skin_shade}"/></g><ellipse cx="200" cy="132" rx="94" ry="98" fill="{skin}"/>{}{}"##,
        hair_back(look),
        if look.hair_style == HairStyle::None { r##"<ellipse cx="172" cy="68" rx="34" ry="14" fill="#fff" opacity="0.28"/>"## } else { "" },
        beard(look),
    ));
    s.push_str(&hair_front(look));
    s.push_str(&brows(e, &look.brows_color));
    let laughing = e == Expression::Laughing;
    s.push_str(r#"<g id="eyes">"#);
    s.push_str(&eye(162.0, e, laughing, st.blink, &look.eye_color));
    s.push_str(&eye(
        238.0,
        e,
        laughing || e == Expression::Wink,
        st.blink,
        &look.eye_color,
    ));
    s.push_str("</g>");
    s.push_str(&format!(r##"<path id="nose" d="M200 128 q-10 22 0 30 q10 -4 12 -10" stroke="{nose}" stroke-width="4" fill="none" stroke-linecap="round"/>"##));
    if look.glasses {
        s.push_str(r##"<g id="glasses" fill="#FFFFFF" fill-opacity="0.12" stroke="#1A1A2E" stroke-width="5"><rect x="134" y="104" width="56" height="44" rx="14"/><rect x="210" y="104" width="56" height="44" rx="14"/><path d="M190 122 q10 -8 20 0" fill="none"/></g>"##);
    }
    s.push_str(&mouth(e, st.mouth));
    s.push_str("</g>");
    s.push_str(&format!(
        r#"<g id="arm_front">{}</g>"#,
        arm(
            (FRONT_SHOULDER.0, FRONT_SHOULDER.1 - lift),
            a.front,
            jacket,
            trim,
            skin
        )
    ));
    s.push_str("</g>");
    s
}

/// Blink every 3 to 5 s for 80 ms (deterministic).
pub fn blinking(t: f64) -> bool {
    let mut start = 0.0;
    let mut k = 0u32;
    while start <= t {
        start += 3.0 + ((k.wrapping_mul(2654435761) >> 16) % 2000) as f64 / 1000.0;
        k += 1;
        if t >= start && t < start + 0.08 {
            return true;
        }
    }
    false
}

/// Contact sheet: every pose (neutral face), then every expression (idle), with labels.
pub fn sheet_svg(marks: &Marks) -> String {
    use studio_core::model::Expression as E;
    let cells: Vec<(Pose, E, &str)> = Pose::ALL
        .iter()
        .map(|&p| (p, E::Neutral, p.name()))
        .chain(E::ALL.iter().map(|&e| (Pose::Idle, e, e.name())))
        .collect();
    let (cw, ch, cols) = (220.0, 400.0, 7);
    let rows = cells.len().div_ceil(cols);
    let mut s = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}"><rect width="100%" height="100%" fill="#EEF2FD"/>"##,
        cw * cols as f64,
        ch * rows as f64
    );
    for (i, (pose, e, label)) in cells.into_iter().enumerate() {
        let (x, y) = ((i % cols) as f64 * cw, (i / cols) as f64 * ch);
        let (angles, body_dy, lift, legs) = pose_state(pose, None, 0.3, false);
        let st = CharState {
            angles,
            expression: e,
            mouth: None,
            blink: false,
            body_dy,
            lift,
            legs,
            flip: false,
        };
        s.push_str(&format!(
            r##"<g transform="translate({:.1},{:.1}) scale(0.5)">{}</g><text x="{:.1}" y="{:.1}" text-anchor="middle" font-family="Inter" font-size="20" fill="#1A1A2E">{label}</text>"##,
            x + 10.0, y + 20.0, character_svg(&st, marks), x + cw / 2.0, y + ch - 14.0
        ));
    }
    s.push_str("</svg>");
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(pose: Pose, e: Expression) -> CharState {
        let (angles, body_dy, lift, legs) = pose_state(pose, None, 0.4, true);
        CharState {
            angles,
            expression: e,
            mouth: None,
            blink: false,
            body_dy,
            lift,
            legs,
            flip: false,
        }
    }

    #[test]
    fn every_pose_keeps_the_identity_of_the_character() {
        for &pose in Pose::ALL {
            for &e in Expression::ALL {
                let svg = character_svg(&state(pose, e), &Marks::default());
                let iris = if e == Expression::Laughing {
                    None
                } else {
                    Some("#B98B4E")
                }; // eyes shut when laughing
                for c in ["#F1C9A5", "#5A3A22", "#0040FF", "#7F5D3D"]
                    .into_iter()
                    .chain(iris)
                {
                    assert!(svg.contains(c), "{pose:?}/{e:?} sans {c}");
                }
                assert!(svg.contains(">Tobin IA</text>"));
                assert!(!svg.to_lowercase().contains("hair"));
            }
        }
    }

    #[test]
    fn rig_shapes_come_from_the_reference_file() {
        let svg = character_svg(&state(Pose::Idle, Expression::Neutral), &Marks::default());
        for piece in [
            "M116 152 q4 84 84 90",
            "M74 246 q126 -46 252 0",
            "M176 188 q24 10 48 0",
            "M200 128 q-10 22 0 30",
        ] {
            assert!(
                RIG_REFERENCE.contains(piece) && svg.contains(piece),
                "{piece}"
            );
        }
        for id in [
            "shadow",
            "legs",
            "arm_back",
            "torso",
            "neck",
            "arm_front",
            "head",
            "beard",
            "brows",
            "eyes",
            "nose",
            "uniform_text",
        ] {
            assert!(svg.contains(&format!("id=\"{id}\"")), "{id}");
        }
    }

    #[test]
    fn blinks_are_short_and_spaced() {
        let frames: Vec<bool> = (0..600).map(|i| blinking(i as f64 / 30.0)).collect();
        let blinks = frames.windows(2).filter(|w| !w[0] && w[1]).count();
        assert!((3..=7).contains(&blinks), "{blinks}");
    }

    #[test]
    fn company_marks_replace_the_default_ones() {
        let marks = Marks::new(
            "Exemple & Fils Rénovation",
            "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 10 10'/>",
        );
        let svg = character_svg(&state(Pose::Idle, Expression::Neutral), &marks);
        assert!(
            svg.contains(">Exemple &amp; Fils Rénovation</text>") && !svg.contains(">Tobin IA<")
        );
        assert!(
            svg.contains(&marks.logo_href)
                && marks.logo_href.starts_with("data:image/svg+xml;base64,")
        );
        assert!(
            svg.contains(r#"font-size="14.7""#),
            "long names shrink to fit the chest"
        );
    }

    #[test]
    fn outfit_colours_come_from_the_brand() {
        let brand = studio_core::config::Brand {
            uniform_jacket: "#c0392b".into(),
            uniform_trim: "#7b241c".into(),
            uniform_pants: "#222222".into(),
            uniform_shoes: "#5d4037".into(),
            ..Default::default()
        };
        let marks = Marks::from_brand(&brand).unwrap();
        let svg = character_svg(&state(Pose::Wave, Expression::Happy), &marks);
        for c in [
            "#C0392B",
            "#7B241C",
            "#222222",
            "#5D4037",
            &mix("#C0392B", WHITE, 0.17),
        ] {
            assert!(svg.contains(c), "{c}");
        }
        for tobin in ["#0040FF", "#001E9E", "#0B1F5C", "#12151F", "#2A6DFF"] {
            assert!(!svg.contains(tobin), "{tobin} still in the outfit");
        }
        let bad = studio_core::config::Brand {
            uniform_pants: "#000\"/><script>".into(),
            ..Default::default()
        };
        assert!(
            Marks::from_brand(&bad).is_err(),
            "colours are validated before reaching the SVG"
        );
    }

    #[test]
    fn a_custom_character_gets_its_hair_beard_glasses_and_colours() {
        let look = CharacterLook {
            skin: "#8D5524".into(),
            hair_style: HairStyle::Long,
            hair_color: "#1B1B1B".into(),
            beard: BeardStyle::None,
            glasses: true,
            eye_color: "#3B2F2F".into(),
            ..Default::default()
        };
        let marks = Marks {
            look,
            ..Marks::default()
        };
        let svg = character_svg(&state(Pose::Talk, Expression::Happy), &marks);
        for c in [
            "#8D5524",
            "#1B1B1B",
            "#3B2F2F",
            "id=\"hair\"",
            "id=\"hair_back\"",
            "id=\"glasses\"",
        ] {
            assert!(svg.contains(c), "{c}");
        }
        assert!(!svg.contains("id=\"beard\"") && !svg.contains("#F1C9A5"));
        let tobin = character_svg(&state(Pose::Talk, Expression::Happy), &Marks::default());
        assert!(
            !tobin.contains("id=\"hair") && !tobin.contains("glasses"),
            "Tobin IA stays bald, without glasses"
        );
    }
}
