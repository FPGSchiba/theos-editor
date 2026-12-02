//! `theos-mcp --version` (CE-08R.5).

use std::process::Command;

use crate::common::TestResult;

// AC: CE-08R.5
#[test]
fn theos_mcp_version_names_version_commit_schema_and_protocol() -> TestResult {
    let head = Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()?;
    let head = String::from_utf8(head.stdout)?.trim().to_owned();
    let output = Command::new(env!("CARGO_BIN_EXE_theos-mcp"))
        .arg("--version")
        .output()?;
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout)?;
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 4, "{text}");
    assert_eq!(lines[0], concat!("theos-mcp ", env!("CARGO_PKG_VERSION")));
    assert_eq!(lines[1], format!("commit {head}"));
    assert_eq!(lines[2], "schema_version 1");
    assert_eq!(lines[3], "generator protocol 1");
    Ok(())
}
