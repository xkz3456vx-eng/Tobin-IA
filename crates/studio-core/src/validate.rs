//! Validation of Claude's JSON: JSON Schema first, then strict typing, then Rust-side rules.
use crate::model::{AnimType, Purpose, Scene, Storyboard, Target};
use serde_json::Value;
use std::sync::OnceLock;

pub const SCHEMA: &str = include_str!("../../../schemas/storyboard.schema.json");

fn schema() -> &'static Value {
    static S: OnceLock<Value> = OnceLock::new();
    S.get_or_init(|| serde_json::from_str(SCHEMA).expect("bundled schema is valid JSON"))
}

fn storyboard_validator() -> &'static jsonschema::Validator {
    static V: OnceLock<jsonschema::Validator> = OnceLock::new();
    V.get_or_init(|| jsonschema::validator_for(schema()).expect("bundled schema compiles"))
}

/// Schema of a single scene (used when Claude modifies one scene).
pub fn scene_schema() -> Value {
    serde_json::json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$defs": schema()["$defs"],
        "$ref": "#/$defs/scene"
    })
}

fn scene_validator() -> &'static jsonschema::Validator {
    static V: OnceLock<jsonschema::Validator> = OnceLock::new();
    V.get_or_init(|| jsonschema::validator_for(&scene_schema()).expect("scene schema compiles"))
}

fn schema_errors(v: &jsonschema::Validator, value: &Value) -> Vec<String> {
    v.iter_errors(value)
        .map(|e| {
            let path = e.instance_path.to_string();
            format!("{} : {e}", if path.is_empty() { "/" } else { &path })
        })
        .collect()
}

/// Extracts the JSON object from a model answer (tolerates stray Markdown fences or text).
pub fn extract_json(text: &str) -> Result<Value, Vec<String>> {
    let (start, end) = match (text.find('{'), text.rfind('}')) {
        (Some(s), Some(e)) if e > s => (s, e),
        _ => return Err(vec!["/ : la réponse ne contient aucun objet JSON".into()]),
    };
    serde_json::from_str(&text[start..=end]).map_err(|e| vec![format!("/ : JSON illisible : {e}")])
}

pub fn validate_storyboard(value: &Value) -> Result<Storyboard, Vec<String>> {
    let errs = schema_errors(storyboard_validator(), value);
    if !errs.is_empty() {
        return Err(errs);
    }
    let sb: Storyboard =
        serde_json::from_value(value.clone()).map_err(|e| vec![format!("/ : {e}")])?;
    let errs = storyboard_rules(&sb);
    if errs.is_empty() {
        Ok(sb)
    } else {
        Err(errs)
    }
}

/// Validates an already typed storyboard (after manual edits in the UI).
pub fn check_storyboard(sb: &Storyboard) -> Result<(), Vec<String>> {
    let value = serde_json::to_value(sb).map_err(|e| vec![e.to_string()])?;
    validate_storyboard(&value).map(|_| ())
}

pub fn validate_scene(value: &Value, expected_id: &str) -> Result<Scene, Vec<String>> {
    let errs = schema_errors(scene_validator(), value);
    if !errs.is_empty() {
        return Err(errs);
    }
    let scene: Scene =
        serde_json::from_value(value.clone()).map_err(|e| vec![format!("/ : {e}")])?;
    let mut errs: Vec<String> = scene_rules(&scene)
        .into_iter()
        .map(|e| format!("/ : {e}"))
        .collect();
    if scene.id != expected_id {
        errs.push(format!(
            "/id : l'identifiant doit rester \"{expected_id}\" (reçu \"{}\")",
            scene.id
        ));
    }
    if errs.is_empty() {
        Ok(scene)
    } else {
        Err(errs)
    }
}

fn storyboard_rules(sb: &Storyboard) -> Vec<String> {
    let mut errs = Vec::new();
    for (i, w) in sb.scenes.windows(2).enumerate() {
        if w[0].id >= w[1].id {
            errs.push(format!(
                "/scenes/{} : identifiants non croissants ou en double ({} puis {})",
                i + 1,
                w[0].id,
                w[1].id
            ));
        }
    }
    for (i, s) in sb.scenes.iter().enumerate() {
        errs.extend(
            scene_rules(s)
                .into_iter()
                .map(|e| format!("/scenes/{i} ({}) : {e}", s.id)),
        );
    }
    errs
}

