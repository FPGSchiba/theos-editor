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
//! member such a member depends on, or one of [`ALWAYS`]; or when `Cargo.lock` or a `Cargo.toml`
//! changes in a way that counts: the build part of the root manifest ([`manifest::counts`]) or
//! the dependencies of a member with slow tests with the features the workspace build turns on in
//! them ([`tree::read`], compared with the base commit). Only the set of packages (name, version,
//! source, features) is compared, not the edges between them: a member's own manifest change is
//! caught by the folder rule and the root manifest by [`manifest::counts`]. Otherwise it is
//! reported as not
//! needed, with the reason, and runs nothing, so a pull request that cannot affect them does not
//! pay for their build. The job still runs and reports, so the required status check is never
//! missing. A push to `main` and a manual or scheduled run always run them; so does
//! `cargo xtask gate` outside CI, unless the change touches no code (`docs/gate.md` §1) and the
//! gate reports every check as not needed first. Inside a CI job the gate hands this check the
//! event, so a pull request decides as above.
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
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::Path;

use crate::changes;
use crate::checks::cargo_cmds;
use crate::ci::{CiEvent, PullRequestEvent};
use crate::git::Git;
use crate::verdict::{Check, Verdict};
use crate::worktree::in_worktree;
use crate::{Error, Result};
use tree::Trees;

pub mod manifest;
mod members;
pub mod normalize;
pub mod tree;

pub use members::{GATE_PACKAGE, MARKER, Member, file_has_slow_tests, has_slow_tests, members};

/// The paths outside the members whose change can change the outcome of a slow test: the
/// toolchain (the compiler), the cargo configuration, and the nextest profiles that pick the slow
/// tests (`.config/nextest.toml` and its original `gate/nextest.toml`).
/// The rest of the gate, xtask and the workflows are not here:
/// they do not change what a slow test does. An entry that ends with `/` is a folder and covers
/// everything in it; any other entry is one file. The root `Cargo.toml` and `Cargo.lock` are not
/// here: they count only when the build part of the manifest or a dependency tree changes
/// ([`needed_by`]).
pub const ALWAYS: [&str; 4] = [
    "rust-toolchain.toml",
    ".cargo/",
    ".config/nextest.toml",
    "gate/nextest.toml",
];

/// The reason for a pull request whose changes cannot change the outcome of a slow test.
pub const NOT_NEEDED: &str = "the slow tests did not run: the pull request changes no workspace \
     member with slow tests, no member they depend on, no toolchain, cargo configuration or \
     nextest profile, and no change to the build part of the root Cargo.toml or to the \
     dependency tree of a member with slow tests";

/// Runs the slow tests in `root`, or, on a pull request that cannot change their outcome,
/// reports it as not needed with the reason [`NOT_NEEDED`], without running them.
///
/// When they run on a pull request, `out` gets the line `slow tests needed: <reason>` first.
/// Cargo's own output goes straight to the terminal and the caller writes the verdict.
///
/// # Errors
///
/// Fails when git cannot read the commits of the pull request, cargo cannot give the metadata of
/// the workspace, a source file cannot be read, or cargo cannot be started. Failing tests are a
/// finding, not an error.
pub fn run(root: &Path, ci: Option<&CiEvent>, out: &mut dyn Write) -> Result<Verdict> {
    if let Some(CiEvent::PullRequest(pull_request)) = ci {
        let Some(reason) = needed_by(root, pull_request)? else {
            return Ok(Verdict::not_needed(Check::SlowTests, NOT_NEEDED));
        };
        writeln!(out, "slow tests needed: {reason}").map_err(|source| Error::Io {
            path: root.to_path_buf(),
            source,
        })?;
    }
    cargo_cmds::run_cargo_check(root, Check::SlowTests, &cargo_cmds::slow_tests())
}

