//! The JSON view of the review queue (P07 §5.12): `theos review list --json`.

mod show;

pub use show::{
    ApprovedView, DiffKind, DiffView, FieldChangeKind, FieldChangeView, FileView, MergedState,
    MergedView, RejectedView, ShowView, WordKind, WordView,
};

use schemars::JsonSchema;
use serde::Serialize;

use super::codex::RecordRef;
use crate::marks::{MarkView, Marks};
use crate::review::{ContentEntry, EntryRecord, EntryState, ReviewPayload, Significance};

/// The entries of the review queue, newest first.
#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct ReviewListView {
    /// One element per entry.
    pub entries: Vec<EntryView>,
}

/// One review entry.
#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct EntryView {
    /// The entry id, `s-0004.3`.
    pub id: String,
    /// The session that proposed it.
    pub session: String,
    /// The entry's commit.
    pub commit: String,
    /// The first line of the commit message.
    pub summary: String,
    /// `low`, `medium` or `high`.
    pub significance: Significance,
    /// `pending`, `approved` or `rejected`.
    pub state: String,
    /// The note of a rejected entry; `null` otherwise.
    pub note: Option<String>,
    /// The files the commit changed.
    pub records: Vec<EntryRecordView>,
}

/// A file of an entry: the record it is, and how the commit changed it.
#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct EntryRecordView {
    /// The record; for a file that is no record the id is its path.
    #[serde(flatten)]
    pub record: RecordRef,
    /// `added`, `modified`, `deleted`, `renamed`, `copied` or `type_changed`.
    pub change: String,
}

impl ReviewListView {
    /// The view of `payloads`; `marks` are the human workspace's.
    #[must_use]
    pub fn new(payloads: &[ReviewPayload], marks: &Marks) -> ReviewListView {
        ReviewListView {
            entries: payloads
                .iter()
                .map(|payload| match payload {
                    ReviewPayload::Content(entry) => EntryView::new(entry, marks),
                })
                .collect(),
        }
    }
}

impl EntryView {
    /// The view of `entry`.
    #[must_use]
    pub fn new(entry: &ContentEntry, marks: &Marks) -> EntryView {
        EntryView {
            id: entry.id.clone(),
            session: entry.session.clone(),
            commit: entry.commit.clone(),
            summary: entry.summary.clone(),
            significance: entry.significance,
            state: entry.state.word().to_owned(),
            note: match &entry.state {
                EntryState::Rejected { note, .. } => Some(note.clone()),
                EntryState::Pending | EntryState::Approved => None,
            },
            records: entry
                .records
                .iter()
                .map(|record| EntryRecordView::new(record, marks))
                .collect(),
        }
    }
}

impl EntryRecordView {
    /// The view of `record`, with the marks of its path on the human's branch.
    fn new(record: &EntryRecord, marks: &Marks) -> EntryRecordView {
        EntryRecordView {
            record: RecordRef {
                id: record.id.clone().unwrap_or_else(|| record.path.clone()),
                path: Some(record.path.clone()),
                kind: record.kind.clone(),
                title: record.title.clone(),
                status: record.status.clone(),
                mark: if record.id.is_some() {
                    marks.of_path(&record.path)
                } else {
                    MarkView::default()
                },
            },
            change: record.change.clone(),
        }
    }
}
