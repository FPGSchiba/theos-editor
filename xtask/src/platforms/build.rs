//! `platforms build`: builds the tests of the platform once into nextest archives, lists them,
//! runs the doc tests on that build, writes the plan (the expected tests, the shard matrix and
//! the outcome of the doc tests) and copies its own binary for the shards. Cargo and nextest do
//! the work ([`crate::process`]); the matrix and the plan are the ones of [`crate::shards`].
//!
//! The scope of the run ([`crate::scope::for_run`]) decides what is built: the whole workspace
//! (the suites [`TESTS`], [`ENGINE`] and, when needed, [`SLOW`]) or, for a change to gate
//! documents, the gate package alone; a scope that runs no tests builds nothing.
//!
//! The doc tests ([`super::doc_tests`]) run right after the tests archive, with its selection and
//! no features, so cargo builds nothing again and only rustdoc compiles them. A failing doc test
//! is recorded in the plan, not a failure of the build: the shards still run, and the verdict
//! judges the doc tests with `test`.

use std::io::Write;
use std::path::Path;

use super::doc_tests;
use crate::checks::cargo_cmds::{GATE_PACKAGE, Packages};
use crate::checks::slow::{
    self, Member, NO_SLOW_TESTS, NOT_NEEDED, members, needed_by_members, slow_packages,
};
use crate::ci::{CiEvent, PullRequestEvent};
use crate::github_output::append_output;
use crate::process::{CargoCommand, capture_cargo_showing_stderr, run_cargo};
use crate::scope::{self, Scope};
use crate::shards::commands::{archive, list_built};
use crate::shards::list::{TestId, listed};
use crate::shards::matrix::{SuiteRun, matrix};
use crate::shards::plan::{self, Plan};
use crate::shards::{ENGINE, SLICES, SLOW, TESTS};
use crate::verdict::Check;
use crate::{Error, Result};

/// The folder of the archives, the plan and the binary, relative to the workspace root.
pub const DIR: &str = "target/platform";
/// The archive with the tests and the slow tests of the workspace.
pub const TESTS_ARCHIVE: &str = "target/platform/tests.tar.zst";
/// The archive with the tests of `theos-editor` built with the feature `engine`.
pub const ENGINE_ARCHIVE: &str = "target/platform/engine.tar.zst";
/// The plan the verdict reads.
pub const EXPECTED: &str = "target/platform/expected.json";
/// The nextest profile of the tests and the engine tests.
pub const CI_PROFILE: &str = "ci";
/// The nextest profile of the slow tests.
pub const SLOW_PROFILE: &str = "slow";
/// The nextest filter that keeps the engine archive to the crate that has engine code.
pub const ENGINE_FILTER: &str = "package(theos-editor)";

/// Whether the slow tests are part of the run.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum SlowNeed {
    /// They run.
    Needed,
    /// They do not, for this reason.
    NotNeeded(String),
}

/// The tests each archive lists, and the outcome of the doc tests run on the build.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Listed {
    /// The ordinary tests (`tests.tar.zst`, profile `ci`).
    pub tests: Vec<TestId>,
    /// The tests of the engine archive (profile `ci`).
    pub engine: Vec<TestId>,
    /// The slow tests (`tests.tar.zst`, profile `slow`).
    pub slow: Vec<TestId>,
    /// The slow tests of the heavy group.
    pub heavy: Vec<TestId>,
    /// What the doc tests found wrong, empty when they passed; `None` when none ran.
    pub doc_tests: Option<Vec<String>>,
}

/// What the tests archive and its lists select: `--workspace` for [`Packages::Workspace`],
/// `-p xtask` for [`Packages::Gate`].
fn tests_selection(packages: Packages) -> &'static [&'static str] {
    match packages {
        Packages::Workspace => &["--workspace"],
        Packages::Gate => &["-p", GATE_PACKAGE],
    }
}

/// What the engine archive and its list select: the workspace with `--features
/// theos-editor/engine` (the feature across the workspace, so nothing shared is built twice),
/// filtered to [`ENGINE_FILTER`].
const ENGINE_SELECTION: [&str; 5] = [
    "--workspace",
    "--features",
    "theos-editor/engine",
    "-E",
    ENGINE_FILTER,
];

