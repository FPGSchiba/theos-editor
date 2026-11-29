//! The view types of the manuscript editor's commands: specta mirrors of `theos_studio::draft`.
//! Every offset is a UTF-16 code unit of the LF text (spec section 5.3). The studio decides what
//! a range means; these types only carry it.

use serde::{Deserialize, Serialize};
use specta::Type;
use theos_content::PatchOp;
use theos_content::yaml::{RawEntry, RawValue};
use theos_studio::draft::{self, FieldEditor, Merged};
use theos_studio::views::check::FindingView;

use super::views::{FieldValue, Finding, RecordRef, Severity, ViewInline, ViewLink, ViewNode};

fn all<S, T: From<S>>(items: impl IntoIterator<Item = S>) -> Vec<T> {
    items.into_iter().map(T::from).collect()
}

/// A range of the text in UTF-16 code units.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Type)]
pub struct Range {
    /// First code unit.
    pub from: u32,
    /// One past the last code unit.
    pub to: u32,
}

impl From<draft::Range16> for Range {
    fn from(range: draft::Range16) -> Self {
        Range {
            from: range.from,
            to: range.to,
        }
    }
}

/// A record file opened for editing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Type)]
pub struct OpenedView {
    /// The file as LF text.
    pub text: String,
    /// The base of the bytes read, which a save hands back.
    pub base: String,
    /// Whether the file had CRLF line ends.
    pub was_crlf: bool,
    /// The front matter, `---` lines included; `null` for a record without one.
    pub front: Option<Range>,
}

impl From<draft::Opened> for OpenedView {
    fn from(opened: draft::Opened) -> Self {
        OpenedView {
            text: opened.text,
            base: opened.base.to_string(),
            was_crlf: opened.was_crlf,
            front: opened.front.map(Into::into),
        }
    }
}

/// A link of a draft.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Type)]
pub struct DraftLink {
    /// The link, `[[` to `]]`.
    pub range: Range,
    /// The id it names.
    pub id: String,
    /// The text after `#`.
    pub fragment: Option<String>,
    /// The text after `|`.
    pub shown: Option<String>,
    /// The slot, as text.
    pub slot: String,
    /// The record it names; `null` when none has the id (a dangling link).
    pub target: Option<RecordRef>,
}

impl From<draft::DraftLink> for DraftLink {
    fn from(link: draft::DraftLink) -> Self {
        DraftLink {
            range: link.range.into(),
            id: link.id,
            fragment: link.fragment,
            shown: link.shown,
            slot: link.slot,
            target: link.target.map(Into::into),
        }
    }
}

/// A finding of a draft.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Type)]
pub struct DraftFinding {
    /// The rule, `<group>/<name>`.
    pub rule: String,
    /// How bad it is.
    pub severity: Severity,
    /// What is wrong.
    pub message: String,
    /// Where; `null` for a finding on the whole record.
    pub range: Option<Range>,
}

impl From<draft::DraftFinding> for DraftFinding {
    fn from(finding: draft::DraftFinding) -> Self {
        DraftFinding {
            rule: finding.rule,
            severity: finding.severity.into(),
            message: finding.message,
            range: finding.range.map(Into::into),
        }
    }
}

/// How the side panel edits a field.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FieldEditorView {
    /// Not editable here.
    ReadOnly,
    /// Raw text.
    Text,
    /// An integer in `min..=max`.
    Integer {
        /// Smallest value; a bound beyond `i32` saturates.
        min: i32,
        /// Largest value; a bound beyond `i32` saturates.
        max: i32,
    },
    /// One of the listed values.
    Enum {
        /// The values.
        values: Vec<String>,
    },
    /// One link to a record of one of the kinds.
    Link {
        /// The kinds.
        kinds: Vec<String>,
    },
    /// A list of links.
    Links {
        /// The kinds.
        kinds: Vec<String>,
    },
    /// A list of texts.
    TextList,
    /// The entries of a map.
    Entries,
}

/// `value` as `i32`; a value beyond it saturates (the bindings forbid 64-bit integers).
fn saturate_i32(value: i64) -> i32 {
    i32::try_from(value).unwrap_or(if value < 0 { i32::MIN } else { i32::MAX })
}

impl From<FieldEditor> for FieldEditorView {
    fn from(editor: FieldEditor) -> Self {
        match editor {
            FieldEditor::ReadOnly => FieldEditorView::ReadOnly,
            FieldEditor::Text => FieldEditorView::Text,
            FieldEditor::Integer { min, max } => FieldEditorView::Integer {
                min: saturate_i32(min),
                max: saturate_i32(max),
            },
            FieldEditor::Enum { values } => FieldEditorView::Enum { values },
            FieldEditor::Link { kinds } => FieldEditorView::Link { kinds },
            FieldEditor::Links { kinds } => FieldEditorView::Links { kinds },
            FieldEditor::TextList => FieldEditorView::TextList,
            FieldEditor::Entries => FieldEditorView::Entries,
        }
    }
}

