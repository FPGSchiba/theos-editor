//! `cargo xtask platforms`: the operating systems a `platforms` run tests.
//!
//! The workflow asks this command for the OS entries of its run and gets them as a JSON matrix in
//! the step outputs, so a run lists only the jobs it runs and no skipped job covers the real job
//! of another run on a pull request.
//!
//! The per-OS jobs of the reusable workflow are the subcommands of `cargo xtask platforms`, one
//! module each: [`build`] (archives, the doc tests on their build, plan and matrix), [`shard`]
//! (one matrix entry) and [`verdict`] (the judgement of the whole leg); [`doc_tests`] holds which
//! doc tests the build runs. They share the machinery of [`crate::shards`] with the slow-test
//! chain.

pub mod build;
pub mod doc_tests;
pub mod shard;
pub mod verdict;

use std::cell::{OnceCell, RefCell};
use std::ffi::OsStr;
use std::io::Write;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::ci;
use crate::github_output::{append_output, not_set};
use crate::scope::{self, Scope};
use crate::verdict::Check;
use crate::{Error, Result, needs};

/// One operating system job of the `platforms` workflow, as a matrix entry.
#[derive(Serialize, Clone, PartialEq, Eq, Debug)]
#[serde(rename_all = "kebab-case")]
pub struct Platform {
    /// The name of the job and of the label that asks for it.
    pub name: &'static str,
    /// The GitHub runner image.
    pub runner: &'static str,
    /// The checks the job runs, comma separated.
    pub checks: &'static str,
    /// Whether the job needs Node and Playwright.
    pub ui: bool,
    /// Where Playwright keeps its browsers on this OS (empty without `ui`).
    pub browsers_path: &'static str,
    /// How many shard jobs run at the same time (the `max-parallel` of the shard matrix).
    pub shards: usize,
    /// The checks of the `checks` job, comma separated, run as `gate --only`; empty for no
    /// `checks` job. The rest of `checks` is covered by the build (the doc tests of `test`),
    /// shard and `ui` jobs.
    pub gate_checks: &'static str,
}

/// One platform as the workflow passes it on (`PLATFORM`, JSON): the shape of [`Platform`], owned.
#[derive(Deserialize, Serialize, Clone, PartialEq, Eq, Default, Debug)]
#[serde(rename_all = "kebab-case")]
pub struct Entry {
    /// The name of the job and of the label that asks for it.
    pub name: String,
    /// The GitHub runner image.
    pub runner: String,
    /// The checks the platform runs, comma separated.
    pub checks: String,
    /// Whether the platform runs the `ui` job.
    pub ui: bool,
    /// Where Playwright keeps its browsers on this OS.
    pub browsers_path: String,
    /// How many shard jobs run at the same time.
    pub shards: usize,
    /// The checks of the `checks` job; empty for no `checks` job.
    pub gate_checks: String,
}

/// The environment variable with the [`Entry`] of the leg, as JSON.
pub const PLATFORM_VAR: &str = "PLATFORM";

/// The platform of this job, read from [`PLATFORM_VAR`].
///
/// # Errors
///
/// Fails when the variable is not set or is not the JSON of an [`Entry`].
pub fn entry_from_env(var: impl Fn(&str) -> Option<String>) -> Result<Entry> {
    let text = var(PLATFORM_VAR).ok_or_else(|| Error::Missing {
        what: format!("environment variable {PLATFORM_VAR}"),
    })?;
    serde_json::from_str(&text).map_err(|error| Error::Parse {
        what: format!("the environment variable {PLATFORM_VAR}"),
        message: error.to_string(),
    })
}

impl Platform {
    /// The checks the job runs, as the gate names them. A name that is no check is left out.
    #[must_use]
    pub fn check_list(&self) -> Vec<Check> {
        self.checks
            .split(',')
            .filter_map(Check::from_name)
            .collect()
    }
}

