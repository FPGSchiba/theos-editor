//! The input hash of the slow tests (spec §5.5): every input that can change a slow test's
//! outcome changes it, and nothing else does, over temporary repositories made with the `git`
//! command line.
//!
//! No test here has a name segment that starts with `slow_`: the profiles would take it for a
//! slow test and leave it out of `test`.

mod support;

use std::fs;
use std::path::PathBuf;

use support::{Repo, TestResult, enable_big};
use xtask::checks::slow;
use xtask::checks::slow::hash::{Runner, input_hash, input_lines};

/// The runner of most tests.
fn linux() -> Runner {
    Runner {
        os: "Linux".to_owned(),
        arch: "X64".to_owned(),
    }
}

/// The real `rust-toolchain.toml`, so cargo in the temporary repository runs the same toolchain.
fn toolchain() -> TestResult<String> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let root = root.parent().ok_or("xtask has no parent folder")?;
    Ok(fs::read_to_string(root.join("rust-toolchain.toml"))?)
}

/// The workspace of [`Repo::new`] with the files the hash reads beyond the members: the tool
/// pins, a CI workflow, the toolchain and a `[workspace.package]` table.
fn workspace() -> TestResult<Repo> {
    let repo = Repo::new()?;
    repo.write(
        "gate/tools.toml",
        "[tools]\ncargo-nextest = \"0.9.150\"\ncargo-deny = \"0.20.2\"\n\
         cargo-llvm-cov = \"0.9.1\"\n",
    )?;
    repo.write(".github/workflows/ci.yml", "name: ci\n")?;
    repo.write("rust-toolchain.toml", &toolchain()?)?;
    repo.replace(
        "Cargo.toml",
        "[workspace.dependencies]",
        "[workspace.package]\nversion = \"0.1.0\"\n\n[workspace.dependencies]",
    )?;
    repo.commit("the inputs")?;
    Ok(repo)
}

/// The hash of `repo` as it is committed, on `runner`.
fn hash_on(repo: &Repo, runner: &Runner) -> TestResult<String> {
    Ok(input_hash(
        repo.path(),
        &slow::members(repo.path())?,
        runner,
    )?)
}

/// The hash before and after one commit of the change `edit` makes.
fn around(repo: &Repo, edit: impl FnOnce(&Repo) -> TestResult) -> TestResult<(String, String)> {
    let before = hash_on(repo, &linux())?;
    edit(repo)?;
    repo.commit("the change")?;
    Ok((before, hash_on(repo, &linux())?))
}

/// Whether one commit that writes `text` at the end of `path` changes the hash.
fn appending_changes(repo: &Repo, path: &str, text: &str) -> TestResult<bool> {
    let (before, after) = around(repo, |repo| {
        let old = fs::read_to_string(repo.path().join(path)).unwrap_or_default();
        repo.write(path, &format!("{old}{text}"))
    })?;
    Ok(before != after)
}

// AC: CE-08S.4
#[test]
fn the_lines_name_every_input() -> TestResult {
    let repo = workspace()?;
    let lines = input_lines(repo.path(), &slow::members(repo.path())?, &linux())?;
    let mut sorted = lines.clone();
    sorted.sort();
    assert_eq!(lines, sorted, "the lines are sorted");
    let has = |prefix: &str| lines.iter().any(|line| line.starts_with(prefix));
    for prefix in [
        "version 1",
        "blob crates/maps/src/lib.rs ",
        "blob crates/maps/tests/runs.rs ",
        "blob crates/format/Cargo.toml ",
        "blob rust-toolchain.toml ",
        "blob .github/workflows/ci.yml ",
        "manifest [workspace]",
        "graph maps maps v0.1.0 (crates/maps)",
        "graph maps format v0.1.0 (crates/format)",
        "tool cargo-nextest 0.9.150",
        "runner Linux X64",
    ] {
        assert!(has(prefix), "no line starts with {prefix:?}: {lines:#?}");
    }
    for prefix in [
        "blob crates/vcs/",
        "blob crates/cli/",
        "blob docs/",
        "blob xtask/",
    ] {
        assert!(!has(prefix), "a line starts with {prefix:?}: {lines:#?}");
    }
    Ok(())
}

