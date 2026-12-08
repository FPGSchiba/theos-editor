//! `schema/unknown-entry` (warning): an entry of a typed map field (a lens, a frame) that its
//! type does not have.

use super::{SchemaRule, Subject};
use crate::finding::Severity;
use crate::kinds::Problem;
use crate::yaml::Value;

/// The rule.
pub(super) const RULE: SchemaRule = SchemaRule {
    id: "schema/unknown-entry",
    severity: Severity::Warning,
    run,
};

fn run(subject: &Subject<'_>) -> Vec<Problem> {
    subject
        .spec
        .fields
        .iter()
        .filter_map(|field| Some((field.key, field.ty.entries()?)))
        .filter_map(|(key, known)| match &subject.front.get(key)?.value {
            Value::Map(map) => Some((key, known, map)),
            _ => None,
        })
        .flat_map(|(key, known, map)| {
            map.entries
                .iter()
                .filter(|entry| known.iter().all(|k| k.key != entry.key))
                .map(move |entry| Problem {
                    span: entry.key_span,
                    message: format!("`{}` is not an entry of `{key}`", entry.key),
                })
        })
        .collect()
}
