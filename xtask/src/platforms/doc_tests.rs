//! The doc tests of the `test` check, which nextest cannot run. `platforms build` runs them right
//! after the tests archive, with the same selection, so cargo reuses that build and only rustdoc
//! compiles the doc tests. Their outcome goes into the plan, not into the result of the build job:
//! a failing doc test must not stop the shards; the verdict judges it with `test`.

use crate::checks::cargo_cmds::doc_tests;
use crate::process::CargoCommand;
use crate::scope::{self, Scope};
use crate::verdict::Check;

/// The commands of the doc tests under `scope`: [`doc_tests`] for the packages `test` tests, or
/// `None` when the scope does not run `test` at all.
#[must_use]
pub fn commands(scope: &Scope) -> Option<Vec<CargoCommand>> {
    scope::runs(scope, Check::Test).then(|| doc_tests(scope::test_packages(scope)))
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
