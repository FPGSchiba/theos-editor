//! The text of a new record: the kind's template or skeleton with a title, fields and a body.

use std::io::ErrorKind;
use std::path::Path;

use theos_content::yaml::{RawEntry, RawValue, Value};
use theos_content::{Index, KindRegistry, KindSpec, PatchOp, Placement, Record, RecordError};

use super::{CreateError, RecordRequest};
use crate::report::report;

/// A record ready to be created.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drafted {
    /// The project-relative path, with `/`.
    pub path: String,
    /// The id.
    pub id: String,
    /// The text of the record.
    pub text: String,
}

/// The record `request` describes under the id `id`: the kind's template when the project has
/// one, else a skeleton, with the title and fields set and the body replaced when one is given.
///
/// # Errors
///
/// A [`CreateError`] when the kind, a field, a value, the template or the parent is wrong.
pub fn draft(
    root: &Path,
    registry: &KindRegistry,
    index: &Index,
    request: &RecordRequest,
    id: &str,
) -> Result<Drafted, CreateError> {
    let spec = registry
        .kind(&request.kind)
        .ok_or_else(|| CreateError::UnknownKind {
            kind: request.kind.clone(),
        })?;
    let record = fill(root, spec, id, request)?;
    let path = place(index, spec, id, &record)?;
    let text = match &request.body {
        Some(body) => {
            let head = &record.text()[..record.body_span().start];
            format!("{head}{body}")
        }
        None => record.text().to_owned(),
    };
    Ok(Drafted {
        path,
        id: id.to_owned(),
        text,
    })
}

/// A field value from JSON: a string, number or bool is a text, an array of those a list, an
/// object whose values are those or arrays of those a map.
///
/// # Errors
///
/// What is wrong, when the value is `null` or nested deeper than that.
pub fn raw_value(json: &serde_json::Value) -> Result<RawValue, String> {
    if let Some(text) = scalar(json) {
        return Ok(RawValue::Text(text));
    }
    match json {
        serde_json::Value::Array(items) => Ok(RawValue::List(texts(items)?)),
        serde_json::Value::Object(map) => map
            .iter()
            .map(|(key, value)| Ok((key.clone(), raw_entry(key, value)?)))
            .collect::<Result<Vec<_>, String>>()
            .map(RawValue::Map),
        _ => Err("null is no value".to_owned()),
    }
}

/// The text of a JSON string, number or bool.
fn scalar(json: &serde_json::Value) -> Option<String> {
    match json {
        serde_json::Value::String(text) => Some(text.clone()),
        serde_json::Value::Number(number) => Some(number.to_string()),
        serde_json::Value::Bool(flag) => Some(flag.to_string()),
        _ => None,
    }
}

/// The texts of a JSON array of scalars.
fn texts(items: &[serde_json::Value]) -> Result<Vec<String>, String> {
    items
        .iter()
        .map(|item| {
            scalar(item).ok_or_else(|| "a list holds only text, numbers and bools".to_owned())
        })
        .collect()
}

/// A map entry from JSON: a scalar or an array of scalars.
fn raw_entry(key: &str, json: &serde_json::Value) -> Result<RawEntry, String> {
    if let Some(text) = scalar(json) {
        return Ok(RawEntry::Text(text));
    }
    match json {
        serde_json::Value::Array(items) => texts(items)
            .map(RawEntry::List)
            .map_err(|message| format!("{key}: {message}")),
        _ => Err(format!("{key}: a map entry is text or a list of text")),
    }
}

/// The template text with each `{{title}}` replaced by `id`; other placeholders stay.
fn fill_title(template: &str, id: &str) -> String {
    template.replace("{{title}}", id)
}

/// The text of a record without a template: `id`, `kind`, `title` (the id) and `status: draft`
/// where the kind has them, and an empty body.
fn skeleton(spec: &KindSpec, id: &str) -> String {
    let mut lines = vec![format!("id: {id}"), format!("kind: {}", spec.name)];
    if spec.field("title").is_some() {
        lines.push(format!("title: {id}"));
    }
    if spec.field("status").is_some() {
        lines.push("status: draft".to_owned());
    }
    format!("---\n{}\n---\n", lines.join("\n"))
}