/// A front-matter field of a draft.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Type)]
pub struct DraftField {
    /// The key as written.
    pub key: String,
    /// The field's lines, without the final line break.
    pub range: Range,
    /// The value as the side column draws it.
    pub value: FieldValue,
    /// How the side panel edits it.
    pub editor: FieldEditorView,
    /// Whether the kind requires it.
    pub required: bool,
}

impl From<draft::DraftField> for DraftField {
    fn from(field: draft::DraftField) -> Self {
        DraftField {
            key: field.key,
            range: field.range.into(),
            value: field.value.into(),
            editor: field.editor.into(),
            required: field.required,
        }
    }
}

/// A field of the record's kind that the record lacks.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Type)]
pub struct FieldSlot {
    /// The key.
    pub key: String,
    /// How the side panel edits it.
    pub editor: FieldEditorView,
}

impl From<draft::FieldSlot> for FieldSlot {
    fn from(slot: draft::FieldSlot) -> Self {
        FieldSlot {
            key: slot.key,
            editor: slot.editor.into(),
        }
    }
}

/// The head of a voice block.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Type)]
pub struct VoiceHead {
    /// Who speaks.
    pub speaker: ViewLink,
    /// The beliefs voiced.
    pub beliefs: Vec<ViewLink>,
    /// The tier, when the title names one.
    pub tier: Option<String>,
}

impl From<draft::VoiceHead> for VoiceHead {
    fn from(head: draft::VoiceHead) -> Self {
        VoiceHead {
            speaker: head.speaker.into(),
            beliefs: all(head.beliefs),
            tier: head.tier,
        }
    }
}

/// A callout of a draft.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Type)]
pub struct Callout {
    /// The type in lower case.
    pub name: String,
    /// The whole block quote.
    pub range: Range,
    /// The head line.
    pub head: Range,
    /// The parsed head of a voice block.
    pub voice: Option<VoiceHead>,
    /// The state of a note as written.
    pub state: Option<String>,
}

impl From<draft::CalloutRegion> for Callout {
    fn from(region: draft::CalloutRegion) -> Self {
        Callout {
            name: region.name,
            range: region.range.into(),
            head: region.head.into(),
            voice: region.voice.map(Into::into),
            state: region.state,
        }
    }
}

/// One `key:: value` line of a beat.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Type)]
pub struct BeatLine {
    /// The whole line.
    pub range: Range,
    /// The key before `::`.
    pub key: String,
    /// The value.
    pub value: Vec<ViewInline>,
}

impl From<draft::BeatLine> for BeatLine {
    fn from(line: draft::BeatLine) -> Self {
        BeatLine {
            range: line.range.into(),
            key: line.key,
            value: all(line.value),
        }
    }
}

/// A beat of a script draft.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Type)]
pub struct Beat {
    /// The heading.
    pub heading: Range,
    /// The attribute lines that parse.
    pub lines: Vec<BeatLine>,
}

impl From<draft::BeatRegion> for Beat {
    fn from(region: draft::BeatRegion) -> Self {
        Beat {
            heading: region.heading.into(),
            lines: all(region.lines),
        }
    }
}

/// Everything the editor draws over a draft.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Type)]
pub struct DraftView {
    /// The links, in file order.
    pub links: Vec<DraftLink>,
    /// The record's findings, errors first.
    pub findings: Vec<DraftFinding>,
    /// The front-matter fields.
    pub fields: Vec<DraftField>,
    /// The fields of the kind that the record lacks.
    pub missing: Vec<FieldSlot>,
    /// The block tree of the body.
    pub blocks: Vec<ViewNode>,
    /// The callouts.
    pub callouts: Vec<Callout>,
    /// The `Design note:` paragraphs, each from its marker to the paragraph's end.
    pub design_notes: Vec<Range>,
    /// The beats of a script.
    pub beats: Vec<Beat>,
    /// The front matter, `---` lines included.
    pub front: Option<Range>,
}

impl From<draft::Draft> for DraftView {
    fn from(draft: draft::Draft) -> Self {
        DraftView {
            links: all(draft.links),
            findings: all(draft.findings),
            fields: all(draft.fields),
            missing: all(draft.missing),
            blocks: all(draft.blocks),
            callouts: all(draft.callouts),
            design_notes: all(draft.design_notes),
            beats: all(draft.beats),
            front: draft.front.map(Into::into),
        }
    }
}

/// What a `[[` may name at a place.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Type)]
pub struct SuggestView {
    /// The slot the link fills; empty outside a link.
    pub slot: String,
    /// The kinds the slot allows.
    pub kinds: Vec<String>,
    /// The records that fit, best first.
    pub hits: Vec<RecordRef>,
}

impl From<draft::Suggestions> for SuggestView {
    fn from(suggestions: draft::Suggestions) -> Self {
        SuggestView {
            slot: suggestions.slot,
            kinds: suggestions.kinds,
            hits: all(suggestions.hits),
        }
    }
}

