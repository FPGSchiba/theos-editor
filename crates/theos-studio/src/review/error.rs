//! Why a review call failed.

use theos_vcs::GitError;

use crate::StudioError;
use crate::lock::LockError;
use crate::session::SessionError;

/// Why listing, finding, rejecting or approving an entry failed.
#[non_exhaustive]
#[derive(Debug, thiserror::Error)]
pub enum ReviewError {
    /// No session has an entry with this id.
    #[error("there is no review entry {entry}")]
    UnknownEntry {
        /// The entry asked for.
        entry: String,
    },
    /// The entry is approved or rejected already.
    #[error("the entry {entry} is {state}, not pending")]
    NotPending {
        /// The entry.
        entry: String,
        /// Its state, `approved` or `rejected`.
        state: String,
    },
    /// Two commits of the session's branch carry the same `Proposal:` trailer.
    #[error("the entry {entry} names more than one commit: {}", .commits.join(", "))]
    DuplicateEntry {
        /// The entry.
        entry: String,
        /// The commits.
        commits: Vec<String>,
    },
    /// Approval waits: the human has uncommitted edits to these records (CE-24.3).
    #[error(
        "approval waits: uncommitted edits to {}; commit or discard them, then approve again",
        .records.join(", ")
    )]
    Waiting {
        /// The records.
        records: Vec<String>,
    },
    /// The proposal conflicts with the human's branch in these records.
    #[error("the proposal conflicts with the human's branch in {}", .records.join(", "))]
    Conflict {
        /// The records.
        records: Vec<String>,
    },
    /// The human's branch holds the changes of the entry already.
    #[error("the human's branch holds the changes of this entry already")]
    AlreadyApplied,
    /// The human's `HEAD` is not a commit on a branch.
    #[error("HEAD is not a commit on a branch")]
    NoBranch,
    /// The registry, a liveness lock or a session failed.
    #[error(transparent)]
    Session(#[from] SessionError),
    /// git failed.
    #[error(transparent)]
    Git(#[from] GitError),
    /// The repo lock could not be taken.
    #[error(transparent)]
    Lock(#[from] LockError),
    /// The workspace or the project failed.
    #[error(transparent)]
    Studio(#[from] StudioError),
}

impl From<theos_content::IndexError> for ReviewError {
    fn from(error: theos_content::IndexError) -> Self {
        ReviewError::Studio(error.into())
    }
}
