//! Why a proposal was refused.

use theos_content::{Finding, IndexError};
use theos_vcs::GitError;
use theos_vcs::commit::CommitRefused;

use crate::lock::LockError;
use crate::propose::LockedRecord;
use crate::session::SessionError;
use crate::{CommandError, StagedCheck, StudioError};

/// Why a proposal committed nothing. The session's worktree is back at its last commit.
#[non_exhaustive]
#[derive(Debug, thiserror::Error)]
pub enum ProposeError {
    /// The human paused the session (CE-23.3).
    #[error("the session is paused; proposals are refused until the human resumes it")]
    Paused,
    /// The human closed the session from outside.
    #[error("the session was closed by the human")]
    Closed,
    /// The summary is empty.
    #[error("a proposal needs a summary: it is the subject of its commit")]
    Summary,
    /// A step touches a path outside the session's scope.
    #[error("`{path}` is outside the scope of this session")]
    OutOfScope {
        /// The project-relative path.
        path: String,
    },
    /// Steps touch locked records (CE-26.2).
    #[error("the proposal touches locked records: {}", joined(.0))]
    Locked(Vec<LockedRecord>),
    /// A step would introduce errors (CE-26.3).
    #[error("step {step} would introduce errors: {}", rules(.blocking))]
    Rejected {
        /// The index of the step, from 0.
        step: usize,
        /// The errors it would introduce.
        blocking: Vec<Finding>,
        /// Every finding of the records it touches after the change.
        findings: Vec<Finding>,
    },
    /// The `old` text of an edit does not occur in the record.
    #[error("`{old}` does not occur in {id}")]
    EditNotFound {
        /// The record.
        id: String,
        /// The text looked for.
        old: String,
    },
    /// The `old` text of an edit occurs more than once in the record.
    #[error("`{old}` occurs more than once in {id}; give more of the text around it")]
    EditAmbiguous {
        /// The record.
        id: String,
        /// The text looked for.
        old: String,
    },
    /// A created id lies outside the session's id block.
    #[error("{id} is not in this session's id block; leave the id out to get the next one")]
    IdNotReserved {
        /// The id.
        id: String,
    },
    /// No record has the id.
    #[error("there is no record {id}")]
    UnknownRecord {
        /// The id.
        id: String,
    },
    /// The human's branch changed records that a pending proposal of this session changes.
    #[error(
        "the human's branch changed records that a pending proposal of this session changes: \
         {}; this clears when that entry is approved or rejected",
        .records.join(", ")
    )]
    Behind {
        /// The records.
        records: Vec<String>,
    },
    /// A rejected entry cannot be reverted: a later pending proposal builds on it.
    #[error(
        "the rejected entry {entry} cannot be undone: a later pending proposal builds on it \
         ({}); the human reviews that entry first",
        .records.join(", ")
    )]
    DependsOnRejected {
        /// The rejected entry.
        entry: String,
        /// The records in conflict.
        records: Vec<String>,
    },
    /// The commit is refused: the human's branch has standing errors.
    #[error(
        "the commit is refused: the human's branch has {} standing error(s) in `{}`; they are \
         fixed there first",
        .0.errors(),
        error_paths(&.0.findings)
    )]
    Blocked(StagedCheck),
    /// A step cannot run.
    #[error("step {step}: {source}")]
    Command {
        /// The index of the step, from 0.
        step: usize,
        /// The cause.
        source: CommandError,
    },
    /// The session's registry, lock or workspace failed.
    #[error(transparent)]
    Session(#[from] SessionError),
    /// git failed.
    #[error(transparent)]
    Git(#[from] GitError),
}

impl From<StudioError> for ProposeError {
    fn from(error: StudioError) -> Self {
        ProposeError::Session(error.into())
    }
}

impl From<IndexError> for ProposeError {
    fn from(error: IndexError) -> Self {
        ProposeError::Session(error.into())
    }
}

impl From<LockError> for ProposeError {
    fn from(error: LockError) -> Self {
        ProposeError::Session(error.into())
    }
}

impl From<CommitRefused> for ProposeError {
    /// A message git cannot take is the summary's fault; the trailers are built here and always
    /// valid, so a refused trailer is reported as git's.
    fn from(refused: CommitRefused) -> Self {
        match refused {
            CommitRefused::Message(_) => ProposeError::Summary,
            CommitRefused::Git(error) => ProposeError::Git(error),
            other => ProposeError::Git(GitError::Output {
                args: vec!["commit".to_owned()],
                message: other.to_string(),
            }),
        }
    }
}

/// The locked records, each with its reasons.
fn joined(records: &[LockedRecord]) -> String {
    records
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("; ")
}

/// Each finding as `rule` in `path`.
fn rules(findings: &[Finding]) -> String {
    findings
        .iter()
        .map(|finding| format!("{} in `{}`", finding.rule, finding.path))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The distinct paths of the error findings.
fn error_paths(findings: &[Finding]) -> String {
    let mut paths: Vec<&str> = findings
        .iter()
        .filter(|finding| finding.severity == theos_content::Severity::Error)
        .map(|finding| finding.path.as_str())
        .collect();
    paths.sort_unstable();
    paths.dedup();
    paths.join("`, `")
}
