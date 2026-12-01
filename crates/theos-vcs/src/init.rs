//! Making a repository and adding a remote, for the new-project flow.
//!
//! Follows spec P14 (CE-38.2).

use std::path::Path;

use crate::write_args::{checked, write, write_args};
use crate::{Cancel, Git, GitError};

/// Runs a write in `cwd`; a failure becomes the error of [`checked`]. The arguments are passed
/// one by one, never through a shell, and logged with URL credentials replaced.
fn run(git: &Git, cwd: &Path, command: &str, flags: &[&str]) -> Result<(), GitError> {
    let out = write(git, cwd, command, flags, None, &Cancel::new())?;
    checked(&write_args(command, flags), out).map(drop)
}

/// Makes `folder` a repository whose first branch is `main` (`git init -q -b main`).
///
/// # Errors
///
/// [`GitError::Failed`] when git cannot make the repository, and the errors of [`Git::output`].
pub fn init(git: &Git, folder: &Path) -> Result<(), GitError> {
    run(git, folder, "init", &["-q", "-b", "main"])
}

/// Adds the remote `name` with `url` to the repository at `top` (`git remote add`). The URL is
/// one argument and is never logged with its credentials.
///
/// # Errors
///
/// [`GitError::Failed`] when the remote exists or git refuses it, and the errors of
/// [`Git::output`].
pub fn remote_add(git: &Git, top: &Path, name: &str, url: &str) -> Result<(), GitError> {
    run(git, top, "remote", &["add", "--", name, url])
}
