//! Putting a work tree back to its last commit: every tracked change and every untracked file
//! goes, ignored files stay.
//!
//! Follows spec P07 §5.5 step 6 (a session worktree after a stopped proposal).

use std::path::Path;

use crate::write_args::{checked, write, write_args};
use crate::{Cancel, Git, GitError};

/// Resets the index and the work tree at `top` to `HEAD` (`git reset --hard -q`), then removes
/// untracked files and folders (`git clean -fdq`). Ignored files, such as a cache, stay. Never
/// run this on a human's work tree.
///
/// # Errors
///
/// [`GitError::IndexLocked`], [`GitError::Failed`] and the errors of [`Git::output`].
pub fn reset_to_head(git: &Git, top: &Path) -> Result<(), GitError> {
    for (command, flags) in [("reset", ["--hard", "-q"]), ("clean", ["-fd", "-q"])] {
        let out = write(git, top, command, &flags, None, &Cancel::new())?;
        checked(&write_args(command, &flags), out)?;
    }
    Ok(())
}
