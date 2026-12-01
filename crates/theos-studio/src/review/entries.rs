//! The review entry and its parts (spec §5.8).

use super::Significance;

/// A review entry. `#[non_exhaustive]`: the engine part adds `Engine` (architecture §8).
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReviewPayload {
    /// An entry of content records.
    Content(ContentEntry),
}

/// A proposal of an agent, read from its commit on `agent/<session>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContentEntry {
    /// The entry id, the `Proposal:` trailer's value (`s-0004.3`).
    pub id: String,
    /// The session that proposed it.
    pub session: String,
    /// The entry's commit.
    pub commit: String,
    /// The first line of the commit message.
    pub summary: String,
    /// Computed against the human's `HEAD` now, not the trailer's value.
    pub significance: Significance,
    /// The files the commit changed, named by record where they are one.
    pub records: Vec<EntryRecord>,
    /// Pending, approved or rejected.
    pub state: EntryState,
}

/// One file of an entry's commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntryRecord {
    /// The record id (the file name without `.md`); `None` when the file is no record.
    pub id: Option<String>,
    /// The project-relative path with `/`.
    pub path: String,
    /// How the commit changed it: `added`, `modified`, `deleted`, `renamed`, `copied`,
    /// `type_changed`.
    pub change: String,
    /// The kind, when the file is a record.
    pub kind: Option<String>,
    /// The `title` scalar, when the record has one.
    pub title: Option<String>,
    /// The `status` scalar, when the record has one.
    pub status: Option<String>,
}

/// Where an entry stands, derived each time it is asked (spec §5.8).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EntryState {
    /// Waiting for the human.
    Pending,
    /// The human's branch holds the approval commit.
    Approved,
    /// The human rejected it.
    Rejected {
        /// The human's note.
        note: String,
        /// Who rejected it.
        by: String,
        /// When, as RFC 3339 UTC.
        at: String,
    },
}

impl EntryState {
    /// The word of the state, as the views and `NotPending` spell it.
    #[must_use]
    pub fn word(&self) -> &'static str {
        match self {
            EntryState::Pending => "pending",
            EntryState::Approved => "approved",
            EntryState::Rejected { .. } => "rejected",
        }
    }
}