/// `cargo nextest archive --locked <packages> --archive-file target/platform/tests.tar.zst`, with
/// `--workspace` for [`Packages::Workspace`], `-p xtask` for [`Packages::Gate`].
#[must_use]
pub fn tests_archive_command(packages: Packages) -> CargoCommand {
    archive(tests_selection(packages), TESTS_ARCHIVE)
}

/// The archive of the engine run: the workspace with `--features theos-editor/engine`, filtered
/// to [`ENGINE_FILTER`].
#[must_use]
pub fn engine_archive_command() -> CargoCommand {
    archive(&ENGINE_SELECTION, ENGINE_ARCHIVE)
}

/// The lists of a run. Each reads the build that its archive just made (the same selection and
/// features, so cargo builds nothing), so no archive is extracted to be listed.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ListCommands {
    /// The tests of the tests archive.
    pub tests: CargoCommand,
    /// The slow and the heavy tests of the tests archive, when the slow tests are needed.
    pub slow: Option<(CargoCommand, CargoCommand)>,
    /// The tests of the engine archive, for the whole workspace.
    pub engine: Option<CargoCommand>,
}

/// The [`ListCommands`] of a run of `packages`.
#[must_use]
pub fn list_commands(packages: Packages, slow: &SlowNeed) -> ListCommands {
    let tests = tests_selection(packages);
    ListCommands {
        tests: list_built(tests, CI_PROFILE, false),
        slow: (*slow == SlowNeed::Needed).then(|| {
            (
                list_built(tests, SLOW_PROFILE, false),
                list_built(tests, SLOW_PROFILE, true),
            )
        }),
        engine: (packages == Packages::Workspace)
            .then(|| list_built(&ENGINE_SELECTION, CI_PROFILE, false)),
    }
}

/// Whether the slow tests are part of the run under `scope`, in this order: not when the scope
/// does not run `slow-tests` (its reason), not when no member has slow tests
/// ([`NO_SLOW_TESTS`]), not when `narrowing` is a pull request and `needed_by` finds no reason in
/// its changes ([`NOT_NEEDED`]); otherwise yes. `narrowing` is
/// [`slow::narrowed_by_event`]: a label run narrows, a release run does not.
///
/// # Errors
///
/// The errors of `needed_by`.
pub fn slow_need(
    scope: &Scope,
    members: &[Member],
    narrowing: Option<&PullRequestEvent>,
    needed_by: impl FnOnce(&PullRequestEvent) -> Result<Option<String>>,
) -> Result<SlowNeed> {
    if !scope::runs(scope, Check::SlowTests) {
        return Ok(SlowNeed::NotNeeded(
            scope::not_needed_reason(scope).to_owned(),
        ));
    }
    if slow_packages(members).is_empty() {
        return Ok(SlowNeed::NotNeeded(NO_SLOW_TESTS.to_owned()));
    }
    if let Some(pull_request) = narrowing
        && needed_by(pull_request)?.is_none()
    {
        return Ok(SlowNeed::NotNeeded(NOT_NEEDED.to_owned()));
    }
    Ok(SlowNeed::Needed)
}

/// The plan of a run: the suites it runs with their tests, the matrix over them, the outcome of
/// the doc tests, and for the checks it does not run the reason. `slow-tests` runs the suite
/// [`SLOW`] when `slow` says so, first in the matrix; `test` the suites [`TESTS`] and, for the
/// whole workspace, [`ENGINE`], whose tests run cargo and so need the toolchain, and the doc
/// tests. Pure.
#[must_use]
pub fn plan(scope: &Scope, slow: &SlowNeed, listed: &Listed) -> Plan {
    let mut plan = Plan::default();
    let mut runs = Vec::new();
    // The slow suite first, its heavy tests at its head: GitHub starts the matrix in order,
    // `max-parallel` at a time, so the longest jobs start in the first wave.
    match slow {
        SlowNeed::Needed => {
            plan.suites.insert(SLOW.to_owned(), listed.slow.clone());
            runs.push(SuiteRun {
                suite: SLOW,
                archive: TESTS_ARCHIVE,
                profile: SLOW_PROFILE,
                all: &listed.slow,
                heavy: &listed.heavy,
                slices: SLICES,
                toolchain: false,
            });
        }
        SlowNeed::NotNeeded(reason) => {
            plan.not_needed
                .insert(Check::SlowTests.name().to_owned(), reason.clone());
        }
    }
    if scope::runs(scope, Check::Test) {
        plan.doc_tests.clone_from(&listed.doc_tests);
        plan.suites.insert(TESTS.to_owned(), listed.tests.clone());
        runs.push(SuiteRun {
            suite: TESTS,
            archive: TESTS_ARCHIVE,
            profile: CI_PROFILE,
            all: &listed.tests,
            heavy: &[],
            slices: SLICES,
            toolchain: true,
        });
        if scope::test_packages(scope) == Packages::Workspace {
            plan.suites.insert(ENGINE.to_owned(), listed.engine.clone());
            runs.push(SuiteRun {
                suite: ENGINE,
                archive: ENGINE_ARCHIVE,
                profile: CI_PROFILE,
                all: &listed.engine,
                heavy: &[],
                slices: 1,
                toolchain: true,
            });
        }
    } else {
        plan.not_needed.insert(
            Check::Test.name().to_owned(),
            scope::not_needed_reason(scope).to_owned(),
        );
    }
    plan.entries = matrix(&runs);
    plan
}

