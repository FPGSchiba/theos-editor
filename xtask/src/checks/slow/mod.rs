//! The `slow-tests` check: the tests the `test` check leaves out because they take minutes, such
//! as the parity and golden runs of the map generator (`docs/gate.md` §1).
//!
//! A test is slow when a segment of its name, the path nextest shows, starts with `slow_`:
//! `maps::parity::slow_recipes_match` or `stages::slow_runs::full_pipeline`. The nextest profiles
//! of `gate/nextest.toml` split the tests by that name: `default` and `ci` leave the slow ones
//! out, `slow` runs only them. This check is [`cargo_cmds::slow_tests`]: it builds the members
//! with slow tests only (`-p`, [`slow_packages`]), the same selection everywhere.
//!
//! On a pull request the check runs the slow tests only when the pull request can change their
//! outcome ([`needed_by`]): when it changes a file of a workspace member with slow tests, of a
//! member such a member depends on, or one of [`ALWAYS`]; or when `Cargo.lock` or a `Cargo.toml`
//! changes in a way that counts: the build part of the root manifest ([`manifest::counts`]) or
//! the build graph of a member with slow tests, the packages cargo's resolved graph reaches from
//! it with the features the workspace build turns on in them ([`graph::read`], compared with the
//! base commit). Only the set of packages (name, version, source, features) is compared, not the
//! edges between them: a member's own manifest change is caught by the folder rule and the root
//! manifest by [`manifest::counts`]. Otherwise it is reported as not needed, with the reason, and
//! runs nothing, so a pull request that cannot affect them does not pay for their build. The job
//! still runs and reports, so the required status check is never missing. A push to `main` and a
//! manual or scheduled run always run them; so does
//! `cargo xtask gate` outside CI, unless the change touches no code (`docs/gate.md` §1) and the
//! gate reports every check as not needed first. Inside a CI job the gate hands this check the
//! event, so a pull request decides as above, except that a run with `--every` (the release
//! workflow's) runs them without asking ([`narrowed_by_event`]).
//!
//! Rule 1 also watches the files a member with slow tests (or one it depends on) includes by
//! literal path, found with `syn` (`includes_of`): `include_bytes!`, `include_str!`, `include!`
//! and `#[path]` on a `mod`; a non-literal argument is ignored.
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

use std::collections::{BTreeMap, BTreeSet};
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
use graph::Entry;

pub mod graph;
pub mod hash;
pub mod includes;
pub mod jobs;
pub mod manifest;
mod members;

pub use members::{
    GATE_PACKAGE, MARKER, Member, file_has_slow_tests, has_slow_tests, members, rust_sources,
};

/// The paths outside the members whose change can change the outcome of a slow test: the
/// toolchain (the compiler), the cargo configuration, and the nextest profiles that pick the slow
/// tests (`.config/nextest.toml` and its original `gate/nextest.toml`).
/// The rest of the gate, xtask and the workflows are not here:
/// they do not change what a slow test does. An entry that ends with `/` is a folder and covers
/// everything in it; any other entry is one file. The root `Cargo.toml` and `Cargo.lock` are not
/// here: they count only when the build part of the manifest or a build graph changes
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
     nextest profile, and no change to the build part of the root Cargo.toml or to the build \
     graph of a member with slow tests";

/// The reason when no workspace member has slow tests.
pub const NO_SLOW_TESTS: &str = "no workspace member has slow tests";

