//! `slow-tests verdict`: the required check `slow-tests` (spec §5.4). It gathers the plan, the
//! results of the build and shard jobs, the expected tests and every shard's `JUnit` into one
//! verdict, writes the table of every slow test to the job summary and decides whether this run
//! stores the pass marker of its input hash ([`super::marker`]).
//!
//! The inputs are read by [`super::inputs`]; the rules of [`decide`] are custom code, because
//! they are this check.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Write;
use std::path::Path;

use crate::Result;
use crate::checks::ac_trace::junit::{Case, CaseResult};
use crate::github_output::append_output;
use crate::report;
use crate::verdict::{Check, Finding, Verdict};

use super::inputs::gather;
use super::marker::{self, MARKER_PATH, Marker};
use super::matrix::TestId;

/// The result of a job, as GitHub gives `needs.<job>.result`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum JobResult {
    /// `success`.
    Success,
    /// `failure`.
    Failure,
    /// `cancelled`.
    Cancelled,
    /// `skipped`.
    Skipped,
    /// Any other text, including none; never a success.
    Unknown(String),
}

impl JobResult {
    /// The result named by `text`.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        match text {
            "success" => Self::Success,
            "failure" => Self::Failure,
            "cancelled" => Self::Cancelled,
            "skipped" => Self::Skipped,
            other => Self::Unknown(other.to_owned()),
        }
    }

    /// The result as GitHub names it; an unknown one is quoted.
    #[must_use]
    pub fn word(&self) -> String {
        match self {
            Self::Success => "success".to_owned(),
            Self::Failure => "failure".to_owned(),
            Self::Cancelled => "cancelled".to_owned(),
            Self::Skipped => "skipped".to_owned(),
            Self::Unknown(text) => format!("an unknown result `{text}`"),
        }
    }
}

/// Everything the verdict is made of.
#[derive(Clone, Debug)]
pub struct Inputs {
    /// The result of `slow-plan`.
    pub plan: JobResult,
    /// The result of `slow-build`.
    pub build: JobResult,
    /// The result of `slow-shard`, all its matrix jobs together.
    pub shards: JobResult,
    /// Whether the run needs the slow tests (the plan's `needed`).
    pub needed: bool,
    /// Why, from the plan.
    pub reason: String,
    /// Whether the cache had a pass of this hash.
    pub hit: bool,
    /// The input hash; `None` when the plan could not compute it, and then nothing is stored.
    pub hash: Option<String>,
    /// The restored pass marker, on a hit.
    pub marker: Option<Marker>,
    /// The tests the build listed.
    pub expected: Vec<TestId>,
    /// The cases of each shard's report, by the shard's entry id (the artifact folder name).
    pub reports: Vec<(String, Vec<Case>)>,
    /// An input that could not be read, each one a finding when it is needed.
    pub unreadable: Vec<String>,
}

/// What the verdict job does.
#[derive(Clone, Debug)]
pub struct Outcome {
    /// The verdict of `slow-tests`.
    pub verdict: Verdict,
    /// The markdown table of every expected test for the job summary; empty when no test ran.
    pub table: String,
    /// The marker to store: only when the tests ran and every check passed.
    pub store: Option<Marker>,
}

