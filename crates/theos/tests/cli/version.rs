//! `theos --version` and `theos -V` (CE-08R.5).

use std::path::Path;
use std::process::Command;

use crate::common::{Sandbox, TestResult, stdout};

/// The commit of the checkout the tests run in.
fn head() -> Result<String, Box<dyn std::error::Error>> {
    let output = Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()?;
    Ok(String::from_utf8(output.stdout)?.trim().to_owned())
}

// AC: CE-08R.5
#[test]
fn theos_version_names_version_commit_schema_and_protocol() -> TestResult {
    let sandbox = Sandbox::new()?;
    let output = sandbox.run(&["--version"], Path::new(env!("CARGO_MANIFEST_DIR")))?;
    assert!(output.status.success());
    let text = stdout(&output);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 4, "{text}");
    assert_eq!(lines[0], concat!("theos ", env!("CARGO_PKG_VERSION")));
    assert_eq!(lines[1], format!("commit {}", head()?));
    assert_eq!(lines[2], "schema_version 1");
    assert_eq!(lines[3], "generator protocol 1");
    Ok(())
}

#[test]
fn short_version_stays_one_line() -> TestResult {
    let sandbox = Sandbox::new()?;
    let output = sandbox.run(&["-V"], Path::new(env!("CARGO_MANIFEST_DIR")))?;
    assert_eq!(
        stdout(&output),
        concat!("theos ", env!("CARGO_PKG_VERSION"), "\n")
    );
    Ok(())
}
