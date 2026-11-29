//! Showing one entry (spec §5.12): P46's diff of each file of its commit, and the merged result
//! as an approval would see it (steps 3–5 of §5.9), without the lock and without writing
//! anything but a temporary index.

use theos_vcs::Git;
use theos_vcs::history::{Commit, Person};
use theos_vcs::range::{RangeCommit, RangeFile};

use super::entries::ContentEntry;
use super::error::ReviewError;
use super::merged::{Outcome, prepare};
use super::query::find;
use super::temp_index::TempIndex;
use crate::diff::{FileDiff, Side, diff};
use crate::staged::StagedCheck;
use crate::workspace::Workspace;

/// An entry with its diff and the merged result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    /// The entry.
    pub entry: ContentEntry,
    /// Each file of the entry's commit, by project path (git's path for a file outside the
    /// project), with its diff against the commit's parent.
    pub files: Vec<(String, FileDiff)>,
    /// What an approval would find now.
    pub merged: MergedResult,
}

/// The merged result of an entry as an approval would see it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MergedResult {
    /// The change applies; the check of the merged result.
    Findings(StagedCheck),
    /// An approval would wait: the human has uncommitted edits to these records.
    Waiting(Vec<String>),
    /// The change conflicts with the human's branch in these records.
    Conflict(Vec<String>),
    /// The human's branch holds the change already.
    AlreadyApplied,
}

/// The entry `entry` with its diff and its merged result. Nothing is locked; the only file
/// written is the temporary index `.theos/cache/show-<entry>-<process id>.index`, removed before
/// returning; two processes showing one entry use two files.
///
/// # Errors
///
/// [`ReviewError::UnknownEntry`], [`ReviewError::NoBranch`], and the errors of git, the registry
/// and the check.
pub fn show(workspace: &mut Workspace, git: &Git, entry: &str) -> Result<Shown, ReviewError> {
    let found = find(workspace, git, entry)?;
    let root = workspace.project().root().to_path_buf();
    let index = TempIndex::new(&root, &format!("show-{entry}-{}", std::process::id()))?;
    let (prepared, outcome) = prepare(workspace, git, &found, &index)?;
    drop(index);
    let mut files = Vec::new();
    for file in &prepared.commit.files {
        let commit = commit_of(&prepared.commit, file);
        let shown = diff(
            workspace,
            git,
            &file.path,
            file.from.as_deref(),
            Side::Commit(&commit),
        )?;
        let name = prepared
            .namer
            .project_path(&file.path)
            .unwrap_or_else(|| String::from_utf8_lossy(&file.path).into_owned());
        files.push((name, shown));
    }
    let merged = match outcome {
        Outcome::Checked(check) => MergedResult::Findings(check),
        Outcome::Waiting(records) => MergedResult::Waiting(records),
        Outcome::Conflict(records) => MergedResult::Conflict(records),
        Outcome::AlreadyApplied => MergedResult::AlreadyApplied,
    };
    Ok(Shown {
        entry: found,
        files,
        merged,
    })
}

/// The history commit [`Side::Commit`] reads for one file of `commit`: its id, the file's path
/// and its path before a rename. The author and time are not read by the diff and stay empty.
fn commit_of(commit: &RangeCommit, file: &RangeFile) -> Commit {
    Commit {
        id: commit.id.clone(),
        author: Person {
            name: String::new(),
            email: String::new(),
        },
        time: 0,
        offset_minutes: 0,
        subject: commit.subject.clone(),
        trailers: commit.trailers.clone(),
        change: file.change,
        path: file.path.clone(),
        from: file.from.clone(),
    }
}
