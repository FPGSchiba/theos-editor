//! Bringing a session current before its steps run (spec §5.5 step 2): rejected entries are
//! reverted on `agent/<id>`, then the human's `HEAD` is merged in. Both commits pass P05's rule
//! (§5.6 "Errors"); neither is a review entry. The caller holds the repo lock and resets the
//! worktree when this fails.

use std::path::Path;

use theos_vcs::merge::{Merged, abort_merge, conclude, merge, unmerged_paths};
use theos_vcs::revert::{Reverted, abort_revert, revert};
use theos_vcs::{Git, range, repo};

use super::commit::{check_snapshot, commit_checked, trailer};
use super::error::ProposeError;
use super::ledger;
use crate::lock::LockGuard;
use crate::session::Session;

/// Reverts the rejected entries not yet reverted, newest first, and merges the human's `HEAD`
/// into the session's branch. The session's index is synced after.
///
/// # Errors
///
/// [`ProposeError::DependsOnRejected`] when a revert conflicts, [`ProposeError::Behind`] when
/// the merge conflicts (both aborted), [`ProposeError::Blocked`] when a revert or merge commit
/// would hold an error, and the errors of git, the index and the registry.
pub(crate) fn catch_up(
    session: &mut Session,
    git: &Git,
    held: &LockGuard,
) -> Result<(), ProposeError> {
    let mut pending: Vec<String> = session
        .file
        .rejected
        .iter()
        .filter(|(_, rejection)| !rejection.reverted)
        .map(|(entry, _)| entry.clone())
        .collect();
    pending.sort_by_key(|entry| std::cmp::Reverse(entry_number(entry)));
    for entry in pending {
        revert_entry(session, git, &entry)?;
        ledger::update(session, held, |file| {
            if let Some(rejection) = file.rejected.get_mut(&entry) {
                rejection.reverted = true;
            }
        })?;
    }
    merge_human(session, git)
}

/// The number `n` of the entry `<session>.<n>`; 0 when it has none.
fn entry_number(entry: &str) -> u64 {
    entry
        .rsplit_once('.')
        .and_then(|(_, n)| n.parse().ok())
        .unwrap_or(0)
}

/// Reverts the commit of `entry` with `Revert "<summary>"` and the trailer `Reverts: <entry>`.
/// An entry whose commit is not on the branch is left as it is, with a warning; an entry that
/// names several commits is refused.
fn revert_entry(session: &mut Session, git: &Git, entry: &str) -> Result<(), ProposeError> {
    let base = session.file.base.clone();
    let workspace = session.workspace()?;
    let root = workspace.project().root().to_path_buf();
    let commits = range::log(git, &root, &base, "HEAD")?;
    let found: Vec<_> = commits
        .iter()
        .filter(|commit| {
            commit
                .trailers
                .iter()
                .any(|t| t.key == "Proposal" && t.value == entry)
        })
        .collect();
    let rejected = match found.as_slice() {
        [] => {
            tracing::warn!(%entry, "the rejected entry has no commit on the session branch");
            return Ok(());
        }
        [one] => *one,
        many => {
            return Err(ProposeError::DuplicateEntry {
                entry: entry.to_owned(),
                commits: many.iter().map(|commit| commit.id.clone()).collect(),
            });
        }
    };
    match revert(git, &root, &rejected.id)? {
        Reverted::Conflicts => {
            let records = conflicted(git, &root)?;
            abort_revert(git, &root)?;
            Err(ProposeError::DependsOnRejected {
                entry: entry.to_owned(),
                records,
            })
        }
        Reverted::Staged => {
            let message = format!("Revert \"{}\"", rejected.subject);
            let trailers = [trailer("Reverts", entry)];
            match commit_checked(workspace, git, &message, &trailers) {
                Ok(_) => Ok(()),
                Err(error) => {
                    abort_revert(git, &root)?;
                    Err(error)
                }
            }
        }
    }
}

/// Merges the human's `HEAD` (read on the main project) into the session's branch.
fn merge_human(session: &mut Session, git: &Git) -> Result<(), ProposeError> {
    let Some(human) = repo::head(git, session.project_root())? else {
        return Ok(());
    };
    let workspace = session.workspace()?;
    let root = workspace.project().root().to_path_buf();
    match merge(git, &root, &human.0)? {
        Merged::UpToDate | Merged::FastForward { .. } => {}
        Merged::Conflicts => {
            let records = conflicted(git, &root)?;
            abort_merge(git, &root)?;
            return Err(ProposeError::Behind { records });
        }
        Merged::Staged => {
            if let Err(error) = check_snapshot(workspace, git) {
                abort_merge(git, &root)?;
                return Err(error);
            }
            if let Err(error) = conclude(git, &root) {
                abort_merge(git, &root)?;
                return Err(error.into());
            }
        }
    }
    workspace.write(theos_content::Index::sync)?;
    Ok(())
}

/// The records in conflict, named by their file stem (the data model makes it the id).
fn conflicted(git: &Git, root: &Path) -> Result<Vec<String>, ProposeError> {
    Ok(unmerged_paths(git, root)?
        .iter()
        .map(|path| {
            let path = String::from_utf8_lossy(path);
            let name = path.rsplit('/').next().unwrap_or(&path);
            name.strip_suffix(".md").unwrap_or(name).to_owned()
        })
        .collect())
}
