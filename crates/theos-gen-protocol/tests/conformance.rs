//! The conformance check against the fake process generator.

use std::ffi::OsString;
use std::time::Duration;

use theos_gen_protocol::conformance::{Report, check};

fn fake(mode: &str) -> Vec<OsString> {
    vec![
        OsString::from(env!("CARGO_BIN_EXE_theos-fake-generator")),
        OsString::from(mode),
    ]
}

fn report(mode: &str) -> Report {
    check(&fake(mode), None, Duration::from_secs(60))
}

// AC: CE-29.5
#[test]
fn the_conforming_fake_passes() {
    let report = report("ok");
    assert!(report.passed(), "{report:?}");
}

// AC: CE-29.5
#[test]
fn each_broken_mode_names_its_rule() {
    let table = [
        ("bad-json-line", "process.json"),
        ("missing-manifest", "process.manifest"),
        ("output-outside", "manifest.output-path"),
        ("bad-result-key", "manifest.result-key"),
        ("leftover-file", "out-dir.leftover"),
        ("wrong-echo", "manifest.echo"),
        ("bad-constraint", "manifest.constraint"),
        ("exit-nonzero", "process.exit"),
    ];
    for (mode, rule) in table {
        let report = report(mode);
        let rules: Vec<&str> = report.violations.iter().map(|v| v.rule).collect();
        assert_eq!(rules, [rule], "mode {mode}: {report:?}");
        assert!(!report.passed());
    }
}

// AC: CE-29.5
#[test]
fn an_unknown_recipe_is_a_violation() {
    let report = check(&fake("ok"), Some("nope"), Duration::from_secs(60));
    let rules: Vec<&str> = report.violations.iter().map(|v| v.rule).collect();
    assert_eq!(rules, ["conformance.no-recipe"]);
}

// AC: CE-29.5
#[test]
fn a_missing_command_fails_describe() {
    let command = [OsString::from("theos-no-such-generator-binary")];
    let report = check(&command, None, Duration::from_secs(5));
    let rules: Vec<&str> = report.violations.iter().map(|v| v.rule).collect();
    assert_eq!(rules, ["process.describe"]);
}

// AC: CE-29.5
#[test]
fn every_describe_violation_is_listed() {
    let report = report("bad-describe");
    let rules: Vec<&str> = report.violations.iter().map(|v| v.rule).collect();
    assert_eq!(
        rules,
        ["describe.name", "describe.recipe-ids"],
        "{report:?}"
    );
}
