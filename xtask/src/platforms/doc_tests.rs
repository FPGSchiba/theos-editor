//! `platforms doc-tests`: the doc tests of the `test` check, which nextest cannot run. They run in
//! the `checks` job of a platform with the packages the scope of the run tests.

use std::io::Write;
use std::path::Path;

use crate::Result;
use crate::checks::cargo_cmds::{doc_tests, run_cargo_check};
use crate::ci::CiEvent;
use crate::process::CargoCommand;
use crate::scope::{self, Scope};
use crate::verdict::{Check, Verdict};

/// The commands of the doc tests under `scope`: [`doc_tests`] for the packages `test` tests, or
/// `None` when the scope does not run `test` at all.
#[must_use]
pub fn commands(scope: &Scope) -> Option<Vec<CargoCommand>> {
    scope::runs(scope, Check::Test).then(|| doc_tests(scope::test_packages(scope)))
}

/// Runs the doc tests the scope of this run asks for in `root`; with a scope that does not run
/// `test` the check is not needed, with the scope's reason. `every` is a release run.
///
/// # Errors
///
/// Fails when cargo cannot be started. Failing doc tests are a finding, not an error.
pub fn run(
    root: &Path,
    ci: Option<&CiEvent>,
    every: bool,
    _out: &mut dyn Write,
) -> Result<Verdict> {
    let scope = scope::for_run(root, ci, every);
    match commands(&scope) {
        Some(commands) => run_cargo_check(root, Check::Test, &commands),
        None => Ok(Verdict::not_needed(
            Check::Test,
            scope::not_needed_reason(&scope),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(commands: Option<Vec<CargoCommand>>) -> Vec<Vec<String>> {
        commands
            .unwrap_or_default()
            .into_iter()
            .map(|command| command.args)
            .collect()
    }

    // AC: CE-08T.2
    #[test]
    fn doc_tests_follow_the_test_scope() {
        let every = Scope::Every { note: None };
        assert_eq!(
            args(commands(&every)),
            [["test", "--doc", "--workspace", "--locked"]]
        );
        assert_eq!(
            args(commands(&Scope::GateDocs)),
            [["test", "--doc", "-p", "xtask", "--locked"]]
        );
        assert!(commands(&Scope::DocsOnly).is_none());
    }
}
