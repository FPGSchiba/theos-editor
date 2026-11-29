//! `cargo xtask platforms`: the operating systems a `platforms` run tests.
//!
//! The workflow asks this command for the OS entries of its run and gets them as a JSON matrix in
//! the step outputs, so a run lists only the jobs it runs and no skipped job covers the real job
//! of another run on a pull request.

use std::ffi::OsStr;
use std::io::Write;

use serde::Serialize;
use serde_json::Value;

use crate::github_output::{append_output, not_set};
use crate::{Error, Result};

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
}

/// Every platform, in the order a run lists them.
pub const PLATFORMS: [Platform; 4] = [
    Platform {
        name: "windows",
        runner: "windows-latest",
        checks: "clippy,test,slow-tests,lints,ac-trace,ui",
        ui: true,
        browsers_path: "~/AppData/Local/ms-playwright",
    },
    Platform {
        name: "macos",
        runner: "macos-latest",
        checks: "clippy,test,slow-tests,lints,ac-trace,ui",
        ui: true,
        browsers_path: "~/Library/Caches/ms-playwright",
    },
    Platform {
        name: "macos-intel",
        runner: "macos-15-intel",
        checks: "test,slow-tests",
        ui: false,
        browsers_path: "",
    },
    Platform {
        name: "linux",
        runner: "ubuntu-latest",
        checks: "test,slow-tests,ui",
        ui: true,
        browsers_path: "~/.cache/ms-playwright",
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
/// true; a pull request the one its label names, `windows` or `macos` only; anything else none.
/// `linux` is never selected: it runs in the release workflow only (see [`all`]).
#[must_use]
pub fn select(event_name: &str, payload: &Value) -> Vec<&'static Platform> {
    let named = |name: &str| PLATFORMS.iter().find(|platform| platform.name == name);
    let selected: Vec<&'static Platform> = match event_name {
        "schedule" => ["windows", "macos"].into_iter().filter_map(named).collect(),
        "workflow_dispatch" => PLATFORMS
            .iter()
            .filter(|platform| input_is_true(payload, &platform.name.replace('-', "_")))
            .collect(),
        "pull_request" => payload
            .pointer("/label/name")
            .and_then(Value::as_str)
            .filter(|name| matches!(*name, "windows" | "macos"))
            .and_then(named)
            .into_iter()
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
/// the selection is the schedule's. With `all` every platform is written and the event is not
/// read. Always succeeds, so returns `true`.
///
/// # Errors
///
/// Fails when the event file cannot be read or parsed, when `out` or the step output file cannot
/// be written, and under GitHub Actions when there is no step output file: the jobs that wait
/// for the matrix would not run, and the run would end green without testing anything.
pub fn run(all: bool, output_file: Option<&OsStr>, out: &mut dyn Write) -> Result<bool> {
    if std::env::var("GITHUB_ACTIONS").as_deref() == Ok("true") && output_file.is_none() {
        return Err(not_set());
    }
    if all {
        write_matrix(&self::all(), output_file, out)?;
        return Ok(true);
    }
    let (name, payload) = match (
        std::env::var("GITHUB_EVENT_NAME"),
        std::env::var_os("GITHUB_EVENT_PATH"),
    ) {
        (Ok(name), Some(path)) => {
            let text = std::fs::read_to_string(&path).map_err(|source| Error::Io {
                path: path.clone().into(),
                source,
            })?;
            let payload = serde_json::from_str(&text).map_err(|error| Error::Parse {
                what: "the GitHub event payload".to_owned(),
                message: error.to_string(),
            })?;
            (name, payload)
        }
        _ => ("schedule".to_owned(), Value::Null),
    };
    write_matrix(&select(&name, &payload), output_file, out)?;
    Ok(true)
}

/// Writes `platforms` as compact JSON to `out` and, when there is an `output_file`, as
/// `matrix=<json>` to it.
fn write_matrix(
    platforms: &[&'static Platform],
    output_file: Option<&OsStr>,
    out: &mut dyn Write,
) -> Result<()> {
    let json = serde_json::to_string(platforms).map_err(|error| Error::Parse {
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

    type TestResult = std::result::Result<(), Box<dyn std::error::Error>>;

    fn names(event: &str, payload: &Value) -> Vec<&'static str> {
        select(event, payload)
            .into_iter()
            .map(|platform| platform.name)
            .collect()
    }

    #[test]
    fn the_schedule_runs_windows_and_macos() {
        assert_eq!(names("schedule", &Value::Null), ["windows", "macos"]);
    }

    #[test]
    fn a_manual_run_reads_string_and_boolean_inputs() {
        let strings =
            json!({"inputs": {"windows": "true", "macos": "false", "macos_intel": "true"}});
        let booleans = json!({"inputs": {"windows": true, "macos": false, "macos_intel": true}});
        for payload in [strings, booleans] {
            assert_eq!(
                names("workflow_dispatch", &payload),
                ["windows", "macos-intel"]
            );
        }
        assert_eq!(names("workflow_dispatch", &json!({})), NONE);
    }

    #[test]
    fn a_pull_request_runs_the_platform_its_label_names() {
        let label = |name: &str| json!({"action": "labeled", "label": {"name": name}});
        assert_eq!(names("pull_request", &label("macos")), ["macos"]);
        assert_eq!(names("pull_request", &label("windows")), ["windows"]);
        assert_eq!(names("pull_request", &label("approved")), NONE);
        assert_eq!(names("pull_request", &label("macos-intel")), NONE);
        assert_eq!(names("pull_request", &json!({"action": "opened"})), NONE);
    }

    #[test]
    fn any_other_event_runs_nothing() {
        assert_eq!(names("push", &json!({"label": {"name": "windows"}})), NONE);
    }

    #[test]
    fn an_entry_serializes_with_kebab_case_names() -> TestResult {
        let json = serde_json::to_value(&PLATFORMS[0])?;
        assert_eq!(
            json,
            json!({"name": "windows", "runner": "windows-latest",
                "checks": "clippy,test,slow-tests,lints,ac-trace,ui", "ui": true,
                "browsers-path": "~/AppData/Local/ms-playwright"})
        );
        Ok(())
    }

    #[test]
    fn the_matrix_goes_to_stdout_and_the_step_outputs() -> TestResult {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("output");
        let mut out = Vec::new();
        write_matrix(
            &select("schedule", &Value::Null),
            Some(file.as_os_str()),
            &mut out,
        )?;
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
        assert!(!names("schedule", &Value::Null).contains(&"linux"));
        assert!(!names("workflow_dispatch", &everything).contains(&"linux"));
        let label = json!({"action": "labeled", "label": {"name": "linux"}});
        assert!(!names("pull_request", &label).contains(&"linux"));
    }

    #[test]
    fn the_all_flag_writes_every_entry() -> TestResult {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("output");
        let mut out = Vec::new();
        assert!(run(true, Some(file.as_os_str()), &mut out)?);
        let written = std::fs::read_to_string(&file)?;
        let json = written.strip_prefix("matrix=").ok_or("no matrix=")?;
        let entries: Vec<Value> = serde_json::from_str(json.trim_end())?;
        assert_eq!(entries.len(), 4);
        Ok(())
    }
}
