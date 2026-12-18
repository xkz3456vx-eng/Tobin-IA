//! `config.toml` in the OS config folder. Never holds a secret.
use crate::{Result, StudioError};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub claude: ClaudeCfg,
    pub elevenlabs: ElevenCfg,
    pub local_voice: crate::local::Speech,
    pub comfy: crate::local::Comfy,
    /// Engine of the realistic shot (Wan, Google Gemini Omni, Grok or an imported MP4).
    pub realistic: crate::cloud_video::RealisticCfg,
    /// Logo proposals drawn by Grok Imagine (paid, after acknowledgement).
    pub logo_gen: crate::logo_gen::LogoGenCfg,
    /// Voxtral: speech to text for the assistant (off by default).
    pub voxtral: crate::mistral::Voxtral,
    /// Timestral: local time-series forecasts.
    pub timestral: crate::mistral::Timestral,
    /// YouTube Analytics connector (read-only).
    pub youtube: crate::youtube::YouTubeCfg,
    /// Instagram statistics connector (read-only).
    pub instagram: crate::instagram::InstagramCfg,
    /// Facebook Page statistics connector (read-only).
    pub facebook: crate::facebook::FacebookCfg,
    /// TikTok statistics connector (read-only).
    pub tiktok: crate::tiktok::TikTokCfg,
    /// X statistics connector (read-only, billed per use by X).
    pub x: crate::x::XCfg,
    /// Marketing assistant: provider and model chosen by the user (never used for the screenplay).
    pub assistant: crate::assistant::AssistantCfg,
    pub paths: Paths,
    pub video: VideoCfg,
    /// Company identity: everything a reseller changes to rebrand the studio.
    pub brand: Brand,
    /// Word → spoken form applied before text-to-speech (e.g. "n8n" = "n huit n").
    pub pronunciations: BTreeMap<String, String>,
}

/// How the app reaches Claude.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Connection {
    /// Claude API with an API key (billed per token).
    #[default]
    Api,
    /// The `claude` command (Claude Code) and its own login, e.g. a Claude subscription.
    ClaudeCode,
    /// The `codex` command (OpenAI Codex CLI) and its own login, e.g. a ChatGPT subscription.
    Codex,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ClaudeCfg {
    pub connection: Connection,
    /// Path of the `claude` command; empty = PATH and the usual install folders.
    pub cli_path: String,
    /// Path of the `codex` command; empty = PATH and the usual install folders.
    pub codex_path: String,
    /// Model passed to Codex (`-m`); empty = Codex's own default.
    pub codex_model: String,
    /// Claude Opus model ID. The app never switches to another model on its own.
    pub model: String,
    pub max_tokens: u32,
    pub timeout_s: u64,
    pub anthropic_version: String,
    /// `output_config.effort` ("low" … "max"); empty = API default.
    pub effort: String,
    /// Model that writes the mascot sheet (user's choice: Claude Haiku). Never used for the screenplay.
    pub character_model: String,
    pub base_url: String,
}