/// Why `pull_request` can change the outcome of a slow test, or `None` when it cannot. The first
/// of these decides, the cheap ones first:
///
/// 1. a file it changes since the merge base of its base and head commits is [`watched`] in the
///    workspace checked out at `root`: a member's folder or one of [`ALWAYS`];
/// 2. it changes neither `Cargo.lock` nor a `Cargo.toml` ([`build_input`]): nothing is left that
///    can;
/// 3. the root `Cargo.toml` changed outside [`manifest::IGNORED`] ([`manifest::counts`]);
/// 4. the dependencies of a member with slow tests, with the features the workspace build turns
///    on in them ([`tree::read`]), differ between the base commit and `root`, or cannot be read
///    on one side.
///
/// Only the set of packages (name, version, source, features) is compared, not the edges between
/// them: a member's own manifest change is caught by rule 1, the root manifest by rule 3.
///
/// Rules 3 and 4 compare with the base commit of the event, the tip of the base branch, not
/// with the merge base: in CI `root` is the merge commit of the pull request into that tip, so
/// what the base branch changed since the branch left it is on both sides and does not count as
/// the pull request's. Rule 1 reads the pull request's own commits, so the merge base is right
/// there. The base commit is checked out, not built, in a temporary work tree at
/// `target/xtask/slow-tests/base`, once for all members, and removed again.
///
/// # Errors
///
/// Fails when either commit is not in the repository, cargo or git cannot be run, or a file
/// cannot be read. A base commit that cannot be checked out is no error: the slow tests run.
pub fn needed_by(root: &Path, pull_request: &PullRequestEvent) -> Result<Option<String>> {
    let git = Git::new(root);
    let changed = changes::of_pull_request(&git, pull_request)?.paths;
    let members = members(root)?;
    let dirs = watched_dirs(&members);
    if let Some(path) = changed.iter().find(|path| watched(path, &dirs)) {
        return Ok(Some(format!("{path} changed")));
    }
    if !changed.iter().any(|path| build_input(path)) {
        return Ok(None);
    }
    let base = &pull_request.base_sha;
    let head_manifest = read_manifest(root)?;
    if manifest::counts(
        git.show(base, "Cargo.toml")?.as_deref(),
        head_manifest.as_deref(),
    ) {
        return Ok(Some(format!(
            "the root Cargo.toml changed outside {}",
            manifest::IGNORED.join(", ")
        )));
    }
    trees_differ(root, &git, base, &members)
}

/// Whether a change to `path` (relative to the root, with `/`) can change the dependencies the
/// slow tests are built with: `Cargo.lock`, or a `Cargo.toml` anywhere, because a member without
/// slow tests can turn on a feature of a dependency it shares with one that has them.
#[must_use]
pub fn build_input(path: &str) -> bool {
    path == "Cargo.lock" || path == "Cargo.toml" || path.ends_with("/Cargo.toml")
}

/// The root `Cargo.toml` as checked out, `None` when there is none.
fn read_manifest(root: &Path) -> Result<Option<String>> {
    let path = root.join("Cargo.toml");
    match fs::read_to_string(&path) {
        Ok(text) => Ok(Some(text)),
        Err(source) if source.kind() == ErrorKind::NotFound => Ok(None),
        Err(source) => Err(Error::Io { path, source }),
    }
}

/// The first member with slow tests whose dependencies at `root` are not the ones at `base`, as a
/// reason ([`difference`]).
fn trees_differ(root: &Path, git: &Git, base: &str, members: &[Member]) -> Result<Option<String>> {
    let packages: Vec<&str> = members
        .iter()
        .filter(|member| member.has_slow_tests)
        .map(|member| member.package.as_str())
        .collect();
    let head = tree::read(root, &packages)?;
    if let Trees::Failed(what) = &head {
        return Ok(Some(failed(what, HEAD)));
    }
    let base_dir = ["target", "xtask", "slow-tests", "base"]
        .iter()
        .fold(root.to_path_buf(), |dir, part| dir.join(part));
    // The work returns its own result inside, so an error of `in_worktree` itself is one of git
    // making or removing the work tree.
    let checked_out = in_worktree(git, &base_dir, base, |base_root| {
        Ok(tree::read(base_root, &packages))
    });
    let base_trees = match checked_out {
        Ok(read) => read?,
        Err(error) => return Ok(Some(checkout_failed(base, &error))),
    };
    Ok(difference(&packages, &head, &base_trees))
}

