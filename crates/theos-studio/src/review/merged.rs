//! Steps 3–5 of an approval (spec §5.9), shared by `approve` and `show`: the wait on the human's
//! uncommitted edits, the three-way apply into a temporary index, and P05's check of the merged
//! result. Nothing but the temporary index is written.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use theos_vcs::apply::{ApplyOutcome, apply_commit};
use theos_vcs::range::{self, RangeCommit};
use theos_vcs::status::{Change, Entry, Status, status};
use theos_vcs::{Cancel, CommitId, Folding, Git, repo};

use super::entries::ContentEntry;
use super::error::ReviewError;
use super::temp_index::TempIndex;
use crate::repo_path::project_path;
use crate::staged::{StagedCheck, check_staged};
use crate::top::repo_top;
use crate::workspace::Workspace;

/// What steps 3–5 found.
pub(super) enum Outcome {
    /// The change applies; the check of the merged result.
    Checked(StagedCheck),
    /// The human has uncommitted edits to these records.
    Waiting(Vec<String>),
    /// The change conflicts with the human's branch in these records.
    Conflict(Vec<String>),
    /// The human's branch holds the change already.
    AlreadyApplied,
}

/// The inputs of an approval as read at step 2.
pub(super) struct Prepared {
    /// The top folder of the repository.
    pub(super) top: PathBuf,
    /// The human's `HEAD` when it was read.
    pub(super) head: CommitId,
    /// The entry's commit with its files and message.
    pub(super) commit: RangeCommit,
    /// Names the files of the entry by record.
    pub(super) namer: Namer,
}

/// Runs steps 3–5 for `entry`, applying into `index`: the inputs and what the steps found.
///
/// # Errors
///
/// [`ReviewError::NoBranch`] when the human's `HEAD` is unborn or detached, and the errors of
/// git and of the check.
pub(super) fn prepare(
    workspace: &mut Workspace,
    git: &Git,
    entry: &ContentEntry,
    index: &TempIndex,
) -> Result<(Prepared, Outcome), ReviewError> {
    let root = workspace.project().root().to_path_buf();
    let top = repo_top(git, &root)?;
    let status = status(git, &top, &Cancel::new())?;
    let head = match (&status.branch.head, &status.branch.commit) {
        (Some(_), Some(commit)) => CommitId(commit.clone()),
        _ => return Err(ReviewError::NoBranch),
    };
    let commit = entry_commit(git, &top, entry)?;
    let namer = Namer {
        place: repo::place(&top, &root)?,
        folding: Folding::read(git, &top)?,
        records: entry
            .records
            .iter()
            .map(|r| (r.path.clone(), r.id.clone()))
            .collect(),
    };
    let busy = uncommitted(&status, &commit);
    let outcome = if busy.is_empty() {
        match apply_commit(git, &top, index.path(), &head, &commit.id)? {
            ApplyOutcome::Conflict(paths) => Outcome::Conflict(namer.names(&paths)),
            ApplyOutcome::Empty => Outcome::AlreadyApplied,
            _ => Outcome::Checked(check_staged(workspace, &index.git(git)?)?),
        }
    } else {
        Outcome::Waiting(namer.names(&busy))
    };
    let prepared = Prepared {
        top,
        head,
        commit,
        namer,
    };
    Ok((prepared, outcome))
}

/// The entry's commit, read with its files as the range log reads it.
fn entry_commit(
    git: &Git,
    top: &std::path::Path,
    entry: &ContentEntry,
) -> Result<RangeCommit, ReviewError> {
    let parent = format!("{}~1", entry.commit);
    range::log(git, top, &parent, &entry.commit)?
        .into_iter()
        .next()
        .ok_or_else(|| ReviewError::UnknownEntry {
            entry: entry.id.clone(),
        })
}

/// The paths of `commit` (before and after a rename) that the human has a staged, unstaged or
/// untracked change at, in the commit's order.
fn uncommitted(status: &Status, commit: &RangeCommit) -> Vec<Vec<u8>> {
    let changed: BTreeSet<&[u8]> = status
        .entries
        .iter()
        .flat_map(|entry| -> Vec<&[u8]> {
            match entry {
                Entry::Changed { path, .. }
                | Entry::Conflicted { path, .. }
                | Entry::Untracked { path } => vec![path],
                Entry::Renamed { from, to, .. } => vec![from, to],
                _ => Vec::new(),
            }
        })
        .collect();
    touched(commit)
        .into_iter()
        .filter(|path| changed.contains(path))
        .map(<[u8]>::to_vec)
        .collect()
}

/// Every path `commit` touches: each file's path, and its path before a rename or copy.
pub(super) fn touched(commit: &RangeCommit) -> Vec<&[u8]> {
    commit
        .files
        .iter()
        .flat_map(|file| std::iter::once(file.path.as_slice()).chain(file.from.as_deref()))
        .collect()
}

/// Names repository paths of an entry: by record id where the entry lists one, else by project
/// path, else by git's path.
pub(super) struct Namer {
    place: String,
    folding: Folding,
    /// Project path → record id, from the entry's records.
    records: BTreeMap<String, Option<String>>,
}

impl Namer {
    /// The project path of the repository path `path`, when it lies in the project.
    pub(super) fn project_path(&self, path: &[u8]) -> Option<String> {
        project_path(self.folding, &self.place, path)
    }

    /// The name of each path, each once, in order.
    pub(super) fn names(&self, paths: &[Vec<u8>]) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for path in paths {
            let name = match self.project_path(path) {
                Some(project) => match self.records.get(&project) {
                    Some(Some(id)) => id.clone(),
                    _ => project,
                },
                None => String::from_utf8_lossy(path).into_owned(),
            };
            if !names.contains(&name) {
                names.push(name);
            }
        }
        names
    }

    /// Old project path → new project path for each file `commit` renamed.
    pub(super) fn moved(&self, commit: &RangeCommit) -> BTreeMap<String, String> {
        commit
            .files
            .iter()
            .filter(|file| file.change == Change::Renamed)
            .filter_map(|file| {
                let from = self.project_path(file.from.as_deref()?)?;
                Some((from, self.project_path(&file.path)?))
            })
            .collect()
    }
}