impl Default for ClaudeCfg {
    fn default() -> Self {
        Self {
            connection: Connection::Api,
            cli_path: String::new(),
            codex_path: String::new(),
            codex_model: String::new(),
            model: "claude-opus-5-5".into(),
            max_tokens: 16000,
            timeout_s: 600,
            anthropic_version: "2026-10-21".into(),
            effort: "high".into(),
            character_model: "claude-haiku-5-5".into(),
            base_url: "https://api.anthropic.com".into(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ElevenCfg {
    /// Keep the desktop app offline even with a saved voice ID.
    pub offline: bool,
    /// ID of an existing voice the account is allowed to use. The app never creates or clones voices.
    pub voice_id: String,
    pub model_id: String,
    pub output_format: String,
    pub base_url: String,
    pub timeout_s: u64,
}

impl Default for ElevenCfg {
    fn default() -> Self {
        Self {
            offline: false,
            voice_id: String::new(),
            model_id: "eleven_multilingual_v2".into(),
            output_format: "mp3_44100_128".into(),
            base_url: "https://api.elevenlabs.io".into(),
            timeout_s: 120,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Paths {
    /// Empty = look up `ffmpeg` / `ffprobe` in PATH.
    pub ffmpeg: String,
    pub ffprobe: String,
    /// Empty = OS data folder.
    pub data_dir: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct VideoCfg {
    pub fps: u32,
    pub crf: u32,
    pub subtitles_burned_in: bool,
    pub loudnorm: bool,
}

impl Default for VideoCfg {
    fn default() -> Self {
        Self {
            fps: 30,
            crf: 18,
            subtitles_burned_in: true,
            loudnorm: true,
        }
    }
}

/// Company identity. Empty text fields fall back to the bundled Tobin IA defaults.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Brand {
    pub company_name: String,
    pub product_name: String,
    /// Text printed on the character's uniform.
    pub uniform_text: String,
    /// Path of the logo (SVG, PNG or JPEG); empty = bundled logo. Field name kept for old configs.
    pub logo_svg: String,
    /// Facts the AI may use about the company; empty = bundled `tobin_facts.md`.
    pub facts: String,
    /// System prompt sent with every AI call; empty = bundled `prompts/systeme-video.md`.
    pub system_prompt: String,
    /// Brand colour (#RRGGBB): buttons, text pills, props, studio set.
    pub color_primary: String,
    /// Highlight colour (#RRGGBB): current subtitle word, glows.
    pub color_accent: String,
    /// Character outfit colours (#RRGGBB).
    pub uniform_jacket: String,
    pub uniform_trim: String,
    pub uniform_pants: String,
    pub uniform_shoes: String,
    /// The character's look (face, hair, beard, glasses); Tobin IA's character by default.
    pub character: CharacterLook,
}

impl Default for Brand {
    fn default() -> Self {
        Self {
            company_name: "Tobin IA".into(),
            product_name: "Tobin IA Vidéo Studio".into(),
            uniform_text: "Tobin IA".into(),
            logo_svg: String::new(),
            facts: String::new(),
            system_prompt: String::new(),
            color_primary: "#0040FF".into(),
            color_accent: "#00D4FF".into(),
            uniform_jacket: "#0040FF".into(),
            uniform_trim: "#001E9E".into(),
            uniform_pants: "#0B1F5C".into(),
            uniform_shoes: "#12151F".into(),
            character: CharacterLook::default(),
        }
    }
}

impl Brand {
    pub fn facts(&self) -> &str {
        if self.facts.trim().is_empty() {
            crate::BRAND_FACTS
        } else {
            &self.facts
        }
    }

    pub fn system_prompt(&self) -> &str {
        if self.system_prompt.trim().is_empty() {
            crate::claude::SYSTEM_PROMPT
        } else {
            &self.system_prompt
        }
    }

    /// Logo as an SVG document (custom file or bundled logo). A PNG or JPEG is wrapped in an SVG
    /// that embeds it as a `data:` image.
    pub fn logo(&self) -> Result<String> {
        Ok(self.logo_parts()?.0)
    }

    /// `data:` URI for an `<image>` element. A PNG or JPEG is referenced directly: resvg does not
    /// load images inside a nested SVG image, so the wrapper would draw nothing there.
    pub fn logo_href(&self) -> Result<String> {
        use base64::Engine;
        let (svg, raster) = self.logo_parts()?;
        Ok(raster.unwrap_or_else(|| {
            format!(
                "data:image/svg+xml;base64,{}",
                base64::engine::general_purpose::STANDARD.encode(svg)
            )
        }))
    }

    /// The SVG document, and for a PNG or JPEG the raster `data:` URI.
    fn logo_parts(&self) -> Result<(String, Option<String>)> {
        use base64::Engine;
        if self.logo_svg.trim().is_empty() {
            return Ok((crate::DEFAULT_LOGO_SVG.to_owned(), None));
        }
        let bytes = std::fs::read(self.logo_svg.trim()).map_err(|e| {
            StudioError::Config(format!("logo « {} » illisible : {e}", self.logo_svg))
        })?;
        if bytes.len() > 10 * 1024 * 1024 {
            return Err(StudioError::Config(
                "Logo trop volumineux (10 Mo au plus).".into(),
            ));
        }
        if let Some(mime) = image_mime(&bytes) {
            let size = imagesize::blob_size(&bytes).map_err(|e| {
                StudioError::Config(format!(
                    "logo « {} » : image illisible ({e}).",
                    self.logo_svg
                ))
            })?;
            let (w, h) = (size.width.max(1), size.height.max(1));
            let href = format!(
                "data:{mime};base64,{}",
                base64::engine::general_purpose::STANDARD.encode(&bytes)
            );
            let svg = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}"><image width="{w}" height="{h}" href="{href}"/></svg>"#
            );
            return Ok((svg, Some(href)));
        }
        let text = String::from_utf8(bytes).unwrap_or_default();
        if !text.contains("<svg") {
            return Err(StudioError::Config(format!(
                "« {} » n'est ni un SVG, ni un PNG, ni un JPEG.",
                self.logo_svg
            )));
        }
        Ok((text, None))
    }
}

/// PNG or JPEG type read from the file signature, never from its extension.
pub fn image_mime(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [0xFF, 0xD8, 0xFF, ..] => Some("image/jpeg"),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HairStyle {
    #[default]
    None,
    Short,
    Long,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BeardStyle {
    None,
    Moustache,
    #[default]
    Short,
}

/// Face and hair of the character (colours #RRGGBB).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CharacterLook {
    pub skin: String,
    pub hair_style: HairStyle,
    pub hair_color: String,
    pub beard: BeardStyle,
    pub beard_color: String,
    pub brows_color: String,
    pub eye_color: String,
    pub glasses: bool,
}

impl Default for CharacterLook {
    fn default() -> Self {
        Self {
            skin: "#F1C9A5".into(),
            hair_style: HairStyle::None,
            hair_color: "#5A3A22".into(),
            beard: BeardStyle::Short,
            beard_color: "#7F5D3D".into(),
            brows_color: "#5A3A22".into(),
            eye_color: "#B98B4E".into(),
            glasses: false,
        }
    }
}

/// Character sheet returned by ChatGPT or Gemini (see `prompts/personnage.md`).
/// Untrusted pasted text: unknown fields, bad colours and long texts are refused.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CharacterSheet {
    pub skin: String,
    pub hair_style: HairStyle,
    pub hair_color: String,
    pub beard: BeardStyle,
    pub beard_color: String,
    pub brows_color: String,
    pub eye_color: String,
    pub glasses: bool,
    pub jacket: String,
    pub trim: String,
    pub pants: String,
    pub shoes: String,
    pub uniform_text: String,
}

impl CharacterSheet {
    pub fn parse(text: &str) -> std::result::Result<Self, String> {
        let value = crate::validate::extract_json(text).map_err(|e| e.join(" ; "))?;
        let sheet: Self =
            serde_json::from_value(value).map_err(|e| format!("fiche invalide : {e}"))?;
        for (name, c) in [
            ("skin", &sheet.skin),
            ("hair_color", &sheet.hair_color),
            ("beard_color", &sheet.beard_color),
            ("brows_color", &sheet.brows_color),
            ("eye_color", &sheet.eye_color),
            ("jacket", &sheet.jacket),
            ("trim", &sheet.trim),
            ("pants", &sheet.pants),
            ("shoes", &sheet.shoes),
        ] {
            if rgb(c).is_none() {
                return Err(format!(
                    "« {name} » : couleur « {c} » invalide (format attendu #RRGGBB)."
                ));
            }
        }
        let n = sheet.uniform_text.trim().chars().count();
        if n == 0 || n > 24 {
            return Err("« uniform_text » doit faire de 1 à 24 caractères.".into());
        }
        Ok(sheet)
    }

    /// Puts the sheet into the brand settings (look, outfit, text on the outfit).
    pub fn apply(self, brand: &mut Brand) {
        brand.character = CharacterLook {
            skin: self.skin,
            hair_style: self.hair_style,
            hair_color: self.hair_color,
            beard: self.beard,
            beard_color: self.beard_color,
            brows_color: self.brows_color,
            eye_color: self.eye_color,
            glasses: self.glasses,
        };
        (
            brand.uniform_jacket,
            brand.uniform_trim,
            brand.uniform_pants,
            brand.uniform_shoes,
        ) = (self.jacket, self.trim, self.pants, self.shoes);
        brand.uniform_text = self.uniform_text.trim().to_owned();
    }
}

/// Parses a `#RRGGBB` colour. Anything else is refused: colours are written into SVG.
pub fn rgb(hex: &str) -> Option<[u8; 3]> {
    let h = hex.strip_prefix('#')?;
    if h.len() != 6 || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let v = u32::from_str_radix(h, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

fn dirs() -> Option<directories::ProjectDirs> {
    directories::ProjectDirs::from("fr", "Tobin IA", "Tobin IA Video Studio")
}

impl Config {
    pub fn path() -> Option<PathBuf> {
        dirs().map(|d| d.config_dir().join("config.toml"))
    }

    /// Loads the config, creating it with defaults on first launch.
    pub fn load() -> Result<Self> {
        let Some(path) = Self::path() else {
            return Ok(Self::default());
        };
        match std::fs::read_to_string(&path) {
            Ok(s) => toml::from_str(&s)
                .map_err(|e| StudioError::Config(format!("{} : {e}", path.display()))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let cfg = Self::default();
                cfg.save()?;
                Ok(cfg)
            }
            Err(e) => Err(e.into()),
        }
    }

    pub fn save(&self) -> Result<()> {
        if !self.local_voice.path_valid() {
            return Err(StudioError::Config("Dans Paramètres voix, entrez uniquement le chemin local du service, sans adresse ni clé.".into()));
        }
        let path = Self::path()
            .ok_or_else(|| StudioError::Config("dossier de configuration introuvable".into()))?;
        std::fs::create_dir_all(path.parent().unwrap())?;
        let text = toml::to_string_pretty(self).map_err(|e| StudioError::Config(e.to_string()))?;
        std::fs::write(path, text)?;
        Ok(())
    }

    pub fn data_dir(&self) -> PathBuf {
        if !self.paths.data_dir.is_empty() {
            return PathBuf::from(&self.paths.data_dir);
        }
        dirs()
            .map(|d| d.data_dir().to_path_buf())
            .unwrap_or_else(|| PathBuf::from("tobin-ia-data"))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn colours_are_strict_hex() {
        assert_eq!(super::rgb("#0040ff"), Some([0, 0x40, 0xFF]));
        for bad in ["0040FF", "#0040F", "#0040FG", "#000\"/><script>", ""] {
            assert_eq!(super::rgb(bad), None, "{bad}");
        }
    }

    #[test]
    fn character_sheet_from_chatgpt_is_validated_then_applied() {
        let answer = "Voici la fiche :\n```json\n{\"skin\": \"#8D5524\", \"hair_style\": \"long\", \"hair_color\": \"#1B1B1B\", \"beard\": \"none\", \"beard_color\": \"#1B1B1B\", \"brows_color\": \"#1B1B1B\", \"eye_color\": \"#3B2F2F\", \"glasses\": true, \"jacket\": \"#2E7D32\", \"trim\": \"#1B5E20\", \"pants\": \"#263238\", \"shoes\": \"#3E2723\", \"uniform_text\": \"Vert & Co\"}\n```";
        let sheet = super::CharacterSheet::parse(answer).unwrap();
        let mut brand = super::Brand::default();
        sheet.apply(&mut brand);
        assert_eq!(brand.character.hair_style, super::HairStyle::Long);
        assert!(
            brand.character.glasses
                && brand.uniform_jacket == "#2E7D32"
                && brand.uniform_text == "Vert & Co"
        );
        let tampered = answer.replace("\"#8D5524\"", "\"#8D5524\\\"/><script>\"");
        assert!(super::CharacterSheet::parse(&tampered).is_err());
        assert!(super::CharacterSheet::parse(&answer.replace("\"long\"", "\"mohawk\"")).is_err());
        assert!(super::CharacterSheet::parse(
            &answer.replace("\"glasses\"", "\"hat\": true, \"glasses\"")
        )
        .is_err());
    }

    #[test]
    fn example_config_parses_and_roundtrips() {
        let cfg: super::Config =
            toml::from_str(include_str!("../../../config.example.toml")).unwrap();
        assert_eq!(cfg.claude.model, "claude-opus-5-5");
        assert_eq!(cfg.brand, super::Brand::default());
        assert_eq!(cfg.brand.system_prompt(), crate::claude::SYSTEM_PROMPT);
        let again: super::Config = toml::from_str(&toml::to_string_pretty(&cfg).unwrap()).unwrap();
        assert_eq!(again.elevenlabs.model_id, cfg.elevenlabs.model_id);
    }
}
