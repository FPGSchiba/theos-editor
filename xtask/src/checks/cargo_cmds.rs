//! The checks that are one or two cargo commands: `fmt`, `clippy`, `test`, `docs` and `deny`,
//! and the command of `slow-tests`, which [`crate::checks::slow`] runs when it is needed.
//!
//! The commands are `docs/gate.md` §1, with `--locked` where cargo takes it. The same lists run
//! locally and in CI, which is what makes the verdicts the same (CE-08.4). Cargo and the tools
//! write their own output to the terminal; a command that exits non-zero is one finding that
//! names it.

use std::io::Write;
use std::path::Path;

use crate::ci::CiEvent;
use crate::process::{CargoCommand, run_cargo};
use crate::verdict::{Check, Finding, Verdict};
use crate::{Error, Result};

/// The package of the gate itself, the crate this file belongs to. `slow` leaves it out of the
/// members with slow tests, and [`Packages::Gate`] tests only it.
pub const GATE_PACKAGE: &str = "xtask";

/// Which packages the `test` check tests.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Packages {
    /// The whole workspace, with the engine feature.
    Workspace,
    /// The gate package ([`GATE_PACKAGE`]) only, for a change to gate documents.
    Gate,
}

fn cargo(args: &[&str]) -> CargoCommand {
    CargoCommand {
        args: args.iter().map(|arg| (*arg).to_owned()).collect(),
        env: Vec::new(),
        env_remove: Vec::new(),
    }
}

/// `cargo fmt --all --check`.
#[must_use]
pub fn fmt() -> Vec<CargoCommand> {
    vec![cargo(&["fmt", "--all", "--check"])]
}

/// `cargo clippy --workspace --all-targets --locked -- -D warnings`, then the same with
/// `--features theos-editor/engine`, so the feature is built too (CE-32.3). The feature is
/// switched on across the workspace, not with `-p`, so the dependencies are unified as in the
/// first run and nothing shared is built twice.
#[must_use]
pub fn clippy() -> Vec<CargoCommand> {
    vec![
        cargo(&[
            "clippy",
            "--workspace",
            "--all-targets",
            "--locked",
            "--",
            "-D",
            "warnings",
        ]),
        cargo(&[
            "clippy",
            "--workspace",
            "--all-targets",
            "--features",
            "theos-editor/engine",
            "--locked",
            "--",
            "-D",
            "warnings",
        ]),
    ]
}

/// `cargo nextest run --workspace --features theos-editor/engine --locked --profile <ci|default>
/// -E 'package(theos-editor)'` (CE-32.3: the feature across the workspace, so nothing shared is
/// rebuilt, and only the tests of `theos-editor`), then
/// `cargo nextest run --workspace --locked --profile <same>`, then
/// `cargo test --doc --workspace --locked`. The full run comes second so that its report is the
/// one left in `target/nextest/<profile>/junit.xml`, which `ac-trace` reads; the filtered run
/// writes to the same file. The profile is `ci` when `ci` is true. Both profiles leave out the
/// slow tests, which [`slow_tests`] runs.
///
/// For [`Packages::Gate`] it is `cargo nextest run -p xtask --locked --profile <same>`, then
/// `cargo test --doc -p xtask --locked`.
#[must_use]
pub fn test(ci: bool, packages: Packages) -> Vec<CargoCommand> {
    let profile = if ci { "ci" } else { "default" };
    match packages {
        Packages::Workspace => test_workspace(profile),
        Packages::Gate => vec![cargo(&[
            "nextest",
            "run",
            "-p",
            GATE_PACKAGE,
            "--locked",
            "--profile",
            profile,
        ])]
        .into_iter()
        .chain(doc_tests(packages))
        .collect(),
    }
}

/// The commands of the whole-workspace `test` check; see [`test`](fn@test).
fn test_workspace(profile: &str) -> Vec<CargoCommand> {
    vec![
        cargo(&[
            "nextest",
            "run",
            "--workspace",
            "--features",
            "theos-editor/engine",
            "--locked",
            "--profile",
            profile,
            "-E",
            "package(theos-editor)",
        ]),
        cargo(&[
            "nextest",
            "run",
            "--workspace",
            "--locked",
            "--profile",
            profile,
        ]),
    ]
    .into_iter()
    .chain(doc_tests(Packages::Workspace))
    .collect()
}

/// The doc tests of `packages`: `cargo test --doc --workspace --locked`, or
/// `cargo test --doc -p xtask --locked` for [`Packages::Gate`]. Nextest cannot run them, so `test`
/// and `platforms doc-tests` both run these.
#[must_use]
pub fn doc_tests(packages: Packages) -> Vec<CargoCommand> {
    vec![match packages {
        Packages::Workspace => cargo(&["test", "--doc", "--workspace", "--locked"]),
        Packages::Gate => cargo(&["test", "--doc", "-p", GATE_PACKAGE, "--locked"]),
    }]
}

