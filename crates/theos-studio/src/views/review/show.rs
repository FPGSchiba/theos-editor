//! The JSON views of `review show` and `review approve` (P07 §5.12).

use schemars::JsonSchema;
use serde::Serialize;
use theos_content::Severity;
use theos_content::diff::{FieldChange, FieldDelta, FieldsDiff, RecordDiff, WordDiff, WordOp};
use theos_content::text::Span;
use theos_content::yaml::Field;

use super::EntryView;
use crate::diff::FileDiff;
use crate::marks::Marks;
use crate::review::{Approved, MergedResult, Shown};
use crate::views::check::FindingView;

/// The result of `review::show` (`theos review show --json`).
#[derive(Debug, Serialize, JsonSchema)]
pub struct ShowView {
    /// The entry.
    pub entry: EntryView,
    /// One element per file of the entry's commit.
    pub files: Vec<FileView>,
    /// What an approval would do now.
    pub merged: MergedView,
}

/// One file of an entry with its diff.
#[derive(Debug, Serialize, JsonSchema)]
pub struct FileView {
    /// The project-relative path with `/`.
    pub path: String,
    /// The record id; for a file that is no record, its path.
    pub id: String,
    /// How the commit changed the file.
    pub diff: DiffView,
}

/// A file's diff: the fields of a record and the words of its text.
#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct DiffView {
    /// `record`, `text` or `binary`.
    pub kind: String,
    /// The texts differ, but no field value and no word does.
    pub layout_only: bool,
    /// The changed fields of a record.
    pub fields: Vec<FieldChangeView>,
    /// The word diff of the front matter, when a side's YAML is invalid; else empty.
    pub front_words: Vec<WordView>,
    /// The word diff of the body, or of the whole text of a file that is no record.
    pub words: Vec<WordView>,
}

/// One changed field.
#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct FieldChangeView {
    /// The field's key.
    pub key: String,
    /// `added`, `removed` or `changed`.
    pub change: String,
    /// The old value as written; `null` for an added field.
    pub old: Option<String>,
    /// The new value as written; `null` for a removed field.
    pub new: Option<String>,
    /// The items a list gained; empty for other values.
    pub added: Vec<String>,
    /// The items a list lost; empty for other values.
    pub removed: Vec<String>,
}

/// A run of words kept, removed or added.
#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct WordView {
    /// `equal`, `delete` or `insert`.
    pub op: String,
    /// The words; an `equal` run reads from the new text.
    pub text: String,
}

/// What an approval would do now: the merged result of the entry.
#[derive(Debug, Serialize, JsonSchema)]
pub struct MergedView {
    /// `findings`, `waiting`, `conflict` or `already_applied`.
    pub state: String,
    /// The findings of the merged result; empty unless the state is `findings`.
    pub findings: Vec<FindingView>,
    /// How many of them are errors.
    pub errors: usize,
    /// How many of them are warnings.
    pub warnings: usize,
    /// The records of a wait or a conflict; empty otherwise.
    pub records: Vec<String>,
}

/// An approved entry (`theos review approve --json`).
#[derive(Debug, Serialize, JsonSchema)]
pub struct ApprovedView {
    /// The approval commit.
    pub commit: String,
    /// The entry.
    pub entry: String,
    /// The warnings of the merged result.
    pub warnings: Vec<FindingView>,
}

impl ShowView {
    /// The view of `shown`; `marks` are the human workspace's.
    #[must_use]
    pub fn new(shown: &Shown, marks: &Marks) -> ShowView {
        ShowView {
            entry: EntryView::new(&shown.entry, marks),
            files: shown
                .files
                .iter()
                .map(|(path, diff)| FileView {
                    path: path.clone(),
                    id: shown
                        .entry
                        .records
                        .iter()
                        .find(|record| &record.path == path)
                        .and_then(|record| record.id.clone())
                        .unwrap_or_else(|| path.clone()),
                    diff: DiffView::new(diff),
                })
                .collect(),
            merged: MergedView::new(&shown.merged),
        }
    }
}