/// Every platform, in the order a run lists them.
pub const PLATFORMS: [Platform; 4] = [
    Platform {
        name: "windows",
        runner: "windows-latest",
        checks: "clippy,test,slow-tests,lints,ac-trace,ui",
        ui: true,
        browsers_path: "~/AppData/Local/ms-playwright",
        shards: 4,
        gate_checks: "clippy,lints,ac-trace",
    },
    Platform {
        name: "macos",
        runner: "macos-latest",
        checks: "clippy,test,slow-tests,lints,ac-trace,ui",
        ui: true,
        browsers_path: "~/Library/Caches/ms-playwright",
        shards: 3,
        gate_checks: "clippy,lints,ac-trace",
    },
    Platform {
        name: "macos-intel",
        runner: "macos-15-intel",
        checks: "test,slow-tests",
        ui: false,
        browsers_path: "",
        shards: 2,
        gate_checks: "",
    },
    Platform {
        name: "linux",
        runner: "ubuntu-latest",
        checks: "test,slow-tests,ui",
        ui: true,
        browsers_path: "~/.cache/ms-playwright",
        shards: 4,
        gate_checks: "",
    },
];

/// Every platform of a release, `linux` included, in the order of the table.
#[must_use]
pub fn all() -> Vec<&'static Platform> {
    PLATFORMS.iter().collect()
}

/// Whether the manual-run input `name` of `payload` is true, as a JSON boolean or as the string
/// `"true"` (inputs arrive as either).
fn input_is_true(payload: &Value, name: &str) -> bool {
    match payload.pointer(&format!("/inputs/{name}")) {
        Some(Value::Bool(value)) => *value,
        Some(Value::String(text)) => text == "true",
        _ => false,
    }
}

/// The platforms of the event called `event_name` with the payload `payload`: the schedule runs
/// `windows` and `macos`; a manual run the ones whose input (`windows`, `macos`, `macos_intel`) is
/// true; a label on a pull request the platform it names, `windows` or `macos` only; any other
/// pull request event `windows` and `macos` when `runs` says the run's scope runs any of their
/// checks; anything else none. `runs` is asked only for pull request events other than a label.
/// `linux` is never selected: it runs in the release workflow only (see [`all`]).
#[must_use]
pub fn select(
    event_name: &str,
    payload: &Value,
    runs: &dyn Fn(&[Check]) -> bool,
) -> Vec<&'static Platform> {
    let named = |name: &str| PLATFORMS.iter().find(|platform| platform.name == name);
    let selected: Vec<&'static Platform> = match event_name {
        "schedule" => ["windows", "macos"].into_iter().filter_map(named).collect(),
        "workflow_dispatch" => PLATFORMS
            .iter()
            .filter(|platform| input_is_true(payload, &platform.name.replace('-', "_")))
            .collect(),
        "pull_request" if payload["action"] == "labeled" => payload
            .pointer("/label/name")
            .and_then(Value::as_str)
            .filter(|name| matches!(*name, "windows" | "macos"))
            .and_then(named)
            .into_iter()
            .collect(),
        "pull_request" => ["windows", "macos"]
            .into_iter()
            .filter_map(named)
            .filter(|platform| runs(&platform.check_list()))
            .collect(),
        _ => Vec::new(),
    };
    selected
        .into_iter()
        .filter(|platform| platform.name != "linux")
        .collect()
}

/// Picks the platforms of the current run and writes them as compact JSON to `out` and, when
/// there is a step output file, as `matrix=<json>` to it. The event is read from
/// `GITHUB_EVENT_NAME` and the file at `GITHUB_EVENT_PATH`; without them (outside GitHub Actions)
/// the selection is the schedule's. `root` is the repository the scope of a pull request is
/// decided in. With `all` every platform is written and neither the event nor the scope is read.
/// Always succeeds, so returns `true`.
///
/// # Errors
///
/// Fails when the event file cannot be read or parsed, when `out` or the step output file cannot
/// be written, and under GitHub Actions when there is no step output file: the jobs that wait
/// for the matrix would not run, and the run would end green without testing anything.
pub fn run(
    root: &Path,
    all: bool,
    output_file: Option<&OsStr>,
    out: &mut dyn Write,
) -> Result<bool> {
    if std::env::var("GITHUB_ACTIONS").as_deref() == Ok("true") && output_file.is_none() {
        return Err(not_set());
    }
    if all {
        write_matrix(&self::all(), output_file, out)?;
        return Ok(true);
    }
    let name = std::env::var("GITHUB_EVENT_NAME").ok();
    let payload_text = match (&name, std::env::var_os("GITHUB_EVENT_PATH")) {
        (Some(_), Some(path)) => {
            Some(std::fs::read_to_string(&path).map_err(|source| Error::Io {
                path: path.into(),
                source,
            })?)
        }
        _ => None,
    };
    let event_name = match (&name, &payload_text) {
        (Some(name), Some(_)) => name.as_str(),
        _ => "schedule",
    };
    run_with(root, event_name, payload_text.as_deref(), output_file, out)
}

