//! The commands of a shard: the cargo commands that archive and list the tests, and the program
//! of one matrix entry. Cargo and nextest do the work ([`crate::process`]).

use crate::process::{CargoCommand, Program};
use crate::{Error, Result};

use super::HEAVY_GROUP;

/// The environment variable with the archive file of the entry.
pub const ARCHIVE_VAR: &str = "SHARD_ARCHIVE";
/// The environment variable with the nextest profile of the entry.
pub const PROFILE_VAR: &str = "SHARD_PROFILE";
/// The environment variable with the entry's nextest filter; empty or unset for none.
pub const FILTER_VAR: &str = "SHARD_FILTER";
/// The environment variable with the entry's partition, such as `slice:1/2`; empty for none.
pub const PARTITION_VAR: &str = "SHARD_PARTITION";

/// What a shard job runs: one entry of the matrix, as the workflow passes it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ShardEnv {
    /// The archive file.
    pub archive: String,
    /// The nextest profile.
    pub profile: String,
    /// The nextest filter, empty for none.
    pub filter: String,
    /// The nextest partition, empty for none.
    pub partition: String,
}

fn cargo(args: &[&str]) -> CargoCommand {
    CargoCommand {
        args: args.iter().map(|&arg| arg.to_owned()).collect(),
        env: Vec::new(),
        env_remove: Vec::new(),
    }
}

/// `cargo nextest archive --locked <selection…> --archive-file <file>`; `selection` is what
/// picks the tests, such as `["-p", "theos-maps"]` or `["--workspace"]`.
#[must_use]
pub fn archive(selection: &[&str], file: &str) -> CargoCommand {
    let mut args = vec!["nextest", "archive", "--locked"];
    args.extend(selection);
    args.extend(["--archive-file", file]);
    cargo(&args)
}

/// `cargo nextest list --archive-file <archive> --profile <profile> --message-format json`, with
/// `-E 'group(slow-heavy)'` when `heavy`.
#[must_use]
pub fn list(archive: &str, profile: &str, heavy: bool) -> CargoCommand {
    let group = format!("group({HEAVY_GROUP})");
    let mut args = vec![
        "nextest",
        "list",
        "--archive-file",
        archive,
        "--profile",
        profile,
        "--message-format",
        "json",
    ];
    if heavy {
        args.extend(["-E", group.as_str()]);
    }
    cargo(&args)
}

/// `cargo nextest list --locked <selection…> --profile <profile> --message-format json`, with
/// `-E 'group(slow-heavy)'` when `heavy`: the tests of a build that is already done, read from the
/// target folder without extracting an archive. The selection and the features must be the ones
/// of the build, or cargo builds again.
#[must_use]
pub fn list_built(selection: &[&str], profile: &str, heavy: bool) -> CargoCommand {
    let group = format!("group({HEAVY_GROUP})");
    let mut args = vec!["nextest", "list", "--locked"];
    args.extend(selection);
    args.extend(["--profile", profile, "--message-format", "json"]);
    if heavy {
        args.extend(["-E", group.as_str()]);
    }
    cargo(&args)
}

/// `cargo-nextest nextest run --archive-file <a> --extract-to . --extract-overwrite --profile <p>
/// --no-tests=warn`, with `-E <filter>` and `--partition <partition>` when they are not empty. It
/// is started directly, not through `cargo`, so rustup does not install the pinned toolchain on a
/// job that needs none.
///
/// The shard runs in the workspace root, and the archive is extracted there, not into a temporary
/// folder: tests start their binaries from the absolute path compiled into them
/// (`env!("CARGO_BIN_EXE_<bin>")`), and every runner of an OS checks out to the same path as the
/// build. `--extract-overwrite` because the `target` folder already exists (the downloaded
/// artifact); it replaces only the files of the archive.
#[must_use]
pub fn shard(entry_env: &ShardEnv) -> Program {
    let mut args: Vec<String> = [
        "nextest",
        "run",
        "--archive-file",
        &entry_env.archive,
        "--extract-to",
        ".",
        "--extract-overwrite",
        "--profile",
        &entry_env.profile,
        "--no-tests=warn",
    ]
    .map(str::to_owned)
    .into();
    if !entry_env.filter.is_empty() {
        args.extend(["-E".to_owned(), entry_env.filter.clone()]);
    }
    if !entry_env.partition.is_empty() {
        args.extend(["--partition".to_owned(), entry_env.partition.clone()]);
    }
    Program {
        program: "cargo-nextest".to_owned(),
        args,
    }
}