// AC: CE-08S.4
#[test]
fn a_watched_file_changes_the_hash() -> TestResult {
    let repo = workspace()?;
    assert!(appending_changes(
        &repo,
        "crates/maps/src/lib.rs",
        "// changed\n"
    )?);
    assert!(appending_changes(
        &repo,
        "crates/format/src/lib.rs",
        "// changed\n"
    )?);
    Ok(())
}

// AC: CE-08S.4
#[test]
fn a_fixture_of_a_member_with_slow_tests_changes_the_hash() -> TestResult {
    let repo = workspace()?;
    assert!(appending_changes(
        &repo,
        "crates/maps/tests/fixtures/recipe.toml",
        "# changed\n"
    )?);
    Ok(())
}

// AC: CE-08S.4
#[test]
fn an_unwatched_file_keeps_the_hash() -> TestResult {
    let repo = workspace()?;
    for path in ["docs/x.md", "xtask/src/lib.rs", "crates/vcs/src/lib.rs"] {
        assert!(!appending_changes(&repo, path, "// changed\n")?, "{path}");
    }
    Ok(())
}

// AC: CE-08S.4
#[test]
fn a_counted_manifest_change_changes_the_hash_and_an_ignored_one_does_not() -> TestResult {
    let repo = workspace()?;
    let (before, after) = around(&repo, |repo| {
        repo.replace("Cargo.toml", "version = \"0.1.0\"", "version = \"0.2.0\"")
    })?;
    assert_eq!(before, after, "workspace.package.version is ignored");
    let (before, after) = around(&repo, |repo| {
        repo.replace(
            "Cargo.toml",
            "[workspace]",
            "[profile.dev]\nopt-level = 1\n\n[workspace]",
        )
    })?;
    assert_ne!(before, after, "a profile counts");
    Ok(())
}

// AC: CE-08S.4
#[test]
fn a_dependency_change_in_the_build_graph_changes_the_hash() -> TestResult {
    let repo = workspace()?;
    repo.share_format()?;
    repo.commit("extra shares format")?;
    // Only the manifest of `extra`, a member without slow tests, changes; the workspace build
    // turns `big` on in `format` for `maps` too.
    let (before, after) = around(&repo, enable_big)?;
    assert_ne!(before, after);
    Ok(())
}

// AC: CE-08S.4
#[test]
fn the_nextest_pin_a_ci_file_and_the_toolchain_change_the_hash() -> TestResult {
    let repo = workspace()?;
    let (before, after) = around(&repo, |repo| {
        repo.replace("gate/tools.toml", "\"0.9.150\"", "\"0.9.151\"")
    })?;
    assert_ne!(before, after, "the nextest pin");
    assert!(
        appending_changes(&repo, ".github/workflows/ci.yml", "# changed\n")?,
        "the CI workflow"
    );
    assert!(
        appending_changes(&repo, ".github/actions/setup/action.yml", "# changed\n")?,
        "the setup action"
    );
    assert!(
        appending_changes(&repo, "rust-toolchain.toml", "# changed\n")?,
        "the toolchain"
    );
    Ok(())
}

// AC: CE-08S.4
#[test]
fn the_runner_changes_the_hash() -> TestResult {
    let repo = workspace()?;
    let linux = hash_on(&repo, &linux())?;
    let runner = |os: &str, arch: &str| Runner {
        os: os.to_owned(),
        arch: arch.to_owned(),
    };
    assert_eq!(linux, hash_on(&repo, &runner("Linux", "X64"))?);
    assert_ne!(linux, hash_on(&repo, &runner("Windows", "X64"))?);
    assert_ne!(linux, hash_on(&repo, &runner("Linux", "ARM64"))?);
    Ok(())
}
