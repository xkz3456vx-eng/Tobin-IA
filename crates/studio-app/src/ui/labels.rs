//! French labels for display only. Serialized storyboard values stay unchanged.
use studio_core::model::*;

pub(super) fn purpose(v: Purpose) -> &'static str {
    match v {
        Purpose::Hook => "Accroche",
        Purpose::Point => "Idée clé",
        Purpose::Example => "Exemple",
        Purpose::Joke => "Humour",
        Purpose::Recap => "Résumé",
        Purpose::Cta => "Invitation à agir",
    }
}

pub(super) fn preset(v: Preset) -> &'static str {
    match v {
        Preset::BureauIa => "Bureau",
        Preset::PlateauStudio => "Studio",
        Preset::ReseauNeuronal => "Réseau",
        Preset::SalleFormation => "Formation",
        Preset::EcranCode => "Code",
        Preset::ToitsRose => "Toits roses",
        Preset::FondUni => "Fond uni",
    }
}

pub(super) fn pose(v: Pose) -> &'static str {
    match v {
        Pose::Idle => "Au repos",
        Pose::Talk => "Parle",
        Pose::PointLeft => "Montre à gauche",
        Pose::PointRight => "Montre à droite",
        Pose::Celebrate => "Célèbre",
        Pose::Shrug => "Hausse les épaules",
        Pose::Think => "Réfléchit",
        Pose::Present => "Présente",
        Pose::Wave => "Salue",
        Pose::WalkA => "Marche · pas 1",
        Pose::WalkB => "Marche · pas 2",
    }
}

pub(super) fn expression(v: Expression) -> &'static str {
    match v {
        Expression::Neutral => "Neutre",
        Expression::Happy => "Sourire",
        Expression::Surprised => "Surprise",
        Expression::Thinking => "Réflexion",
        Expression::Skeptical => "Doute",
        Expression::Laughing => "Rire",
        Expression::Serious => "Sérieux",
        Expression::Wink => "Clin d’œil",
    }
}

pub(super) fn transition(v: TransitionType) -> &'static str {
    match v {
        TransitionType::Cut => "Coupe directe",
        TransitionType::Fade => "Fondu",
        TransitionType::SlideLeft => "Glissement à gauche",
        TransitionType::SlideUp => "Glissement vers le haut",
        TransitionType::ZoomThrough => "Zoom",
    }
}

pub(super) fn prop(v: PropType) -> &'static str {
    match v {
        PropType::Laptop => "Ordinateur",
        PropType::Phone => "Téléphone",
        PropType::SpeechBubble => "Bulle de dialogue",
        PropType::ThoughtBubble => "Bulle de pensée",
        PropType::Arrow => "Flèche",
        PropType::Checkmark => "Coche",
        PropType::Cross => "Croix",
        PropType::Lightbulb => "Ampoule",
        PropType::Clock => "Horloge",
        PropType::EuroCoin => "Pièce en euros",
        PropType::Gear => "Engrenage",
        PropType::ChartUp => "Graphique en hausse",
        PropType::ChartDown => "Graphique en baisse",
        PropType::Shield => "Bouclier",
        PropType::Envelope => "Enveloppe",
        PropType::RobotHead => "Tête de robot",
        PropType::Magnifier => "Loupe",
        PropType::Document => "Document",
        PropType::Calendar => "Calendrier",
        PropType::NewsCard => "Actualité",
        PropType::TitleCard => "Titre",
        PropType::Sparkles => "Étincelles",
    }
}

pub(super) fn movement(v: AnimType) -> &'static str {
    match v {
        AnimType::FadeIn => "Apparition",
        AnimType::FadeOut => "Disparition",
        AnimType::SlideIn => "Entrée glissée",
        AnimType::SlideOut => "Sortie glissée",
        AnimType::Pop => "Surgissement",
        AnimType::Bounce => "Rebond",
        AnimType::Shake => "Secousse",
        AnimType::Wiggle => "Balancement",
        AnimType::TypeOn => "Frappe du texte",
        AnimType::DrawLine => "Tracé",
        AnimType::KenBurns => "Zoom progressif",
    }
}

pub(super) fn target(v: Option<Target>) -> String {
    match v {
        Some(Target::Text) => "texte".into(),
        Some(Target::Character) => "personnage".into(),
        Some(Target::Background) => "décor".into(),
        Some(Target::Prop(i)) => format!("accessoire {}", i.saturating_add(1)),
        None => "cible inconnue".into(),
    }
}
