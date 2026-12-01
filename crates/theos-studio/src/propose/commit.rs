//! Git writes in a session's worktree: staging a proposal's paths, committing under P05's rule
//! (spec §5.6 "Errors"), and putting the worktree back after a stop (§5.5 step 6).

use std::collections::BTreeSet;

use theos_content::Index;
use theos_vcs::commit::Trailer;
use theos_vcs::reset::reset_to_head;
use theos_vcs::{CommitId, Git, stage};

use super::error::ProposeError;
use crate::check_staged;
use crate::command::Applied;
use crate::workspace::Workspace;

/// Stages every path the applied steps changed, deletions and both sides of a move included.
///
/// # Errors
///
/// git's error.
pub(crate) fn stage_applied(
    workspace: &Workspace,
    git: &Git,
    applied: &[Applied],
) -> Result<(), ProposeError> {
    let paths: BTreeSet<&str> = applied
        .iter()
        .flat_map(|step| step.changes.iter())
        .filter(|change| change.is_real())
        .map(|change| change.path.as_str())
        .collect();
    let paths: Vec<&[u8]> = paths.iter().map(|path| path.as_bytes()).collect();
    stage::stage(git, workspace.project().root(), &paths)?;
    Ok(())
}

/// Judges the staged snapshot of the worktree by P05's rule: any error blocks, so the rule
/// holds with or without the `pre-commit` hook. The index syncs with the folder first.
///
/// # Errors
///
/// [`ProposeError::Blocked`] with the whole check when it has an error; the errors of the index
/// and of git.
pub(crate) fn check_snapshot(workspace: &mut Workspace, git: &Git) -> Result<(), ProposeError> {
    workspace.write(Index::sync)?;
    let check = check_staged(workspace, git)?;
    if check.blocks() {
        return Err(ProposeError::Blocked(check));
    }
    Ok(())
}

/// Commits the staged snapshot of the worktree with `message` and `trailers` when it has no
/// error. Hooks run.
///
/// # Errors
///
/// As [`check_snapshot`], and git's error (a hook refusing included).
pub(crate) fn commit_checked(
    workspace: &mut Workspace,
    git: &Git,
    message: &str,
    trailers: &[Trailer],
) -> Result<CommitId, ProposeError> {
    check_snapshot(workspace, git)?;
    let root = workspace.project().root().to_path_buf();
    Ok(theos_vcs::commit::commit(git, &root, message, trailers)?)
}

/// Puts the worktree back to its last commit (`git reset --hard`, `git clean -fd`; ignored
/// files such as the cache stay) and syncs the index. Failures are logged: the error that
/// stopped the proposal is the one the caller reports.
pub(crate) fn discard(workspace: &mut Workspace, git: &Git) {
    let root = workspace.project().root().to_path_buf();
    if let Err(error) = reset_to_head(git, &root) {
        tracing::warn!(%error, worktree = %root.display(), "cannot reset the session worktree");
    }
    if let Err(error) = workspace.write(Index::sync) {
        tracing::warn!(%error, "cannot sync the session index after a reset");
    }
}

/// A trailer `key: value`.
pub(crate) fn trailer(key: &str, value: &str) -> Trailer {
    Trailer {
        key: key.to_owned(),
        value: value.to_owned(),
    }
}