/// How the build runs cargo: [`Cargo`] for real, a recording fake in the tests.
trait Runner {
    /// Runs `command` with its output shown; says whether it succeeded.
    fn run(&mut self, command: &CargoCommand) -> Result<bool>;
    /// Runs `command` and returns its stdout, or `None` when it failed.
    fn capture(&mut self, command: &CargoCommand) -> Result<Option<String>>;
}

/// Cargo in the workspace root.
struct Cargo<'a>(&'a Path);

impl Runner for Cargo<'_> {
    fn run(&mut self, command: &CargoCommand) -> Result<bool> {
        run_cargo(self.0, command)
    }

    fn capture(&mut self, command: &CargoCommand) -> Result<Option<String>> {
        capture_cargo_showing_stderr(self.0, command)
    }
}

/// Builds and lists what `scope` and `slow` ask for, and runs the doc tests on the tests archive's
/// build, before the engine build, whose features would make cargo build the workspace again.
fn build_and_list(cargo: &mut dyn Runner, scope: &Scope, slow: &SlowNeed) -> Result<Listed> {
    let mut found = Listed::default();
    let Some(doc_tests) = doc_tests::commands(scope) else {
        return Ok(found);
    };
    let packages = scope::test_packages(scope);
    build(cargo, &tests_archive_command(packages))?;
    let lists = list_commands(packages, slow);
    found.tests = list_of(cargo, &lists.tests)?;
    if let Some((slow, heavy)) = &lists.slow {
        found.slow = list_of(cargo, slow)?;
        found.heavy = list_of(cargo, heavy)?;
    }
    found.doc_tests = Some(failures(cargo, &doc_tests)?);
    if let Some(engine) = &lists.engine {
        build(cargo, &engine_archive_command())?;
        found.engine = list_of(cargo, engine)?;
    }
    Ok(found)
}

/// Runs `commands` to their end and names each that failed; its output is in the log above.
fn failures(cargo: &mut dyn Runner, commands: &[CargoCommand]) -> Result<Vec<String>> {
    let mut failed = Vec::new();
    for command in commands {
        if !cargo.run(command)? {
            failed.push(format!(
                "`cargo {}` failed; its output is in the build job's log",
                command.args.join(" ")
            ));
        }
    }
    Ok(failed)
}

fn build(cargo: &mut dyn Runner, command: &CargoCommand) -> Result<()> {
    if cargo.run(command)? {
        Ok(())
    } else {
        Err(failed(command))
    }
}

