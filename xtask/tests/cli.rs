//! How `cargo xtask` tells a person that a check could not run: one line on stderr, exit code 2.

use std::error::Error;
use std::process::{Command, Output};

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

/// Runs xtask outside GitHub Actions with `args`, unless `configure` says otherwise.
fn xtask(args: &[&str], configure: impl FnOnce(&mut Command)) -> TestResult<Output> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_xtask"));
    command
        .args(args)
        .env_remove("GITHUB_ACTIONS")
        .env_remove("GITHUB_EVENT_NAME")
        .env_remove("GITHUB_EVENT_PATH");
    configure(&mut command);
    Ok(command.output()?)
}

#[test]
fn an_io_error_says_what_the_system_said_once() -> TestResult {
    let dir = tempfile::tempdir()?;
    let root = dir.path().join("no-such-root");
    let root = root.to_str().ok_or("temporary path is not UTF-8")?;
    let output = xtask(&["--root", root, "tools", "--print-install-spec"], |_| {})?;
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8(output.stderr)?;
    assert!(stderr.starts_with("error: "), "{stderr}");
    assert!(stderr.contains("tools.toml"), "{stderr}");
    // The message of `Error::Io` has the text of the operating system in it, and the source
    // of the error is that same text, so a printout of the whole chain says it twice.
    assert_eq!(stderr.matches("(os error").count(), 1, "{stderr}");
    assert_eq!(stderr.lines().count(), 1, "{stderr}");
    Ok(())
}

#[test]
fn an_error_with_a_context_keeps_the_context_and_the_cause() -> TestResult {
    let output = xtask(&["lints"], |command| {
        command.env("GITHUB_ACTIONS", "true");
    })?;
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8(output.stderr)?;
    assert_eq!(
        stderr.trim_end(),
        "error: cannot read the GitHub Actions event: missing environment variable \
         GITHUB_EVENT_NAME under GitHub Actions"
    );
    Ok(())
}

// AC: CE-08.4
#[test]
fn no_line_of_an_error_can_start_a_workflow_command() -> TestResult {
    // A revision name is text the caller controls, and git's complaint repeats it. The branch is
    // named so that the run reaches git whatever is checked out: CI checks out a detached HEAD.
    let output = xtask(
        &[
            "commit-msg",
            "--branch",
            "phase/P00-foundation-and-gate",
            "--base",
            "no-such\n::error::forged",
        ],
        |_| {},
    )?;
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8(output.stderr)?;
    assert!(stderr.contains("forged"), "{stderr}");
    assert!(stderr.starts_with("error: "), "{stderr}");
    for line in stderr.lines() {
        assert!(!line.starts_with("::"), "{stderr}");
    }
    Ok(())
}

#[test]
fn gate_rejects_names_it_cannot_select() -> TestResult {
    for (flag, name) in [
        ("--only", "approval"),
        ("--skip", "nope"),
        ("--only", "tools"),
    ] {
        let output = xtask(&["gate", flag, name], |_| {})?;
        assert_eq!(output.status.code(), Some(2), "{flag} {name}");
        let stderr = String::from_utf8(output.stderr)?;
        assert!(stderr.contains(name), "{stderr}");
    }
    let output = xtask(&["gate", "--only", "test", "--skip", "fmt"], |_| {})?;
    assert_eq!(output.status.code(), Some(2), "--only and --skip conflict");
    Ok(())
}

#[test]
fn the_release_table_prints_its_pins_for_the_install_action() -> TestResult {
    // The changelog action installs git-cliff with exactly this line; the gate's own line stays
    // the `[tools]` table.
    let root = env!("CARGO_MANIFEST_DIR");
    let root = std::path::Path::new(root).join("..");
    let root = root.to_str().ok_or("the root is not UTF-8")?;
    let spec = |args: &[&str]| -> TestResult<(Option<i32>, String)> {
        let mut all = vec!["--root", root, "tools", "--print-install-spec"];
        all.extend_from_slice(args);
        let output = xtask(&all, |_| {})?;
        Ok((output.status.code(), String::from_utf8(output.stdout)?))
    };
    let pins = xtask::release::config::release_pins(std::path::Path::new(root))?;
    let cliff = pins.get("git-cliff").ok_or("no git-cliff pin")?;
    let plz = pins.get("release-plz").ok_or("no release-plz pin")?;
    assert_eq!(
        spec(&["--table", "release", "--tool", "git-cliff"])?,
        (Some(0), format!("git-cliff@{cliff}\n"))
    );
    assert_eq!(
        spec(&["--table", "release"])?,
        (Some(0), format!("git-cliff@{cliff},release-plz@{plz}\n"))
    );
    let (code, gate) = spec(&[])?;
    assert_eq!(code, Some(0));
    assert!(gate.starts_with("cargo-nextest@"), "{gate}");
    // One gate tool alone, for the shard jobs, which run nothing but nextest; a release tool is
    // not one of the gate's.
    let gate_pins = xtask::tools::load_pins(std::path::Path::new(root))?;
    let nextest = gate_pins
        .iter()
        .find(|pin| pin.name == "cargo-nextest")
        .ok_or("no cargo-nextest pin")?;
    assert_eq!(
        spec(&["--tool", "cargo-nextest"])?,
        (Some(0), format!("cargo-nextest@{}\n", nextest.version))
    );
    assert_eq!(spec(&["--tool", "git-cliff"])?.0, Some(2));
    assert_eq!(spec(&["--table", "other"])?.0, Some(2));
    Ok(())
}

// AC: CE-08W.1
#[test]
fn pr_watch_help_names_the_interval() -> TestResult {
    let output = xtask(&["pr-watch", "--help"], |_| {})?;
    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8(output.stdout)?;
    assert!(stdout.contains("--interval"), "{stdout}");
    Ok(())
}

// AC: CE-08W.3
#[test]
fn an_interval_below_ten_seconds_is_refused() -> TestResult {
    let output = xtask(&["pr-watch", "7", "--interval", "9"], |_| {})?;
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8(output.stderr)?;
    assert!(stderr.contains("10"), "{stderr}");
    Ok(())
}