fn scene_rules(s: &Scene) -> Vec<String> {
    let mut errs = Vec::new();
    if !s.character.visible
        && !matches!(
            s.purpose,
            Purpose::Point | Purpose::Example | Purpose::Recap
        )
    {
        errs.push("personnage invisible seulement pour point, example ou recap".into());
    }
    for (i, a) in s.animations.iter().enumerate() {
        if a.start >= a.end {
            errs.push(format!("animation {i} : start doit être < end"));
        }
        match a.target() {
            Some(Target::Prop(n)) if n >= s.props.len() => {
                errs.push(format!("animation {i} : prop:{n} n'existe pas"))
            }
            Some(Target::Text) if s.on_screen_text.is_none() => errs.push(format!(
                "animation {i} : cible \"text\" sans on_screen_text"
            )),
            Some(t) if a.kind == AnimType::TypeOn && t != Target::Text => {
                errs.push(format!("animation {i} : type_on seulement sur \"text\""))
            }
            None => errs.push(format!("animation {i} : cible inconnue \"{}\"", a.target)),
            _ => {}
        }
    }
    errs
}

/// Non-blocking warnings shown to the user.
pub fn warnings(sb: &Storyboard) -> Vec<String> {
    let mut w = Vec::new();
    if let Some(target) = sb.target_duration_s {
        let chars: usize = sb.scenes.iter().map(|s| s.narration.chars().count()).sum();
        if chars as f64 > 1.3 * target * 14.0 {
            w.push(format!("Narration longue : {chars} caractères pour {target:.0} s visées (≈ {:.0} s à l'oral).", chars as f64 / 14.0));
        }
    }
    w
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn demo() -> Value {
        serde_json::from_str(include_str!("../../../examples/demo/storyboard.json")).unwrap()
    }

    #[test]
    fn demo_storyboard_is_valid() {
        let sb = validate_storyboard(&demo()).unwrap();
        assert_eq!(sb.scenes.len(), 3);
    }

    #[test]
    fn invalid_storyboards_are_rejected_with_a_path() {
        type Mutation = Box<dyn Fn(&mut Value)>;
        let cases: Vec<(&str, Mutation)> = vec![
            (
                "décor inconnu",
                Box::new(|v| v["scenes"][0]["background"]["preset"] = "xyz".into()),
            ),
            (
                "start >= end",
                Box::new(|v| {
                    v["scenes"][0]["animations"][0]["start"] = 0.8.into();
                    v["scenes"][0]["animations"][0]["end"] = 0.2.into();
                }),
            ),
            (
                "accessoire hors catalogue",
                Box::new(|v| v["scenes"][1]["props"][0]["type"] = "custom_svg".into()),
            ),
            (
                "svg libre",
                Box::new(|v| v["scenes"][1]["props"][0]["svg"] = "<svg><script/></svg>".into()),
            ),
            (
                "fraction hors 0-1",
                Box::new(|v| v["scenes"][0]["character"]["x"] = 1.4.into()),
            ),
            (
                "id mal formé",
                Box::new(|v| v["scenes"][0]["id"] = "scene1".into()),
            ),
            (
                "ids en double",
                Box::new(|v| v["scenes"][1]["id"] = "s01".into()),
            ),
            (
                "type_on hors texte",
                Box::new(|v| v["scenes"][0]["animations"][0]["type"] = "type_on".into()),
            ),
            (
                "prop inexistant",
                Box::new(|v| v["scenes"][0]["animations"][0]["target"] = "prop:2".into()),
            ),
            (
                "champ inconnu",
                Box::new(|v| v["scenes"][0]["code"] = "echo pwned".into()),
            ),
            (
                "pose inconnue",
                Box::new(|v| v["scenes"][2]["character"]["pose"] = "dab".into()),
            ),
            (
                "pas assez de scènes",
                Box::new(|v| v["scenes"].as_array_mut().unwrap().truncate(2)),
            ),
        ];
        for (name, mutate) in cases {
            let mut v = demo();
            mutate(&mut v);
            let errs = validate_storyboard(&v)
                .err()
                .unwrap_or_else(|| panic!("{name} accepté"));
            assert!(errs.iter().all(|e| e.starts_with('/')), "{name}: {errs:?}");
        }
    }

    #[test]
    fn scene_id_must_not_change() {
        let scene = demo()["scenes"][1].clone();
        assert!(validate_scene(&scene, "s02").is_ok());
        assert!(validate_scene(&scene, "s03").is_err());
    }

    #[test]
    fn extract_json_tolerates_fences() {
        let v = extract_json("```json\n{\"a\": 1}\n```").unwrap();
        assert_eq!(v["a"], 1);
        assert!(extract_json("pas de json").is_err());
    }
}
