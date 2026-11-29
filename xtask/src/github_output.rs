//! The step outputs of GitHub Actions: the file a step writes `name=value` lines to, which later
//! steps and jobs read. `needs` and `platforms` hand their answers to the workflows through it.

use std::io::Write;
use std::path::Path;

use crate::{Error, Result};

/// The environment variable GitHub Actions gives the file of the step outputs in.
pub const OUTPUT_FILE: &str = "GITHUB_OUTPUT";

/// The error of a command that must write a step output under GitHub Actions and finds no file
/// for it in [`OUTPUT_FILE`].
#[must_use]
pub fn not_set() -> Error {
    Error::Missing {
        what: format!("the file of the step outputs: ${OUTPUT_FILE} is not set"),
    }
}

/// Appends one `name=value` line to the step output file.
///
/// # Errors
///
/// Fails when the file cannot be opened or written.
pub fn append_output(file: &Path, line: &str) -> Result<()> {
    let io = |source| Error::Io {
        path: file.to_path_buf(),
        source,
    };
    let mut handle = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(file)
        .map_err(io)?;
    writeln!(handle, "{line}").map_err(io)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::git::testing::TestResult;

    #[test]
    fn the_missing_file_error_names_the_variable() {
        assert!(not_set().to_string().contains("$GITHUB_OUTPUT is not set"));
    }

    // AC: CE-08C.2
    #[test]
    fn the_answer_goes_to_the_step_outputs() -> TestResult {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("output");
        append_output(&file, "needed=true")?;
        append_output(&file, "needed=false")?;
        assert_eq!(fs::read_to_string(&file)?, "needed=true\nneeded=false\n");
        Ok(())
    }

    // AC: CE-08C.2
    #[test]
    fn an_output_that_cannot_be_written_is_an_error() {
        let file = Path::new("no-such-folder").join("output");
        assert!(append_output(&file, "needed=true").is_err());
    }
}
