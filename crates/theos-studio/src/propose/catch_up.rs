//! Bringing a session current before its steps run (spec §5.5 step 2): rejected entries are
//! reverted on `agent/<id>`, then the human's `HEAD` is merged in, after the approvals of the
//! session's own entries. Revert and merge commits pass P05's rule (§5.6 "Errors"); none is a
//! review entry. The caller holds the repo lock and resets the
//! worktree when this fails.

use std::path::Path;

use theos_vcs::merge::{
    Merged, abort_merge, conclude, merge, merge_base, merge_ours, unmerged_paths,
};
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

/// Merges the human's `HEAD` (read on the main project) into the session's branch. Approval
/// commits of this session's entries on the human's branch come first, oldest first: their parent
/// is merged as usual, then the approval itself with the `ours` strategy (its change is the
/// session's own entry, on the branch already), so a later human edit of the same lines merges
/// without a conflict.
fn merge_human(session: &mut Session, git: &Git) -> Result<(), ProposeError> {
    let Some(human) = repo::head(git, session.project_root())? else {
        return Ok(());
    };
    for approval in approvals(session, git, &human.0)? {
        if is_merged(session, git, &approval)? {
            continue;
        }
        merge_one(session, git, &format!("{approval}~1"), false)?;
        merge_one(session, git, &approval, true)?;
    }
    merge_one(session, git, &human.0, false)?;
    session.workspace()?.write(theos_content::Index::sync)?;
    Ok(())
}

/// The approval commits of this session's entries on the human's first-parent line since the
/// session's `base`, oldest first: they carry `Approved-by:` and a `Proposal:` of this session.
fn approvals(session: &mut Session, git: &Git, human: &str) -> Result<Vec<String>, ProposeError> {
    let base = session.file.base.clone();
    let prefix = format!("{}.", session.file.id);
    let root = session.workspace()?.project().root().to_path_buf();
    let log = range::log(git, &root, &base, human)?;
    Ok(log
        .into_iter()
        .rev()
        .filter(|commit| {
            commit.trailers.iter().any(|t| t.key == "Approved-by")
                && commit
                    .trailers
                    .iter()
                    .any(|t| t.key == "Proposal" && t.value.starts_with(&prefix))
        })
        .map(|commit| commit.id)
        .collect())
}

/// Whether `commit` is an ancestor of the session's branch.
fn is_merged(session: &mut Session, git: &Git, commit: &str) -> Result<bool, ProposeError> {
    let root = session.workspace()?.project().root().to_path_buf();
    let base = merge_base(git, &root, commit, "HEAD")?;
    Ok(base.is_some_and(|base| base.0 == commit))
}

/// Merges `upstream` into the session's branch, with the `ours` strategy when `ours`; a staged
/// merge is checked and committed. A conflict is aborted and gives `Behind`.
fn merge_one(
    session: &mut Session,
    git: &Git,
    upstream: &str,
    ours: bool,
) -> Result<(), ProposeError> {
    let workspace = session.workspace()?;
    let root = workspace.project().root().to_path_buf();
    let merged = if ours {
        merge_ours(git, &root, upstream)?
    } else {
        merge(git, &root, upstream)?
    };
    match merged {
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
