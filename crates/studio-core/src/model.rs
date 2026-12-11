//! Storyboard data model. Mirrors `schemas/storyboard.schema.json` exactly.
use serde::{Deserialize, Serialize};

/// Closed catalogue enum with its wire names and the list of all values.
macro_rules! catalog {
    ($name:ident { $($var:ident = $s:literal),+ $(,)? }) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub enum $name { $(#[serde(rename = $s)] $var),+ }
        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$var),+];
            pub fn name(self) -> &'static str { match self { $($name::$var => $s),+ } }
        }
    };
}

catalog!(Format { Vertical = "9:16", Horizontal = "16:9" });
catalog!(Purpose { Hook = "hook", Point = "point", Example = "example", Joke = "joke", Recap = "recap", Cta = "cta" });
catalog!(VoiceStyle { Neutre = "neutre", Enjoue = "enjoué", Serieux = "sérieux", Complice = "complice", Surpris = "surpris", Ironique = "ironique" });
catalog!(Preset { BureauIa = "bureau_ia", SalleFormation = "salle_formation", EcranCode = "ecran_code", ReseauNeuronal = "reseau_neuronal", PlateauStudio = "plateau_studio", ToitsRose = "toits_rose", FondUni = "fond_uni" });
catalog!(Variant { Clair = "clair", Sombre = "sombre" });
catalog!(Pose { Idle = "idle", Talk = "talk", PointLeft = "point_left", PointRight = "point_right", Celebrate = "celebrate", Shrug = "shrug", Think = "think", Present = "present", Wave = "wave", WalkA = "walk_a", WalkB = "walk_b" });
catalog!(Expression { Neutral = "neutral", Happy = "happy", Surprised = "surprised", Thinking = "thinking", Skeptical = "skeptical", Laughing = "laughing", Serious = "serious", Wink = "wink" });
catalog!(PropType { Laptop = "laptop", Phone = "phone", SpeechBubble = "speech_bubble", ThoughtBubble = "thought_bubble", Arrow = "arrow", Checkmark = "checkmark", Cross = "cross", Lightbulb = "lightbulb", Gear = "gear", RobotHead = "robot_head", ChartUp = "chart_up", ChartDown = "chart_down", Magnifier = "magnifier", Shield = "shield", Envelope = "envelope", Clock = "clock", EuroCoin = "euro_coin", Document = "document", Calendar = "calendar", NewsCard = "news_card", TitleCard = "title_card", Sparkles = "sparkles" });
catalog!(AnimType { FadeIn = "fade_in", FadeOut = "fade_out", SlideIn = "slide_in", SlideOut = "slide_out", Pop = "pop", Bounce = "bounce", Shake = "shake", KenBurns = "ken_burns", TypeOn = "type_on", Wiggle = "wiggle", DrawLine = "draw_line" });
catalog!(Easing { Linear = "linear", EaseIn = "ease_in", EaseOut = "ease_out", EaseInOut = "ease_in_out" });
catalog!(Direction { Left = "left", Right = "right", Top = "top", Bottom = "bottom" });
catalog!(TransitionType { Cut = "cut", Fade = "fade", SlideLeft = "slide_left", SlideUp = "slide_up", ZoomThrough = "zoom_through" });

impl Format {
    pub fn size(self) -> (u32, u32) {
        match self {
            Format::Vertical => (1080, 1920),
            Format::Horizontal => (1920, 1080),
        }
    }
    /// File-name friendly tag.
    pub fn tag(self) -> &'static str {
        match self {
            Format::Vertical => "9x16",
            Format::Horizontal => "16x9",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Storyboard {
    pub schema_version: String,
    pub title: String,
    pub language: String,
    pub format: Format,
    pub summary: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_duration_s: Option<f64>,
    pub scenes: Vec<Scene>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scene {
    pub id: String,
    pub purpose: Purpose,
    pub narration: String,
    pub style_voix: VoiceStyle,
    pub duration_hint_s: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_screen_text: Option<String>,
    pub background: Background,
    pub character: Character,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub props: Vec<Prop>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub animations: Vec<Animation>,
    pub transition: Transition,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_visual_duration_s: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Background {
    pub preset: Preset,
    pub variant: Variant,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Character {
    pub visible: bool,
    pub pose: Pose,
    pub expression: Expression,
    pub x: f64,
    pub y: f64,
    pub scale: f64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flip: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Prop {
    #[serde(rename = "type")]
    pub kind: PropType,
    pub x: f64,
    pub y: f64,
    pub scale: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation_deg: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Animation {
    pub target: String,
    #[serde(rename = "type")]
    pub kind: AnimType,
    pub start: f64,
    pub end: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub easing: Option<Easing>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<Direction>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Character,
    Background,
    Text,
    Prop(usize),
}

impl Animation {
    pub fn target(&self) -> Option<Target> {
        match self.target.as_str() {
            "character" => Some(Target::Character),
            "background" => Some(Target::Background),
            "text" => Some(Target::Text),
            t => t.strip_prefix("prop:")?.parse().ok().map(Target::Prop),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Transition {
    #[serde(rename = "type")]
    pub kind: TransitionType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_s: Option<f64>,
}
