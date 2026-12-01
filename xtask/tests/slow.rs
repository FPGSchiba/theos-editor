//! The split of the tests into `test` and `slow-tests`: the nextest profiles that make it, and
//! what `slow-tests` reads from git and cargo to decide whether the slow tests run on a pull
//! request, over temporary repositories made with the `git` command line.
//!
//! No test here has a name segment that starts with `slow_`: the profiles would take it for a
//! slow test and leave it out of `test`.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use xtask::checks::slow::{self, Member};
use xtask::ci::PullRequestEvent;

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

/// The nextest filter of the slow tests: a segment of the test's name starts with `slow_`.
const SLOW: &str = "test(/(^|::)slow_/)";

fn root() -> TestResult<PathBuf> {
    Ok(PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or("xtask has no parent folder")?
        .to_path_buf())
}

/// The default filter of each profile of `gate/nextest.toml`, in the order of `profiles`.
fn filters(profiles: &[&str]) -> TestResult<Vec<Option<String>>> {
    let text = fs::read_to_string(root()?.join("gate").join("nextest.toml"))?;
    let config: toml::Table = text.parse()?;
    let all = config
        .get("profile")
        .and_then(toml::Value::as_table)
        .ok_or("gate/nextest.toml has no profiles")?;
    profiles
        .iter()
        .map(|profile| {
            let table = all
                .get(*profile)
                .and_then(toml::Value::as_table)
                .ok_or_else(|| format!("gate/nextest.toml has no profile {profile}"))?;
            Ok(table
                .get("default-filter")
                .and_then(toml::Value::as_str)
                .map(str::to_owned))
        })
        .collect()
}

// AC: CE-08.1
#[test]
fn every_test_runs_in_exactly_one_of_test_and_slow_tests() -> TestResult {
    // `default` is the `test` check locally and the coverage run, `ci` the `test` check in CI,
    // `slow` the `slow-tests` check everywhere. One filter and its negation: no test is in both,
    // and none is in neither.
    let not_slow = format!("not {SLOW}");
    assert_eq!(
        filters(&["default", "ci", "slow"])?,
        [
            Some(not_slow.clone()),
            Some(not_slow),
            Some(SLOW.to_owned())
        ]
    );
    Ok(())
}

/// A repository on branch `main` with a small workspace, with a helper for each thing the tests
/// do to it.
struct Repo {
    dir: tempfile::TempDir,
}