/// [`run`] for the event `event_name` with the payload text `payload_text` (none: `null`).
///
/// # Errors
///
/// As [`run`], for the payload and the outputs.
pub fn run_with(
    root: &Path,
    event_name: &str,
    payload_text: Option<&str>,
    output_file: Option<&OsStr>,
    out: &mut dyn Write,
) -> Result<bool> {
    let payload = match payload_text {
        Some(text) => serde_json::from_str(text).map_err(|error| Error::Parse {
            what: "the GitHub event payload".to_owned(),
            message: error.to_string(),
        })?,
        None => Value::Null,
    };
    let scope: OnceCell<Option<Scope>> = OnceCell::new();
    let failure = RefCell::new(None);
    let runs = |checks: &[Check]| {
        let decided = scope.get_or_init(|| {
            match ci::parse_event(event_name, payload_text.unwrap_or("null")) {
                Ok(event) => Some(scope::for_run(root, Some(&event), false)),
                Err(error) => {
                    *failure.borrow_mut() = Some(error);
                    None
                }
            }
        });
        decided
            .as_ref()
            .is_some_and(|scope| needs::needed_under(scope, root, checks))
    };
    let selected = select(event_name, &payload, &runs);
    if let Some(error) = failure.into_inner() {
        return Err(error);
    }
    write_matrix(&selected, output_file, out)?;
    Ok(true)
}

