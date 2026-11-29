//! The files on every branch below a ref namespace, such as `refs/heads/agent/`.

use std::path::Path;

use crate::Cancel;
use crate::git::{Git, GitError};
use crate::read_args::read_args;

/// The paths of every file on every branch whose ref starts with `namespace` (`refs/heads/agent/`
/// with its final `/`), relative to `folder` and with `/`. A path on several branches is listed
/// once per branch. Empty when there is no such branch. A path that is not UTF-8 is read lossily.
///
/// # Errors
///
/// The errors of [`Git::run`].
pub fn paths(git: &Git, folder: &Path, namespace: &str) -> Result<Vec<String>, GitError> {
    let cancel = Cancel::new();
    let mut found = Vec::new();
    for name in refs(git, folder, namespace)? {
        let args = read_args(
            "ls-tree",
            &["-r", "--name-only", "-z", "--end-of-options", &name],
        );
        let listing = git.run_cancellable(&args, folder, None, &[], &cancel)?;
        found.extend(
            listing
                .split(|byte| *byte == 0)
                .filter(|path| !path.is_empty())
                .map(|path| String::from_utf8_lossy(path).into_owned()),
        );
    }
    Ok(found)
}

/// The full names of the refs that start with `namespace` (`refs/heads/agent/` with its final
/// `/`), one per branch.
///
/// # Errors
///
/// The errors of [`Git::run`].
pub fn refs(git: &Git, folder: &Path, namespace: &str) -> Result<Vec<String>, GitError> {
    let args = read_args("for-each-ref", &["--format=%(refname)", namespace]);
    let out = git.run(&args, folder, None, &[])?;
    Ok(String::from_utf8_lossy(&out)
        .lines()
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect())
}
