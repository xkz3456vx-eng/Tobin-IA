use thiserror::Error;

/// Application error. Every message is French, actionable, and never contains a secret.
#[derive(Debug, Error)]
pub enum StudioError {
    #[error("Configuration : {0}")]
    Config(String),
    #[error("Clé {0} absente : ouvrez le guide correspondant dans Réglages ou utilisez la variable d'environnement {1}.")]
    MissingKey(&'static str, &'static str),
    #[error("Trousseau du système : {0}")]
    Secret(String),
    #[error("Réseau ({service}) : {message}")]
    Network {
        service: &'static str,
        message: String,
    },
    #[error("{service} a répondu {status} : {message}")]
    Api {
        service: &'static str,
        status: u16,
        message: String,
    },
    #[error(
        "Crédits {0} insuffisants. Réessayez plus tard : les voix déjà générées restent en cache."
    )]
    Quota(&'static str),
    #[error("Claude : {0}")]
    Claude(String),
    #[error("Claude n'a pas produit un JSON valide après 2 corrections. Première erreur : {}", errors.first().map(String::as_str).unwrap_or("?"))]
    InvalidJson { errors: Vec<String>, raw: String },
    #[error("Storyboard invalide : {}", .0.join(" ; "))]
    Validation(Vec<String>),
    #[error("Rendu : {0}")]
    Render(String),
    #[error("FFmpeg : {0}")]
    Ffmpeg(String),
    #[error("Opération annulée.")]
    Cancelled,
    #[error("Fichier : {0}")]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, StudioError>;
