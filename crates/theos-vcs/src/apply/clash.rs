//! The paths where a commit's change meets a change of the other side, found from the trees
//! alone. `apply --3way` leaves no unmerged entry when the two sides do not both change the
//! content of a file (a delete against a change, two adds of one path); its message is never
//! parsed, the trees say where the change clashes.

use std::path::Path;

use crate::read_args::read_args;
use crate::{Git, GitError};

/// The paths that `commit` changes against `parent` and that `onto` also changed against
/// `parent`, each once, in git's order: a path the commit adds that `onto` has, and a path it
/// deletes or changes whose blob in `onto` differs from the one in `parent`.
///
/// # Errors
///
/// The errors of [`Git::run`].
pub(super) fn clashing_paths(
    git: &Git,
    top: &Path,
    parent: &str,
    commit: &str,
    onto: &str,
) -> Result<Vec<Vec<u8>>, GitError> {
    let changed = changed_paths(git, top, parent, commit)?;
    let theirs = changed_paths(git, top, parent, onto)?;
    Ok(changed
        .into_iter()
        .filter(|path| theirs.contains(path))
        .collect())
}

/// The paths that differ between the trees of `from` and `to`, renames as a delete and an add.
fn changed_paths(git: &Git, top: &Path, from: &str, to: &str) -> Result<Vec<Vec<u8>>, GitError> {
    let flags = [
        "-r",
        "-z",
        "--name-only",
        "--no-renames",
        "--no-ext-diff",
        "--end-of-options",
        from,
        to,
    ];
    let out = git.run(&read_args("diff-tree", &flags), top, None, &[])?;
    Ok(out
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
        .map(<[u8]>::to_vec)
        .collect())
}
