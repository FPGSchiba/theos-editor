//! The front-matter fields of a draft with the editor each one gets: P11's rows
//! ([`front_matter::rows`]) with their ranges, the kind's field specs, and the fields the record
//! lacks.

use serde::Serialize;
use theos_content::yaml::FrontMatter;
use theos_content::{FieldType, KindRegistry, KindSpec, Target, TextIndex};

use super::offsets::{Range16, range16, without_line_break};
use crate::codex_view::FieldValue;
use crate::codex_view::front_matter;
use crate::codex_view::resolve::Resolver;

/// One front-matter field of a draft.
#[derive(Clone, Debug, Serialize)]
pub struct DraftField {
    /// The key as written.
    pub key: String,
    /// From the start of the key's line to the end of its last value line, the final line break
    /// excluded.
    pub range: Range16,
    /// The value as the side column draws it.
    pub value: FieldValue,
    /// How the side panel edits it.
    pub editor: FieldEditor,
    /// Whether the kind requires the field; `false` for a key the kind does not know.
    pub required: bool,
}

/// A field of the record's kind that the record does not have.
#[derive(Clone, Debug, Serialize)]
pub struct FieldSlot {
    /// The key.
    pub key: String,
    /// How the side panel edits it.
    pub editor: FieldEditor,
}

/// How the side panel edits a field, by its type (spec §5.6).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FieldEditor {
    /// Not editable here: the id (a change is a rename) and the kind.
    ReadOnly,
    /// Raw text.
    Text,
    /// An integer in `min..=max`.
    Integer {
        /// Smallest value.
        min: i64,
        /// Largest value.
        max: i64,
    },
    /// One of the listed values.
    Enum {
        /// The values, in the spec's order.
        values: Vec<String>,
    },
    /// One link to a record of one of the kinds.
    Link {
        /// The kinds, in the spec's order, each once.
        kinds: Vec<String>,
    },
    /// A list of links to records of the kinds.
    Links {
        /// The kinds, in the spec's order, each once.
        kinds: Vec<String>,
    },
    /// A list of texts.
    TextList,
    /// The entries of a map.
    Entries,
}

impl FieldEditor {
    /// The editor of a field of type `ty`; `None` (a key the kind does not know) gets
    /// [`FieldEditor::Text`].
    #[must_use]
    pub fn of(ty: Option<FieldType>) -> FieldEditor {
        match ty {
            Some(FieldType::Id | FieldType::KindName) => FieldEditor::ReadOnly,
            None
            | Some(
                FieldType::Text
                | FieldType::Url
                | FieldType::True
                | FieldType::Generator
                | FieldType::FloorRange,
            ) => FieldEditor::Text,
            Some(FieldType::Integer { min, max }) => FieldEditor::Integer { min, max },
            Some(FieldType::Enum(values)) => FieldEditor::Enum {
                values: values.iter().map(|v| (*v).to_owned()).collect(),
            },
            Some(FieldType::Link(targets)) => FieldEditor::Link {
                kinds: kinds(targets),
            },
            Some(FieldType::Links(targets)) => FieldEditor::Links {
                kinds: kinds(targets),
            },
            Some(
                FieldType::TextList
                | FieldType::NoteIds
                | FieldType::BinaryRefs
                | FieldType::NumberPair,
            ) => FieldEditor::TextList,
            Some(FieldType::Lens | FieldType::OpenMap | FieldType::Frame) => FieldEditor::Entries,
        }
    }
}

/// The kinds of `targets` in order, each once (two narrowings of one kind give it once).
fn kinds(targets: &[Target]) -> Vec<String> {
    let mut kinds: Vec<String> = Vec::with_capacity(targets.len());
    for target in targets {
        if !kinds.iter().any(|k| k == target.kind) {
            kinds.push(target.kind.to_owned());
        }
    }
    kinds
}

/// The fields of `front` in file order, and the fields of `spec` that `front` lacks in the
/// kind's order. `index` is the record's text index.
#[must_use]
pub(crate) fn fields(
    front: &FrontMatter,
    spec: Option<&KindSpec>,
    index: &TextIndex,
    registry: &KindRegistry,
    resolver: &Resolver,
) -> (Vec<DraftField>, Vec<FieldSlot>) {
    let rows = front_matter::rows(front, spec.map(|s| s.name), registry, resolver);
    let present = front
        .fields
        .iter()
        .zip(rows)
        .map(|(field, row)| {
            let field_spec = spec.and_then(|spec| spec.field(&field.key));
            DraftField {
                key: row.key,
                range: range16(index, without_line_break(index.text(), field.lines)),
                value: row.value,
                editor: FieldEditor::of(field_spec.map(|f| f.ty)),
                required: field_spec.is_some_and(|f| f.required),
            }
        })
        .collect();
    let missing = spec
        .map(|spec| {
            spec.fields
                .iter()
                .filter(|f| !front.fields.iter().any(|field| field.key == f.key))
                .map(|f| FieldSlot {
                    key: f.key.to_owned(),
                    editor: FieldEditor::of(Some(f.ty)),
                })
                .collect()
        })
        .unwrap_or_default();
    (present, missing)
}

#[cfg(test)]
mod tests {
    use super::*;
    use theos_content::kinds::TIERS;

    const TWICE: &[Target] = &[
        Target::narrowed("location", "status", "canon"),
        Target::kind("floor"),
        Target::kind("location"),
    ];

    #[test]
    fn editor_by_field_type() {
        use FieldEditor as E;
        let cases = [
            (Some(FieldType::Id), E::ReadOnly),
            (Some(FieldType::KindName), E::ReadOnly),
            (Some(FieldType::Text), E::Text),
            (Some(FieldType::Url), E::Text),
            (Some(FieldType::True), E::Text),
            (Some(FieldType::Generator), E::Text),
            (Some(FieldType::FloorRange), E::Text),
            (None, E::Text),
            (
                Some(FieldType::Integer { min: 1, max: 9 }),
                E::Integer { min: 1, max: 9 },
            ),
            (Some(FieldType::TextList), E::TextList),
            (Some(FieldType::NoteIds), E::TextList),
            (Some(FieldType::BinaryRefs), E::TextList),
            (Some(FieldType::Lens), E::Entries),
            (Some(FieldType::OpenMap), E::Entries),
        ];
        for (ty, editor) in cases {
            assert_eq!(FieldEditor::of(ty), editor, "{ty:?}");
        }
        assert_eq!(
            FieldEditor::of(Some(FieldType::Enum(TIERS))),
            E::Enum {
                values: TIERS.iter().map(|t| (*t).to_owned()).collect()
            }
        );
        let kinds = vec!["location".to_owned(), "floor".to_owned()];
        assert_eq!(
            FieldEditor::of(Some(FieldType::Link(TWICE))),
            E::Link {
                kinds: kinds.clone()
            }
        );
        assert_eq!(
            FieldEditor::of(Some(FieldType::Links(TWICE))),
            E::Links { kinds }
        );
    }
}
