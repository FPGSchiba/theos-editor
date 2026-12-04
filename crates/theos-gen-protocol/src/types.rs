//! The `describe` answer and the run request.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::input::InputDecl;

/// The answer of `<command> describe`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Description {
    /// Protocol version.
    pub protocol: u32,
    /// Generator name.
    pub name: String,
    /// Generator version.
    pub version: String,
    /// What the generator produces, for example `map`.
    pub produces: Vec<String>,
    /// Whether the request carries the parent's open notes.
    pub accepts_notes: bool,
    /// The recipes the generator offers.
    pub recipes: Vec<Recipe>,
}

/// One recipe of a generator.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Recipe {
    /// Recipe id.
    pub id: String,
    /// Title shown to people.
    pub title: String,
    /// Declared inputs by name.
    pub inputs: BTreeMap<String, InputDecl>,
    /// Whether the seed changes the result.
    pub seeded: bool,
}

/// The request file of `<command> run --request`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Request {
    /// Protocol version.
    pub protocol: u32,
    /// Recipe id.
    pub recipe: String,
    /// Seed of the run.
    pub seed: u64,
    /// Input values by name.
    pub inputs: Map<String, Value>,
    /// Path of a source output, for refinement runs.
    pub from: Option<PathBuf>,
    /// The parent's open notes.
    pub notes: Vec<Note>,
}

