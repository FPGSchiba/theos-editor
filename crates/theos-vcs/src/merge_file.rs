//! A three-way merge of three texts with `git merge-file`, for text that is not in a repository.
//!
//! The texts go to three files in a temporary folder, never into a project. The outcome is read
//! from the exit code: 0 is clean, 1 to 127 is the number of conflicts, anything else an error.

use std::fs;

use crate::git::{args_text, failed};
use crate::read_args::read_args;
use crate::{Cancel, Git, GitError};

/// The length of the conflict marker runs (`<<<<<<<` is 7 by default). Long, so that a line of
/// the texts such as a Markdown `=======` underline is never read as a marker.
pub const MARKER_SIZE: usize = 29;

/// The result of merging three texts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileMerge {
    /// The changes did not overlap; this is the merged text.
    Clean(String),
    /// Some changes overlap. `text` holds the conflicts between marker lines of
    /// [`MARKER_SIZE`] characters: `<<<< mine`, `|||| base`, `====` and `>>>> theirs`.
    Conflicts {
        /// The merged text with the markers.
        text: String,
        /// The number of conflicts (git caps it at 127).
        count: u32,
    },
}

/// Merges `mine` and `theirs`, which both changed `base`:
/// `git merge-file -p --diff3 -L mine -L base -L theirs <mine> <base> <theirs>` on three temp
/// files.
///
/// # Errors
///
/// [`GitError::Io`] when a temp file cannot be written, [`GitError::Failed`] when git reports an
/// error (a negative or other exit code), [`GitError::Output`] when its output is not UTF-8, and
/// the errors of [`Git::output`].
pub fn merge_file(git: &Git, base: &str, mine: &str, theirs: &str) -> Result<FileMerge, GitError> {
    let dir = tempfile::tempdir().map_err(|source| GitError::Io { source })?;
    for (name, text) in [("mine", mine), ("base", base), ("theirs", theirs)] {
        fs::write(dir.path().join(name), text).map_err(|source| GitError::Io { source })?;
    }
    let size = format!("--marker-size={MARKER_SIZE}");
    let args = read_args(
        "merge-file",
        &[
            "-p", "--diff3", &size, "-L", "mine", "-L", "base", "-L", "theirs", "--", "mine",
            "base", "theirs",
        ],
    );
    let out = git.output(&args, dir.path(), None, &[], &Cancel::new())?;
    let count = match out.code {
        Some(code @ 0..=127) => code.unsigned_abs(),
        _ => return Err(failed(&args, out)),
    };
    let text = String::from_utf8(out.stdout).map_err(|_| GitError::Output {
        args: args_text(&args),
        message: "the merged text is not UTF-8".to_owned(),
    })?;
    Ok(if count == 0 {
        FileMerge::Clean(text)
    } else {
        FileMerge::Conflicts { text, count }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn marked(mine: &str, base: &str, theirs: &str) -> String {
        let run = |c: &str| c.repeat(MARKER_SIZE);
        format!(
            "{} mine
{mine}{} base
{base}{}
{theirs}{} theirs
",
            run("<"),
            run("|"),
            run("="),
            run(">")
        )
    }

    #[test]
    fn merge_file_reports_exit_codes() -> TestResult {
        let git = Git::find()?;
        let clean = merge_file(&git, "a\nb\nc\n", "A\nb\nc\n", "a\nb\nC\n")?;
        assert_eq!(clean, FileMerge::Clean("A\nb\nC\n".to_owned()));

        let conflicted = merge_file(&git, "a\n", "mine\n", "theirs\n")?;
        let FileMerge::Conflicts { text, count } = conflicted else {
            return Err("expected conflicts".into());
        };
        assert_eq!(count, 1);
        assert_eq!(text, marked("mine\n", "a\n", "theirs\n"));
        Ok(())
    }
}
