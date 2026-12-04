//! The CI subcommands of `cargo xtask slow-tests`: the jobs of the slow-test workflow, each one a
//! module. They run only under GitHub Actions and write what the next job needs to
//! `$GITHUB_OUTPUT` ([`crate::github_output`]).
//!
//! - [`plan`]: decides whether the run needs the slow tests, computes their input hash and says
//!   whether to look up a cached pass. Outputs `needed`, `reason`, `hash`, `lookup`.
//! - [`build`]: builds the slow tests once into a nextest archive, writes the expected tests (a [`crate::shards::plan::Plan`]) and
//!   outputs the shard `matrix` ([`crate::shards::matrix`]).
//! - [`shard`]: runs one matrix entry (a heavy test or a slice of the rest) from the archive and
//!   writes its `JUnit` to `target/nextest/slow/junit.xml`.
//! - [`verdict`]: the required check `slow-tests`: one verdict from the plan, the job results, the
//!   expected tests and every shard's `JUnit` (read by [`inputs`]), and whether to store the
//!   pass [`marker`].
//!
//! The shard and verdict logic is shared with the platforms jobs: it lives in [`crate::shards`].
//!
//! The runner is described by `RUNNER_OS` and `RUNNER_ARCH`, which GitHub Actions sets.

use crate::checks::slow::hash::Runner;
use crate::{Error, Result};

pub mod build;
pub mod inputs;
pub mod marker;
pub mod plan;
pub mod shard;
pub mod verdict;

/// The runner of this job, from `RUNNER_OS` and `RUNNER_ARCH`.
///
/// # Errors
///
/// Fails when one of the variables is not set.
pub fn runner_from_env() -> Result<Runner> {
    runner_from_vars(|name| std::env::var(name).ok())
}

fn runner_from_vars(var: impl Fn(&str) -> Option<String>) -> Result<Runner> {
    let required = |name: &str| {
        var(name).ok_or_else(|| Error::Missing {
            what: format!("environment variable {name} under GitHub Actions"),
        })
    };
    Ok(Runner {
        os: required("RUNNER_OS")?,
        arch: required("RUNNER_ARCH")?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_runner_comes_from_both_variables() {
        let runner = runner_from_vars(|name| match name {
            "RUNNER_OS" => Some("Linux".to_owned()),
            "RUNNER_ARCH" => Some("X64".to_owned()),
            _ => None,
        });
        assert_eq!(
            runner.ok(),
            Some(Runner {
                os: "Linux".to_owned(),
                arch: "X64".to_owned()
            })
        );
    }

    #[test]
    fn a_missing_variable_is_an_error() {
        let error = runner_from_vars(|name| (name == "RUNNER_OS").then(|| "Linux".to_owned()));
        assert!(
            error
                .err()
                .is_some_and(|e| e.to_string().contains("RUNNER_ARCH"))
        );
    }
}
