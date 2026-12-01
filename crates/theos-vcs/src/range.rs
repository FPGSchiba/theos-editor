//! The commits of a range with their files and trailers (`git log --first-parent --no-merges`).

use std::path::Path;

use crate::git::{Git, GitError, args_text};
use crate::history::{self, Trailer};
use crate::read_args::read_args;
use crate::status::Change;

/// One file a commit changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RangeFile {
    /// How the commit changed the file.
    pub change: Change,
    /// The file's path in the commit (git's bytes, relative to the top, with `/`).
    pub path: Vec<u8>,
    /// The path before, when the commit renamed or copied the file.
    pub from: Option<Vec<u8>>,
}

/// One commit of a range.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RangeCommit {
    /// The commit id, in hex.
    pub id: String,
    /// The first line of the message.
    pub subject: String,
    /// The whole message, as git stores it.
    pub message: String,
    /// The trailers, unfolded, in order (see [`history::Commit::trailers`]).
    pub trailers: Vec<Trailer>,
    /// The files the commit changed, against its parent.
    pub files: Vec<RangeFile>,
}

/// The non-merge commits of `<base>..<tip>` on the first-parent line, newest first, each with
/// its files (renames found with git's default threshold, whatever `diff.renames` says) and
/// trailers. `base == tip` gives an empty list.
///
/// # Errors
///
/// [`GitError::Failed`] when a revision does not exist, [`GitError::Output`] when an answer of
/// git cannot be read, and the errors of [`Git::run`].
pub fn log(git: &Git, top: &Path, base: &str, tip: &str) -> Result<Vec<RangeCommit>, GitError> {
    let format = format!("{}%x00%B", history::FORMAT);
    let range = format!("{base}..{tip}");
    let args = read_args(
        "log",
        &[
            "--first-parent",
            "--no-merges",
            "--no-ext-diff",
            "--no-textconv",
            "--find-renames",
            "--name-status",
            "-z",
            "--date=raw",
            &format,
            "--end-of-options",
            &range,
            "--",
        ],
    );
    let out = git.run(&args, top, None, &[])?;
    let entries = history::parse::entries(&out, true).map_err(|message| GitError::Output {
        args: args_text(&args),
        message,
    })?;
    Ok(entries
        .into_iter()
        .map(|entry| RangeCommit {
            id: entry.id,
            subject: entry.subject,
            message: entry.message,
            trailers: entry.trailers,
            files: entry
                .files
                .into_iter()
                .map(|file| RangeFile {
                    change: file.change,
                    path: file.path,
                    from: file.from,
                })
                .collect(),
        })
        .collect())
}
