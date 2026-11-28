//! The `slow-tests` check: the tests the `test` check leaves out because they take minutes, such
//! as the parity and golden runs of the map generator (`docs/gate.md` §1).
//!
//! A test is slow when a segment of its name, the path nextest shows, starts with `slow_`:
//! `maps::parity::slow_recipes_match` or `stages::slow_runs::full_pipeline`. The nextest profiles
//! of `gate/nextest.toml` split the tests by that name: `default` and `ci` leave the slow ones
//! out, `slow` runs only them. This check is [`cargo_cmds::slow_tests`].
//!
//! On a pull request the check runs the slow tests only when the pull request can change their
//! outcome ([`needed_by`]): when it changes a file of a workspace member with slow tests, of a
//! member such a member depends on, or one of [`ALWAYS`]. Otherwise it is reported as not needed,
//! with the reason, and runs nothing, so a pull request that cannot affect them does not pay for
//! their build. The job still runs and reports, so the required status check is never missing. A
//! push to `main` and a manual or scheduled run always run them; so does `cargo xtask gate`
//! outside CI, unless the change touches no code (`docs/gate.md` §1) and the gate reports every
//! check as not needed first. Inside a CI job the gate hands this check the event, so a pull
//! request decides as above.
//!
//! A member has slow tests when one of its `.rs` files has a slow test by name
//! ([`has_slow_tests`]): a `#[test]` function or a `mod` whose name starts with `slow_`, or a file
//! whose name does. The files are parsed with `syn`, so a helper `fn slow_alias`, a comment or a
//! string that contains `slow_` does not count; a file that does not parse counts, so the tests
//! run more often, never less. The gate's own package [`GATE_PACKAGE`] is left out: it holds the
//! marker as text. A pull request that removes the last slow test of a member leaves none there
//! to run.
//!
//! The module is not called `slow_tests`: its own tests would be `checks::slow_tests::tests::…`,
//! which the profiles take for slow tests.

use std::collections::BTreeSet;
use std::io::Write;
use std::path::Path;

use crate::Result;
use crate::changes;
use crate::checks::cargo_cmds;
use crate::ci::{CiEvent, PullRequestEvent};
use crate::git::Git;
use crate::verdict::{Check, Verdict};

pub mod manifest;
mod members;
pub mod tree;

pub use members::{GATE_PACKAGE, MARKER, Member, file_has_slow_tests, has_slow_tests, members};

/// The paths outside the members whose change can change the outcome of a slow test: the
/// workspace manifest and lock file (dependencies), the toolchain (the compiler), the cargo
/// configuration, and the nextest profiles that pick the slow tests (`.config/nextest.toml` and
/// its original `gate/nextest.toml`). The rest of the gate, xtask and the workflows are not here:
/// they do not change what a slow test does. An entry that ends with `/` is a folder and covers
/// everything in it; any other entry is one file.
pub const ALWAYS: [&str; 6] = [
    "Cargo.toml",
    "Cargo.lock",
    "rust-toolchain.toml",
    ".cargo/",
    ".config/nextest.toml",
    "gate/nextest.toml",
];

/// The reason for a pull request whose changes cannot change the outcome of a slow test.
pub const NOT_NEEDED: &str = "the slow tests did not run: the pull request changes no workspace \
                              member with slow tests, no member they depend on, and none of the \
                              workspace manifest, the lock file, the toolchain, the cargo \
                              configuration and the nextest profiles";

/// Runs the slow tests in `root`, or, on a pull request that cannot change their outcome,
/// reports it as not needed with the reason [`NOT_NEEDED`], without running them.
///
/// `_out` is not written to: cargo's own output goes straight to the terminal and the caller
/// writes the verdict.
///
/// # Errors
///
/// Fails when git cannot read the commits of the pull request, cargo cannot give the metadata of
/// the workspace, a source file cannot be read, or cargo cannot be started. Failing tests are a
/// finding, not an error.
pub fn run(root: &Path, ci: Option<&CiEvent>, _out: &mut dyn Write) -> Result<Verdict> {
    if let Some(CiEvent::PullRequest(pull_request)) = ci
        && !needed_by(root, pull_request)?
    {
        return Ok(Verdict::not_needed(Check::SlowTests, NOT_NEEDED));
    }
    cargo_cmds::run_cargo_check(root, Check::SlowTests, &cargo_cmds::slow_tests())
}