impl Repo {
    /// The workspace has five members under `crates/`, listed one by one: `maps` has a slow test
    /// and depends on `format`; `cli` depends on `maps`; `vcs` and `extra` stand alone. Plus a
    /// document outside them. The dependencies are shared in `[workspace.dependencies]` and the
    /// lock file is committed.
    fn new() -> TestResult<Self> {
        let repo = Self {
            dir: tempfile::tempdir()?,
        };
        repo.git(&["init", "-q", "-b", "main"])?;
        repo.write(
            "Cargo.toml",
            "[workspace]\nresolver = \"3\"\nmembers = [\"crates/maps\", \"crates/format\", \
             \"crates/cli\", \"crates/vcs\", \"crates/extra\", \"xtask\"]\n\n\
             [workspace.dependencies]\n\
             maps = { path = \"crates/maps\" }\n\
             format = { path = \"crates/format\" }\n",
        )?;
        repo.member("maps", &["format"])?;
        repo.write(
            "crates/maps/tests/runs.rs",
            "//! Map-scale runs.\n\n#[test]\nfn slow_full_run() {}\n",
        )?;
        repo.member("format", &[])?;
        repo.member("cli", &["maps"])?;
        repo.member("vcs", &[])?;
        repo.member("extra", &[])?;
        // The gate's own crate holds the marker as text, as the real `xtask` does.
        repo.write(
            "xtask/Cargo.toml",
            "[package]\nname = \"xtask\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        )?;
        repo.write(
            "xtask/src/lib.rs",
            "//! The gate.\npub const MARKER: &str = \"slow_\";\n",
        )?;
        repo.write("docs/notes.md", "# Notes\n")?;
        repo.lock()?;
        repo.commit("the workspace")?;
        Ok(repo)
    }

    fn path(&self) -> &Path {
        self.dir.path()
    }

    /// Line endings are left as written and every call carries an identity, because CI runners
    /// have none.
    fn git(&self, args: &[&str]) -> TestResult<String> {
        let output = Command::new("git")
            .arg("-C")
            .arg(self.path())
            .args([
                "-c",
                "core.autocrlf=false",
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .output()?;
        if !output.status.success() {
            return Err(format!(
                "git {args:?} failed: {}",
                String::from_utf8_lossy(&output.stderr)
            )
            .into());
        }
        Ok(String::from_utf8(output.stdout)?.trim_end().to_owned())
    }

    fn write(&self, path: &str, text: &str) -> TestResult {
        let path = self.path().join(path);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, text)?;
        Ok(())
    }

    /// A library member `crates/<name>` with path dependencies on the members `depends_on`.
    fn member(&self, name: &str, depends_on: &[&str]) -> TestResult {
        let dependencies: Vec<String> = depends_on
            .iter()
            .map(|dependency| format!("{dependency}.workspace = true"))
            .collect();
        self.write(
            &format!("crates/{name}/Cargo.toml"),
            &format!(
                "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n\
                 [dependencies]\n{}\n",
                dependencies.join("\n")
            ),
        )?;
        self.write(&format!("crates/{name}/src/lib.rs"), "//! A member.\n")
    }

    /// Writes `Cargo.lock` for the workspace as it is, offline: the workspace has no registry
    /// dependencies.
    fn lock(&self) -> TestResult {
        let status = Command::new("cargo")
            .args(["generate-lockfile", "--offline"])
            .current_dir(self.path())
            .status()?;
        if !status.success() {
            return Err("cargo generate-lockfile failed".into());
        }
        Ok(())
    }

    /// The work trees git knows, the main one included.
    fn worktrees(&self) -> TestResult<usize> {
        Ok(self.git(&["worktree", "list"])?.lines().count())
    }

    /// Replaces `from` by `to` in the file `path`.
    fn replace(&self, path: &str, from: &str, to: &str) -> TestResult {
        let text = fs::read_to_string(self.path().join(path))?;
        if !text.contains(from) {
            return Err(format!("{path} has no {from:?}").into());
        }
        self.write(path, &text.replacen(from, to, 1))
    }

    /// A pull request from a new branch off `main` whose change `edit` makes, checked out as CI
    /// has it.
    fn pull_request_with(
        &self,
        branch: &str,
        edit: impl FnOnce(&Self) -> TestResult,
    ) -> TestResult<PullRequestEvent> {
        self.git(&["switch", "-q", "-c", branch, "main"])?;
        edit(self)?;
        let head_sha = self.commit("the change")?;
        Ok(event(&self.git(&["rev-parse", "main"])?, &head_sha, branch))
    }

    /// Commits everything in the work tree and returns the new commit.
    fn commit(&self, message: &str) -> TestResult<String> {
        self.git(&["add", "-A"])?;
        self.git(&["commit", "-q", "--allow-empty", "-m", message])?;
        self.git(&["rev-parse", "HEAD"])
    }

    /// A pull request from a new branch off `main` that writes `path`, checked out as CI has it.
    /// The text is a comment, in Rust for a `.rs` file (a file that does not parse counts as having
    /// slow tests) and in TOML otherwise; nothing compiles the Rust files.
    fn pull_request(&self, branch: &str, path: &str) -> TestResult<PullRequestEvent> {
        let text = if Path::new(path).extension().is_some_and(|ext| ext == "rs") {
            "// changed\n"
        } else {
            "# changed\n"
        };
        self.pull_request_with(branch, |repo| repo.write(path, text))
    }
}

fn event(base_sha: &str, head_sha: &str, branch: &str) -> PullRequestEvent {
    PullRequestEvent {
        action: "synchronize".to_owned(),
        number: 1,
        title: "ci(gate): a change (gate)".to_owned(),
        body: None,
        base_sha: base_sha.to_owned(),
        head_sha: head_sha.to_owned(),
        head_ref: branch.to_owned(),
        label: None,
    }
}

#[test]
fn members_are_read_from_cargo_and_their_sources() -> TestResult {
    let repo = Repo::new()?;
    let mut members = slow::members(repo.path())?;
    members.sort_by(|a, b| a.dir.cmp(&b.dir));
    let member = |dir: &str, depends_on: &[&str], has_slow_tests| Member {
        dir: dir.to_owned(),
        package: dir.rsplit('/').next().unwrap_or(dir).to_owned(),
        depends_on: depends_on.iter().map(|dep| (*dep).to_owned()).collect(),
        includes: Vec::new(),
        has_slow_tests,
    };
    assert_eq!(
        members,
        [
            member("crates/cli", &["crates/maps"], false),
            member("crates/extra", &[], false),
            member("crates/format", &[], false),
            member("crates/maps", &["crates/format"], true),
            member("crates/vcs", &[], false),
            member("xtask", &[], false),
        ]
    );
    Ok(())
}

#[test]
fn a_pull_request_needs_the_slow_tests_when_it_can_change_them() -> TestResult {
    let repo = Repo::new()?;
    for (branch, path, needed) in [
        ("maps", "crates/maps/src/lib.rs", true),
        (
            "maps-fixture",
            "crates/maps/tests/fixtures/recipe.toml",
            true,
        ),
        ("format", "crates/format/src/lib.rs", true),
        ("config", ".config/nextest.toml", true),
        ("gate-nextest", "gate/nextest.toml", true),
        ("toolchain", "rust-toolchain.toml", true),
        // The gate does not change what a slow test does.
        ("gate-tools", "gate/tools.toml", false),
        ("xtask", "xtask/src/x.rs", false),
        ("xtask-marker", "xtask/src/lib.rs", false),
        ("workflow", ".github/workflows/ci.yml", false),
        ("cli", "crates/cli/src/lib.rs", false),
        ("vcs", "crates/vcs/src/lib.rs", false),
        ("docs", "docs/notes.md", false),
        // The pull request replaces the last slow test, so it leaves none to run.
        ("maps-last", "crates/maps/tests/runs.rs", false),
    ] {
        let pull_request = repo.pull_request(branch, path)?;
        assert_eq!(
            slow::needed_by(repo.path(), &pull_request)?.is_some(),
            needed,
            "a pull request that changes {path}"
        );
        assert_eq!(repo.worktrees()?, 1, "{path}");
    }
    Ok(())
}

#[test]
fn only_the_changes_since_the_merge_base_count() -> TestResult {
    let repo = Repo::new()?;
    let pull_request = repo.pull_request("docs", "docs/notes.md")?;
    // `main` moves on with a change to `maps` after the branch left it: that change is not the
    // pull request's.
    repo.git(&["switch", "-q", "main"])?;
    repo.write("crates/maps/src/lib.rs", "//! Moved on.\n")?;
    let base_sha = repo.commit("main moves on")?;
    repo.git(&["switch", "-q", "docs"])?;
    let pull_request = event(&base_sha, &pull_request.head_sha, "docs");
    assert_eq!(slow::needed_by(repo.path(), &pull_request)?, None);
    Ok(())
}

#[test]
fn a_pull_request_without_its_head_commit_cannot_be_decided() -> TestResult {
    let repo = Repo::new()?;
    let base_sha = repo.git(&["rev-parse", "main"])?;
    let missing = "0123456789abcdef0123456789abcdef01234567";
    let result = slow::needed_by(repo.path(), &event(&base_sha, missing, "gone"));
    assert!(result.is_err(), "{result:?}");
    Ok(())
}

#[test]
fn members_of_this_workspace_with_slow_tests() -> TestResult {
    let root = root()?;
    let with_slow_tests: Vec<String> = slow::members(&root)?
        .into_iter()
        .filter(|member| member.has_slow_tests)
        .map(|member| member.dir)
        .collect();
    assert_eq!(with_slow_tests, ["crates/theos-maps"]);
    Ok(())
}

#[test]
fn the_fonts_theos_maps_embeds_are_watched() -> TestResult {
    let members = slow::members(&root()?)?;
    let dirs = slow::watched_dirs(&members);
    let files = slow::watched_includes(&members, &dirs);
    assert!(
        files
            .iter()
            .any(|file| file.starts_with("design/theos-ui/fonts/")),
        "{files:?}"
    );
    Ok(())
}

#[test]
fn a_file_a_member_with_slow_tests_includes_from_outside_needs_them() -> TestResult {
    let repo = Repo::new()?;
    repo.on_main(|repo| {
        repo.write(
            "assets/font.bin",
            "1
",
        )?;
        repo.write(
            "crates/maps/src/lib.rs",
            "//! A member.
const F: &[u8] = include_bytes!(\"../../../assets/font.bin\");
",
        )
    })?;
    let unrelated = repo.pull_request("other-asset", "assets/other.bin")?;
    assert_eq!(reason(&repo, &unrelated)?, None);
    let pull_request = repo.pull_request("font", "assets/font.bin")?;
    let reason = reason(&repo, &pull_request)?.ok_or("the slow tests are not needed")?;
    assert!(reason.contains("assets/font.bin"), "{reason}");
    Ok(())
}

/// The reason, when the pull request needs the slow tests.
fn reason(repo: &Repo, pull_request: &PullRequestEvent) -> TestResult<Option<String>> {
    let reason = slow::needed_by(repo.path(), pull_request)?;
    assert_eq!(repo.worktrees()?, 1, "no work tree is left behind");
    Ok(reason)
}

#[test]
fn a_new_member_in_the_manifest_does_not_need_the_slow_tests() -> TestResult {
    let repo = Repo::new()?;
    let pull_request = repo.pull_request_with("other", |repo| {
        repo.replace("Cargo.toml", "\"xtask\"]", "\"crates/other\", \"xtask\"]")?;
        repo.member("other", &[])?;
        repo.lock()
    })?;
    assert_eq!(reason(&repo, &pull_request)?, None);
    Ok(())
}

#[test]
fn a_lock_file_change_with_the_same_graph_does_not_need_the_slow_tests() -> TestResult {
    let repo = Repo::new()?;
    let pull_request = repo.pull_request_with("lock", |repo| {
        let lock = fs::read_to_string(repo.path().join("Cargo.lock"))?;
        repo.write("Cargo.lock", &format!("# a comment\n{lock}"))
    })?;
    assert_eq!(reason(&repo, &pull_request)?, None);
    Ok(())
}

#[test]
fn a_dependency_of_a_member_with_slow_tests_needs_them() -> TestResult {
    let repo = Repo::new()?;
    // `maps` reads its dependency `format` from the workspace table; the pull request points the
    // table at `extra`, so the manifest changes only where it does not count.
    let pull_request = repo.pull_request_with("dependency", |repo| {
        repo.replace(
            "Cargo.toml",
            "format = { path = \"crates/format\" }",
            "format = { path = \"crates/extra\", package = \"extra\" }",
        )?;
        repo.lock()
    })?;
    let reason = reason(&repo, &pull_request)?.ok_or("the slow tests are not needed")?;
    assert!(
        reason.contains("the build graph of maps changed"),
        "{reason}"
    );
    Ok(())
}

#[test]
fn a_profile_change_needs_them() -> TestResult {
    let repo = Repo::new()?;
    let pull_request = repo.pull_request_with("profile", |repo| {
        repo.replace(
            "Cargo.toml",
            "[workspace]",
            "[profile.test]\nopt-level = 1\n\n[workspace]",
        )
    })?;
    let reason = reason(&repo, &pull_request)?.ok_or("the slow tests are not needed")?;
    assert!(reason.contains("Cargo.toml"), "{reason}");
    Ok(())
}

#[test]
fn a_member_with_slow_tests_new_at_the_head_needs_them() -> TestResult {
    let repo = Repo::new()?;
    let pull_request = repo.pull_request_with("fresh", |repo| {
        repo.replace("Cargo.toml", "\"xtask\"]", "\"crates/fresh\", \"xtask\"]")?;
        repo.member("fresh", &[])?;
        repo.write(
            "crates/fresh/tests/runs.rs",
            "#[test]\nfn slow_new_run() {}\n",
        )?;
        repo.lock()
    })?;
    let reason = reason(&repo, &pull_request)?.ok_or("the slow tests are not needed")?;
    assert!(reason.starts_with("crates/fresh/"), "{reason}");
    Ok(())
}

#[test]
fn a_graph_that_cannot_be_read_needs_the_slow_tests() -> TestResult {
    let repo = Repo::new()?;
    // The lock file no longer matches the manifest, so `cargo metadata --locked` fails at the head.
    let pull_request = repo.pull_request_with("stale-lock", |repo| {
        repo.replace("Cargo.toml", "\"xtask\"]", "\"crates/other\", \"xtask\"]")?;
        repo.member("other", &[])
    })?;
    let reason = reason(&repo, &pull_request)?.ok_or("the slow tests are not needed")?;
    assert!(
        reason.starts_with("cargo metadata failed at the head"),
        "{reason}"
    );
    Ok(())
}

impl Repo {
    /// Commits on `main` a change `edit` makes, and returns the new tip.
    fn on_main(&self, edit: impl FnOnce(&Self) -> TestResult) -> TestResult<String> {
        self.git(&["switch", "-q", "main"])?;
        edit(self)?;
        self.commit("main moves on")
    }

    /// `format` gets a feature `big`, and `extra`, a member without slow tests, depends on it as
    /// `maps` does.
    fn share_format(&self) -> TestResult {
        self.replace(
            "crates/format/Cargo.toml",
            "[dependencies]",
            "[features]\nbig = []\n\n[dependencies]",
        )?;
        self.member("extra", &["format"])?;
        self.lock()
    }
}

/// The manifest of `extra` with the feature `big` of `format` turned on.
fn enable_big(repo: &Repo) -> TestResult {
    repo.replace(
        "crates/extra/Cargo.toml",
        "format.workspace = true",
        "format = { workspace = true, features = [\"big\"] }",
    )
}

#[test]
fn a_feature_another_member_turns_on_in_a_shared_dependency_needs_them() -> TestResult {
    let repo = Repo::new()?;
    repo.on_main(Repo::share_format)?;
    // Only the manifest of `extra` changes, and not the lock: features are not in it. The slow
    // tests are built with the whole workspace, so `format` is built with `big` for them too.
    let pull_request = repo.pull_request_with("big", enable_big)?;
    let reason = reason(&repo, &pull_request)?.ok_or("the slow tests are not needed")?;
    assert!(
        reason.contains("the build graph of maps changed"),
        "{reason}"
    );
    Ok(())
}

#[test]
fn what_the_base_branch_changed_since_the_branch_left_it_does_not_count() -> TestResult {
    let repo = Repo::new()?;
    repo.on_main(Repo::share_format)?;
    let pull_request = repo.pull_request_with("lock", |repo| {
        let lock = fs::read_to_string(repo.path().join("Cargo.lock"))?;
        repo.write("Cargo.lock", &format!("# a comment\n{lock}"))
    })?;
    // `main` turns the feature on after the branch left it; CI checks out the pull request merged
    // into that tip, so the feature is on at both sides.
    let base_sha = repo.on_main(enable_big)?;
    repo.git(&["switch", "-q", "-c", "merged", "main"])?;
    repo.git(&["merge", "-q", "--no-ff", "-m", "merge", "lock"])?;
    let merged = event(&base_sha, &pull_request.head_sha, "lock");
    assert_eq!(reason(&repo, &merged)?, None);
    // Compared with where the branch left `main`, the change of `main` would count.
    assert!(reason(&repo, &pull_request)?.is_some());
    Ok(())
}

#[test]
fn a_graph_that_cannot_be_read_at_the_base_needs_the_slow_tests() -> TestResult {
    let repo = Repo::new()?;
    // `main` adds a member without updating the lock, so `cargo metadata --locked` fails there; the
    // pull request only updates the lock.
    repo.on_main(|repo| {
        repo.replace("Cargo.toml", "\"xtask\"]", "\"crates/other\", \"xtask\"]")?;
        repo.member("other", &[])
    })?;
    let pull_request = repo.pull_request_with("fix-lock", Repo::lock)?;
    let reason = reason(&repo, &pull_request)?.ok_or("the slow tests are not needed")?;
    assert!(
        reason.starts_with("cargo metadata failed at the base commit"),
        "{reason}"
    );
    Ok(())
}

#[test]
fn a_base_commit_that_cannot_be_checked_out_needs_the_slow_tests() -> TestResult {
    let repo = Repo::new()?;
    let pull_request = repo.pull_request_with("lock", |repo| {
        let lock = fs::read_to_string(repo.path().join("Cargo.lock"))?;
        repo.write("Cargo.lock", &format!("# a comment\n{lock}"))
    })?;
    // A file where the folder of the work tree has to go: git cannot make it.
    repo.write("target/xtask/slow-tests", "in the way\n")?;
    let reason = reason(&repo, &pull_request)?.ok_or("the slow tests are not needed")?;
    assert!(
        reason.contains("could not check out the base commit"),
        "{reason}"
    );
    Ok(())
}

impl Repo {
    /// `vendor/helper`, a path package outside the workspace, becomes an optional dependency of
    /// `format` behind its feature `big`, and `extra`, a member without slow tests, turns `big`
    /// on: the workspace build links `helper` into the slow tests, `maps` alone would not.
    fn share_vendored_helper(&self) -> TestResult {
        self.replace(
            "Cargo.toml",
            "[workspace]\n",
            "[workspace]\nexclude = [\"vendor/helper\"]\n",
        )?;
        self.write(
            "vendor/helper/Cargo.toml",
            "[package]\nname = \"helper\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        )?;
        self.write("vendor/helper/src/lib.rs", "//! A vendored helper.\n")?;
        self.replace(
            "crates/format/Cargo.toml",
            "[dependencies]\n",
            "[features]\nbig = [\"dep:helper\"]\n\n[dependencies]\n\
             helper = { path = \"../../vendor/helper\", optional = true }\n",
        )?;
        self.member("extra", &["format"])?;
        enable_big(self)?;
        self.lock()
    }
}

#[test]
fn an_optional_dependency_another_member_turns_on_needs_them() -> TestResult {
    let repo = Repo::new()?;
    repo.on_main(Repo::share_vendored_helper)?;
    // Only the version of `helper` moves, in its own manifest and the lock; `maps` alone does not
    // turn `big` on, so only the graph of the whole workspace reaches `helper`.
    let pull_request = repo.pull_request_with("helper", |repo| {
        repo.replace(
            "vendor/helper/Cargo.toml",
            "version = \"0.1.0\"",
            "version = \"0.1.1\"",
        )?;
        repo.lock()
    })?;
    let reason = reason(&repo, &pull_request)?.ok_or("the slow tests are not needed")?;
    assert!(
        reason.contains("the build graph of maps changed") && reason.contains("helper"),
        "{reason}"
    );
    Ok(())
}

// AC: CE-08S.2
#[test]
fn the_heavy_group_runs_one_test_at_a_time_and_takes_every_thread() -> TestResult {
    let text = fs::read_to_string(root()?.join("gate").join("nextest.toml"))?;
    let config: toml::Table = text.parse()?;
    let max_threads = config
        .get("test-groups")
        .and_then(toml::Value::as_table)
        .and_then(|groups| groups.get("slow-heavy"))
        .and_then(toml::Value::as_table)
        .and_then(|group| group.get("max-threads"))
        .and_then(toml::Value::as_integer);
    assert_eq!(max_threads, Some(1), "slow-heavy runs one test at a time");

    let overrides = config
        .get("profile")
        .and_then(toml::Value::as_table)
        .and_then(|profiles| profiles.get("slow"))
        .and_then(toml::Value::as_table)
        .and_then(|slow| slow.get("overrides"))
        .and_then(toml::Value::as_array)
        .ok_or("profile slow has no overrides")?;
    let heavy: Vec<&toml::Table> = overrides
        .iter()
        .filter_map(toml::Value::as_table)
        .filter(|entry| entry.get("test-group").and_then(toml::Value::as_str) == Some("slow-heavy"))
        .collect();
    assert_eq!(heavy.len(), 1, "exactly one override fills slow-heavy");
    assert_eq!(
        heavy[0]
            .get("threads-required")
            .and_then(toml::Value::as_str),
        Some("num-test-threads")
    );
    Ok(())
}