/// `cargo nextest run --locked -p <package>… --profile slow --no-tests=warn`: the slow tests, the
/// ones the profiles of [`test`](fn@test) leave out (`gate/nextest.toml`), locally and in CI alike.
/// `packages` are the members with slow tests ([`crate::checks::slow::slow_packages`]); building
/// only them keeps every place that runs the slow tests on one build selection, and needs no
/// build of the other members (the Tauri app). The `slow-tests` check ([`crate::checks::slow`])
/// decides whether these run.
#[must_use]
pub fn slow_tests(packages: &[&str]) -> Vec<CargoCommand> {
    let mut args = vec!["nextest", "run", "--locked"];
    for package in packages {
        args.extend(["-p", package]);
    }
    args.extend(["--profile", "slow", "--no-tests=warn"]);
    vec![cargo(&args)]
}

/// `cargo doc --workspace --no-deps --locked` with `RUSTDOCFLAGS=-D warnings` on the child.
#[must_use]
pub fn docs() -> Vec<CargoCommand> {
    vec![CargoCommand {
        env: vec![("RUSTDOCFLAGS".to_owned(), "-D warnings".to_owned())],
        ..cargo(&["doc", "--workspace", "--no-deps", "--locked"])
    }]
}

/// `cargo deny --locked check`: licences, advisories, bans and sources, with `deny.toml`.
#[must_use]
pub fn deny() -> Vec<CargoCommand> {
    vec![cargo(&["deny", "--locked", "check"])]
}

/// The commands of a check, or `None` for a check that is not a cargo command. `Test` takes its
/// profile from the run (`ci` under GitHub Actions, `default` otherwise) and its packages from
/// `packages`.
fn commands_for(
    check: Check,
    ci: Option<&CiEvent>,
    packages: Packages,
) -> Option<Vec<CargoCommand>> {
    match check {
        Check::Fmt => Some(fmt()),
        Check::Clippy => Some(clippy()),
        Check::Test => Some(test(ci.is_some(), packages)),
        Check::Docs => Some(docs()),
        Check::Deny => Some(deny()),
        _ => None,
    }
}

/// Runs the cargo check `check` in `root`: all of its commands, in order.
///
/// Under GitHub Actions (`ci`) the tests use the nextest profile `ci`. `_out` is not written to:
/// cargo's own output goes straight to the terminal and the caller writes the verdict.
///
/// # Errors
///
/// Fails when `check` is not one of `fmt`, `clippy`, `test`, `docs` and `deny`, or when cargo
/// cannot be started. A command that runs and fails is a finding, not an error.
pub fn run(
    check: Check,
    root: &Path,
    ci: Option<&CiEvent>,
    packages: Packages,
    _out: &mut dyn Write,
) -> Result<Verdict> {
    let cmds = commands_for(check, ci, packages).ok_or_else(|| Error::Missing {
        what: format!("cargo commands for the `{}` check", check.name()),
    })?;
    run_cargo_check(root, check, &cmds)
}

/// Runs every command of `cmds` in `root`, even after one has failed, so one run shows all that
/// is wrong. Each command that exits non-zero is one finding that names it.
///
/// # Errors
///
/// Fails when cargo cannot be started.
pub fn run_cargo_check(root: &Path, check: Check, cmds: &[CargoCommand]) -> Result<Verdict> {
    run_commands(check, cmds, |cmd| run_cargo(root, cmd))
}

fn run_commands(
    check: Check,
    cmds: &[CargoCommand],
    mut run: impl FnMut(&CargoCommand) -> Result<bool>,
) -> Result<Verdict> {
    let mut findings = Vec::new();
    for cmd in cmds {
        if !run(cmd)? {
            findings.push(Finding::new(format!(
                "`{}` failed; its output is above",
                describe(cmd)
            )));
        }
    }
    Ok(Verdict::with(check, findings))
}

