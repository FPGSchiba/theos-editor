//! `slow-tests build`: builds the members with slow tests once into a nextest archive, lists
//! their slow tests from it and writes the shard matrix and the list of expected tests (spec
//! §5.4). Cargo and nextest do the building and listing ([`crate::process`]); the list is read
//! and the matrix built by [`super::matrix`].

use std::io::Write;
use std::path::Path;

use crate::checks::slow::{members, slow_packages};
use crate::github_output::append_output;
use crate::process::{CargoCommand, capture_cargo_showing_stderr, run_cargo};
use crate::{Error, Result};

use super::matrix::{Entry, HEAVY_GROUP, TestId, listed, matrix};

/// The folder of the archive and the expected tests, relative to the workspace root.
pub const DIR: &str = "target/slow-tests";
/// The nextest archive of the slow tests, relative to the workspace root.
pub const ARCHIVE: &str = "target/slow-tests/slow.tar.zst";
/// The sorted list of every slow test the shards must report, relative to the workspace root.
pub const EXPECTED: &str = "target/slow-tests/expected.json";

fn cargo(args: &[&str]) -> CargoCommand {
    CargoCommand {
        args: args.iter().map(|&arg| arg.to_owned()).collect(),
        env: Vec::new(),
        env_remove: Vec::new(),
    }
}

/// `cargo nextest archive --locked -p <package>… --archive-file target/slow-tests/slow.tar.zst`.
#[must_use]
pub fn archive_command(packages: &[&str]) -> CargoCommand {
    let mut args = vec!["nextest", "archive", "--locked"];
    for package in packages {
        args.extend(["-p", package]);
    }
    args.extend(["--archive-file", ARCHIVE]);
    cargo(&args)
}

/// `cargo nextest list --archive-file target/slow-tests/slow.tar.zst --profile slow
/// --message-format json`, with `-E 'group(slow-heavy)'` when `heavy`.
#[must_use]
pub fn list_command(heavy: bool) -> CargoCommand {
    let group = format!("group({HEAVY_GROUP})");
    let mut args = vec![
        "nextest",
        "list",
        "--archive-file",
        ARCHIVE,
        "--profile",
        "slow",
        "--message-format",
        "json",
    ];
    if heavy {
        args.extend(["-E", group.as_str()]);
    }
    cargo(&args)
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
    let entries = matrix(&all, &heavy);
    write_expected(&root.join(EXPECTED), &all)?;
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
    let command = list_command(heavy);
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

fn write_expected(path: &Path, tests: &[TestId]) -> Result<()> {
    let io = |source| Error::Io {
        path: path.to_path_buf(),
        source,
    };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(io)?;
    }
    let mut text = serde_json::to_string_pretty(tests).map_err(|error| Error::Parse {
        what: "the expected slow tests".to_owned(),
        message: error.to_string(),
    })?;
    text.push('\n');
    std::fs::write(path, text).map_err(io)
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

    // AC: CE-08S.2
    #[test]
    fn the_heavy_list_filters_the_heavy_group() {
        let all = list_command(false).args;
        let heavy = list_command(true).args;
        assert!(!all.contains(&"-E".to_owned()));
        assert_eq!(&heavy[..all.len()], all.as_slice());
        assert_eq!(&heavy[all.len()..], ["-E", "group(slow-heavy)"]);
        assert!(all.windows(2).any(|w| w == ["--profile", "slow"]));
        assert!(all.windows(2).any(|w| w == ["--message-format", "json"]));
    }

    #[test]
    fn the_expected_tests_are_written_as_json() -> TestResult {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("a/expected.json");
        let tests = vec![TestId {
            binary_id: "m::maps".to_owned(),
            name: "parity::big".to_owned(),
        }];
        write_expected(&path, &tests)?;
        let back: Vec<TestId> = serde_json::from_str(&std::fs::read_to_string(&path)?)?;
        assert_eq!(back, tests);
        Ok(())
    }

    #[test]
    fn the_matrix_output_is_one_line() -> TestResult {
        let entries = matrix(
            &[TestId {
                binary_id: "m".to_owned(),
                name: "a".to_owned(),
            }],
            &[],
        );
        let json = to_json(&entries)?;
        assert!(!json.contains('\n'));
        assert!(json.starts_with("[{\"id\":\"slice-1\""));
        Ok(())
    }
}
