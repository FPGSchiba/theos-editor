//! `cargo xtask generator-check -- <command…>`: runs the conformance check of a generator
//! (`docs/generators.md`) and prints one line per broken rule.

use std::ffi::OsString;
use std::io::Write;
use std::time::Duration;

use theos_gen_protocol::conformance;

/// Checks the generator `command` and writes the report: `note: …` lines, one `rule: detail` line
/// per violation, then `pass` or `FAIL`. Says whether the generator passed.
///
/// # Errors
/// When writing to `out` fails.
pub fn run(
    command: &[OsString],
    recipe: Option<&str>,
    timeout: Duration,
    out: &mut dyn Write,
) -> std::io::Result<bool> {
    let report = conformance::check(command, recipe, timeout);
    for note in &report.notes {
        writeln!(out, "note: {note}")?;
    }
    for violation in &report.violations {
        writeln!(out, "{}: {}", violation.rule, violation.detail)?;
    }
    let passed = report.passed();
    writeln!(out, "{}", if passed { "pass" } else { "FAIL" })?;
    Ok(passed)
}
