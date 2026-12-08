//! Why a proposal was refused.

use theos_content::{Finding, IndexError};
use theos_vcs::GitError;
use theos_vcs::commit::CommitRefused;

use crate::generate::GenError;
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
    /// The commit is refused: its snapshot has errors. Errors on paths the commit does not
    /// change are standing errors of the human's branch.
    #[error("{}", blocked_message(.0))]
    Blocked(StagedCheck),
    /// The proposal has no step, or its steps changed nothing.
    #[error("the proposal changes nothing")]
    Empty,
    /// Two commits of the session's branch carry the same `Proposal:` trailer.
    #[error("the entry {entry} names more than one commit: {}", .commits.join(", "))]
    DuplicateEntry {
        /// The entry.
        entry: String,
        /// The commits.
        commits: Vec<String>,
    },
    /// A script request cannot be turned into steps.
    #[error("{message}")]
    Script {
        /// What is wrong, naming the beat or field.
        message: String,
    },
    /// A generator request, pick or note cannot be turned into steps or a run (P09 §5.10).
    #[error("{}", generate_message(.0))]
    Generate(#[from] GenError),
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

/// The text of a refused generator request without its `refused: ` word, which the caller's own
/// word replaces; every other generator error as it is.
fn generate_message(error: &GenError) -> String {
    match error {
        GenError::Refused(message) => message.clone(),
        other => other.to_string(),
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

/// The message of [`ProposeError::Blocked`]: every error with its path, and which of them are
/// on paths the proposal did not touch, the human's branch.
fn blocked_message(check: &StagedCheck) -> String {
    let errors: Vec<&Finding> = check
        .findings
        .iter()
        .filter(|finding| finding.severity == theos_content::Severity::Error)
        .collect();
    let listed = errors
        .iter()
        .map(|finding| format!("{} in `{}`", finding.rule, finding.path))
        .collect::<Vec<_>>()
        .join(", ");
    let mut message = format!(
        "the snapshot of this proposal has {} error(s): {listed}",
        errors.len()
    );
    let mut standing: Vec<&str> = errors
        .iter()
        .map(|finding| finding.path.as_str())
        .filter(|path| !check.changed.iter().any(|changed| changed == path))
        .collect();
    standing.sort_unstable();
    standing.dedup();
    if !standing.is_empty() {
        message.push_str("; those in `");
        message.push_str(&standing.join("`, `"));
        message.push_str("` are on the human's branch and are fixed there first");
    }
    message
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{error, warning};

    fn blocked(findings: Vec<Finding>, changed: &[&str]) -> String {
        ProposeError::Blocked(StagedCheck {
            findings,
            changed: changed.iter().map(|path| (*path).to_owned()).collect(),
        })
        .to_string()
    }

    #[test]
    fn blocked_blames_the_human_only_for_untouched_paths() {
        let own = blocked(
            vec![error("a.md", "x/a", "m"), warning("b.md", "x/b", "m")],
            &["a.md"],
        );
        assert_eq!(
            own,
            "the snapshot of this proposal has 1 error(s): x/a in `a.md`"
        );
        let standing = blocked(
            vec![error("a.md", "x/a", "m"), error("c.md", "x/c", "m")],
            &["a.md"],
        );
        assert!(standing.starts_with("the snapshot of this proposal has 2 error(s)"));
        assert!(
            standing
                .ends_with("those in `c.md` are on the human's branch and are fixed there first"),
            "{standing}"
        );
    }
}
