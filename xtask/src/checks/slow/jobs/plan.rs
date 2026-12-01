//! `slow-tests plan`: does this run need the slow tests, what is their input hash, and is a
//! cached earlier pass worth looking up (spec §5.4, §5.5).

use std::io::Write;
use std::path::Path;

use crate::checks::slow::hash::{Runner, input_hash};
use crate::checks::slow::{NOT_NEEDED, members, needed_by};
use crate::ci::{CiEvent, PullRequestEvent};
use crate::github_output::append_output;
use crate::{Error, Result};

/// The reason of a push to `main`.
pub const PUSH_REASON: &str = "a push to main always runs the slow tests";
/// The reason of any other event that is not a pull request.
pub const OTHER_REASON: &str = "a manual or scheduled run always runs the slow tests";

/// What the run does about the slow tests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    /// Whether the slow tests run.
    pub needed: bool,
    /// Why, on one line.
    pub reason: String,
    /// The input hash; `None` when not needed or when it could not be computed.
    pub hash: Option<String>,
    /// Whether to look up a cached pass of this hash.
    pub lookup: bool,
}

/// A pull request asks `needed`; a push or any other event is always needed and never looked up:
/// they never run from cache (spec §5.5).
///
/// # Errors
///
/// Those of `needed`.
pub fn decide(
    event: &CiEvent,
    needed: impl FnOnce(&PullRequestEvent) -> Result<Option<String>>,
) -> Result<Plan> {
    let plan = |needed, reason: &str, lookup| Plan {
        needed,
        reason: reason.to_owned(),
        hash: None,
        lookup,
    };
    Ok(match event {
        CiEvent::PullRequest(pull_request) => match needed(pull_request)? {
            Some(reason) => plan(true, &reason, true),
            None => plan(false, NOT_NEEDED, false),
        },
        CiEvent::Push(_) => plan(true, PUSH_REASON, false),
        CiEvent::Other => plan(true, OTHER_REASON, false),
    })
}

/// [`decide`], then the hash when the slow tests are needed. When `hash` fails the slow tests
/// still run, without a cache: `out` gets `slow tests run without a cache: <error>`.
///
/// # Errors
///
/// Those of `needed`, or a failed write to `out`.
pub fn resolve(
    event: &CiEvent,
    needed: impl FnOnce(&PullRequestEvent) -> Result<Option<String>>,
    hash: impl FnOnce() -> Result<String>,
    out: &mut dyn Write,
) -> Result<Plan> {
    let mut plan = decide(event, needed)?;
    if plan.needed {
        match hash() {
            Ok(hash) => plan.hash = Some(hash),
            Err(error) => {
                plan.lookup = false;
                writeln!(out, "slow tests run without a cache: {error}").map_err(|source| {
                    Error::Io {
                        path: "stdout".into(),
                        source,
                    }
                })?;
            }
        }
    }
    Ok(plan)
}

/// Plans the run in `root` and writes `needed=`, `reason=`, `hash=` (empty when not needed) and
/// `lookup=` to the step output file `output`. `out` gets the line about a failed hash.
///
/// # Errors
///
/// Fails when the members or the changes cannot be read or the output cannot be written.
pub fn run(
    root: &Path,
    event: &CiEvent,
    runner: &Runner,
    output: &Path,
    out: &mut dyn Write,
) -> Result<()> {
    let members = members(root)?;
    let plan = resolve(
        event,
        |pull_request| needed_by(root, pull_request),
        || input_hash(root, &members, runner),
        out,
    )?;
    write_outputs(&plan, output)
}

fn write_outputs(plan: &Plan, output: &Path) -> Result<()> {
    let reason = plan.reason.replace(['\r', '\n'], " ");
    let hash = plan.hash.as_deref().unwrap_or("");
    append_output(output, &format!("needed={}", plan.needed))?;
    append_output(output, &format!("reason={reason}"))?;
    append_output(output, &format!("hash={hash}"))?;
    append_output(output, &format!("lookup={}", plan.lookup))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ci::PushEvent;
    use crate::git::testing::TestResult;

    fn pull_request() -> CiEvent {
        CiEvent::PullRequest(PullRequestEvent {
            action: "synchronize".into(),
            number: 1,
            title: String::new(),
            body: None,
            base_sha: "b".into(),
            head_sha: "h".into(),
            head_ref: "x".into(),
            label: None,
        })
    }

    fn never(_: &PullRequestEvent) -> Result<Option<String>> {
        panic!("a push or a manual run does not ask the pull request");
    }

    // AC: CE-08S.5
    #[test]
    fn a_push_and_a_manual_run_are_needed_and_never_looked_up() -> TestResult {
        let push = CiEvent::Push(PushEvent {
            before: "a".into(),
            after: "b".into(),
        });
        let plan = decide(&push, never)?;
        assert!(plan.needed && !plan.lookup);
        assert_eq!(plan.reason, PUSH_REASON);
        let plan = decide(&CiEvent::Other, never)?;
        assert!(plan.needed && !plan.lookup);
        assert_eq!(plan.reason, OTHER_REASON);
        Ok(())
    }

    // AC: CE-08S.4
    #[test]
    fn a_pull_request_that_needs_them_is_looked_up() -> TestResult {
        let plan = decide(&pull_request(), |_| Ok(Some("it changes maps".into())))?;
        assert!(plan.needed && plan.lookup);
        assert_eq!(plan.reason, "it changes maps");
        Ok(())
    }

    #[test]
    fn a_pull_request_that_cannot_change_them_is_not_needed() -> TestResult {
        let plan = decide(&pull_request(), |_| Ok(None))?;
        assert!(!plan.needed && !plan.lookup);
        assert_eq!(plan.reason, NOT_NEEDED);
        assert_eq!(plan.hash, None);
        Ok(())
    }

    #[test]
    fn the_outputs_are_one_line_each() -> TestResult {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("output");
        let plan = decide(&pull_request(), |_| Ok(Some("a\nb\r\nc".into())))?;
        write_outputs(&plan, &file)?;
        let text = std::fs::read_to_string(&file)?;
        assert_eq!(text.lines().count(), 4);
        assert!(text.contains("reason=a b  c\n"));
        assert!(text.contains("hash=\n"));
        Ok(())
    }

    #[test]
    fn the_hash_is_computed_only_when_needed() -> TestResult {
        let mut out = Vec::new();
        let plan = resolve(
            &pull_request(),
            |_| Ok(None),
            || panic!("not needed, no hash"),
            &mut out,
        )?;
        assert_eq!(plan.hash, None);
        let plan = resolve(&CiEvent::Other, never, || Ok("abc".into()), &mut out)?;
        assert_eq!(plan.hash.as_deref(), Some("abc"));
        Ok(())
    }

    #[test]
    fn a_failed_hash_runs_the_slow_tests_without_a_cache() -> TestResult {
        let mut out = Vec::new();
        let plan = resolve(
            &pull_request(),
            |_| Ok(Some("why".into())),
            || {
                Err(Error::Missing {
                    what: "a file".into(),
                })
            },
            &mut out,
        )?;
        assert!(plan.needed && !plan.lookup);
        assert_eq!(plan.hash, None);
        assert_eq!(
            String::from_utf8(out)?,
            "slow tests run without a cache: missing a file\n"
        );
        Ok(())
    }
}
