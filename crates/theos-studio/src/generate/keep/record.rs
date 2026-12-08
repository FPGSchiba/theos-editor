//! The version record of a keep (P09 §5.8 step 3, data model §8): its fields from the seed's
//! manifest, the copied outputs and the addresses, for P05's record builder.

use std::collections::BTreeMap;

use serde_json::{Map, Value};
use theos_content::yaml::{RawEntry, RawValue};
use theos_gen_protocol::{Frame, Manifest};

use crate::create::RecordRequest;

/// The request for the version of `parent` (a `parent_kind`, `map` or `concept`) that keeps the
/// seed of `manifest`. The id is left to [`IdSource::NextVersion`](crate::create::IdSource).
///
/// `outputs` maps role → `path@sha256:<hex>`. For a child map (a frame with `origin_m`), the run's
/// `from_version` lies in the parent map: it becomes `frame.parent`, not `from`, since `from`
/// names a version of the same map.
#[must_use]
pub fn version_request(
    parent_kind: &str,
    parent: &str,
    manifest: &Manifest,
    from_version: Option<&str>,
    outputs: BTreeMap<String, String>,
    addresses: &[String],
) -> RecordRequest {
    let fields = version_fields(
        parent_kind,
        parent,
        manifest,
        from_version,
        outputs,
        addresses,
    )
    .into_iter()
    .filter_map(|(key, value)| Some((key, raw(&value)?)))
    .collect();
    RecordRequest {
        kind: format!("{parent_kind}-version"),
        id: None,
        title: None,
        fields,
        body: None,
    }
}

/// The fields of [`version_request`] as JSON, for callers that build the record themselves (the
/// agent pick). The keys are sorted; the record builder writes them in the kind's order.
#[must_use]
pub fn version_fields(
    parent_kind: &str,
    parent: &str,
    manifest: &Manifest,
    from_version: Option<&str>,
    outputs: BTreeMap<String, String>,
    addresses: &[String],
) -> Map<String, Value> {
    let frame = (parent_kind == "map")
        .then_some(manifest.frame.as_ref())
        .flatten();
    let child = frame.is_some_and(|f| f.origin_m.is_some());
    let mut fields = Map::new();
    fields.insert(parent_kind.to_owned(), parent.into());
    fields.insert("generator".into(), manifest.generator.clone().into());
    fields.insert("recipe".into(), manifest.recipe.clone().into());
    fields.insert("seed".into(), manifest.seed.into());
    if !manifest.inputs.is_empty() {
        fields.insert("inputs".into(), Value::Object(manifest.inputs.clone()));
    }
    if let (Some(from), false) = (from_version, child) {
        fields.insert("from".into(), from.into());
    }
    let outputs: Map<String, Value> = outputs.into_iter().map(|(k, v)| (k, v.into())).collect();
    fields.insert("outputs".into(), Value::Object(outputs));
    if !manifest.results.is_empty() {
        fields.insert("results".into(), Value::Object(manifest.results.clone()));
    }
    if !addresses.is_empty() {
        fields.insert("addresses".into(), addresses.into());
    }
    fields.insert("rating".into(), "unrated".into());
    if let Some(frame) = frame {
        let parent_version = from_version.filter(|_| child);
        fields.insert("frame".into(), frame_value(frame, parent_version));
    }
    fields
}

/// `fields` (from [`version_fields`]) as the fields of a proposal's `create` step: a map entry
/// that front matter cannot hold is replaced by its JSON text, as [`version_request`] writes it,
/// so an agent pick writes the same record as a human keep.
#[must_use]
pub fn step_fields(fields: Map<String, Value>) -> Map<String, Value> {
    fields
        .into_iter()
        .map(|(key, value)| {
            let value = match value {
                Value::Object(map) => Value::Object(
                    map.into_iter()
                        .map(|(key, value)| {
                            let held = is_scalar(&value)
                                || matches!(&value, Value::Array(items) if items.iter().all(is_scalar));
                            (key, if held { value } else { text(&value).into() })
                        })
                        .collect(),
                ),
                other => other,
            };
            (key, value)
        })
        .collect()
}

/// The `frame` of data model §8 from the manifest's frame.
fn frame_value(frame: &Frame, parent: Option<&str>) -> Value {
    let mut out = Map::new();
    out.insert("size_m".into(), pair(frame.size_m));
    if let Some(parent) = parent {
        out.insert("parent".into(), parent.into());
    }
    if let Some(origin) = frame.origin_m {
        out.insert("origin_m".into(), pair(origin));
    }
    if let Some(levels) = &frame.levels {
        let ids: Vec<Value> = levels.iter().map(|l| l.id.clone().into()).collect();
        out.insert("levels".into(), Value::Array(ids));
    }
    Value::Object(out)
}

/// Two metres as JSON numbers; a whole number stays whole (`24000`, not `24000.0`).
fn pair(values: [f64; 2]) -> Value {
    Value::Array(values.iter().map(|&m| metres(m)).collect())
}

