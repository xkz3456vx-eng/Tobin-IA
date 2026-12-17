//! API keys: environment variable first, then the OS keychain. Never written to disk or logs.
use crate::{Result, StudioError};
pub use secrecy::{ExposeSecret, SecretString};

const SERVICE: &str = "tobin-ia-video-studio";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyKind {
    Anthropic,
    ElevenLabs,
    Mistral,
    /// Secret of the user's Google OAuth client (YouTube connector).
    GoogleClientSecret,
    /// YouTube refresh token obtained at sign-in (never typed by the user).
    YouTube,
    /// 60-day Instagram token generated in the Meta App Dashboard (renewed automatically).
    Instagram,
    /// Facebook Page access token (no expiry when derived from a long-lived User token).
    Facebook,
    /// Client secret of the user's TikTok app.
    TikTokSecret,
    /// TikTok refresh token (rotated at each refresh).
    TikTok,
    /// X refresh token (public client, no secret; rotated at each refresh).
    X,
    /// Gemini API key (realistic video with Gemini Omni).
    Gemini,
    /// xAI API key (realistic video with Grok Imagine).
    Xai,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeySource {
    Env,
    Keyring,
    Missing,
}

impl KeyKind {
    pub fn env_var(self) -> &'static str {
        match self {
            KeyKind::Anthropic => "ANTHROPIC_API_KEY",
            KeyKind::ElevenLabs => "ELEVENLABS_API_KEY",
            KeyKind::Mistral => "MISTRAL_API_KEY",
            KeyKind::GoogleClientSecret => "GOOGLE_CLIENT_SECRET",
            KeyKind::YouTube => "YOUTUBE_REFRESH_TOKEN",
            KeyKind::Instagram => "INSTAGRAM_ACCESS_TOKEN",
            KeyKind::Facebook => "FACEBOOK_PAGE_TOKEN",
            KeyKind::TikTokSecret => "TIKTOK_CLIENT_SECRET",
            KeyKind::TikTok => "TIKTOK_REFRESH_TOKEN",
            KeyKind::X => "X_REFRESH_TOKEN",
            KeyKind::Gemini => "GEMINI_API_KEY",
            KeyKind::Xai => "XAI_API_KEY",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            KeyKind::Anthropic => "Claude (Anthropic)",
            KeyKind::ElevenLabs => "ElevenLabs",
            KeyKind::Mistral => "Mistral (Voxtral)",
            KeyKind::GoogleClientSecret => "Secret du client OAuth Google",
            KeyKind::YouTube => "Autorisation YouTube",
            KeyKind::Instagram => "Jeton Instagram",
            KeyKind::Facebook => "Jeton de la Page Facebook",
            KeyKind::TikTokSecret => "Secret du client TikTok",
            KeyKind::TikTok => "Autorisation TikTok",
            KeyKind::X => "Autorisation X",
            KeyKind::Gemini => "Google Gemini",
            KeyKind::Xai => "xAI (Grok)",
        }
    }
    fn entry(self) -> Result<keyring::Entry> {
        let user = match self {
            KeyKind::Anthropic => "anthropic_api_key",
            KeyKind::ElevenLabs => "elevenlabs_api_key",
            KeyKind::Mistral => "mistral_api_key",
            KeyKind::GoogleClientSecret => "google_client_secret",
            KeyKind::YouTube => "youtube_refresh_token",
            KeyKind::Instagram => "instagram_access_token",
            KeyKind::Facebook => "facebook_page_token",
            KeyKind::TikTokSecret => "tiktok_client_secret",
            KeyKind::TikTok => "tiktok_refresh_token",
            KeyKind::X => "x_refresh_token",
            KeyKind::Gemini => "gemini_api_key",
            KeyKind::Xai => "xai_api_key",
        };
        keyring::Entry::new(SERVICE, user).map_err(|e| StudioError::Secret(e.to_string()))
    }
}

fn from_env(kind: KeyKind) -> Option<SecretString> {
    std::env::var(kind.env_var())
        .ok()
        .filter(|v| !v.trim().is_empty())
        .map(|v| SecretString::from(v.trim().to_owned()))
}

fn from_keyring(kind: KeyKind) -> Option<SecretString> {
    kind.entry()
        .ok()?
        .get_password()
        .ok()
        .map(SecretString::from)
}

pub fn get_key(kind: KeyKind) -> Result<SecretString> {
    from_env(kind)
        .or_else(|| from_keyring(kind))
        .ok_or(StudioError::MissingKey(kind.label(), kind.env_var()))
}

pub fn key_source(kind: KeyKind) -> KeySource {
    if from_env(kind).is_some() {
        KeySource::Env
    } else if from_keyring(kind).is_some() {
        KeySource::Keyring
    } else {
        KeySource::Missing
    }
}

pub fn save_key(kind: KeyKind, value: &str) -> Result<()> {
    kind.entry()?.set_password(value.trim()).map_err(|e| {
        StudioError::Secret(format!(
            "{e} (sous Linux, un service Secret Service comme GNOME Keyring doit tourner)"
        ))
    })
}

pub fn delete_key(kind: KeyKind) -> Result<()> {
    match kind.entry()?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(StudioError::Secret(e.to_string())),
    }
}

/// Removes any occurrence of the secret from a text that is about to be shown or logged.
pub fn redact(text: &str, secret: &SecretString) -> String {
    let s = secret.expose_secret();
    if s.len() < 4 {
        text.to_owned()
    } else {
        text.replace(s, "●●●●")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redact_hides_the_key_and_debug_never_shows_it() {
        let k = SecretString::from("sk-test-DO-NOT-LOG".to_owned());
        assert_eq!(
            redact("bad key sk-test-DO-NOT-LOG here", &k),
            "bad key ●●●● here"
        );
        assert!(!format!("{k:?}").contains("DO-NOT-LOG"));
    }
}