/// The record of the template or skeleton with the title and the fields of the request.
fn fill(
    root: &Path,
    spec: &KindSpec,
    id: &str,
    request: &RecordRequest,
) -> Result<Record, CreateError> {
    let record = base(root, spec, id)?;
    patched(record, spec, request.title.as_deref(), &request.fields)
}

/// `record` with the title and the fields set, in the order of the kind's fields.
///
/// # Errors
///
/// [`CreateError::ReservedField`], [`CreateError::UnknownField`] or [`CreateError::Value`].
pub(crate) fn patched(
    mut record: Record,
    spec: &KindSpec,
    title: Option<&str>,
    fields: &[(String, RawValue)],
) -> Result<Record, CreateError> {
    let order = spec.order();
    let mut ops = Vec::new();
    if let Some(title) = title {
        ops.push((
            "title",
            PatchOp::Set {
                key: "title".to_owned(),
                value: RawValue::Text(title.to_owned()),
            },
        ));
    }
    for (key, value) in fields {
        if key == "id" || key == "kind" {
            return Err(CreateError::ReservedField { field: key.clone() });
        }
        if spec.field(key).is_none() {
            return Err(CreateError::UnknownField {
                kind: spec.name.to_owned(),
                field: key.clone(),
            });
        }
        ops.push((
            key.as_str(),
            PatchOp::Set {
                key: key.clone(),
                value: value.clone(),
            },
        ));
    }
    for (field, op) in ops {
        record = record
            .patch(&[op], &order)
            .map_err(|error| CreateError::Value {
                field: field.to_owned(),
                message: report(&error),
            })?;
    }
    Ok(record)
}

/// The record of the kind's template when the project has one, else the skeleton.
fn base(root: &Path, spec: &KindSpec, id: &str) -> Result<Record, CreateError> {
    let relative = format!("templates/records/{}.template.md", spec.name);
    let template = |message: String| CreateError::Template {
        path: relative.clone(),
        message,
    };
    let text = match std::fs::read_to_string(root.join(&relative)) {
        Ok(template_text) => fill_title(&template_text, id),
        Err(error) if error.kind() == ErrorKind::NotFound => skeleton(spec, id),
        Err(error) => return Err(template(error.to_string())),
    };
    let record = Record::parse(&text).map_err(|error: RecordError| template(error.to_string()))?;
    if let Some(error) = record.front_matter_error() {
        return Err(template(error.to_string()));
    }
    Ok(record)
}

/// The value of `--set field=value`, read as the front matter reads `field: value`.
pub(super) fn read_value(field: &str, value: &str) -> Result<RawValue, CreateError> {
    let bad = |message: String| CreateError::Value {
        field: field.to_owned(),
        message,
    };
    if value.contains(['\n', '\r']) {
        return Err(bad("a value cannot hold a line break".to_owned()));
    }
    let record = Record::parse(&format!("---\n{field}: {value}\n---\n"))
        .map_err(|error| bad(error.to_string()))?;
    let front = record
        .front_matter()
        .map_err(|error| bad(error.to_string()))?;
    match front.fields.as_slice() {
        [only] if only.key == field => Ok(only.value.to_raw()),
        _ => Err(bad("not one value".to_owned())),
    }
}

