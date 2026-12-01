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
    pub kind: DiffKind,
    /// The texts differ, but no field value and no word does.
    pub layout_only: bool,
    /// The changed fields of a record.
    pub fields: Vec<FieldChangeView>,
    /// The word diff of the front matter, when a side's YAML is invalid; else empty.
    pub front_words: Vec<WordView>,
    /// The word diff of the body, or of the whole text of a file that is no record.
    pub words: Vec<WordView>,
}

/// What a diff is of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DiffKind {
    /// A record: fields and body.
    Record,
    /// A text file, or a file whose side is no record.
    Text,
    /// A side is not text.
    Binary,
}

/// How a field changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FieldChangeKind {
    /// Only the new record has it.
    Added,
    /// Only the old record has it.
    Removed,
    /// Both have it with different values.
    Changed,
}

/// What a run of words is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WordKind {
    /// Kept.
    Equal,
    /// Removed.
    Delete,
    /// Added.
    Insert,
}

/// What an approval would do now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MergedState {
    /// It would go on; the findings are those of the merged result.
    Findings,
    /// Uncommitted edits to records of the entry.
    Waiting,
    /// The proposal conflicts with the human's branch.
    Conflict,
    /// The human's branch holds the changes already.
    AlreadyApplied,
}

/// A rejected entry (`theos review reject --json`).
#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct RejectedView {
    /// The entry.
    pub entry: String,
    /// Always `rejected`.
    pub state: String,
    /// The human's note.
    pub note: String,
}

impl RejectedView {
    /// The view of the rejection of `entry` with `note`.
    #[must_use]
    pub fn new(entry: &str, note: &str) -> RejectedView {
        RejectedView {
            entry: entry.to_owned(),
            state: "rejected".to_owned(),
            note: note.to_owned(),
        }
    }
}

/// One changed field.
#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct FieldChangeView {
    /// The field's key.
    pub key: String,
    /// `added`, `removed` or `changed`.
    pub change: FieldChangeKind,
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
    pub op: WordKind,
    /// The words; an `equal` run reads from the new text.
    pub text: String,
}

