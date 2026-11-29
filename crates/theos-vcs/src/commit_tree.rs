//! Writing a commit without touching the checked-out branch: `write-tree` of an index file,
//! trailers, `commit-tree`, a guarded `update-ref`, and bringing chosen paths of the working
//! tree in line. P07's approval is built from these.
//!
//! Follows spec P07 §5.9 (steps 6 and 7).

use std::path::Path;

use crate::commit::{TRAILER_SETTINGS, Trailer, check_trailer, comment_char};
use crate::read_args::read_args;
use crate::worktree::os_string;
use crate::write_args::{checked, write_args, write_args_with};
use crate::{Cancel, CommitId, Git, GitError};

/// A name and an e-mail address, as git prints an identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ident {
    /// The name.
    pub name: String,
    /// The e-mail address, without `<` and `>`.
    pub email: String,
}

fn unusable(command: &str, message: String) -> GitError {
    GitError::Output {
        args: vec![command.to_owned()],
        message,
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).trim().to_owned()
}

/// Runs a write and returns its stdout.
fn run_write(
    git: &Git,
    top: &Path,
    command: &str,
    flags: &[&str],
    stdin: Option<&[u8]>,
    env: &[(&str, &str)],
) -> Result<Vec<u8>, GitError> {
    let args = write_args(command, flags);
    let out = git.output(&args, top, stdin, env, &Cancel::new())?;
    checked(&args, out).map(|out| out.stdout)
}

/// The committer git would use (`git var GIT_COMMITTER_IDENT`): the user's configuration or the
/// `GIT_COMMITTER_*` variables.
///
/// # Errors
///
/// [`GitError::Failed`] when git has no identity, [`GitError::Output`] when its answer has an
/// unexpected shape, and the errors of [`Git::run`].
pub fn committer(git: &Git, top: &Path) -> Result<Ident, GitError> {
    let args = read_args("var", &["GIT_COMMITTER_IDENT"]);
    let out = text(&git.run(&args, top, None, &[])?);
    // "Name <email> 1700000000 +0000"
    let shaped = out.rsplit_once('<').and_then(|(name, rest)| {
        let (email, _) = rest.split_once('>')?;
        Some(Ident {
            name: name.trim().to_owned(),
            email: email.to_owned(),
        })
    });
    shaped.ok_or_else(|| unusable("var", format!("unexpected identity {out:?}")))
}

/// Fills the index file `index_file` (an absolute path: git runs in `top`; created or
/// overwritten) with the tree of `commit` (`read-tree`). The real index is not touched.
///
/// # Errors
///
/// [`GitError::Failed`] when `commit` names no commit, [`GitError::Output`] when `index_file` is
/// not UTF-8, and the errors of [`Git::output`].
pub fn read_tree(
    git: &Git,
    top: &Path,
    index_file: &Path,
    commit: &CommitId,
) -> Result<(), GitError> {
    let index = index_file
        .to_str()
        .ok_or_else(|| unusable("read-tree", "the index path is not UTF-8".to_owned()))?;
    let env = [("GIT_INDEX_FILE", index)];
    run_write(git, top, "read-tree", &[&commit.0], None, &env).map(drop)
}

/// Writes the index file `index_file` (an absolute path: git runs in `top`) as a tree and returns
/// its id.
///
/// # Errors
///
/// [`GitError::Failed`] when the index has unmerged entries, [`GitError::Output`] when
/// `index_file` is not UTF-8, and the errors of [`Git::output`].
pub fn write_tree(git: &Git, top: &Path, index_file: &Path) -> Result<String, GitError> {
    let index = index_file
        .to_str()
        .ok_or_else(|| unusable("write-tree", "the index path is not UTF-8".to_owned()))?;
    let env = [("GIT_INDEX_FILE", index)];
    Ok(text(&run_write(git, top, "write-tree", &[], None, &env)?))
}