impl DiffView {
    /// The view of `diff`.
    #[must_use]
    pub fn new(diff: &FileDiff) -> DiffView {
        match diff {
            FileDiff::Record(RecordDiff::Record {
                old,
                new,
                fields,
                body,
                layout_only,
            }) => {
                let (changes, front_words) = match fields {
                    FieldsDiff::Fields(changes) => (
                        changes
                            .iter()
                            .map(|change| FieldChangeView::new(change, old, new))
                            .collect(),
                        Vec::new(),
                    ),
                    FieldsDiff::Text(words) => (Vec::new(), word_views(words, old, new)),
                };
                DiffView {
                    kind: "record".to_owned(),
                    layout_only: *layout_only,
                    fields: changes,
                    front_words,
                    words: word_views(body, old, new),
                }
            }
            FileDiff::Record(RecordDiff::Text { old, new, words })
            | FileDiff::Text { old, new, words } => DiffView {
                kind: "text".to_owned(),
                layout_only: false,
                fields: Vec::new(),
                front_words: Vec::new(),
                words: word_views(words, old, new),
            },
            FileDiff::Binary => DiffView {
                kind: "binary".to_owned(),
                layout_only: false,
                fields: Vec::new(),
                front_words: Vec::new(),
                words: Vec::new(),
            },
        }
    }
}

impl FieldChangeView {
    fn new(change: &FieldChange, old: &str, new: &str) -> FieldChangeView {
        let (kind, old_text, new_text, items) = match &change.delta {
            FieldDelta::Added { new: field } => ("added", None, Some(value_text(new, field)), None),
            FieldDelta::Removed { old: field } => {
                ("removed", Some(value_text(old, field)), None, None)
            }
            FieldDelta::Changed {
                old: before,
                new: after,
                items,
            } => (
                "changed",
                Some(value_text(old, before)),
                Some(value_text(new, after)),
                items.as_ref(),
            ),
        };
        FieldChangeView {
            key: change.key.clone(),
            change: kind.to_owned(),
            old: old_text,
            new: new_text,
            added: items.map(|i| i.added.clone()).unwrap_or_default(),
            removed: items.map(|i| i.removed.clone()).unwrap_or_default(),
        }
    }
}

/// The value of `field` as written in `text`: its lines without the key and the colon.
fn value_text(text: &str, field: &Field) -> String {
    let lines = field.lines.get(text).unwrap_or_default().trim_end();
    let rest = lines.strip_prefix(field.key.as_str()).unwrap_or(lines);
    rest.trim_start_matches(':').trim().to_owned()
}

/// The runs of `diff`, read from the texts its spans point into.
fn word_views(diff: &WordDiff, old: &str, new: &str) -> Vec<WordView> {
    let text = |source: &str, span: Span| span.get(source).unwrap_or_default().to_owned();
    diff.ops
        .iter()
        .map(|op| match *op {
            WordOp::Equal { new: span, .. } => WordView {
                op: "equal".to_owned(),
                text: text(new, span),
            },
            WordOp::Delete { old: span } => WordView {
                op: "delete".to_owned(),
                text: text(old, span),
            },
            WordOp::Insert { new: span } => WordView {
                op: "insert".to_owned(),
                text: text(new, span),
            },
        })
        .collect()
}

impl MergedView {
    /// The view of `merged`.
    #[must_use]
    pub fn new(merged: &MergedResult) -> MergedView {
        let (state, findings, errors, warnings, records) = match merged {
            MergedResult::Findings(check) => (
                "findings",
                check.findings.iter().map(FindingView::from).collect(),
                check.errors(),
                check.warnings(),
                Vec::new(),
            ),
            MergedResult::Waiting(records) => ("waiting", Vec::new(), 0, 0, records.clone()),
            MergedResult::Conflict(records) => ("conflict", Vec::new(), 0, 0, records.clone()),
            MergedResult::AlreadyApplied => ("already_applied", Vec::new(), 0, 0, Vec::new()),
        };
        MergedView {
            state: state.to_owned(),
            findings,
            errors,
            warnings,
            records,
        }
    }
}

impl From<&Approved> for ApprovedView {
    fn from(approved: &Approved) -> Self {
        ApprovedView {
            commit: approved.commit.0.clone(),
            entry: approved.entry.clone(),
            warnings: approved
                .check
                .findings
                .iter()
                .filter(|finding| finding.severity == Severity::Warning)
                .map(FindingView::from)
                .collect(),
        }
    }
}