/// The entry of this job from its environment: [`ARCHIVE_VAR`] and [`PROFILE_VAR`] are required,
/// [`FILTER_VAR`] and [`PARTITION_VAR`] default to empty.
///
/// # Errors
///
/// Fails when a required variable is not set.
pub fn shard_env(var: impl Fn(&str) -> Option<String>) -> Result<ShardEnv> {
    let required = |name: &str| {
        var(name).ok_or_else(|| Error::Missing {
            what: format!("environment variable {name}"),
        })
    };
    Ok(ShardEnv {
        archive: required(ARCHIVE_VAR)?,
        profile: required(PROFILE_VAR)?,
        filter: var(FILTER_VAR).unwrap_or_default(),
        partition: var(PARTITION_VAR).unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(filter: &str, partition: &str) -> ShardEnv {
        ShardEnv {
            archive: "target/slow-tests/slow.tar.zst".to_owned(),
            profile: "slow".to_owned(),
            filter: filter.to_owned(),
            partition: partition.to_owned(),
        }
    }

    // AC: CE-08S.2
    #[test]
    fn the_shard_runs_its_entry_from_the_archive() {
        let heavy = shard(&env(
            "binary_id(=theos-maps::maps) & test(=recipes::slow_x)",
            "",
        ));
        assert_eq!(heavy.program, "cargo-nextest");
        assert_eq!(
            heavy.args,
            [
                "nextest",
                "run",
                "--archive-file",
                "target/slow-tests/slow.tar.zst",
                "--extract-to",
                ".",
                "--extract-overwrite",
                "--profile",
                "slow",
                "--no-tests=warn",
                "-E",
                "binary_id(=theos-maps::maps) & test(=recipes::slow_x)"
            ]
        );
        let slice = shard(&env("not group(slow-heavy)", "slice:1/2"));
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

    // The tests find the binaries they start (`env!("CARGO_BIN_EXE_<bin>")`) and their fixtures at
    // the absolute paths of the build, so the shard extracts the archive into the workspace it
    // runs in, which is the build's path on every runner of an OS, and over the `target` folder
    // the artifact already created.
    // AC: CE-08T.2
    #[test]
    fn the_shard_extracts_the_archive_where_it_was_built() {
        for entry in [env("", ""), env("not group(slow-heavy)", "slice:1/2")] {
            let args = shard(&entry).args;
            assert!(
                args.windows(2).any(|w| w == ["--extract-to", "."]),
                "{args:?}"
            );
            assert!(args.contains(&"--extract-overwrite".to_owned()), "{args:?}");
            assert!(!args.iter().any(|arg| arg.ends_with("-remap")), "{args:?}");
        }
    }

    // AC: CE-08T.2
    #[test]
    fn the_shard_command_omits_an_empty_filter() {
        let whole = shard(&env("", ""));
        assert!(!whole.args.contains(&"-E".to_owned()));
        assert!(!whole.args.contains(&"--partition".to_owned()));
        let slice = shard(&env("", "slice:2/2"));
        assert!(!slice.args.contains(&"-E".to_owned()));
        assert_eq!(
            &slice.args[slice.args.len() - 2..],
            ["--partition", "slice:2/2"]
        );
    }

    // AC: CE-08T.2
    #[test]
    fn the_built_list_reads_the_selection_without_an_archive() {
        assert_eq!(
            list_built(&["--workspace"], "slow", true).args,
            [
                "nextest",
                "list",
                "--locked",
                "--workspace",
                "--profile",
                "slow",
                "--message-format",
                "json",
                "-E",
                "group(slow-heavy)"
            ]
        );
        let tests = list_built(&["-p", "xtask"], "ci", false).args;
        assert!(!tests.contains(&"-E".to_owned()));
        assert!(!tests.iter().any(|arg| arg.contains("archive")));
    }

    // AC: CE-08S.2
    #[test]
    fn the_archive_holds_what_the_selection_names() {
        assert_eq!(
            archive(
                &["-p", "theos-maps", "-p", "theos-flows"],
                "target/s.tar.zst"
            )
            .args,
            [
                "nextest",
                "archive",
                "--locked",
                "-p",
                "theos-maps",
                "-p",
                "theos-flows",
                "--archive-file",
                "target/s.tar.zst"
            ]
        );
        assert_eq!(
            archive(&["--workspace"], "a").args[3],
            "--workspace",
            "a whole-workspace selection passes through"
        );
    }

    // AC: CE-08S.2
    #[test]
    fn the_heavy_list_filters_the_heavy_group() {
        let all = list("a.tar.zst", "slow", false).args;
        let heavy = list("a.tar.zst", "slow", true).args;
        assert!(!all.contains(&"-E".to_owned()));
        assert_eq!(&heavy[..all.len()], all.as_slice());
        assert_eq!(&heavy[all.len()..], ["-E", "group(slow-heavy)"]);
        assert!(all.windows(2).any(|w| w == ["--profile", "slow"]));
        assert!(all.windows(2).any(|w| w == ["--archive-file", "a.tar.zst"]));
        assert!(all.windows(2).any(|w| w == ["--message-format", "json"]));
    }

    // AC: CE-08T.2
    #[test]
    fn the_entry_comes_from_the_shard_variables() {
        let vars = |name: &str| match name {
            "SHARD_ARCHIVE" => Some("a".to_owned()),
            "SHARD_PROFILE" => Some("ci".to_owned()),
            "SHARD_PARTITION" => Some("slice:1/2".to_owned()),
            _ => None,
        };
        let entry = shard_env(vars).ok();
        assert_eq!(
            entry,
            Some(ShardEnv {
                archive: "a".to_owned(),
                profile: "ci".to_owned(),
                filter: String::new(),
                partition: "slice:1/2".to_owned(),
            })
        );
        let missing = shard_env(|name| (name == "SHARD_ARCHIVE").then(|| "a".to_owned()));
        assert!(
            missing
                .err()
                .is_some_and(|e| e.to_string().contains("SHARD_PROFILE"))
        );
    }
}