/// Puts `trailers` last in `message` with `git interpret-trailers`. Lines starting with `#` stay
/// in the message: git is told a comment character that starts no line.
///
/// # Errors
///
/// [`GitError::Output`] for a bad trailer key, a value of more than one line, or a message that
/// has a line starting with each candidate comment character; [`GitError::Failed`] and the
/// errors of [`Git::output`].
pub fn with_trailers(
    git: &Git,
    top: &Path,
    message: &str,
    trailers: &[Trailer],
) -> Result<String, GitError> {
    trailers
        .iter()
        .try_for_each(check_trailer)
        .map_err(|error| unusable("interpret-trailers", error.to_string()))?;
    let comment = comment_char(message).ok_or_else(|| {
        unusable(
            "interpret-trailers",
            "every one of # ; @ ! $ % ^ & | : starts a line".to_owned(),
        )
    })?;
    let comment = format!("core.commentChar={comment}");
    let mut config = vec![comment.as_str()];
    config.extend(TRAILER_SETTINGS);
    let lines: Vec<String> = trailers
        .iter()
        .map(|t| format!("{}: {}", t.key, t.value))
        .collect();
    let mut flags = vec!["--no-divider"];
    for line in &lines {
        flags.push("--trailer");
        flags.push(line);
    }
    let args = write_args_with(&config, "interpret-trailers", &flags);
    let out = git.output(&args, top, Some(message.as_bytes()), &[], &Cancel::new())?;
    let out = checked(&args, out)?;
    String::from_utf8(out.stdout)
        .map_err(|_| unusable("interpret-trailers", "the message is not UTF-8".to_owned()))
}

/// Makes a commit of `tree` on `parent` with `message` (on stdin, unchanged) and returns it. It
/// is signed as the user's `commit.gpgSign` says; no hook runs (`commit-tree` has none).
///
/// # Errors
///
/// [`GitError::Failed`] (no identity, a bad tree, a signing failure) and the errors of
/// [`Git::output`].
pub fn commit_tree(
    git: &Git,
    top: &Path,
    tree: &str,
    parent: &CommitId,
    message: &str,
) -> Result<CommitId, GitError> {
    let flags = ["-p", &parent.0, "-F", "-", "--end-of-options", tree];
    let out = run_write(
        git,
        top,
        "commit-tree",
        &flags,
        Some(message.as_bytes()),
        &[],
    )?;
    Ok(CommitId(text(&out)))
}

/// Moves the reference `name` to `new` when it is at `old` and at no other commit, recording
/// `reason` in its reflog.
///
/// # Errors
///
/// [`GitError::Failed`] when `name` is not at `old`, [`GitError::IndexLocked`] and the errors of
/// [`Git::output`].
pub fn update_ref(
    git: &Git,
    top: &Path,
    name: &str,
    new: &CommitId,
    old: &CommitId,
    reason: &str,
) -> Result<(), GitError> {
    let flags = ["-m", reason, "--end-of-options", name, &new.0, &old.0];
    run_write(git, top, "update-ref", &flags, None, &[]).map(drop)
}

/// The paths as `--pathspec-from-file=-` reads them with `--pathspec-file-nul`.
fn nul_separated(paths: &[&[u8]]) -> Vec<u8> {
    paths
        .iter()
        .flat_map(|path| path.iter().chain(&[0]))
        .copied()
        .collect()
}

/// Brings `paths` of the working tree and the index to their state in `commit`; nothing else is
/// touched. No paths, no command.
///
/// # Errors
///
/// [`GitError::Failed`] when `commit` has no such path, [`GitError::IndexLocked`] and the errors
/// of [`Git::output`].
pub fn checkout_paths(
    git: &Git,
    top: &Path,
    commit: &CommitId,
    paths: &[&[u8]],
) -> Result<(), GitError> {
    if paths.is_empty() {
        return Ok(());
    }
    let flags = [
        commit.0.as_str(),
        "--pathspec-from-file=-",
        "--pathspec-file-nul",
    ];
    let stdin = nul_separated(paths);
    run_write(git, top, "checkout", &flags, Some(&stdin), &[]).map(drop)
}

/// Removes `paths` from the index (`rm --cached -q`), then deletes their files; a file that is
/// already gone is no error. No paths, no command.
///
/// # Errors
///
/// [`GitError::Failed`] when a path is not in the index, [`GitError::IndexLocked`],
/// [`GitError::Io`] when a file cannot be deleted, and the errors of [`Git::output`].
pub fn remove_paths(git: &Git, top: &Path, paths: &[&[u8]]) -> Result<(), GitError> {
    if paths.is_empty() {
        return Ok(());
    }
    let flags = [
        "--cached",
        "-q",
        "--pathspec-from-file=-",
        "--pathspec-file-nul",
    ];
    let stdin = nul_separated(paths);
    run_write(git, top, "rm", &flags, Some(&stdin), &[])?;
    for path in paths {
        match std::fs::remove_file(top.join(os_string(path))) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(source) => return Err(GitError::Io { source }),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_nul_ended() {
        assert_eq!(nul_separated(&[b"a", b"b c"]), b"a\0b c\0");
        assert_eq!(nul_separated(&[]), b"");
    }
}
