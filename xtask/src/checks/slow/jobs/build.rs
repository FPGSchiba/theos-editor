//! `slow-tests build`: builds the members with slow tests once into a nextest archive, lists
//! their slow tests from it and writes the shard matrix and the list of expected tests (spec
//! §5.4). Cargo and nextest do the building and listing ([`crate::process`]); the list is read
//! and the matrix built by [`crate::shards::matrix`].

use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;

use crate::checks::slow::{members, slow_packages};
use crate::github_output::append_output;
use crate::process::{CargoCommand, capture_cargo_showing_stderr, run_cargo};
use crate::shards::commands::{archive, list as list_command};
use crate::shards::list::{TestId, listed};
use crate::shards::matrix::{Entry, SuiteRun, matrix};
use crate::shards::plan::{self, Plan};
use crate::shards::{SLICES, SLOW};
use crate::{Error, Result};

/// The folder of the archive and the expected tests, relative to the workspace root.
pub const DIR: &str = "target/slow-tests";
/// The nextest archive of the slow tests, relative to the workspace root.
pub const ARCHIVE: &str = "target/slow-tests/slow.tar.zst";
/// The plan with the slow tests every shard must report, relative to the workspace root.
pub const EXPECTED: &str = "target/slow-tests/expected.json";
/// The nextest profile of the slow tests.
pub const PROFILE: &str = "slow";

/// `cargo nextest archive --locked -p <package>… --archive-file target/slow-tests/slow.tar.zst`.
#[must_use]
pub fn archive_command(packages: &[&str]) -> CargoCommand {
    let selection: Vec<&str> = packages
        .iter()
        .flat_map(|package| ["-p", package])
        .collect();
    archive(&selection, ARCHIVE)
}

/// Builds the archive in `root`, lists the slow tests, writes [`EXPECTED`] and appends
/// `matrix=<compact JSON>` to the step output file `output`. `out` gets one line with the counts.
/// Without a member with slow tests nothing is built and both lists are empty.
///
/// # Errors
///
/// Fails when the members cannot be read, cargo fails or cannot be started, its list cannot be
/// parsed, or a file cannot be written.
pub fn run(root: &Path, output: &Path, out: &mut dyn Write) -> Result<()> {
    let members = members(root)?;
    let packages = slow_packages(&members);
    let (all, heavy) = if packages.is_empty() {
        (Vec::new(), Vec::new())
    } else {
        let dir = root.join(DIR);
        std::fs::create_dir_all(&dir).map_err(|source| Error::Io { path: dir, source })?;
        let archive = archive_command(&packages);
        if !run_cargo(root, &archive)? {
            return Err(failed(&archive));
        }
        (list(root, false)?, list(root, true)?)
    };
    let entries = matrix(&[SuiteRun {
        suite: SLOW,
        archive: ARCHIVE,
        profile: PROFILE,
        all: &all,
        heavy: &heavy,
        slices: SLICES,
        toolchain: false,
    }]);
    let expected = Plan {
        suites: BTreeMap::from([(SLOW.to_owned(), all.clone())]),
        entries: entries.clone(),
        not_needed: BTreeMap::new(),
        doc_tests: None,
    };
    plan::write(&root.join(EXPECTED), &expected)?;
    append_output(output, &format!("matrix={}", to_json(&entries)?))?;
    writeln!(
        out,
        "slow tests: {} listed, {} heavy, {} jobs",
        all.len(),
        heavy.len(),
        entries.len()
    )
    .map_err(|source| Error::Io {
        path: "stdout".into(),
        source,
    })
}

fn list(root: &Path, heavy: bool) -> Result<Vec<TestId>> {
    let command = list_command(ARCHIVE, PROFILE, heavy);
    let json = capture_cargo_showing_stderr(root, &command)?.ok_or_else(|| failed(&command))?;
    listed(&json)
}

fn failed(command: &CargoCommand) -> Error {
    Error::Command {
        program: "cargo".to_owned(),
        args: command.args.clone(),
        status: None,
        stderr: "see the output above".to_owned(),
    }
}

fn to_json(entries: &[Entry]) -> Result<String> {
    serde_json::to_string(entries).map_err(|error| Error::Parse {
        what: "the slow-test matrix".to_owned(),
        message: error.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::testing::TestResult;

    // AC: CE-08S.2
    #[test]
    fn the_archive_holds_the_members_with_slow_tests_only() {
        assert_eq!(
            archive_command(&["theos-maps", "theos-flows"]).args,
            [
                "nextest",
                "archive",
                "--locked",
                "-p",
                "theos-maps",
                "-p",
                "theos-flows",
                "--archive-file",
                "target/slow-tests/slow.tar.zst"
            ]
        );
    }

    #[test]
    fn the_matrix_output_is_one_line() -> TestResult {
        let all = [TestId {
            binary_id: "m".to_owned(),
            name: "a".to_owned(),
        }];
        let entries = matrix(&[SuiteRun {
            suite: SLOW,
            archive: ARCHIVE,
            profile: PROFILE,
            all: &all,
            heavy: &[],
            slices: SLICES,
            toolchain: false,
        }]);
        let json = to_json(&entries)?;
        assert!(!json.contains('\n'));
        assert!(json.starts_with("[{\"id\":\"slow-1\""));
        assert!(json.contains("\"archive\":\"target/slow-tests/slow.tar.zst\""));
        assert!(json.contains("\"profile\":\"slow\""));
        Ok(())
    }
}