fn list_of(cargo: &mut dyn Runner, command: &CargoCommand) -> Result<Vec<TestId>> {
    let json = cargo.capture(command)?.ok_or_else(|| failed(command))?;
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

/// Copies the running binary to `target/platform/xtask` (with the OS's suffix), so the shards
/// run it without building xtask again.
fn copy_binary(root: &Path) -> Result<()> {
    let current = std::env::current_exe().map_err(|source| Error::Io {
        path: "the running xtask".into(),
        source,
    })?;
    let target = root
        .join(DIR)
        .join(format!("xtask{}", std::env::consts::EXE_SUFFIX));
    std::fs::copy(&current, &target)
        .map(|_| ())
        .map_err(|source| Error::Io {
            path: target,
            source,
        })
}

/// Builds the archives the run needs in `root`, writes [`EXPECTED`], copies the binary and
/// appends `matrix=<compact JSON of the entries>` to the step output file `output`. `out` gets one
/// line with the counts. `every` is a release run.
///
/// # Errors
///
/// Fails when the members cannot be read, cargo fails or cannot be started, its list cannot be
/// parsed, or a file cannot be written.
pub fn run(
    root: &Path,
    ci: Option<&CiEvent>,
    every: bool,
    output: &Path,
    out: &mut dyn Write,
) -> Result<()> {
    let scope = scope::for_run(root, ci, every);
    let members = members(root)?;
    let slow = slow_need(
        &scope,
        &members,
        slow::narrowed_by_event(ci, every),
        |pull_request| needed_by_members(root, pull_request, &members),
    )?;
    let dir = root.join(DIR);
    std::fs::create_dir_all(&dir).map_err(|source| Error::Io { path: dir, source })?;
    let found = build_and_list(&mut Cargo(root), &scope, &slow)?;
    let plan = plan(&scope, &slow, &found);
    plan::write(&root.join(EXPECTED), &plan)?;
    copy_binary(root)?;
    let matrix = serde_json::to_string(&plan.entries).map_err(|error| Error::Parse {
        what: "the shard matrix".to_owned(),
        message: error.to_string(),
    })?;
    append_output(output, &format!("matrix={matrix}"))?;
    let tests: usize = plan.suites.values().map(Vec::len).sum();
    let doc_tests = match &plan.doc_tests {
        None => "not run",
        Some(failures) if failures.is_empty() => "passed",
        Some(_) => "failed (judged by the verdict)",
    };
    writeln!(
        out,
        "platform build: {tests} tests in {} suites, {} jobs; doc tests {doc_tests}",
        plan.suites.len(),
        plan.entries.len()
    )
    .map_err(|source| Error::Io {
        path: "stdout".into(),
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::testing::{TestResult, commit, git, init_repo};

    fn id(name: &str) -> TestId {
        TestId {
            binary_id: "theos-maps::maps".to_owned(),
            name: name.to_owned(),
        }
    }

    fn found() -> Listed {
        Listed {
            tests: vec![id("a"), id("b")],
            engine: vec![id("e")],
            slow: vec![id("slow_big"), id("slow_small")],
            heavy: vec![id("slow_big")],
            doc_tests: Some(Vec::new()),
        }
    }

    fn member(has_slow_tests: bool) -> Member {
        Member {
            package: "theos-maps".to_owned(),
            dir: "crates/maps".to_owned(),
            depends_on: Vec::new(),
            includes: Vec::new(),
            has_slow_tests,
        }
    }

    fn event(action: &str, base: &str, head: &str, head_ref: &str) -> TestResult<CiEvent> {
        let json = serde_json::json!({
            "action": action,
            "pull_request": {
                "number": 1,
                "title": "feat: a",
                "body": null,
                "base": {"ref": "main", "sha": base},
                "head": {"ref": head_ref, "sha": head},
            },
        });
        Ok(crate::ci::parse_event("pull_request", &json.to_string())?)
    }

    fn pull_request(event: &CiEvent) -> Option<&PullRequestEvent> {
        match event {
            CiEvent::PullRequest(pull_request) => Some(pull_request),
            _ => None,
        }
    }

    fn ids(plan: &Plan) -> Vec<&str> {
        plan.entries.iter().map(|entry| entry.id.as_str()).collect()
    }

    fn suites(plan: &Plan) -> Vec<&str> {
        plan.suites.keys().map(String::as_str).collect()
    }

    fn every() -> Scope {
        Scope::Every { note: None }
    }

    // AC: CE-08T.2
    #[test]
    fn a_code_change_plans_tests_engine_and_slow() -> TestResult {
        let need = slow_need(&every(), &[member(true)], None, |_| {
            Ok(Some("x".to_owned()))
        })?;
        assert_eq!(need, SlowNeed::Needed);
        let plan = plan(&every(), &need, &found());
        assert_eq!(suites(&plan), ["engine", "slow", "tests"]);
        // The longest tests first: GitHub starts the matrix in order, `max-parallel` at a time.
        assert_eq!(
            ids(&plan),
            [
                "slow-heavy-1",
                "slow-1",
                "slow-2",
                "tests-1",
                "tests-2",
                "engine"
            ]
        );
        assert!(plan.not_needed.is_empty());
        assert_eq!(plan.doc_tests, Some(Vec::new()));
        let by_id = |wanted: &str| plan.entries.iter().find(|entry| entry.id == wanted);
        let slow = by_id("slow-1").ok_or("no slow-1")?;
        assert_eq!(slow.archive, TESTS_ARCHIVE);
        assert_eq!(slow.profile, "slow");
        let engine = by_id("engine").ok_or("no engine")?;
        assert_eq!(engine.archive, ENGINE_ARCHIVE);
        assert_eq!(engine.profile, "ci");
        // The workspace's tests run cargo (`cargo metadata`, test workspaces), so their jobs install
        // the toolchain; the slow tests of `theos-maps` run from the archive alone.
        let toolchain: Vec<(&str, bool)> = plan
            .entries
            .iter()
            .map(|entry| (entry.id.as_str(), entry.toolchain))
            .collect();
        assert_eq!(
            toolchain,
            [
                ("slow-heavy-1", false),
                ("slow-1", false),
                ("slow-2", false),
                ("tests-1", true),
                ("tests-2", true),
                ("engine", true)
            ]
        );
        Ok(())
    }

    // AC: CE-08T.2
    #[test]
    fn a_pull_request_that_changes_code_needs_the_slow_tests() -> TestResult {
        let dir = init_repo()?;
        let path = dir.path();
        std::fs::create_dir_all(path.join("gate"))?;
        std::fs::create_dir_all(path.join("src"))?;
        std::fs::write(
            path.join("gate/code-paths.toml"),
            include_str!("../../../gate/code-paths.toml"),
        )?;
        std::fs::write(
            path.join("README.md"),
            "x
",
        )?;
        let initial = commit(path, "chore: initial")?;
        git(path, &["update-ref", "refs/remotes/origin/main", &initial])?;
        git(path, &["switch", "-q", "-c", "feat/x"])?;
        std::fs::write(
            path.join("src/lib.rs"),
            "
",
        )?;
        let head = commit(path, "feat: b")?;
        let event = event("synchronize", &initial, &head, "feat/x")?;
        let scope = scope::for_run(path, Some(&event), false);
        assert_eq!(scope, every());
        let narrowing = slow::narrowed_by_event(Some(&event), false);
        assert!(narrowing.is_some());
        let need = slow_need(&scope, &[member(true)], narrowing, |_| {
            Ok(Some("src/lib.rs changed".to_owned()))
        })?;
        assert_eq!(need, SlowNeed::Needed);
        let plan = plan(&scope, &need, &found());
        // The longest tests first: GitHub starts the matrix in order, `max-parallel` at a time.
        assert_eq!(
            ids(&plan),
            [
                "slow-heavy-1",
                "slow-1",
                "slow-2",
                "tests-1",
                "tests-2",
                "engine"
            ]
        );
        Ok(())
    }

    // AC: CE-08T.2
    #[test]
    fn the_binary_is_copied_into_the_platform_folder() -> TestResult {
        let root = tempfile::tempdir()?;
        std::fs::create_dir_all(root.path().join(DIR))?;
        copy_binary(root.path())?;
        let name = format!("xtask{}", std::env::consts::EXE_SUFFIX);
        assert!(root.path().join(DIR).join(name).is_file());
        Ok(())
    }

    // AC: CE-08T.2
    #[test]
    fn a_gate_docs_change_plans_xtask_only() -> TestResult {
        let dir = init_repo()?;
        let path = dir.path();
        std::fs::create_dir_all(path.join("gate"))?;
        std::fs::create_dir_all(path.join("docs"))?;
        std::fs::write(
            path.join("gate/code-paths.toml"),
            include_str!("../../../gate/code-paths.toml"),
        )?;
        std::fs::write(path.join("README.md"), "x\n")?;
        let initial = commit(path, "chore: initial")?;
        git(path, &["update-ref", "refs/remotes/origin/main", &initial])?;
        git(path, &["switch", "-q", "-c", "docs/x"])?;
        std::fs::write(path.join("docs/gate.md"), "a\n")?;
        let head = commit(path, "docs: a")?;
        let event = event("synchronize", &initial, &head, "docs/x")?;
        let scope = scope::for_run(path, Some(&event), false);
        assert_eq!(scope, Scope::GateDocs);
        let need = slow_need(&scope, &[member(true)], pull_request(&event), |_| {
            Err(Error::Missing {
                what: "no question for a scope that runs no slow tests".to_owned(),
            })
        })?;
        assert_eq!(
            need,
            SlowNeed::NotNeeded(scope::GATE_DOCS_REASON.to_owned())
        );
        let plan = plan(&scope, &need, &found());
        assert_eq!(suites(&plan), ["tests"]);
        assert_eq!(ids(&plan), ["tests-1", "tests-2"]);
        assert_eq!(
            plan.not_needed.get("slow-tests").map(String::as_str),
            Some(scope::GATE_DOCS_REASON)
        );
        let args = tests_archive_command(Packages::Gate).args;
        assert_eq!(&args[3..5], ["-p", "xtask"]);
        Ok(())
    }

    // AC: CE-08T.2
    #[test]
    fn a_label_run_still_narrows_the_slow_tests() -> TestResult {
        let label = event("labeled", "b", "h", "feat/x")?;
        let scope = scope::for_run(Path::new("."), Some(&label), false);
        assert!(matches!(scope, Scope::Every { .. }));
        let asked = std::cell::Cell::new(false);
        let need = slow_need(
            &scope,
            &[member(true)],
            slow::narrowed_by_event(Some(&label), false),
            |_| {
                asked.set(true);
                Ok(None)
            },
        )?;
        assert!(asked.get());
        assert_eq!(need, SlowNeed::NotNeeded(NOT_NEEDED.to_owned()));
        let plan = plan(&scope, &need, &found());
        assert!(!plan.suites.contains_key("slow"));
        assert_eq!(
            plan.not_needed.get("slow-tests").map(String::as_str),
            Some(NOT_NEEDED)
        );
        Ok(())
    }

    // AC: CE-08T.2
    #[test]
    fn every_plans_the_slow_tests_on_a_docs_change() -> TestResult {
        let dir = init_repo()?;
        let path = dir.path();
        std::fs::write(path.join("README.md"), "x\n")?;
        let initial = commit(path, "chore: initial")?;
        let docs = event("synchronize", &initial, &initial, "docs/x")?;
        let scope = scope::for_run(path, Some(&docs), true);
        assert_eq!(
            scope::every_note(&scope).as_deref(),
            Some(scope::EVERY_NOTE)
        );
        let need = slow_need(
            &scope,
            &[member(true)],
            slow::narrowed_by_event(Some(&docs), true),
            |_| {
                Err(Error::Missing {
                    what: "a release run asks no question".to_owned(),
                })
            },
        )?;
        assert_eq!(need, SlowNeed::Needed);
        // Without a member with slow tests there is nothing to run, whatever the scope.
        let none = slow_need(&scope, &[member(false)], None, |_| Ok(None))?;
        assert_eq!(none, SlowNeed::NotNeeded(NO_SLOW_TESTS.to_owned()));
        Ok(())
    }

    // AC: CE-08T.2
    #[test]
    fn a_scope_that_runs_no_tests_plans_nothing() {
        let need = SlowNeed::NotNeeded("docs".to_owned());
        let plan = plan(&Scope::DocsOnly, &need, &Listed::default());
        assert!(plan.entries.is_empty() && plan.suites.is_empty());
        assert_eq!(plan.doc_tests, None);
        assert!(plan.not_needed.contains_key("test"));
        assert!(plan.not_needed.contains_key("slow-tests"));
    }

    // AC: CE-08T.2
    #[test]
    fn the_lists_read_the_build_of_their_archive() -> TestResult {
        let lists = list_commands(Packages::Workspace, &SlowNeed::Needed);
        assert_eq!(lists.tests, list_built(&["--workspace"], "ci", false));
        assert_eq!(
            lists.slow,
            Some((
                list_built(&["--workspace"], "slow", false),
                list_built(&["--workspace"], "slow", true)
            ))
        );
        // The engine list selects exactly what its archive selects, features included.
        let engine = lists.engine.ok_or("no engine list")?;
        let archive = engine_archive_command().args;
        let selection: Vec<&str> = archive[3..archive.len() - 2]
            .iter()
            .map(String::as_str)
            .collect();
        assert_eq!(engine, list_built(&selection, "ci", false));
        assert!(selection.contains(&"theos-editor/engine"));
        let gate = list_commands(Packages::Gate, &SlowNeed::NotNeeded("x".to_owned()));
        assert_eq!(gate.tests, list_built(&["-p", "xtask"], "ci", false));
        assert_eq!((gate.slow, gate.engine), (None, None));
        Ok(())
    }

    // AC: CE-08T.2
    #[test]
    fn the_archives_hold_the_workspace_and_the_engine_tests() {
        assert_eq!(
            tests_archive_command(Packages::Workspace).args,
            [
                "nextest",
                "archive",
                "--locked",
                "--workspace",
                "--archive-file",
                "target/platform/tests.tar.zst"
            ]
        );
        assert_eq!(
            engine_archive_command().args,
            [
                "nextest",
                "archive",
                "--locked",
                "--workspace",
                "--features",
                "theos-editor/engine",
                "-E",
                "package(theos-editor)",
                "--archive-file",
                "target/platform/engine.tar.zst"
            ]
        );
    }

    /// Records every cargo command; the doc tests fail when `doc_tests_pass` is false.
    struct Recorder {
        commands: Vec<Vec<String>>,
        doc_tests_pass: bool,
    }

    impl Recorder {
        fn new(doc_tests_pass: bool) -> Self {
            Self {
                commands: Vec::new(),
                doc_tests_pass,
            }
        }

        fn starts(&self) -> Vec<String> {
            self.commands
                .iter()
                .map(|args| args[..2].join(" "))
                .collect()
        }
    }

    impl Runner for Recorder {
        fn run(&mut self, command: &CargoCommand) -> Result<bool> {
            self.commands.push(command.args.clone());
            Ok(command.args[..2] != ["test", "--doc"] || self.doc_tests_pass)
        }

        fn capture(&mut self, command: &CargoCommand) -> Result<Option<String>> {
            self.commands.push(command.args.clone());
            Ok(Some(r#"{"rust-suites": {}}"#.to_owned()))
        }
    }

    // Every leg runs `platforms build` (the workflow pins that), so every leg runs the doc tests
    // of `test`: on the tests archive's build, before the engine build changes the features.
    // AC: CE-08T.2, CE-08R.6
    #[test]
    fn the_build_runs_the_doc_tests_on_the_tests_build() -> TestResult {
        let mut cargo = Recorder::new(true);
        let found = build_and_list(&mut cargo, &every(), &SlowNeed::Needed)?;
        assert_eq!(
            cargo.starts(),
            [
                "nextest archive",
                "nextest list",
                "nextest list",
                "nextest list",
                "test --doc",
                "nextest archive",
                "nextest list"
            ]
        );
        let doc = &cargo.commands[4];
        assert_eq!(doc, &["test", "--doc", "--workspace", "--locked"]);
        // The same selection as the tests archive, and no features.
        assert_eq!(&cargo.commands[0][3..4], &doc[2..3]);
        assert_eq!(found.doc_tests, Some(Vec::new()));
        let plan = plan(&every(), &SlowNeed::Needed, &found);
        assert_eq!(plan.doc_tests, Some(Vec::new()));
        // A change to gate documents runs the gate package's doc tests on its build.
        let mut gate = Recorder::new(true);
        let none = SlowNeed::NotNeeded("x".to_owned());
        let found = build_and_list(&mut gate, &Scope::GateDocs, &none)?;
        assert_eq!(
            gate.commands[2],
            ["test", "--doc", "-p", "xtask", "--locked"]
        );
        assert_eq!(gate.commands.len(), 3);
        assert_eq!(found.doc_tests, Some(Vec::new()));
        // A scope that runs no tests runs nothing, and records no doc tests.
        let mut docs = Recorder::new(true);
        let found = build_and_list(&mut docs, &Scope::DocsOnly, &none)?;
        assert_eq!(docs.commands, Vec::<Vec<String>>::new());
        assert_eq!(found.doc_tests, None);
        Ok(())
    }

    // A red doc test must not stop the shards: the build goes on and the plan carries it.
    // AC: CE-08T.2
    #[test]
    fn a_failing_doc_test_is_recorded_not_a_build_failure() -> TestResult {
        let mut cargo = Recorder::new(false);
        let found = build_and_list(&mut cargo, &every(), &SlowNeed::Needed)?;
        assert_eq!(
            cargo.starts().last().map(String::as_str),
            Some("nextest list")
        );
        let failures = found.doc_tests.clone().ok_or("no doc-test outcome")?;
        assert_eq!(failures.len(), 1);
        assert!(failures[0].contains("cargo test --doc --workspace --locked"));
        let plan = plan(&every(), &SlowNeed::Needed, &found);
        assert_eq!(plan.doc_tests, Some(failures));
        // The engine archive is still built after the failed doc tests.
        assert!(cargo.commands.contains(&engine_archive_command().args));
        Ok(())
    }
}