/// Writes the platforms as compact JSON to `out` and, when there is an `output_file`, as
/// `matrix=<json>` to it.
fn write_matrix(
    selected: &[&Platform],
    output_file: Option<&OsStr>,
    out: &mut dyn Write,
) -> Result<()> {
    let json = serde_json::to_string(selected).map_err(|error| Error::Parse {
        what: "the platform matrix".to_owned(),
        message: error.to_string(),
    })?;
    writeln!(out, "{json}").map_err(|source| Error::Io {
        path: "stdout".into(),
        source,
    })?;
    if let Some(file) = output_file {
        append_output(file.as_ref(), &format!("matrix={json}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const NONE: [&str; 0] = [];
    const ALL: &dyn Fn(&[Check]) -> bool = &|_| true;
    const NOTHING: &dyn Fn(&[Check]) -> bool = &|_| false;

    type TestResult<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

    fn names(event: &str, payload: &Value, runs: &dyn Fn(&[Check]) -> bool) -> Vec<&'static str> {
        select(event, payload, runs)
            .into_iter()
            .map(|platform| platform.name)
            .collect()
    }

    // AC: CE-08P.1
    #[test]
    fn a_push_to_a_pull_request_that_touches_code_runs_windows_and_macos() {
        for action in ["opened", "synchronize", "reopened"] {
            let payload = json!({"action": action});
            assert_eq!(
                names("pull_request", &payload, ALL),
                ["windows", "macos"],
                "{action}"
            );
            assert_eq!(names("pull_request", &payload, NOTHING), NONE, "{action}");
        }
    }

    // AC: CE-08P.1
    #[test]
    fn the_question_names_the_checks_of_each_platform() {
        let asked = std::cell::RefCell::new(Vec::new());
        let runs = |checks: &[Check]| {
            asked.borrow_mut().push(checks.to_vec());
            true
        };
        let _ = select("pull_request", &json!({"action": "synchronize"}), &runs);
        assert_eq!(
            *asked.borrow(),
            [PLATFORMS[0].check_list(), PLATFORMS[1].check_list()]
        );
    }

    // AC: CE-08P.1
    #[test]
    fn a_label_selects_its_platform_whatever_the_scope() {
        let label = |name: &str| json!({"action": "labeled", "label": {"name": name}});
        assert_eq!(
            names("pull_request", &label("windows"), NOTHING),
            ["windows"]
        );
        assert_eq!(names("pull_request", &label("needs-jann"), ALL), NONE);
        assert_eq!(names("pull_request", &label("approved"), ALL), NONE);
    }

    // AC: CE-08P.1
    #[test]
    fn no_pull_request_event_selects_intel() {
        for payload in [
            json!({"action": "synchronize"}),
            json!({"action": "labeled", "label": {"name": "macos-intel"}}),
        ] {
            assert!(!names("pull_request", &payload, ALL).contains(&"macos-intel"));
        }
    }

    #[test]
    fn every_check_name_of_the_table_parses() {
        for platform in &PLATFORMS {
            assert_eq!(
                platform.check_list().len(),
                platform.checks.split(',').count(),
                "{}",
                platform.name
            );
        }
    }

    /// A `pull_request` payload with `action` from `base` to `head` on the branch `head_ref`.
    fn payload(action: &str, base: &str, head: &str, head_ref: &str) -> String {
        json!({
            "action": action,
            "pull_request": {
                "number": 1,
                "title": "docs: a",
                "body": null,
                "base": {"ref": "main", "sha": base},
                "head": {"ref": head_ref, "sha": head},
            },
        })
        .to_string()
    }

    fn selected_by_run(root: &Path, payload: &str) -> TestResult<String> {
        let mut out = Vec::new();
        run_with(root, "pull_request", Some(payload), None, &mut out)?;
        Ok(String::from_utf8(out)?)
    }

    // AC: CE-08P.1
    #[test]
    fn run_selects_from_the_pull_requests_changes() -> TestResult {
        use crate::git::testing::{commit, git, init_repo};
        let dir = init_repo()?;
        let path = dir.path();
        let write = |file: &str, text: &str| -> TestResult {
            let full = path.join(file);
            if let Some(parent) = full.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(full, text)?;
            Ok(())
        };
        write(
            "gate/code-paths.toml",
            include_str!("../../../gate/code-paths.toml"),
        )?;
        write("README.md", "x\n")?;
        let initial = commit(path, "chore: initial")?;
        git(path, &["update-ref", "refs/remotes/origin/main", &initial])?;
        git(path, &["switch", "-q", "-c", "docs/x"])?;
        write("docs/a.md", "a\n")?;
        let docs = commit(path, "docs: a")?;
        let docs_only = payload("synchronize", &initial, &docs, "docs/x");
        assert_eq!(selected_by_run(path, &docs_only)?.trim(), "[]");
        write("src/lib.rs", "\n")?;
        let code = commit(path, "feat: b")?;
        let with_code = payload("synchronize", &initial, &code, "docs/x");
        let printed = selected_by_run(path, &with_code)?;
        assert!(printed.starts_with("[{\"name\":\"windows\""), "{printed}");
        assert!(printed.contains("\"name\":\"macos\""), "{printed}");
        let phase = payload("synchronize", &initial, &docs, "phase/P54-x");
        let printed = selected_by_run(path, &phase)?;
        assert!(printed.contains("\"name\":\"windows\""), "{printed}");
        assert!(printed.contains("\"name\":\"macos\""), "{printed}");
        Ok(())
    }

    #[test]
    fn an_unreadable_pull_request_payload_is_a_parse_error() {
        let mut out = Vec::new();
        let result = run_with(
            Path::new("."),
            "pull_request",
            Some(r#"{"action": "synchronize"}"#),
            None,
            &mut out,
        );
        assert!(matches!(result, Err(Error::Parse { .. })), "{result:?}");
    }

    #[test]
    fn the_schedule_runs_windows_and_macos() {
        assert_eq!(names("schedule", &Value::Null, ALL), ["windows", "macos"]);
    }

    #[test]
    fn a_manual_run_reads_string_and_boolean_inputs() {
        let strings =
            json!({"inputs": {"windows": "true", "macos": "false", "macos_intel": "true"}});
        let booleans = json!({"inputs": {"windows": true, "macos": false, "macos_intel": true}});
        for payload in [strings, booleans] {
            assert_eq!(
                names("workflow_dispatch", &payload, ALL),
                ["windows", "macos-intel"]
            );
        }
        assert_eq!(names("workflow_dispatch", &json!({}), ALL), NONE);
    }

    #[test]
    fn a_pull_request_runs_the_platform_its_label_names() {
        let label = |name: &str| json!({"action": "labeled", "label": {"name": name}});
        assert_eq!(names("pull_request", &label("macos"), ALL), ["macos"]);
        assert_eq!(names("pull_request", &label("windows"), ALL), ["windows"]);
        assert_eq!(names("pull_request", &label("approved"), ALL), NONE);
        assert_eq!(names("pull_request", &label("macos-intel"), ALL), NONE);
    }

    #[test]
    fn any_other_event_runs_nothing() {
        assert_eq!(
            names("push", &json!({"label": {"name": "windows"}}), ALL),
            NONE
        );
    }

    #[test]
    fn an_entry_serializes_with_kebab_case_names() -> TestResult {
        let json = serde_json::to_value(&PLATFORMS[0])?;
        assert_eq!(
            json,
            json!({"name": "windows", "runner": "windows-latest",
                "checks": "clippy,test,slow-tests,lints,ac-trace,ui", "ui": true,
                "browsers-path": "~/AppData/Local/ms-playwright", "shards": 4,
                "gate-checks": "clippy,lints,ac-trace"})
        );
        Ok(())
    }

    // AC: CE-08T.2
    #[test]
    fn windows_and_macos_shard_counts_and_checks() {
        let shards: Vec<usize> = PLATFORMS.iter().map(|platform| platform.shards).collect();
        assert_eq!(shards, [4, 3, 2, 4]);
        for platform in &PLATFORMS {
            let all: Vec<&str> = platform.checks.split(',').collect();
            let gate: Vec<&str> = platform
                .gate_checks
                .split(',')
                .filter(|name| !name.is_empty())
                .collect();
            assert!(
                gate.iter().all(|name| all.contains(name)),
                "{}",
                platform.name
            );
            // What `checks` does not run is run by the build, shard and ui jobs.
            for name in all
                .iter()
                .filter(|name| !gate.contains(name) && **name != "ui")
            {
                assert!(
                    ["test", "slow-tests"].contains(name),
                    "{}: {name}",
                    platform.name
                );
            }
        }
        assert_eq!(PLATFORMS[2].gate_checks, "");
    }

    // AC: CE-08T.2
    #[test]
    fn the_entry_round_trips_through_json() -> TestResult {
        for platform in &PLATFORMS {
            let json = serde_json::to_string(platform)?;
            let entry = entry_from_env(|_| Some(json.clone()))?;
            assert_eq!(entry.name, platform.name);
            assert_eq!(entry.shards, platform.shards);
            assert_eq!(entry.gate_checks, platform.gate_checks);
            assert_eq!(entry.browsers_path, platform.browsers_path);
            assert_eq!(serde_json::to_string(&entry)?, json);
        }
        assert!(entry_from_env(|_| None).is_err());
        assert!(entry_from_env(|_| Some("[]".to_owned())).is_err());
        Ok(())
    }

    #[test]
    fn the_matrix_goes_to_stdout_and_the_step_outputs() -> TestResult {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("output");
        let mut out = Vec::new();
        let selected = select("schedule", &Value::Null, ALL);
        write_matrix(&selected, Some(file.as_os_str()), &mut out)?;
        let printed = String::from_utf8(out)?;
        assert!(printed.starts_with("[{\"name\":\"windows\""), "{printed}");
        let written = std::fs::read_to_string(&file)?;
        assert_eq!(written, format!("matrix={printed}"));
        assert_eq!(written.lines().count(), 1);
        assert!(written.starts_with("matrix=["));
        Ok(())
    }

    // AC: CE-08R.6
    #[test]
    fn all_lists_every_os_of_a_release() {
        let listed: Vec<&str> = all().into_iter().map(|platform| platform.name).collect();
        assert_eq!(listed, ["windows", "macos", "macos-intel", "linux"]);
        for platform in all() {
            for check in ["test", "slow-tests"] {
                assert!(
                    platform.checks.split(',').any(|c| c == check),
                    "{} does not run {check}",
                    platform.name
                );
            }
        }
    }

    #[test]
    fn no_platforms_run_selects_linux() {
        let everything = json!({"inputs": {"windows": true, "macos": true, "macos_intel": true,
            "linux": true}});
        assert!(!names("schedule", &Value::Null, ALL).contains(&"linux"));
        assert!(!names("workflow_dispatch", &everything, ALL).contains(&"linux"));
        let label = json!({"action": "labeled", "label": {"name": "linux"}});
        assert!(!names("pull_request", &label, ALL).contains(&"linux"));
        for action in ["opened", "synchronize", "reopened"] {
            let push = json!({"action": action});
            assert!(
                !names("pull_request", &push, ALL).contains(&"linux"),
                "{action}"
            );
        }
    }

    #[test]
    fn the_all_flag_writes_every_entry() -> TestResult {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("output");
        let mut out = Vec::new();
        assert!(run(Path::new("."), true, Some(file.as_os_str()), &mut out)?);
        let written = std::fs::read_to_string(&file)?;
        let json = written.strip_prefix("matrix=").ok_or("no matrix=")?;
        let entries: Vec<Value> = serde_json::from_str(json.trim_end())?;
        assert_eq!(entries.len(), 4);
        Ok(())
    }
}