/// Runs the slow tests of the members that have them in `root` (built with `-p`, one package
/// selection everywhere), or, on a pull request that cannot change their outcome, reports it as
/// not needed with the reason [`NOT_NEEDED`], without running them; with no such member it
/// reports [`NO_SLOW_TESTS`].
///
/// With `every` (`--every`) a pull request is not narrowed ([`narrowed_by_event`]).
///
/// When they run on a pull request, `out` gets the line `slow tests needed: <reason>` first.
/// Cargo's own output goes straight to the terminal and the caller writes the verdict.
///
/// # Errors
///
/// Fails when git cannot read the commits of the pull request, cargo cannot give the metadata of
/// the workspace, a source file cannot be read, or cargo cannot be started. Failing tests are a
/// finding, not an error.
pub fn run(root: &Path, ci: Option<&CiEvent>, every: bool, out: &mut dyn Write) -> Result<Verdict> {
    let members = members(root)?;
    let packages = slow_packages(&members);
    if packages.is_empty() {
        return Ok(Verdict::not_needed(Check::SlowTests, NO_SLOW_TESTS));
    }
    if let Some(pull_request) = narrowed_by_event(ci, every) {
        let Some(reason) = needed_by_members(root, pull_request, &members)? else {
            return Ok(Verdict::not_needed(Check::SlowTests, NOT_NEEDED));
        };
        writeln!(out, "slow tests needed: {reason}").map_err(|source| Error::Io {
            path: root.to_path_buf(),
            source,
        })?;
    }
    cargo_cmds::run_cargo_check(root, Check::SlowTests, &cargo_cmds::slow_tests(&packages))
}

/// The packages of the members with slow tests, in member order: the `-p` selection the slow
/// tests are built with, locally, in CI and in `platforms` alike.
#[must_use]
pub fn slow_packages(members: &[Member]) -> Vec<&str> {
    members
        .iter()
        .filter(|member| member.has_slow_tests)
        .map(|member| member.package.as_str())
        .collect()
}

/// The pull request whose changes decide whether the slow tests run ([`needed_by`]), or `None`
/// when they run without asking: outside a pull request and with `every` (`--every`, which only
/// the release workflow sets). A run started by a label is narrowed like any other. Every uncertain
/// case adds the slow tests, none removes them.
#[must_use]
pub fn narrowed_by_event(ci: Option<&CiEvent>, every: bool) -> Option<&PullRequestEvent> {
    match ci {
        Some(CiEvent::PullRequest(pull_request)) if !every => Some(pull_request),
        _ => None,
    }
}

/// Why `pull_request` can change the outcome of a slow test, or `None` when it cannot. The first
/// of these decides, the cheap ones first:
///
/// 1. a file it changes since the merge base of its base and head commits is [`watched`] in the
///    workspace checked out at `root`: a member's folder, a file such a member includes by
///    literal path ([`watched_includes`]) or one of [`ALWAYS`];
/// 2. it changes neither `Cargo.lock` nor a `Cargo.toml` ([`build_input`]): nothing is left that
///    can;
/// 3. the root `Cargo.toml` changed outside [`manifest::IGNORED`] ([`manifest::counts`]);
/// 4. the build graph of a member with slow tests, every package cargo's resolved graph reaches
///    from it with the features the workspace build turns on in them ([`graph::read`]), differs
///    between the base commit and `root`, or cannot be read on one side.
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
    needed_by_members(root, pull_request, &members(root)?)
}