/// The project-relative path of the record: in its kind's folder, or under its parent.
fn place(index: &Index, spec: &KindSpec, id: &str, record: &Record) -> Result<String, CreateError> {
    match spec.placement {
        Placement::Flat("") => Ok(format!("{id}.md")),
        Placement::Flat(folder) => Ok(format!("{folder}/{id}.md")),
        Placement::UnderParent(field) => {
            let parent = record
                .front_matter()
                .ok()
                .and_then(|front| front.get(field))
                .and_then(|found| match &found.value {
                    Value::Scalar(scalar) if !scalar.text.is_empty() => Some(scalar.text.clone()),
                    _ => None,
                })
                .ok_or_else(|| CreateError::NoParent {
                    field: field.to_owned(),
                })?;
            let parents = index.record(&parent)?;
            let first = parents
                .first()
                .ok_or(CreateError::ParentMissing { id: parent.clone() })?;
            Ok(format!(
                "{}/{id}.md",
                Placement::under_parent(&first.path, &parent)
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{Fixture, TestResult};
    use serde_json::json;

    #[test]
    fn fill_title_replaces_only_title() {
        assert_eq!(
            fill_title("id: {{title}}\n{{speaker}}: {{title}}", "T-001"),
            "id: T-001\n{{speaker}}: T-001"
        );
    }

    #[test]
    fn the_truth_skeleton() -> TestResult {
        let registry = theos_content::parts::builtin()?;
        let spec = registry.kind("truth").ok_or("no truth kind")?;
        assert_eq!(
            skeleton(spec, "T-001"),
            "---\nid: T-001\nkind: truth\ntitle: T-001\nstatus: draft\n---\n"
        );
        Ok(())
    }

    #[test]
    fn a_value_is_read_as_front_matter_reads_it() {
        assert_eq!(
            read_value("tags", "[a, b]").ok(),
            Some(RawValue::List(vec!["a".to_owned(), "b".to_owned()]))
        );
        assert_eq!(
            read_value("title", "plain text").ok(),
            Some(RawValue::Text("plain text".to_owned()))
        );
        assert!(read_value("title", "a: b").is_err());
        assert!(read_value("title", "a\nb: c").is_err());
    }

    #[test]
    fn draft_with_json_fields_and_body() -> TestResult {
        let fixture = Fixture::new(&[])?;
        let fields = [
            ("title", json!("The stair")),
            ("status", json!("draft")),
            ("target", json!("T3")),
        ]
        .iter()
        .map(|(key, value)| Ok(((*key).to_owned(), raw_value(value)?)))
        .collect::<Result<Vec<_>, String>>()?;
        let request = RecordRequest {
            kind: "truth".to_owned(),
            id: None,
            title: None,
            fields,
            body: Some("\nThe stair turns left.\n".to_owned()),
        };
        let drafted = draft(
            fixture.root(),
            fixture.workspace().registry(),
            fixture.workspace().index(),
            &request,
            "T-001",
        )?;
        assert_eq!(drafted.path, "lore/truths/T-001.md");
        let record = Record::parse(&drafted.text)?;
        let front = record.front_matter().map_err(ToString::to_string)?;
        let keys: Vec<&str> = front.fields.iter().map(|f| f.key.as_str()).collect();
        let pos = |key: &str| keys.iter().position(|k| *k == key);
        assert!(
            pos("title") < pos("status") && pos("status") < pos("target"),
            "{keys:?}"
        );
        assert_eq!(
            front.get("title").map(|f| f.value.to_raw()),
            Some(RawValue::Text("The stair".to_owned()))
        );
        assert!(
            drafted.text.ends_with("---\n\nThe stair turns left.\n"),
            "{}",
            drafted.text
        );
        Ok(())
    }

    #[test]
    fn raw_value_shapes() {
        assert_eq!(raw_value(&json!("a")), Ok(RawValue::Text("a".to_owned())));
        assert_eq!(raw_value(&json!(3)), Ok(RawValue::Text("3".to_owned())));
        assert_eq!(
            raw_value(&json!(true)),
            Ok(RawValue::Text("true".to_owned()))
        );
        assert_eq!(
            raw_value(&json!(["a", 1, false])),
            Ok(RawValue::List(vec!["a".into(), "1".into(), "false".into()]))
        );
        assert_eq!(
            raw_value(&json!({"k": "v", "l": ["x", "y"]})),
            Ok(RawValue::Map(vec![
                ("k".to_owned(), RawEntry::Text("v".to_owned())),
                ("l".to_owned(), RawEntry::List(vec!["x".into(), "y".into()])),
            ]))
        );
        assert!(raw_value(&json!(null)).is_err());
        assert!(raw_value(&json!([["a"]])).is_err());
        assert!(raw_value(&json!({"k": {"n": 1}})).is_err());
        assert!(raw_value(&json!({"k": [["a"]]})).is_err());
    }
}