/// The command as a person would type it: the environment, `cargo`, and the arguments.
fn describe(cmd: &CargoCommand) -> String {
    let env = cmd
        .env
        .iter()
        .map(|(key, value)| format!("{key}=\"{value}\""));
    env.chain(std::iter::once("cargo".to_owned()))
        .chain(cmd.args.iter().cloned())
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    type TestResult = crate::Result<()>;

    fn cmd(args: &[&str], env: &[(&str, &str)]) -> CargoCommand {
        CargoCommand {
            args: args.iter().map(|arg| (*arg).to_owned()).collect(),
            env: env
                .iter()
                .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
                .collect(),
            env_remove: Vec::new(),
        }
    }

    // AC: CE-08.4
    #[test]
    fn commands_match_gate_md() {
        assert_eq!(fmt(), [cmd(&["fmt", "--all", "--check"], &[])]);
        assert_eq!(
            clippy(),
            [
                cmd(
                    &[
                        "clippy",
                        "--workspace",
                        "--all-targets",
                        "--locked",
                        "--",
                        "-D",
                        "warnings"
                    ],
                    &[]
                ),
                cmd(
                    &[
                        "clippy",
                        "--workspace",
                        "--all-targets",
                        "--features",
                        "theos-editor/engine",
                        "--locked",
                        "--",
                        "-D",
                        "warnings"
                    ],
                    &[]
                ),
            ]
        );
    }

    // AC: CE-08.4
    #[test]
    fn test_and_other_commands_match_gate_md() {
        assert_eq!(
            test(true, Packages::Workspace),
            [
                cmd(
                    &[
                        "nextest",
                        "run",
                        "--workspace",
                        "--features",
                        "theos-editor/engine",
                        "--locked",
                        "--profile",
                        "ci",
                        "-E",
                        "package(theos-editor)"
                    ],
                    &[]
                ),
                cmd(
                    &[
                        "nextest",
                        "run",
                        "--workspace",
                        "--locked",
                        "--profile",
                        "ci"
                    ],
                    &[]
                ),
                cmd(&["test", "--doc", "--workspace", "--locked"], &[]),
            ]
        );
        assert_eq!(
            test(false, Packages::Workspace),
            [
                cmd(
                    &[
                        "nextest",
                        "run",
                        "--workspace",
                        "--features",
                        "theos-editor/engine",
                        "--locked",
                        "--profile",
                        "default",
                        "-E",
                        "package(theos-editor)"
                    ],
                    &[]
                ),
                cmd(
                    &[
                        "nextest",
                        "run",
                        "--workspace",
                        "--locked",
                        "--profile",
                        "default"
                    ],
                    &[]
                ),
                cmd(&["test", "--doc", "--workspace", "--locked"], &[]),
            ]
        );
        assert_eq!(
            slow_tests(&["theos-maps", "theos-map-format"]),
            [cmd(
                &[
                    "nextest",
                    "run",
                    "--locked",
                    "-p",
                    "theos-maps",
                    "-p",
                    "theos-map-format",
                    "--profile",
                    "slow",
                    "--no-tests=warn"
                ],
                &[]
            )]
        );
        assert_eq!(
            docs(),
            [cmd(
                &["doc", "--workspace", "--no-deps", "--locked"],
                &[("RUSTDOCFLAGS", "-D warnings")]
            )]
        );
        assert_eq!(deny(), [cmd(&["deny", "--locked", "check"], &[])]);
    }

    #[test]
    fn clippy_also_builds_the_engine_feature() {
        assert_eq!(
            clippy().get(1),
            Some(&cmd(
                &[
                    "clippy",
                    "--workspace",
                    "--all-targets",
                    "--features",
                    "theos-editor/engine",
                    "--locked",
                    "--",
                    "-D",
                    "warnings"
                ],
                &[]
            ))
        );
    }

    #[test]
    fn test_also_runs_the_engine_feature() {
        for (ci, profile) in [(true, "ci"), (false, "default")] {
            assert_eq!(
                test(ci, Packages::Workspace).first(),
                Some(&cmd(
                    &[
                        "nextest",
                        "run",
                        "--workspace",
                        "--features",
                        "theos-editor/engine",
                        "--locked",
                        "--profile",
                        profile,
                        "-E",
                        "package(theos-editor)"
                    ],
                    &[]
                ))
            );
        }
    }

    // AC: CE-08.4
    #[test]
    fn the_full_workspace_run_is_the_last_nextest_run_so_its_report_stays() {
        // Both runs write `target/nextest/<profile>/junit.xml`, which `ac-trace` reads for its
        // result column: the filtered run goes first, or every test outside `theos-editor`
        // would show no result.
        for ci in [true, false] {
            let nextest: Vec<CargoCommand> = test(ci, Packages::Workspace)
                .into_iter()
                .filter(|command| command.args.first().is_some_and(|arg| arg == "nextest"))
                .collect();
            let [filtered, full] = nextest.as_slice() else {
                panic!("expected two nextest runs, found {}", nextest.len());
            };
            assert!(filtered.args.contains(&"-E".to_owned()));
            assert!(!full.args.contains(&"-E".to_owned()));
            assert!(full.args.contains(&"--workspace".to_owned()));
        }
    }

    #[test]
    fn cargo_checks_have_commands_and_other_checks_have_none() {
        assert_eq!(
            commands_for(Check::Fmt, None, Packages::Workspace),
            Some(fmt())
        );
        assert_eq!(
            commands_for(Check::Clippy, None, Packages::Workspace),
            Some(clippy())
        );
        assert_eq!(
            commands_for(Check::Docs, None, Packages::Workspace),
            Some(docs())
        );
        assert_eq!(
            commands_for(Check::Deny, None, Packages::Workspace),
            Some(deny())
        );
        assert_eq!(commands_for(Check::Lints, None, Packages::Workspace), None);
        // `slow-tests` first decides whether to run its command (`checks::slow`).
        assert_eq!(
            commands_for(Check::SlowTests, None, Packages::Workspace),
            None
        );
        assert_eq!(commands_for(Check::Tools, None, Packages::Workspace), None);
    }

    #[test]
    fn test_uses_the_ci_profile_under_ci_and_the_default_profile_otherwise() {
        assert_eq!(
            commands_for(Check::Test, None, Packages::Workspace),
            Some(test(false, Packages::Workspace))
        );
        assert_eq!(
            commands_for(Check::Test, Some(&CiEvent::Other), Packages::Workspace),
            Some(test(true, Packages::Workspace))
        );
    }

    // AC: CE-08V.1
    #[test]
    fn test_for_the_gate_package_runs_xtask_only() {
        for (ci, profile) in [(true, "ci"), (false, "default")] {
            let commands = test(ci, Packages::Gate);
            assert_eq!(
                commands,
                [
                    cmd(
                        &[
                            "nextest",
                            "run",
                            "-p",
                            "xtask",
                            "--locked",
                            "--profile",
                            profile
                        ],
                        &[]
                    ),
                    cmd(&["test", "--doc", "-p", "xtask", "--locked"], &[]),
                ]
            );
            for command in &commands {
                assert!(!command.args.iter().any(|arg| arg == "--workspace"));
                assert!(!command.args.iter().any(|arg| arg == "--features"));
            }
        }
    }

    #[test]
    fn the_package_selection_reaches_the_test_commands() {
        assert_eq!(
            commands_for(Check::Test, None, Packages::Gate),
            Some(test(false, Packages::Gate))
        );
    }

    #[test]
    fn a_command_is_described_as_a_shell_user_would_type_it() {
        assert_eq!(
            describe(&clippy()[0]),
            "cargo clippy --workspace --all-targets --locked -- -D warnings"
        );
        assert_eq!(
            describe(&docs()[0]),
            "RUSTDOCFLAGS=\"-D warnings\" cargo doc --workspace --no-deps --locked"
        );
    }

    #[test]
    fn every_command_runs_and_each_failure_is_a_finding() -> TestResult {
        let cmds = test(true, Packages::Workspace);
        let mut seen = Vec::new();
        let verdict = run_commands(Check::Test, &cmds, |command| {
            seen.push(command.args[0].clone());
            // The first nextest run fails: the one without a filter expression.
            Ok(command.args[0] != "nextest" || command.args.contains(&"-E".to_owned()))
        })?;
        assert_eq!(seen, ["nextest", "nextest", "test"]);
        assert_eq!(verdict.check, Check::Test);
        assert_eq!(verdict.findings.len(), 1);
        let message = &verdict.findings[0].message;
        assert!(
            message.contains("cargo nextest run --workspace --locked --profile ci"),
            "{message}"
        );
        assert!(!verdict.passed());
        Ok(())
    }

    #[test]
    fn commands_that_all_succeed_pass() -> TestResult {
        let verdict = run_commands(Check::Fmt, &fmt(), |_| Ok(true))?;
        assert_eq!(verdict, Verdict::pass(Check::Fmt));
        Ok(())
    }

    #[test]
    fn a_command_that_cannot_run_is_an_error_not_a_finding() {
        let result = run_commands(Check::Fmt, &fmt(), |_| {
            Err(crate::Error::Missing {
                what: "cargo".to_owned(),
            })
        });
        assert!(
            matches!(&result, Err(crate::Error::Missing { what }) if what == "cargo"),
            "{result:?}"
        );
    }

    #[test]
    fn a_check_without_cargo_commands_cannot_be_run_here() {
        let mut out = Vec::new();
        let result = run(
            Check::Lints,
            std::path::Path::new("."),
            None,
            Packages::Workspace,
            &mut out,
        );
        assert!(
            matches!(&result, Err(crate::Error::Missing { .. })),
            "{result:?}"
        );
        assert_eq!(out, b"");
    }
}