/// Whether `pull_request` can change the outcome of a slow test: whether a file it changes since
/// the merge base of its base and head commits is [`watched`] in the workspace checked out at
/// `root`.
///
/// # Errors
///
/// Fails when either commit is not in the repository, cargo cannot give the metadata, or a source
/// file cannot be read.
pub fn needed_by(root: &Path, pull_request: &PullRequestEvent) -> Result<bool> {
    let changed = changes::of_pull_request(&Git::new(root), pull_request)?.paths;
    let dirs = watched_dirs(&members(root)?);
    Ok(changed.iter().any(|path| watched(path, &dirs)))
}
/// The folders a change in which can change the outcome of a slow test: every member with slow
/// tests, and every member such a member depends on, directly or through others.
#[must_use]
pub fn watched_dirs(members: &[Member]) -> BTreeSet<String> {
    let mut watched = BTreeSet::new();
    let mut pending: Vec<&str> = members
        .iter()
        .filter(|member| member.has_slow_tests)
        .map(|member| member.dir.as_str())
        .collect();
    while let Some(dir) = pending.pop() {
        if !watched.insert(dir.to_owned()) {
            continue;
        }
        let dependencies = members
            .iter()
            .filter(|member| member.dir == dir)
            .flat_map(|member| member.depends_on.iter().map(String::as_str));
        pending.extend(dependencies);
    }
    watched
}

/// Whether changing `path` (relative to the root, with `/`) can change the outcome of a slow
/// test: it is one of [`ALWAYS`] or lies in one of `dirs`.
#[must_use]
pub fn watched(path: &str, dirs: &BTreeSet<String>) -> bool {
    let always = ALWAYS.iter().any(|entry| {
        if entry.ends_with('/') {
            path.starts_with(entry)
        } else {
            path == *entry
        }
    });
    always || dirs.iter().any(|dir| inside(path, dir))
}

/// Whether `path` lies in the folder `dir`; every path lies in the root, which is empty.
fn inside(path: &str, dir: &str) -> bool {
    dir.is_empty()
        || path
            .strip_prefix(dir)
            .is_some_and(|rest| rest.starts_with('/'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn member(dir: &str, depends_on: &[&str], has_slow_tests: bool) -> Member {
        Member {
            dir: dir.to_owned(),
            depends_on: depends_on.iter().map(|dep| (*dep).to_owned()).collect(),
            has_slow_tests,
        }
    }

    fn set(dirs: &[&str]) -> BTreeSet<String> {
        dirs.iter().map(|dir| (*dir).to_owned()).collect()
    }

    #[test]
    fn members_with_slow_tests_and_their_dependencies_are_watched() {
        let members = [
            member("crates/maps", &["crates/format"], true),
            member("crates/format", &["crates/base"], false),
            member("crates/base", &[], false),
            member("crates/cli", &["crates/maps", "crates/base"], false),
            member("crates/vcs", &[], false),
        ];
        assert_eq!(
            watched_dirs(&members),
            set(&["crates/maps", "crates/format", "crates/base"]),
            "a member that depends on one with slow tests cannot change their outcome"
        );
    }

    #[test]
    fn no_member_with_slow_tests_watches_no_folder() {
        let members = [
            member("crates/a", &["crates/b"], false),
            member("crates/b", &[], false),
        ];
        assert_eq!(watched_dirs(&members), BTreeSet::new());
    }

    #[test]
    fn a_dependency_cycle_ends() {
        let members = [
            member("crates/a", &["crates/b"], true),
            member("crates/b", &["crates/a"], false),
        ];
        assert_eq!(watched_dirs(&members), set(&["crates/a", "crates/b"]));
    }

    #[test]
    fn a_path_is_watched_in_a_watched_folder_and_nowhere_else() {
        let dirs = set(&["crates/maps"]);
        assert!(watched("crates/maps/src/lib.rs", &dirs));
        assert!(watched("crates/maps/Cargo.toml", &dirs));
        assert!(!watched("crates/maps-cli/src/lib.rs", &dirs), "a sibling");
        assert!(!watched("crates/vcs/src/lib.rs", &dirs));
        assert!(!watched("docs/gate.md", &dirs));
        assert!(
            !watched("crates/maps", &dirs),
            "a file named like the folder"
        );
    }

    #[test]
    fn the_build_inputs_and_the_gate_are_always_watched() {
        let none = BTreeSet::new();
        for path in [
            "Cargo.toml",
            "Cargo.lock",
            "rust-toolchain.toml",
            ".cargo/config.toml",
            ".config/nextest.toml",
            "gate/nextest.toml",
        ] {
            assert!(watched(path, &none), "{path}");
        }
        for path in [
            ".github/workflows/ci.yml",
            "gate/tools.toml",
            "gate/nextest.toml.orig",
            ".config/other.toml",
            "xtask/src/main.rs",
            "crates/vcs/Cargo.toml",
            "docs/Cargo.toml",
            "Cargo.toml.orig",
            "gate.md",
            "README.md",
            "editor-ui/package.json",
        ] {
            assert!(!watched(path, &none), "{path}");
        }
    }

    #[test]
    fn a_package_at_the_root_watches_everything() {
        let dirs = set(&[""]);
        assert!(watched("docs/gate.md", &dirs));
    }
}
