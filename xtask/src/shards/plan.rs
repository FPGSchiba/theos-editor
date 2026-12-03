//! The plan of a sharded run: the tests each suite must run, the matrix entries and the checks
//! that were not needed. The build job writes it as JSON; the verdict job reads it.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::list::TestId;
use super::matrix::Entry;
use crate::{Error, Result};

/// What a run is expected to do.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Default, Debug)]
pub struct Plan {
    /// The tests every suite must run, by suite name.
    pub suites: BTreeMap<String, Vec<TestId>>,
    /// Every job of the matrix; the verdict maps a report to its suite through these.
    pub entries: Vec<Entry>,
    /// The checks that were not needed, by check name, with the reason.
    pub not_needed: BTreeMap<String, String>,
    /// What the doc tests the build ran found wrong, empty when they passed; `None` when the build
    /// ran none (the slow chain never does; a platform's build does whenever `test` runs).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doc_tests: Option<Vec<String>>,
}

/// Writes `plan` to `path` as pretty JSON with a final newline, creating the folder.
///
/// # Errors
///
/// Fails when the file or its folder cannot be written.
pub fn write(path: &Path, plan: &Plan) -> Result<()> {
    let io = |source| Error::Io {
        path: path.to_path_buf(),
        source,
    };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(io)?;
    }
    let mut text = serde_json::to_string_pretty(plan).map_err(|error| Error::Parse {
        what: "the plan of the shards".to_owned(),
        message: error.to_string(),
    })?;
    text.push('\n');
    std::fs::write(path, text).map_err(io)
}

/// Reads the plan that [`fn@write`] made.
///
/// # Errors
///
/// Fails when the file cannot be read or is not a plan.
pub fn read(path: &Path) -> Result<Plan> {
    let text = std::fs::read_to_string(path).map_err(|source| Error::Io {
        path: path.to_path_buf(),
        source,
    })?;
    serde_json::from_str(&text).map_err(|error| Error::Parse {
        what: "the plan of the shards".to_owned(),
        message: error.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::testing::TestResult;

    #[test]
    fn a_plan_is_written_and_read_back() -> TestResult {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("a/expected.json");
        let mut plan = Plan::default();
        plan.suites.insert(
            "slow".to_owned(),
            vec![TestId {
                binary_id: "m::maps".to_owned(),
                name: "parity::big".to_owned(),
            }],
        );
        plan.not_needed
            .insert("engine".to_owned(), "no engine code".to_owned());
        write(&path, &plan)?;
        assert!(std::fs::read_to_string(&path)?.ends_with("}\n"));
        assert_eq!(read(&path)?, plan);
        Ok(())
    }

    #[test]
    fn a_file_that_is_not_a_plan_is_an_error() -> TestResult {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("x.json");
        std::fs::write(&path, "[]")?;
        assert!(read(&path).is_err());
        assert!(read(&dir.path().join("missing.json")).is_err());
        Ok(())
    }
}
