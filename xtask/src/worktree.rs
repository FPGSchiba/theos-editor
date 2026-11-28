//! A temporary work tree of a commit, for the checks that need to run something on the merge base
//! of a pull request: the coverage baseline and the dependency tree of `slow-tests`.

use std::fs;
use std::path::Path;

use crate::git::Git;
use crate::{Error, Result};

fn io_error(path: &Path) -> impl FnOnce(std::io::Error) -> Error + '_ {
    move |source| Error::Io {
        path: path.to_path_buf(),
        source,
    }
}

/// Runs `work` in a new work tree of `sha` at `dir`, and removes the work tree afterwards, also
/// when `work` fails. The error of `work` comes before one of the removal.
///
/// # Errors
///
/// Fails when the work tree cannot be made or removed, or with the error of `work`.
pub fn in_worktree<T>(
    git: &Git,
    dir: &Path,
    sha: &str,
    work: impl FnOnce(&Path) -> Result<T>,
) -> Result<T> {
    add_worktree(git, dir, sha)?;
    let result = work(dir);
    let removed = remove_worktree(git, dir);
    let value = result?;
    removed?;
    Ok(value)
}

/// Checks `sha` out at `dir`, after clearing what an earlier run that was killed left there.
fn add_worktree(git: &Git, dir: &Path, sha: &str) -> Result<()> {
    if dir.exists() {
        clear(git, dir)?;
    }
    if git.worktree_add_detached(dir, sha).is_ok() {
        return Ok(());
    }
    // A work tree that git still knows although its directory is gone.
    clear(git, dir)?;
    git.worktree_prune()?;
    git.worktree_add_detached(dir, sha)
}

/// Removes the work tree at `dir` and then the directory, if either is still there.
fn clear(git: &Git, dir: &Path) -> Result<()> {
    // It may be no work tree at all, only a directory.
    let _ = git.worktree_remove(dir);
    if dir.exists() {
        fs::remove_dir_all(dir).map_err(io_error(dir))?;
    }
    Ok(())
}

/// Removes the work tree at `dir` so that neither it nor git's record of it is left.
fn remove_worktree(git: &Git, dir: &Path) -> Result<()> {
    let removed = git.worktree_remove(dir);
    if removed.is_ok() && !dir.exists() {
        return Ok(());
    }
    // Git could not take it away, such as a file that something still holds open.
    clear(git, dir)?;
    git.worktree_prune()
}
