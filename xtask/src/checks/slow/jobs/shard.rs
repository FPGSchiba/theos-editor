//! `slow-tests shard`: runs one entry of the matrix (a heavy test or a slice of the rest) from
//! the nextest archive that `slow-tests build` made (spec §5.4). `cargo-nextest` runs the
//! tests and writes the `JUnit` to `target/nextest/slow/junit.xml`; it is started directly, not
//! through `cargo`, so rustup does not install the pinned toolchain on a job that needs none.

use std::path::Path;

use crate::process::{Program, run_program_in};
use crate::{Error, Result};

use super::build::ARCHIVE;

/// The environment variable with the entry's nextest filter.
pub const FILTER_VAR: &str = "SLOW_FILTER";
/// The environment variable with the entry's partition, such as `slice:1/2`; empty for none.
pub const PARTITION_VAR: &str = "SLOW_PARTITION";

/// `cargo-nextest nextest run --archive-file target/slow-tests/slow.tar.zst --profile slow
/// --no-tests=warn -E <filter>`, with `--partition <partition>` when that is not empty.
#[must_use]
pub fn command(filter: &str, partition: &str) -> Program {
    let mut args: Vec<String> = [
        "nextest",
        "run",
        "--archive-file",
        ARCHIVE,
        "--profile",
        "slow",
        "--no-tests=warn",
        "-E",
        filter,
    ]
    .map(str::to_owned)
    .into();
    if !partition.is_empty() {
        args.extend(["--partition".to_owned(), partition.to_owned()]);
    }
    Program {
        program: "cargo-nextest".to_owned(),
        args,
    }
}

/// Runs the entry named by `SLOW_FILTER` and `SLOW_PARTITION` in `root` and says whether every
/// test passed.
///
/// # Errors
///
/// Fails when `SLOW_FILTER` is not set or `cargo-nextest` cannot be started.
pub fn run(root: &Path) -> Result<bool> {
    let filter = std::env::var(FILTER_VAR).map_err(|_| Error::Missing {
        what: format!("environment variable {FILTER_VAR}"),
    })?;
    let partition = std::env::var(PARTITION_VAR).unwrap_or_default();
    run_program_in(root, &command(&filter, &partition))
}

#[cfg(test)]
mod tests {
    use super::*;

    // AC: CE-08S.2
    #[test]
    fn the_shard_runs_its_entry_from_the_archive() {
        let heavy = command("binary_id(=theos-maps::maps) & test(=recipes::slow_x)", "");
        assert_eq!(heavy.program, "cargo-nextest");
        assert_eq!(
            heavy.args,
            [
                "nextest",
                "run",
                "--archive-file",
                "target/slow-tests/slow.tar.zst",
                "--profile",
                "slow",
                "--no-tests=warn",
                "-E",
                "binary_id(=theos-maps::maps) & test(=recipes::slow_x)"
            ]
        );
        let slice = command("not group(slow-heavy)", "slice:1/2");
        assert_eq!(
            &slice.args[slice.args.len() - 2..],
            ["--partition", "slice:1/2"]
        );
        let filter = slice
            .args
            .iter()
            .position(|arg| arg == "-E")
            .and_then(|at| slice.args.get(at + 1));
        assert_eq!(filter.map(String::as_str), Some("not group(slow-heavy)"));
    }
}
