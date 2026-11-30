//! Applying one commit's change onto another commit, three-way, in a temporary index. The real
//! index and the working tree are never read or written: every command runs with
//! `GIT_INDEX_FILE` set to the temporary file.
//!
//! Follows spec P07 §4.2 and §5.9 (step 4).

mod clash;

use std::path::Path;

use crate::git::failed;
use crate::read_args::read_args;
use crate::write_args::write_args;
use crate::{Cancel, CommitId, Git, GitError};

/// The result of [`apply_commit`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ApplyOutcome {
    /// The change applied; the temporary index holds the result.
    Clean,
    /// The change conflicts at these paths (git's spelling, each once). When both sides changed
    /// a file's content the temporary index holds it at stages 1 to 3; when one side deleted
    /// what the other changed, or both added one path, the temporary index is left as it was.
    /// Either way the index is not a result to write as a tree.
    Conflict(Vec<Vec<u8>>),
    /// The result equals the tree of `onto`: the change is already there.
    Empty,
}

/// Applies the change that `commit` made against its first parent onto `onto`, in the temporary
/// index file `index_file` (an absolute path, created or overwritten; git runs in `top`): `read-tree
/// <onto>`, then `diff-tree -p --binary --full-index <commit>~1 <commit>` piped to `apply --3way
/// --cached`.
///
/// # Errors
///
/// [`GitError::Failed`] when a command fails, a conflict excepted (a delete or an add that
/// meets a change of `onto` included), [`GitError::Output`] when `index_file` is not UTF-8, and the errors of
/// [`Git::output`].
pub fn apply_commit(
    git: &Git,
    top: &Path,
    index_file: &Path,
    onto: &CommitId,
    commit: &str,
) -> Result<ApplyOutcome, GitError> {
    let index = index_file.to_str().ok_or_else(|| GitError::Output {
        args: vec!["apply_commit".to_owned()],
        message: "the temporary index path is not UTF-8".to_owned(),
    })?;
    let env = [("GIT_INDEX_FILE", index)];
    let cancel = Cancel::new();

    crate::commit_tree::read_tree(git, top, index_file, onto)?;

    // Plumbing with every option that user settings could change pinned.
    let parent = format!("{commit}~1");
    let flags = [
        "-p",
        "--binary",
        "--full-index",
        "--no-ext-diff",
        "--no-textconv",
        "--no-renames",
        "--src-prefix=a/",
        "--dst-prefix=b/",
        "--end-of-options",
        &parent,
        commit,
    ];
    let patch = git.run(&read_args("diff-tree", &flags), top, None, &env)?;

    let args = write_args("apply", &["--3way", "--cached"]);
    let out = git.output(&args, top, Some(&patch), &env, &cancel)?;
    if !out.success() {
        let mut conflicts = Vec::new();
        if out.code == Some(1) {
            conflicts = unmerged(git, top, &env)?;
            if conflicts.is_empty() {
                conflicts = clash::clashing_paths(git, top, &parent, commit, &onto.0)?;
            }
        }
        if conflicts.is_empty() {
            return Err(failed(&args, out));
        }
        return Ok(ApplyOutcome::Conflict(conflicts));
    }

    let tree = crate::commit_tree::write_tree(git, top, index_file)?;
    let base = format!("{}^{{tree}}", onto.0);
    let args = read_args("rev-parse", &["--verify", "--end-of-options", &base]);
    let base_tree = git.run(&args, top, None, &[])?;
    Ok(if String::from_utf8_lossy(&base_tree).trim() == tree {
        ApplyOutcome::Empty
    } else {
        ApplyOutcome::Clean
    })
}

/// The paths with an unmerged entry in the index named by `env`, each once, in index order.
fn unmerged(git: &Git, top: &Path, env: &[(&str, &str)]) -> Result<Vec<Vec<u8>>, GitError> {
    let args = read_args("ls-files", &["-u", "-z"]);
    let out = git.run(&args, top, None, env)?;
    let mut paths: Vec<Vec<u8>> = Vec::new();
    for entry in out.split(|byte| *byte == 0) {
        // "<mode> <object> <stage>\t<path>"
        let Some(tab) = entry.iter().position(|byte| *byte == b'\t') else {
            continue;
        };
        let path = &entry[tab + 1..];
        // The entries of one path follow each other.
        if paths.last().map(Vec::as_slice) != Some(path) {
            paths.push(path.to_vec());
        }
    }
    Ok(paths)
}