/// An open note of the parent version.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Note {
    /// Note id.
    pub id: String,
    /// What the note is about.
    pub about: String,
    /// The note text.
    pub text: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Event, Frame, InputDecl, Manifest};
    use serde_json::json;

    const DESCRIBE: &str = r#"{"protocol": 1, "name": "theos-maps", "version": "1.0.0", "produces": ["map"],
 "accepts_notes": false,
 "recipes": [{"id": "hearth-valley", "title": "Hearth valley terrain",
              "inputs": {},
              "seeded": true},
             {"id": "town-detail", "title": "Settlement inside a region",
              "inputs": {"feature": {"type": "feature"}},
              "seeded": true}]}"#;

    #[test]
    // AC: CE-29.5
    fn the_describe_example_of_the_protocol_parses() {
        let d: Description = serde_json::from_str(DESCRIBE).unwrap();
        assert_eq!(d.protocol, 1);
        assert_eq!(d.name, "theos-maps");
        assert_eq!(d.recipes.len(), 2);
        assert!(d.recipes[0].inputs.is_empty());
        assert_eq!(
            d.recipes[1].inputs["feature"],
            InputDecl::Feature {
                parent_types: vec![]
            }
        );
        let again: Description = serde_json::from_value(serde_json::to_value(&d).unwrap()).unwrap();
        assert_eq!(again, d);
    }

    #[test]
    // AC: CE-29.7
    fn the_manifest_example_parses_and_keeps_unknown_keys() {
        let text = r#"{"protocol": 1, "generator": "theos-maps@1.0.0", "recipe": "hearth-valley", "seed": 1,
 "inputs": {},
 "outputs": {"base": "s1-base.png", "truth": "s1-truth.png", "inworld": "s1-inworld.png",
             "package": "s1.theosmap"},
 "results": {"relief_m": 1234, "lakes_pct": 2.99, "pass": true}, "timing": {},
 "frame": {"size_m": [24000, 24000], "levels": [{"id": "ground", "elevation_m": 0}]}}"#;
        let m: Manifest = serde_json::from_str(text).unwrap();
        assert_eq!(m.generator, "theos-maps@1.0.0");
        assert_eq!(m.outputs["package"], "s1.theosmap");
        assert_eq!(m.results["pass"], json!(true));
        assert_eq!(m.rest["timing"], json!({}));
        assert!(!m.rest.contains_key("frame"));
        let frame: Frame = m.frame.clone().unwrap();
        assert_eq!(frame.size_m, [24000.0, 24000.0]);
        assert_eq!(frame.levels.unwrap()[0].id, "ground");
        let again: Manifest = serde_json::from_value(serde_json::to_value(&m).unwrap()).unwrap();
        assert_eq!(again, m);
    }

    #[test]
    // AC: CE-29.5
    fn number_and_enum_declarations_parse() {
        let v = json!({"floor": {"type": "number", "default": 1, "min": 1, "max": 10, "integer": true},
 "season": {"type": "enum", "values": ["spring", "autumn"], "default": "spring"}});
        let m: BTreeMap<String, InputDecl> = serde_json::from_value(v).unwrap();
        assert_eq!(
            m["floor"],
            InputDecl::Number {
                default: Some(1.0),
                min: Some(1.0),
                max: Some(10.0),
                integer: true
            }
        );
        assert_eq!(
            m["season"],
            InputDecl::Enum {
                values: vec!["spring".into(), "autumn".into()],
                default: Some("spring".into())
            }
        );
        let cams: InputDecl = serde_json::from_value(json!({"type": "cameras"})).unwrap();
        assert_eq!(cams, InputDecl::Cameras);
        let feat: InputDecl =
            serde_json::from_value(json!({"type": "feature", "parent_types": ["town"]})).unwrap();
        assert_eq!(
            feat,
            InputDecl::Feature {
                parent_types: vec!["town".into()]
            }
        );
    }

    #[test]
    // AC: CE-29.5
    fn an_unknown_input_type_is_kept() {
        let v = json!({"type": "palette", "size": 3});
        let d: InputDecl = serde_json::from_value(v.clone()).unwrap();
        assert_eq!(
            d,
            InputDecl::Other {
                type_name: "palette".into(),
                raw: v
            }
        );
        assert!(serde_json::from_value::<InputDecl>(json!({"values": []})).is_err());
        assert!(serde_json::from_value::<InputDecl>(json!({"type": "enum"})).is_err());
    }

    #[test]
    // AC: CE-29.5
    fn declarations_serialise_like_the_examples() {
        let unknown = json!({"type": "palette", "colours": 3});
        let d: InputDecl = serde_json::from_value(unknown.clone()).unwrap();
        assert_eq!(serde_json::to_value(&d).unwrap(), unknown);
        let number = json!({"type": "number", "default": 1.0, "min": 1.0});
        let d: InputDecl = serde_json::from_value(number.clone()).unwrap();
        assert_eq!(serde_json::to_value(&d).unwrap(), number);
        let feature = json!({"type": "feature"});
        let d: InputDecl = serde_json::from_value(feature.clone()).unwrap();
        assert_eq!(serde_json::to_value(&d).unwrap(), feature);
        let en = json!({"type": "enum", "values": ["a"]});
        let d: InputDecl = serde_json::from_value(en.clone()).unwrap();
        assert_eq!(serde_json::to_value(&d).unwrap(), en);
    }

    #[test]
    // AC: CE-29.5
    fn events_parse_by_their_tag() {
        let p: Event = serde_json::from_str(
            r#"{"event": "progress", "stage": "erosion", "done": 3, "total": 7}"#,
        )
        .unwrap();
        assert_eq!(
            p,
            Event::Progress {
                stage: "erosion".into(),
                done: 3,
                total: 7
            }
        );
        let d: Event =
            serde_json::from_str(r#"{"event": "done", "manifest": "manifest.json"}"#).unwrap();
        assert_eq!(
            d,
            Event::Done {
                manifest: "manifest.json".into()
            }
        );
        let e: Event = serde_json::from_str(r#"{"event": "error", "message": "boom"}"#).unwrap();
        assert_eq!(
            e,
            Event::Error {
                message: "boom".into()
            }
        );
    }

    #[test]
    // AC: CE-29.5
    fn a_request_round_trips() {
        let text = r#"{"protocol": 1, "recipe": "hearth-valley", "seed": 1, "inputs": {}, "from": null,
 "notes": [{"id": "n1", "about": "f04-terrain-v2", "text": "Too much relief."}]}"#;
        let r: Request = serde_json::from_str(text).unwrap();
        assert_eq!(r.from, None);
        assert_eq!(r.notes[0].about, "f04-terrain-v2");
        let again: Request = serde_json::from_value(serde_json::to_value(&r).unwrap()).unwrap();
        assert_eq!(again, r);
    }
}