/// The verdict of `inputs`, for the run `here`, by these rules in order: a `slow-plan` that did
/// not succeed is red; not needed passes with the plan's reason; a cache hit passes and names the
/// run of the marker (red without a marker); a `slow-build` or `slow-shard` that did not succeed
/// is red; then every expected test must have run exactly once and passed, and no other test may
/// have run. A case that did not run ([`CaseResult::Skipped`]) does not count. On a full pass with
/// a hash, `store` is `here` with `tests` set to the number of expected tests.
#[must_use]
pub fn decide(inputs: &Inputs, here: &Marker) -> Outcome {
    let red = |findings| Outcome {
        verdict: Verdict::with(Check::SlowTests, findings),
        table: String::new(),
        store: None,
    };
    if inputs.plan != JobResult::Success {
        return red(vec![job_finding("slow-plan", &inputs.plan)]);
    }
    if !inputs.needed {
        return Outcome {
            verdict: Verdict::not_needed(Check::SlowTests, inputs.reason.clone()),
            table: String::new(),
            store: None,
        };
    }
    if inputs.hit {
        return match &inputs.marker {
            Some(pass) => {
                let mut verdict = Verdict::pass(Check::SlowTests);
                verdict.notes.push(format!(
                    "passed from cache: {} slow tests passed in {} at commit {}",
                    pass.tests, pass.run_url, pass.commit
                ));
                Outcome {
                    verdict,
                    table: String::new(),
                    store: None,
                }
            }
            None => red(std::iter::once(Finding::new(
                "the cache had a pass of this hash, but no readable pass marker",
            ))
            .chain(inputs.unreadable.iter().map(Finding::new))
            .collect()),
        };
    }
    let failed_jobs: Vec<Finding> = [
        ("slow-build", &inputs.build),
        ("slow-shard", &inputs.shards),
    ]
    .into_iter()
    .filter(|(_, result)| **result != JobResult::Success)
    .map(|(job, result)| job_finding(job, result))
    .collect();
    if !failed_jobs.is_empty() {
        return red(failed_jobs);
    }
    let runs = runs_by_test(&inputs.reports);
    let mut findings: Vec<Finding> = inputs.unreadable.iter().map(Finding::new).collect();
    findings.extend(
        inputs
            .expected
            .iter()
            .filter_map(|test| expected_finding(test, runs_of(&runs, test))),
    );
    findings.extend(
        runs.iter()
            .filter(|(test, _)| !inputs.expected.contains(test))
            .map(|(test, shards)| {
                Finding::new(format!(
                    "{} ran in {} but is not an expected slow test",
                    show(test),
                    shard_list(shards)
                ))
            }),
    );
    let table = table(&inputs.expected, &runs);
    let mut verdict = Verdict::with(Check::SlowTests, findings);
    let hash = inputs.hash.as_deref().filter(|hash| !hash.is_empty());
    let store = (verdict.passed() && hash.is_some()).then(|| Marker {
        tests: inputs.expected.len(),
        ..here.clone()
    });
    if verdict.passed() {
        verdict
            .notes
            .push(format!("{} slow tests passed", inputs.expected.len()));
    }
    Outcome {
        verdict,
        table,
        store,
    }
}

/// Where each test ran: its shard and result, for every case that ran.
type Runs<'a> = BTreeMap<TestId, Vec<(&'a str, CaseResult)>>;

fn runs_by_test(reports: &[(String, Vec<Case>)]) -> Runs<'_> {
    let mut runs = Runs::new();
    for (shard, cases) in reports {
        for case in cases
            .iter()
            .filter(|case| case.result != CaseResult::Skipped)
        {
            let test = TestId {
                binary_id: case.binary_id.clone(),
                name: case.name.clone(),
            };
            runs.entry(test)
                .or_default()
                .push((shard.as_str(), case.result));
        }
    }
    runs
}

fn runs_of<'r, 'a>(runs: &'r Runs<'a>, test: &TestId) -> &'r [(&'a str, CaseResult)] {
    runs.get(test).map_or(&[], Vec::as_slice)
}

fn expected_finding(test: &TestId, runs: &[(&str, CaseResult)]) -> Option<Finding> {
    let message = match runs {
        [] => format!("{} did not run in any shard", show(test)),
        [(shard, CaseResult::Failed)] => format!("{} failed in {shard}", show(test)),
        [_] => return None,
        several => format!(
            "{} ran {} times, in {}",
            show(test),
            several.len(),
            shard_list(several)
        ),
    };
    Some(Finding::new(message))
}

fn job_finding(job: &str, result: &JobResult) -> Finding {
    Finding::new(format!("the job {job} ended with {}", result.word()))
}

/// A test as nextest shows it: binary id and name.
fn show(test: &TestId) -> String {
    format!("{} {}", test.binary_id, test.name)
}

fn shard_list(runs: &[(&str, CaseResult)]) -> String {
    runs.iter()
        .map(|(shard, _)| *shard)
        .collect::<Vec<_>>()
        .join(", ")
}