/// [`needed_by`] with the members of `root` already read.
///
/// # Errors
///
/// As [`needed_by`].
pub fn needed_by_members(
    root: &Path,
    pull_request: &PullRequestEvent,
    members: &[Member],
) -> Result<Option<String>> {
    let git = Git::new(root);
    let changed = changes::of_pull_request(&git, pull_request)?.paths;
    let dirs = watched_dirs(members);
    let files = watched_includes(members, &dirs);
    if let Some(path) = changed
        .iter()
        .find(|path| watched(path, &dirs) || files.contains(*path))
    {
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
    graphs_differ(root, &git, base, members)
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

/// The build graph of each member with slow tests at one side, `None` for a member that side does
/// not have ([`graph::read`]).
pub type Graphs = BTreeMap<String, Option<BTreeSet<Entry>>>;

/// What one side gives: its graphs, or the reason when cargo could not give them.
pub type Side = std::result::Result<Graphs, String>;

/// The first member with slow tests whose build graph at `root` is not the one at `base`, as a
/// reason ([`difference`]).
fn graphs_differ(root: &Path, git: &Git, base: &str, members: &[Member]) -> Result<Option<String>> {
    let packages = slow_packages(members);
    let head = read_side(root, &packages, HEAD)?;
    if let Err(reason) = &head {
        return Ok(Some(reason.clone()));
    }
    let base_dir = ["target", "xtask", "slow-tests", "base"]
        .iter()
        .fold(root.to_path_buf(), |dir, part| dir.join(part));
    // The work returns its own result inside, so an error of `in_worktree` itself is one of git
    // making or removing the work tree.
    let checked_out = in_worktree(git, &base_dir, base, |base_root| {
        Ok(read_side(base_root, &packages, BASE))
    });
    let base_graphs = match checked_out {
        Ok(read) => read?,
        Err(error) => return Ok(Some(checkout_failed(base, &error))),
    };
    Ok(difference(&packages, &head, &base_graphs))
}

/// The graphs of `packages` at `root`, the side `side` of the comparison. A cargo that runs and
/// fails, such as a lock that does not match the manifests, is a reason ([`failed`]); a cargo that
/// cannot be started is an error.
fn read_side(root: &Path, packages: &[&str], side: &str) -> Result<Side> {
    match graph::read(root, packages) {
        Ok(graphs) => Ok(Ok(graphs)),
        Err(error @ Error::Command { .. }) => Err(error),
        Err(error) => Ok(Err(failed(&error, side))),
    }
}

/// The reason when the base commit `base` cannot be checked out in a work tree, such as a lock git
/// left in `.git/worktrees` or a file something holds open: in doubt, the slow tests run.
fn checkout_failed(base: &str, error: &Error) -> String {
    format!("git could not check out the base commit {base} to compare with: {error}")
}

/// Why the build graphs of `packages` at the head and at the base differ, or `None` when they are
/// the same. The reason names the first member that differs and the first entry of it on one side
/// only.
#[must_use]
pub fn difference(packages: &[&str], head: &Side, base: &Side) -> Option<String> {
    let (heads, bases) = match (head, base) {
        (Err(reason), _) | (_, Err(reason)) => return Some(reason.clone()),
        (Ok(heads), Ok(bases)) => (heads, bases),
    };
    packages.iter().find_map(|package| {
        let head = heads.get(*package).cloned().flatten();
        let base = bases.get(*package).cloned().flatten();
        (head != base).then(|| {
            let what = first_change(package, head.as_ref(), base.as_ref());
            format!("the build graph of {package} changed: {what}")
        })
    })
}

/// The first entry on one side only, in order, and that side; a graph that one side lacks is
/// named as such.
fn first_change(
    package: &str,
    head: Option<&BTreeSet<Entry>>,
    base: Option<&BTreeSet<Entry>>,
) -> String {
    let (Some(head), Some(base)) = (head, base) else {
        let side = if head.is_some() { HEAD } else { BASE };
        return format!("{package} is only in the metadata of {side}");
    };
    let only_head = head.difference(base).next().map(|entry| (entry, HEAD));
    let only_base = base.difference(head).next().map(|entry| (entry, BASE));
    match (only_head, only_base) {
        (Some(first), Some(second)) => Some(first.min(second)),
        (first, second) => first.or(second),
    }
    .map_or_else(String::new, |(entry, side)| {
        format!("{entry} only at {side}")
    })
}

/// The two sides [`difference`] compares, as its reasons name them.
const HEAD: &str = "the head";
const BASE: &str = "the base commit";

/// The reason when cargo could not give the metadata at `side`.
fn failed(error: &Error, side: &str) -> String {
    format!("cargo metadata failed at {side}: {error}")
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

/// The files that the members of `dirs` (as [`watched_dirs`] gives them) include by literal path:
/// each one is watched as a file, wherever it lies.
#[must_use]
pub fn watched_includes(members: &[Member], dirs: &BTreeSet<String>) -> BTreeSet<String> {
    members
        .iter()
        .filter(|member| dirs.contains(&member.dir))
        .flat_map(|member| member.includes.iter().cloned())
        .collect()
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
pub(crate) fn inside(path: &str, dir: &str) -> bool {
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
            includes: Vec::new(),
            has_slow_tests,
        }
    }

    fn event(action: &str) -> CiEvent {
        CiEvent::PullRequest(PullRequestEvent {
            action: action.to_owned(),
            number: 1,
            title: "docs: a".to_owned(),
            body: None,
            base_sha: "base".to_owned(),
            head_sha: "head".to_owned(),
            head_ref: "docs/x".to_owned(),
            label: None,
        })
    }

    #[test]
    fn a_plain_pull_request_is_narrowed_by_its_changes() {
        for action in ["opened", "synchronize", "reopened"] {
            assert!(narrowed_by_event(Some(&event(action)), false).is_some());
        }
        assert!(narrowed_by_event(None, false).is_none());
    }

    // AC: CE-08R.6
    #[test]
    fn every_runs_the_slow_tests_on_a_docs_only_pull_request() {
        assert!(narrowed_by_event(Some(&event("synchronize")), true).is_none());
    }

    #[test]
    fn a_label_run_still_narrows_the_slow_tests() {
        assert!(narrowed_by_event(Some(&event("labeled")), false).is_some());
    }

    #[test]
    fn the_slow_packages_keep_only_members_with_slow_tests_in_member_order() {
        let members = [
            member("crates/b", &[], true),
            member("crates/a", &[], false),
            member("crates/c", &[], true),
        ];
        assert_eq!(slow_packages(&members), ["crates/b", "crates/c"]);
        assert_eq!(slow_packages(&members[1..2]), Vec::<&str>::new());
    }

    #[test]
    fn the_no_slow_tests_reason_is_one_line_of_single_spaced_text() {
        assert!(!NO_SLOW_TESTS.contains("  "), "{NO_SLOW_TESTS}");
        assert!(!NO_SLOW_TESTS.contains('\n'));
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

    fn entry(name: &str, version: &str, features: &[&str]) -> Entry {
        Entry {
            name: name.to_owned(),
            version: version.to_owned(),
            source: "registry+https://example.org/index".to_owned(),
            features: features
                .iter()
                .map(|feature| (*feature).to_owned())
                .collect(),
        }
    }

    /// A side that cargo read, with the graph of each package.
    fn read(graphs: &[(&str, Option<&[Entry]>)]) -> Graphs {
        graphs
            .iter()
            .map(|(package, entries)| {
                let set = entries.map(|entries| entries.iter().cloned().collect());
                ((*package).to_owned(), set)
            })
            .collect()
    }

    #[test]
    fn the_first_member_whose_graph_differs_is_the_reason() {
        let packages = ["maps", "golden"];
        let a = [entry("a", "1.0.0", &[])];
        let head: Side = Ok(read(&[
            ("maps", Some(&a)),
            ("golden", Some(&[entry("b", "1.0.0", &["big"])])),
        ]));
        assert_eq!(difference(&packages, &head, &head.clone()), None);
        let base: Side = Ok(read(&[
            ("maps", Some(&a)),
            ("golden", Some(&[entry("b", "1.0.0", &[])])),
        ]));
        assert_eq!(
            difference(&packages, &head, &base).as_deref(),
            Some(
                "the build graph of golden changed: b v1.0.0 (registry+https://example.org/index) \
                 only at the base commit"
            )
        );
    }

    #[test]
    fn a_member_one_side_lacks_is_a_change_and_both_lacking_is_none() {
        let packages = ["maps"];
        let found: Side = Ok(read(&[("maps", Some(&[entry("a", "1.0.0", &[])]))]));
        let missing: Side = Ok(read(&[("maps", None)]));
        assert_eq!(
            difference(&packages, &found, &missing).as_deref(),
            Some("the build graph of maps changed: maps is only in the metadata of the head")
        );
        assert_eq!(difference(&packages, &missing, &missing.clone()), None);
    }

    #[test]
    fn a_graph_that_fails_on_either_side_is_the_reason() {
        let packages = ["maps"];
        let found: Side = Ok(read(&[("maps", Some(&[entry("a", "1.0.0", &[])]))]));
        let error = Error::Missing {
            what: "the metadata".to_owned(),
        };
        let at_base: Side = Err(failed(&error, BASE));
        let at_head: Side = Err(failed(&error, HEAD));
        assert_eq!(
            difference(&packages, &found, &at_base).as_deref(),
            Some("cargo metadata failed at the base commit: missing the metadata")
        );
        assert_eq!(
            difference(&packages, &at_head, &found).as_deref(),
            Some("cargo metadata failed at the head: missing the metadata")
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