/// The reason when the base commit `base` cannot be checked out in a work tree, such as a lock git
/// left in `.git/worktrees` or a file something holds open: in doubt, the slow tests run.
fn checkout_failed(base: &str, error: &Error) -> String {
    format!("git could not check out the base commit {base} to compare with: {error}")
}

/// Why the trees of `packages` at the head and at the base differ, or `None` when they are the
/// same.
#[must_use]
pub fn difference(packages: &[&str], head: &Trees, base: &Trees) -> Option<String> {
    let (heads, bases) = match (head, base) {
        (Trees::Failed(what), _) => return Some(failed(what, HEAD)),
        (_, Trees::Failed(what)) => return Some(failed(what, BASE)),
        (Trees::Read(heads), Trees::Read(bases)) => (heads, bases),
    };
    packages
        .iter()
        .zip(heads.iter().zip(bases))
        .find(|(_, (head, base))| head != base)
        .map(|(package, _)| format!("the dependency tree of {package} changed"))
}

/// The two sides [`difference`] compares, as its reasons name them.
const HEAD: &str = "the head";
const BASE: &str = "the base commit";

fn failed(what: &str, side: &str) -> String {
    format!("{what} failed at {side}")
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
            package: dir.to_owned(),
            dir: dir.to_owned(),
            depends_on: depends_on.iter().map(|dep| (*dep).to_owned()).collect(),
            has_slow_tests,
        }
    }

    #[test]
    fn the_not_needed_reason_is_one_line_of_single_spaced_text() {
        assert!(!NOT_NEEDED.contains("  "), "{NOT_NEEDED}");
        assert!(!NOT_NEEDED.contains('\n'));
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
            "rust-toolchain.toml",
            ".cargo/config.toml",
            ".config/nextest.toml",
            "gate/nextest.toml",
        ] {
            assert!(watched(path, &none), "{path}");
        }
        for path in [
            ".github/workflows/ci.yml",
            "Cargo.toml",
            "Cargo.lock",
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

    #[test]
    fn a_lock_or_any_manifest_is_a_build_input() {
        for path in ["Cargo.lock", "Cargo.toml", "crates/extra/Cargo.toml"] {
            assert!(build_input(path), "{path}");
        }
        for path in [
            "Cargo.toml.orig",
            "crates/extra/MyCargo.toml",
            "docs/Cargo.lock",
        ] {
            assert!(!build_input(path), "{path}");
        }
    }

    fn trees(sets: &[&[&str]]) -> Trees {
        Trees::Read(
            sets.iter()
                .map(|lines| lines.iter().map(|line| (*line).to_owned()).collect())
                .collect(),
        )
    }

    #[test]
    fn the_first_member_whose_tree_differs_is_the_reason() {
        let packages = ["maps", "golden"];
        let head = trees(&[&["a v1.0.0"], &["b v1.0.0 big"]]);
        assert_eq!(difference(&packages, &head, &head.clone()), None);
        let base = trees(&[&["a v1.0.0"], &["b v1.0.0"]]);
        assert_eq!(
            difference(&packages, &head, &base).as_deref(),
            Some("the dependency tree of golden changed")
        );
    }

    #[test]
    fn a_tree_that_fails_on_either_side_is_the_reason() {
        let packages = ["maps"];
        let read = trees(&[&["a v1.0.0"]]);
        let failed = Trees::Failed("cargo tree of maps".to_owned());
        assert_eq!(
            difference(&packages, &read, &failed).as_deref(),
            Some("cargo tree of maps failed at the base commit")
        );
        assert_eq!(
            difference(&packages, &failed, &read).as_deref(),
            Some("cargo tree of maps failed at the head")
        );
    }

    #[test]
    fn a_base_that_cannot_be_checked_out_names_the_commit_and_the_error() {
        let error = Error::Missing {
            what: "a work tree".to_owned(),
        };
        let reason = checkout_failed("abc123", &error);
        assert!(
            reason.contains("could not check out the base commit abc123")
                && reason.contains("a work tree"),
            "{reason}"
        );
    }
}
