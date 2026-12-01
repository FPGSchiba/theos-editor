//! Reverting one commit without committing it, so the caller commits the result with its own
//! message and trailers (hooks running), and the way out of a revert that conflicts.
//!
//! Follows spec P07 §5.5 step 2.1. The outcome is read from the exit code and the index, never
//! from git's messages.

use std::path::Path;

use crate::merge::unmerged_paths;
use crate::write_args::{checked, write, write_args};
use crate::{Cancel, Git, GitError};

/// What a revert did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reverted {
    /// The inverse of the commit is staged, uncommitted.
    Staged,
    /// Some paths conflict; the revert is pending until it is aborted.
    Conflicts,
}

/// Stages the inverse of `commit` in the work tree at `top` without committing it.
///
/// # Errors
///
/// [`GitError::IndexLocked`] and [`GitError::Failed`] for any outcome that is not one of
/// [`Reverted`] (an unknown commit, local changes in the way), and the errors of
/// [`Git::output`].
pub fn revert(git: &Git, top: &Path, commit: &str) -> Result<Reverted, GitError> {
    let flags = ["--no-commit", "--end-of-options", commit];
    let out = write(git, top, "revert", &flags, None, &Cancel::new())?;
    match out.code {
        Some(0) => Ok(Reverted::Staged),
        Some(1) if !unmerged_paths(git, top)?.is_empty() => Ok(Reverted::Conflicts),
        _ => checked(&write_args("revert", &flags), out).map(|_| Reverted::Staged),
    }
}

/// Abandons the pending revert and restores the state before it.
///
/// # Errors
///
/// [`GitError::IndexLocked`], [`GitError::Failed`] (also when no revert is pending), and the
/// errors of [`Git::output`].
pub fn abort_revert(git: &Git, top: &Path) -> Result<(), GitError> {
    let flags = ["--abort"];
    let out = write(git, top, "revert", &flags, None, &Cancel::new())?;
    checked(&write_args("revert", &flags), out).map(drop)
}