/// The markdown table of the job summary: one row per expected test with its shard and result.
fn table(expected: &[TestId], runs: &Runs<'_>) -> String {
    let mut text = format!(
        "### Slow tests\n\n{} tests\n\n| Test | Shard | Result |\n|---|---|---|\n",
        expected.len()
    );
    for test in expected {
        let (shard, result) = match runs_of(runs, test) {
            [] => ("-".to_owned(), "not run".to_owned()),
            [(shard, CaseResult::Failed)] => ((*shard).to_owned(), "failed".to_owned()),
            [(shard, _)] => ((*shard).to_owned(), "passed".to_owned()),
            several => (shard_list(several), format!("ran {} times", several.len())),
        };
        // Writing to a `String` cannot fail.
        let _ = writeln!(
            text,
            "| `{}` | {} | {result} |",
            cell(&show(test)),
            cell(&shard)
        );
    }
    text.push('\n');
    text
}

/// Text that cannot end a table cell or row.
fn cell(text: &str) -> String {
    text.replace('|', "\\|").replace(['\r', '\n'], " ")
}

/// Runs the verdict job in `root`: emits the verdict (annotations and the step summary), appends
/// the table to the summary, writes the marker and `store=true` to the step output file `output`
/// when it is to be stored (else `store=false`), and says whether the check passed.
///
/// # Errors
///
/// Fails when a `GITHUB_*` variable of the run is missing or an output cannot be written.
pub fn run(root: &Path, output: &Path, out: &mut dyn Write) -> Result<bool> {
    let var = |name: &str| std::env::var(name).ok();
    let here = marker::here(var)?;
    let outcome = decide(&gather(root, var), &here);
    report::emit(&outcome.verdict, true, out)?;
    if !outcome.table.is_empty() {
        report::append_summary(&outcome.table)?;
    }
    if let Some(pass) = &outcome.store {
        marker::write(&root.join(MARKER_PATH), pass)?;
        append_output(output, "store=true")?;
    } else {
        append_output(output, "store=false")?;
    }
    Ok(outcome.verdict.passed())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(name: &str) -> TestId {
        TestId {
            binary_id: "theos-maps::maps".to_owned(),
            name: name.to_owned(),
        }
    }

    fn case(name: &str, result: CaseResult) -> Case {
        Case {
            binary_id: "theos-maps::maps".to_owned(),
            name: name.to_owned(),
            result,
        }
    }

    fn here() -> Marker {
        Marker {
            run_url: "https://github.com/o/r/actions/runs/9".to_owned(),
            commit: "c0ffee".to_owned(),
            tests: 0,
        }
    }

    /// A run that needed the tests and ran them: every job succeeded.
    fn ran(expected: &[&str], reports: Vec<(&str, Vec<Case>)>) -> Inputs {
        Inputs {
            plan: JobResult::Success,
            build: JobResult::Success,
            shards: JobResult::Success,
            needed: true,
            reason: "theos-maps changed".to_owned(),
            hit: false,
            hash: Some("abc123".to_owned()),
            marker: None,
            expected: expected.iter().map(|name| id(name)).collect(),
            reports: reports
                .into_iter()
                .map(|(shard, cases)| (shard.to_owned(), cases))
                .collect(),
            unreadable: Vec::new(),
        }
    }

    fn full_pass() -> Inputs {
        ran(
            &["parity::slow_a", "recipes::slow_b"],
            vec![
                ("heavy-1", vec![case("parity::slow_a", CaseResult::Passed)]),
                ("slice-1", vec![case("recipes::slow_b", CaseResult::Passed)]),
            ],
        )
    }

    fn messages(outcome: &Outcome) -> String {
        outcome
            .verdict
            .findings
            .iter()
            .map(|finding| finding.message.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }

    // AC: CE-08S.3
    #[test]
    fn not_needed_passes_with_the_reason() {
        let inputs = Inputs {
            needed: false,
            reason: "no member with slow tests changed".to_owned(),
            build: JobResult::Skipped,
            shards: JobResult::Skipped,
            hash: None,
            ..ran(&[], Vec::new())
        };
        let outcome = decide(&inputs, &here());
        assert!(outcome.verdict.passed());
        assert_eq!(
            outcome.verdict.not_needed.as_deref(),
            Some("no member with slow tests changed")
        );
        assert_eq!(outcome.store, None);
    }

    // AC: CE-08S.3
    #[test]
    fn a_cache_hit_passes_with_the_run_that_passed() {
        let earlier = Marker {
            run_url: "https://github.com/o/r/actions/runs/5".to_owned(),
            commit: "beef".to_owned(),
            tests: 21,
        };
        let inputs = Inputs {
            hit: true,
            marker: Some(earlier),
            build: JobResult::Skipped,
            shards: JobResult::Skipped,
            ..ran(&[], Vec::new())
        };
        let outcome = decide(&inputs, &here());
        assert!(outcome.verdict.passed(), "{}", messages(&outcome));
        assert!(!outcome.verdict.is_not_needed());
        let notes = outcome.verdict.notes.join("\n");
        assert!(
            notes.contains("https://github.com/o/r/actions/runs/5"),
            "{notes}"
        );
        assert!(notes.contains("beef"), "{notes}");
        assert_eq!(outcome.store, None);

        let without_marker = Inputs {
            marker: None,
            unreadable: vec!["the pass marker cannot be read".to_owned()],
            ..inputs
        };
        let outcome = decide(&without_marker, &here());
        assert!(!outcome.verdict.passed());
        assert!(
            messages(&outcome).contains("marker"),
            "{}",
            messages(&outcome)
        );
    }

    // AC: CE-08S.3
    // AC: CE-08S.4
    #[test]
    fn every_expected_test_passing_passes_and_stores() {
        let outcome = decide(&full_pass(), &here());
        assert!(outcome.verdict.passed(), "{}", messages(&outcome));
        assert_eq!(outcome.store, Some(Marker { tests: 2, ..here() }));
        assert!(
            outcome
                .table
                .contains("| `theos-maps::maps parity::slow_a` | heavy-1 | passed |")
        );
        assert!(
            outcome
                .table
                .contains("| `theos-maps::maps recipes::slow_b` | slice-1 | passed |")
        );
    }

    // AC: CE-08S.3
    #[test]
    fn a_failed_test_is_red() {
        let inputs = ran(
            &["parity::slow_a", "recipes::slow_b"],
            vec![
                ("heavy-1", vec![case("parity::slow_a", CaseResult::Failed)]),
                ("slice-1", vec![case("recipes::slow_b", CaseResult::Passed)]),
            ],
        );
        let outcome = decide(&inputs, &here());
        assert!(!outcome.verdict.passed());
        let text = messages(&outcome);
        assert!(text.contains("parity::slow_a"), "{text}");
        assert!(text.contains("heavy-1"), "{text}");
        assert!(!text.contains("recipes::slow_b"), "{text}");
        assert!(
            outcome
                .table
                .contains("| `theos-maps::maps parity::slow_a` | heavy-1 | failed |")
        );
        assert_eq!(outcome.store, None);
    }

    // AC: CE-08S.3
    #[test]
    fn a_cancelled_shard_job_is_red() {
        let inputs = Inputs {
            shards: JobResult::Cancelled,
            ..full_pass()
        };
        let outcome = decide(&inputs, &here());
        assert!(!outcome.verdict.passed());
        let text = messages(&outcome);
        assert!(
            text.contains("slow-shard") && text.contains("cancelled"),
            "{text}"
        );
        assert_eq!(outcome.store, None);
    }

    // AC: CE-08S.3
    #[test]
    fn a_missing_report_is_red_even_when_the_jobs_succeeded() {
        let inputs = ran(
            &["parity::slow_a", "recipes::slow_b"],
            vec![("heavy-1", vec![case("parity::slow_a", CaseResult::Passed)])],
        );
        let outcome = decide(&inputs, &here());
        assert!(!outcome.verdict.passed());
        let text = messages(&outcome);
        assert!(text.contains("recipes::slow_b"), "{text}");
        assert!(
            outcome
                .table
                .contains("| `theos-maps::maps recipes::slow_b` | - | not run |")
        );
        assert_eq!(outcome.store, None);
    }

    // AC: CE-08S.3
    #[test]
    fn a_test_reported_twice_is_red() {
        let inputs = ran(
            &["parity::slow_a"],
            vec![
                ("heavy-1", vec![case("parity::slow_a", CaseResult::Passed)]),
                ("slice-2", vec![case("parity::slow_a", CaseResult::Passed)]),
            ],
        );
        let outcome = decide(&inputs, &here());
        assert!(!outcome.verdict.passed());
        let text = messages(&outcome);
        assert!(
            text.contains("parity::slow_a") && text.contains("heavy-1, slice-2"),
            "{text}"
        );
        assert_eq!(outcome.store, None);
    }

    // AC: CE-08S.3
    #[test]
    fn a_failed_plan_or_build_is_red() {
        for (inputs, job, result) in [
            (
                Inputs {
                    plan: JobResult::Failure,
                    ..full_pass()
                },
                "slow-plan",
                "failure",
            ),
            (
                Inputs {
                    build: JobResult::Failure,
                    ..full_pass()
                },
                "slow-build",
                "failure",
            ),
            (
                Inputs {
                    build: JobResult::Skipped,
                    ..full_pass()
                },
                "slow-build",
                "skipped",
            ),
            (
                Inputs {
                    build: JobResult::parse("neutral"),
                    ..full_pass()
                },
                "slow-build",
                "neutral",
            ),
        ] {
            let outcome = decide(&inputs, &here());
            assert!(!outcome.verdict.passed(), "{job} {result}");
            let text = messages(&outcome);
            assert!(text.contains(job) && text.contains(result), "{text}");
            assert_eq!(outcome.store, None);
        }
    }

    // AC: CE-08S.3
    #[test]
    fn an_unexpected_test_is_red() {
        let mut inputs = full_pass();
        inputs.reports[1]
            .1
            .push(case("recipes::slow_stray", CaseResult::Passed));
        let outcome = decide(&inputs, &here());
        assert!(!outcome.verdict.passed());
        let text = messages(&outcome);
        assert!(
            text.contains("recipes::slow_stray") && text.contains("slice-1"),
            "{text}"
        );
    }

    // AC: CE-08S.3
    #[test]
    fn a_skipped_case_did_not_run() {
        let mut inputs = full_pass();
        inputs.reports[1].1 = vec![case("recipes::slow_b", CaseResult::Skipped)];
        inputs.reports[0]
            .1
            .push(case("parity::slow_ignored", CaseResult::Skipped));
        let outcome = decide(&inputs, &here());
        let text = messages(&outcome);
        assert!(text.contains("recipes::slow_b"), "{text}");
        assert!(!text.contains("slow_ignored"), "{text}");
    }

    // AC: CE-08S.3
    #[test]
    fn an_unreadable_input_after_a_good_build_is_red() {
        let inputs = Inputs {
            unreadable: vec!["target/slow-tests/expected.json cannot be read".to_owned()],
            ..full_pass()
        };
        let outcome = decide(&inputs, &here());
        assert!(!outcome.verdict.passed());
        assert!(messages(&outcome).contains("expected.json"));
        assert_eq!(outcome.store, None);
    }

    // AC: CE-08S.4
    #[test]
    fn only_a_full_pass_stores_the_marker() {
        let not_needed = Inputs {
            needed: false,
            ..full_pass()
        };
        let hit = Inputs {
            hit: true,
            marker: Some(here()),
            ..full_pass()
        };
        let red = Inputs {
            shards: JobResult::Failure,
            ..full_pass()
        };
        for inputs in [not_needed, hit, red] {
            let outcome = decide(&inputs, &here());
            assert_eq!(
                outcome.verdict.passed(),
                inputs.shards == JobResult::Success
            );
            assert_eq!(outcome.store, None);
        }
        assert!(decide(&full_pass(), &here()).store.is_some());
    }

    // AC: CE-08S.4
    #[test]
    fn without_a_hash_a_full_pass_stores_nothing() {
        for hash in [None, Some(String::new())] {
            let inputs = Inputs {
                hash,
                ..full_pass()
            };
            let outcome = decide(&inputs, &here());
            assert!(outcome.verdict.passed(), "{}", messages(&outcome));
            assert_eq!(outcome.store, None);
        }
    }

    #[test]
    fn job_results_are_the_words_of_github() {
        assert_eq!(JobResult::parse("success"), JobResult::Success);
        assert_eq!(JobResult::parse("failure"), JobResult::Failure);
        assert_eq!(JobResult::parse("cancelled"), JobResult::Cancelled);
        assert_eq!(JobResult::parse("skipped"), JobResult::Skipped);
        assert_eq!(JobResult::parse(""), JobResult::Unknown(String::new()));
        assert_eq!(JobResult::Cancelled.word(), "cancelled");
    }
}
