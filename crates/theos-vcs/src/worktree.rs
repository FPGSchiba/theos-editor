//! Git worktrees: a second working folder on its own branch, which P07 gives to every agent
//! session. Paths go to git as they are (`OsStr`), never through a lossy conversion.
//!
//! Follows spec P07 (agent sessions).

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use crate::read_args::read_args;
use crate::write_args::{checked, write_args};
use crate::{Cancel, CommitId, Git, GitError};

/// One worktree of a repository, as `git worktree list` names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Worktree {
    /// The worktree's folder.
    pub path: PathBuf,
    /// The commit checked out; `None` for a worktree without one.
    pub head: Option<CommitId>,
    /// The branch checked out, without `refs/heads/`; `None` when `HEAD` is detached.
    pub branch: Option<String>,
}

/// Runs a write whose last arguments are `tail` (paths and names, passed unchanged).
fn run_write(
    git: &Git,
    top: &Path,
    command: &str,
    flags: &[&str],
    tail: &[&OsStr],
) -> Result<(), GitError> {
    let mut args = write_args(command, flags);
    args.extend_from_slice(tail);
    let out = git.output(&args, top, None, &[], &Cancel::new())?;
    checked(&args, out).map(drop)
}

/// Creates the worktree `path` with the new branch `branch`, started at `start`.
///
/// # Errors
///
/// [`GitError::Failed`] when the branch exists, `start` does not resolve or `path` is taken,
/// [`GitError::IndexLocked`], and the errors of [`Git::output`].
pub fn add(git: &Git, top: &Path, path: &Path, branch: &str, start: &str) -> Result<(), GitError> {
    let flags = ["add", "-b", branch, "--end-of-options"];
    run_write(
        git,
        top,
        "worktree",
        &flags,
        &[path.as_os_str(), OsStr::new(start)],
    )
}

/// Removes the worktree `path` with its untracked and modified files, then prunes the records of
/// worktrees whose folder is gone. The branch stays.
///
/// # Errors
///
/// [`GitError::Failed`] when `path` is no worktree, and the errors of [`Git::output`].
pub fn remove(git: &Git, top: &Path, path: &Path) -> Result<(), GitError> {
    run_write(
        git,
        top,
        "worktree",
        &["remove", "--force", "--"],
        &[path.as_os_str()],
    )?;
    run_write(git, top, "worktree", &["prune"], &[])
}

/// The worktrees of the repository at `top`, the main one first.
///
/// # Errors
///
/// [`GitError::Failed`] and the errors of [`Git::run`].
pub fn list(git: &Git, top: &Path) -> Result<Vec<Worktree>, GitError> {
    let args = read_args("worktree", &["list", "--porcelain", "-z"]);
    let out = git.run(&args, top, None, &[])?;
    Ok(parse(&out))
}

/// Deletes the branch `branch`, merged or not.
///
/// # Errors
///
/// [`GitError::Failed`] when it does not exist or is checked out, and the errors of
/// [`Git::output`].
pub fn delete_branch(git: &Git, top: &Path, branch: &str) -> Result<(), GitError> {
    run_write(git, top, "branch", &["-D", "--"], &[OsStr::new(branch)])
}

/// Parses `worktree list --porcelain -z`: NUL-ended `key value` fields, an empty field ending
/// each worktree.
/// The names of the local branches below `prefix` (for example `agent/`), as `agent/s-0001`.
///
/// # Errors
///
/// The errors of [`Git::run`].
pub fn branches(git: &Git, top: &Path, prefix: &str) -> Result<Vec<String>, GitError> {
    let namespace = format!("refs/heads/{prefix}");
    let args = read_args(
        "for-each-ref",
        &["--format=%(refname:short)", namespace.as_str()],
    );
    let out = git.run(&args, top, None, &[])?;
    Ok(String::from_utf8_lossy(&out)
        .lines()
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect())
}

fn parse(bytes: &[u8]) -> Vec<Worktree> {
    let mut found = Vec::new();
    let mut current: Option<Worktree> = None;
    for field in bytes.split(|byte| *byte == 0) {
        if field.is_empty() {
            found.extend(current.take());
            continue;
        }
        if let Some(path) = field.strip_prefix(b"worktree ") {
            found.extend(current.take());
            current = Some(Worktree {
                path: PathBuf::from(os_string(path)),
                head: None,
                branch: None,
            });
        } else if let Some(entry) = current.as_mut() {
            if let Some(id) = field.strip_prefix(b"HEAD ") {
                let id = String::from_utf8_lossy(id).into_owned();
                // A worktree without a commit reports an all-zero id.
                entry.head = (!id.bytes().all(|byte| byte == b'0')).then_some(CommitId(id));
            } else if let Some(name) = field.strip_prefix(b"branch ") {
                let name = String::from_utf8_lossy(name);
                entry.branch = Some(name.strip_prefix("refs/heads/").unwrap_or(&name).to_owned());
            }
        }
    }
    found.extend(current);
    found
}

/// A path git printed, byte for byte on Unix and as UTF-8 on Windows (where git prints UTF-8).
pub(crate) fn os_string(bytes: &[u8]) -> OsString {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        OsStr::from_bytes(bytes).to_owned()
    }
    #[cfg(not(unix))]
    {
        OsString::from(String::from_utf8_lossy(bytes).into_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_reads_main_branch_and_detached_entries() {
        let text =
            b"worktree /r\0HEAD abc\0branch refs/heads/main\0\0worktree /w\0HEAD def\0detached\0\0";
        let found = parse(text);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].branch.as_deref(), Some("main"));
        assert_eq!(found[0].head, Some(CommitId("abc".to_owned())));
        assert_eq!(found[1].path, PathBuf::from("/w"));
        assert_eq!(found[1].branch, None);
    }

    #[test]
    fn parse_gives_no_head_for_the_zero_id() {
        let found = parse(b"worktree /r\0HEAD 0000000000\0branch refs/heads/main\0\0");
        assert_eq!(found[0].head, None);
    }
}
