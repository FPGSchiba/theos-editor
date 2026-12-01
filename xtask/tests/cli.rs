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