/// A raw front-matter value: text or a list of texts. A map goes through `set_entry`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum RawValueView {
    /// A scalar's text.
    Text(String),
    /// The texts of a list's items.
    List(Vec<String>),
}

impl From<RawValueView> for RawValue {
    fn from(value: RawValueView) -> Self {
        match value {
            RawValueView::Text(text) => RawValue::Text(text),
            RawValueView::List(items) => RawValue::List(items),
        }
    }
}

impl From<RawValueView> for RawEntry {
    fn from(value: RawValueView) -> Self {
        match value {
            RawValueView::Text(text) => RawEntry::Text(text),
            RawValueView::List(items) => RawEntry::List(items),
        }
    }
}

/// A change of a front-matter field, as the side panel asks for it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum PatchOpView {
    /// Write the field.
    Set {
        /// The field.
        key: String,
        /// The value.
        value: RawValueView,
    },
    /// Delete the field.
    Remove {
        /// The field.
        key: String,
    },
    /// Write one entry of a map field.
    SetEntry {
        /// The map field.
        key: String,
        /// The entry.
        entry: String,
        /// The value.
        value: RawValueView,
    },
    /// Delete one entry of a map field.
    RemoveEntry {
        /// The map field.
        key: String,
        /// The entry.
        entry: String,
    },
}

impl From<PatchOpView> for PatchOp {
    fn from(op: PatchOpView) -> Self {
        match op {
            PatchOpView::Set { key, value } => PatchOp::Set {
                key,
                value: value.into(),
            },
            PatchOpView::Remove { key } => PatchOp::Remove { key },
            PatchOpView::SetEntry { key, entry, value } => PatchOp::SetEntry {
                key,
                entry,
                value: value.into(),
            },
            PatchOpView::RemoveEntry { key, entry } => PatchOp::RemoveEntry { key, entry },
        }
    }
}

/// What a save did.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Type)]
pub struct SavedView {
    /// The base of the bytes now on disk.
    pub base: String,
    /// Every finding of the record after the write.
    pub findings: Vec<Finding>,
    /// The findings the save introduced.
    pub introduced: Vec<Finding>,
}

/// A studio finding as the view carries it.
pub(crate) fn finding(finding: &theos_content::Finding) -> Finding {
    FindingView::from(finding).into()
}

impl From<draft::Saved> for SavedView {
    fn from(saved: draft::Saved) -> Self {
        SavedView {
            base: saved.base.to_string(),
            findings: saved.findings.iter().map(finding).collect(),
            introduced: saved.introduced.iter().map(finding).collect(),
        }
    }
}

/// What an undo or redo did.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Type)]
pub struct UndoneView {
    /// The label of the entry taken back or applied again.
    pub label: String,
    /// The text of the file afterwards; `null` when the file is absent.
    pub text: Option<String>,
    /// The base of that text's bytes; `null` when the file is absent.
    pub base: Option<String>,
}

impl From<draft::Undone> for UndoneView {
    fn from(undone: draft::Undone) -> Self {
        UndoneView {
            label: undone.label,
            text: undone.text,
            base: undone.base.map(|base| base.to_string()),
        }
    }
}

/// The merge of a dirty tab with a file that changed on disk.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MergedView {
    /// The changes did not overlap.
    Clean {
        /// The merged text.
        text: String,
    },
    /// Some changes overlap; each conflict holds the tab's own version.
    Conflicts {
        /// The merged text.
        text: String,
        /// The conflicts in `text`.
        regions: Vec<Range>,
    },
}

impl From<Merged> for MergedView {
    fn from(merged: Merged) -> Self {
        match merged {
            Merged::Clean(text) => MergedView::Clean { text },
            Merged::Conflicts { text, regions } => MergedView::Conflicts {
                text,
                regions: all(regions),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patch_ops_come_in_tagged() -> Result<(), serde_json::Error> {
        let ops: Vec<PatchOpView> = serde_json::from_value(serde_json::json!([
            { "op": "set", "key": "status", "value": { "type": "text", "value": "canon" } },
            { "op": "remove", "key": "number" },
            { "op": "set_entry", "key": "rooms", "entry": "a",
              "value": { "type": "list", "value": ["x"] } },
            { "op": "remove_entry", "key": "rooms", "entry": "a" },
        ]))?;
        let ops: Vec<PatchOp> = ops.into_iter().map(Into::into).collect();
        assert_eq!(
            ops[0],
            PatchOp::Set {
                key: "status".to_owned(),
                value: RawValue::Text("canon".to_owned())
            }
        );
        assert_eq!(
            ops[2],
            PatchOp::SetEntry {
                key: "rooms".to_owned(),
                entry: "a".to_owned(),
                value: RawEntry::List(vec!["x".to_owned()])
            }
        );
        Ok(())
    }
}