fn metres(value: f64) -> Value {
    // `f64`'s Display writes a whole number without a fraction, so it parses back as an integer.
    serde_json::from_str::<Value>(&value.to_string()).unwrap_or(Value::Null)
}

/// A field value as the record builder takes it; `None` for `null`. A map entry that front
/// matter cannot hold (a nested object, a list of objects, `null`) is written as its JSON text.
fn raw(value: &Value) -> Option<RawValue> {
    match value {
        Value::Null => None,
        Value::Array(items) => Some(RawValue::List(items.iter().map(text).collect())),
        Value::Object(map) => Some(RawValue::Map(
            map.iter()
                .map(|(key, value)| (key.clone(), entry(value)))
                .collect(),
        )),
        scalar => Some(RawValue::Text(text(scalar))),
    }
}

fn entry(value: &Value) -> RawEntry {
    match value {
        Value::Array(items) if items.iter().all(is_scalar) => {
            RawEntry::List(items.iter().map(text).collect())
        }
        other => RawEntry::Text(text(other)),
    }
}

fn is_scalar(value: &Value) -> bool {
    matches!(value, Value::String(_) | Value::Number(_) | Value::Bool(_))
}

/// The text of a string, number or bool; the JSON text of anything else.
fn text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use theos_gen_protocol::{Level, PROTOCOL};

    fn manifest(frame: Option<Frame>) -> Manifest {
        Manifest {
            protocol: PROTOCOL,
            generator: "maps@0.3.0".into(),
            recipe: "basin".into(),
            seed: 7,
            inputs: json!({"floor": 2, "cameras": [{"id": "a"}]})
                .as_object()
                .cloned()
                .unwrap_or_default(),
            outputs: BTreeMap::new(),
            results: Map::new(),
            frame,
            rest: Map::new(),
        }
    }

    fn outputs() -> BTreeMap<String, String> {
        BTreeMap::from([(
            "base".to_owned(),
            "maps/m/m-v2-base-0123abcd.png@sha256:x".to_owned(),
        )])
    }

    // AC: CE-29.2
    #[test]
    fn a_map_version_carries_the_frame_and_from() {
        let frame = Frame {
            size_m: [24000.0, 600.5],
            origin_m: None,
            levels: Some(vec![Level {
                id: "ground".into(),
                elevation_m: 0.0,
            }]),
        };
        let fields = version_fields(
            "map",
            "m",
            &manifest(Some(frame)),
            Some("m-v1"),
            outputs(),
            &["n1".to_owned()],
        );
        assert_eq!(
            Value::Object(fields),
            json!({
                "map": "m", "generator": "maps@0.3.0", "recipe": "basin", "seed": 7,
                "inputs": {"floor": 2, "cameras": [{"id": "a"}]}, "from": "m-v1",
                "outputs": {"base": "maps/m/m-v2-base-0123abcd.png@sha256:x"},
                "addresses": ["n1"], "rating": "unrated",
                "frame": {"size_m": [24000, 600.5], "levels": ["ground"]}
            })
        );
    }

    // AC: CE-29.2
    #[test]
    fn a_child_map_names_its_parent_version_in_the_frame() {
        let frame = Frame {
            size_m: [800.0, 800.0],
            origin_m: Some([1200.0, -40.0]),
            levels: None,
        };
        let fields = version_fields(
            "map",
            "m",
            &manifest(Some(frame)),
            Some("r-v3"),
            outputs(),
            &[],
        );
        assert!(!fields.contains_key("from"));
        assert_eq!(
            fields["frame"],
            json!({"size_m": [800, 800], "parent": "r-v3", "origin_m": [1200, -40]})
        );
    }

    #[test]
    fn step_fields_turn_nested_entries_into_json_text() {
        let fields = version_fields("map", "m", &manifest(None), None, outputs(), &[]);
        let stepped = step_fields(fields);
        assert_eq!(
            stepped["inputs"],
            json!({"floor": 2, "cameras": "[{\"id\":\"a\"}]"})
        );
        assert_eq!(
            stepped["outputs"],
            json!({"base": "maps/m/m-v2-base-0123abcd.png@sha256:x"})
        );
        assert_eq!(stepped["seed"], json!(7));
    }

    // AC: CE-29.2
    #[test]
    fn a_concept_version_has_no_frame_and_nested_inputs_are_json_text() {
        let frame = Frame {
            size_m: [1.0, 1.0],
            origin_m: None,
            levels: None,
        };
        let request = version_request("concept", "c", &manifest(Some(frame)), None, outputs(), &[]);
        assert_eq!(request.kind, "concept-version");
        assert!(request.fields.iter().all(|(key, _)| key != "frame"));
        let inputs = request
            .fields
            .iter()
            .find(|(key, _)| key == "inputs")
            .map(|(_, value)| value.clone());
        assert_eq!(
            inputs,
            Some(RawValue::Map(vec![
                ("cameras".into(), RawEntry::Text("[{\"id\":\"a\"}]".into())),
                ("floor".into(), RawEntry::Text("2".into())),
            ]))
        );
    }
}