/// What an approval would do now: the merged result of the entry.
#[derive(Debug, Serialize, JsonSchema)]
pub struct MergedView {
    /// `findings`, `waiting`, `conflict` or `already_applied`.
    pub state: MergedState,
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
                    kind: DiffKind::Record,
                    layout_only: *layout_only,
                    fields: changes,
                    front_words,
                    words: word_views(body, old, new),
                }
            }
            FileDiff::Record(RecordDiff::Text { old, new, words })
            | FileDiff::Text { old, new, words } => DiffView {
                kind: DiffKind::Text,
                layout_only: false,
                fields: Vec::new(),
                front_words: Vec::new(),
                words: word_views(words, old, new),
            },
            FileDiff::Binary => DiffView {
                kind: DiffKind::Binary,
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
            FieldDelta::Added { new: field } => (
                FieldChangeKind::Added,
                None,
                Some(value_text(new, field)),
                None,
            ),
            FieldDelta::Removed { old: field } => (
                FieldChangeKind::Removed,
                Some(value_text(old, field)),
                None,
                None,
            ),
            FieldDelta::Changed {
                old: before,
                new: after,
                items,
            } => (
                FieldChangeKind::Changed,
                Some(value_text(old, before)),
                Some(value_text(new, after)),
                items.as_ref(),
            ),
        };
        FieldChangeView {
            key: change.key.clone(),
            change: kind,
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
                op: WordKind::Equal,
                text: text(new, span),
            },
            WordOp::Delete { old: span } => WordView {
                op: WordKind::Delete,
                text: text(old, span),
            },
            WordOp::Insert { new: span } => WordView {
                op: WordKind::Insert,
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
                MergedState::Findings,
                check.findings.iter().map(FindingView::from).collect(),
                check.errors(),
                check.warnings(),
                Vec::new(),
            ),
            MergedResult::Waiting(records) => {
                (MergedState::Waiting, Vec::new(), 0, 0, records.clone())
            }
            MergedResult::Conflict(records) => {
                (MergedState::Conflict, Vec::new(), 0, 0, records.clone())
            }
            MergedResult::AlreadyApplied => {
                (MergedState::AlreadyApplied, Vec::new(), 0, 0, Vec::new())
            }
        };
        MergedView {
            state,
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

#[cfg(test)]
mod tests {
    use theos_content::diff::record;

    use super::*;

    const OLD: &str = "---\nid: T-001\nkind: truth\ntitle: Old title\nowner: me\nwhere: [a, b]\n---\nOld body words.\n";
    const NEW: &str = "---\nid: T-001\nkind: truth\ntitle: New title\nstatus: draft\nwhere: [b, c]\n---\nNew body words.\n";

    fn record_view(old: Option<&str>, new: Option<&str>) -> DiffView {
        DiffView::new(&FileDiff::Record(record(old, new)))
    }

    #[test]
    fn a_record_diff_lists_added_removed_and_changed_fields_and_body_words() {
        let view = record_view(Some(OLD), Some(NEW));

        assert_eq!(view.kind, DiffKind::Record);
        assert!(view.front_words.is_empty());
        let field = |key: &str| view.fields.iter().find(|f| f.key == key);
        let title = field("title").expect("title changed");
        assert_eq!(title.change, FieldChangeKind::Changed);
        assert_eq!(title.old.as_deref(), Some("Old title"));
        assert_eq!(title.new.as_deref(), Some("New title"));
        let status = field("status").expect("status added");
        assert_eq!(status.change, FieldChangeKind::Added);
        assert_eq!(status.old, None);
        assert_eq!(status.new.as_deref(), Some("draft"));
        let owner = field("owner").expect("owner removed");
        assert_eq!(owner.change, FieldChangeKind::Removed);
        assert_eq!(owner.old.as_deref(), Some("me"));
        assert_eq!(owner.new, None);
        let list = field("where").expect("where changed");
        assert_eq!(
            (list.added.clone(), list.removed.clone()),
            (vec!["c".to_owned()], vec!["a".to_owned()])
        );
        assert!(
            view.words
                .iter()
                .any(|w| w.op == WordKind::Delete && w.text == "Old")
        );
        assert!(
            view.words
                .iter()
                .any(|w| w.op == WordKind::Insert && w.text == "New")
        );
    }

    #[test]
    fn a_side_with_broken_front_matter_gives_front_words() {
        let broken = "---\nid: T-001\n  : : bad\n---\nBody.\n";
        let view = record_view(Some(broken), Some(NEW));

        assert_eq!(view.kind, DiffKind::Record);
        assert!(view.fields.is_empty());
        assert!(!view.front_words.is_empty());
    }

    #[test]
    fn text_and_binary_files_have_their_own_kinds() {
        let text = DiffView::new(&FileDiff::Text {
            old: "a b".to_owned(),
            new: "a c".to_owned(),
            words: theos_content::diff::words("a b", "a c"),
        });
        let binary = DiffView::new(&FileDiff::Binary);

        assert_eq!(text.kind, DiffKind::Text);
        assert!(
            text.words
                .iter()
                .any(|w| w.op == WordKind::Insert && w.text == "c")
        );
        assert!(
            text.words
                .iter()
                .any(|w| w.op == WordKind::Equal && w.text == "a")
        );
        assert_eq!(binary.kind, DiffKind::Binary);
        assert!(binary.words.is_empty() && binary.fields.is_empty());
    }

    #[test]
    fn the_merged_states_carry_their_records() {
        let waiting = MergedView::new(&MergedResult::Waiting(vec!["T-001".to_owned()]));
        let conflict = MergedView::new(&MergedResult::Conflict(vec!["T-002".to_owned()]));
        let applied = MergedView::new(&MergedResult::AlreadyApplied);

        assert_eq!(waiting.state, MergedState::Waiting);
        assert_eq!(waiting.records, ["T-001"]);
        assert_eq!(conflict.state, MergedState::Conflict);
        assert_eq!(conflict.records, ["T-002"]);
        assert_eq!(applied.state, MergedState::AlreadyApplied);
        assert!(applied.records.is_empty() && applied.findings.is_empty());
    }
}
