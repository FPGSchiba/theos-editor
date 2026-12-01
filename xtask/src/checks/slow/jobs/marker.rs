//! The pass marker of the slow tests (spec §5.5): a few bytes of JSON that say which run passed
//! every slow test of an input hash. `actions/cache/save` stores it under `slow-pass-<hash>`, and
//! a later run with the same hash restores it instead of running the tests. Read and written with
//! `serde_json`.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::{Error, Result};

/// Where the marker is written, and restored from the cache, relative to the workspace root.
pub const MARKER_PATH: &str = "target/slow-tests/pass.json";

/// The run that passed every slow test of a hash.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Marker {
    /// The URL of the workflow run.
    pub run_url: String,
    /// The commit it tested.
    pub commit: String,
    /// How many slow tests passed.
    pub tests: usize,
}

/// The marker of the running job, from `GITHUB_SERVER_URL`, `GITHUB_REPOSITORY`,
/// `GITHUB_RUN_ID` and `GITHUB_SHA` as `var` gives them, with `tests` 0.
///
/// # Errors
///
/// Fails when one of the variables is not set.
pub fn here(var: impl Fn(&str) -> Option<String>) -> Result<Marker> {
    let required = |name: &str| {
        var(name).ok_or_else(|| Error::Missing {
            what: format!("environment variable {name} under GitHub Actions"),
        })
    };
    Ok(Marker {
        run_url: format!(
            "{}/{}/actions/runs/{}",
            required("GITHUB_SERVER_URL")?,
            required("GITHUB_REPOSITORY")?,
            required("GITHUB_RUN_ID")?
        ),
        commit: required("GITHUB_SHA")?,
        tests: 0,
    })
}

/// Reads the marker at `path`.
///
/// # Errors
///
/// Fails when the file cannot be read or is not a marker.
pub fn read(path: &Path) -> Result<Marker> {
    let text = std::fs::read_to_string(path).map_err(|source| Error::Io {
        path: path.to_path_buf(),
        source,
    })?;
    serde_json::from_str(&text).map_err(|error| Error::Parse {
        what: "the slow-test pass marker".to_owned(),
        message: error.to_string(),
    })
}

/// Writes `marker` to `path` as JSON with a final LF, creating its folder.
///
/// # Errors
///
/// Fails when the folder or the file cannot be written.
pub fn write(path: &Path, marker: &Marker) -> Result<()> {
    let io = |source| Error::Io {
        path: path.to_path_buf(),
        source,
    };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(io)?;
    }
    let mut text = serde_json::to_string_pretty(marker).map_err(|error| Error::Parse {
        what: "the slow-test pass marker".to_owned(),
        message: error.to_string(),
    })?;
    text.push('\n');
    std::fs::write(path, text).map_err(io)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::testing::TestResult;

    #[test]
    fn a_written_marker_reads_back() -> TestResult {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("a/pass.json");
        let marker = Marker {
            run_url: "https://github.com/o/r/actions/runs/7".to_owned(),
            commit: "abc".to_owned(),
            tests: 21,
        };
        write(&path, &marker)?;
        assert!(!std::fs::read_to_string(&path)?.contains('\r'));
        assert_eq!(read(&path)?, marker);
        Ok(())
    }

    #[test]
    fn a_file_that_is_not_a_marker_is_an_error() -> TestResult {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("pass.json");
        std::fs::write(&path, "{}")?;
        assert!(matches!(read(&path), Err(Error::Parse { .. })));
        assert!(matches!(
            read(&dir.path().join("none.json")),
            Err(Error::Io { .. })
        ));
        Ok(())
    }

    #[test]
    fn here_is_the_url_of_this_run() {
        let var = |name: &str| {
            Some(
                match name {
                    "GITHUB_SERVER_URL" => "https://github.com",
                    "GITHUB_REPOSITORY" => "o/r",
                    "GITHUB_RUN_ID" => "42",
                    "GITHUB_SHA" => "deadbeef",
                    _ => return None,
                }
                .to_owned(),
            )
        };
        assert_eq!(
            here(var).ok(),
            Some(Marker {
                run_url: "https://github.com/o/r/actions/runs/42".to_owned(),
                commit: "deadbeef".to_owned(),
                tests: 0,
            })
        );
        assert!(
            here(|name| (name != "GITHUB_SHA").then(|| "x".to_owned()))
                .err()
                .is_some_and(|e| e.to_string().contains("GITHUB_SHA"))
        );
    }
}
