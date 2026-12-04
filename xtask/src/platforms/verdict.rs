//! `platforms verdict`: one verdict for the leg of an operating system, from the results of its
//! jobs (`build`, `shard`, and `checks` and `ui` where the platform has them), the plan of the
//! build (with the outcome of the doc tests it ran) and the `JUnit` report of every shard (spec
//! §5.3).
//!
//! The reports are judged by [`crate::shards::verdict`]; the rules of [`decide`] are custom
//! code, because they are this check. They never give [`Status::Success`] for a job that did not
//! succeed, a plan or report that cannot be read, or a test that is missing, ran twice or failed.

use std::fmt::Write as _;
use std::io::Write;
use std::path::Path;

use super::build::EXPECTED;
use super::{Entry, entry_from_env};
use crate::checks::ac_trace::junit::Case;
use crate::github_output::append_output;
use crate::report;
use crate::shards::plan::{self, Plan};
use crate::shards::verdict::{JobResult, read_reports, table, tests_findings};
use crate::shards::{ENGINE, SLOW, TESTS};
use crate::verdict::{Check, Finding, Verdict};
use crate::{Error, Result};

/// The folder the workflow downloads the shards' reports into, one folder per shard.
pub const REPORTS: &str = "target/platform/reports";

/// The prefix of a report folder (the artifact name) on `os`; the rest is the shard's entry id.
#[must_use]
pub fn report_prefix(os: &str) -> String {
    format!("{os}-junit-")
}

/// What the leg ended as, for the commit status.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    /// Everything passed.
    Success,
    /// Something failed.
    Failure,
    /// A job was cancelled: a newer run replaced this one, which writes its own status.
    None,
}

impl Status {
    /// The word the workflow reads from the step output `status`.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::Failure => "failure",
            Self::None => "none",
        }
    }
}

/// Everything the verdict is made of.
#[derive(Clone, Debug)]
pub struct Inputs {
    /// The platform of the leg.
    pub platform: Entry,
    /// The jobs the leg expects, with their results, in order.
    pub jobs: Vec<(String, JobResult)>,
    /// The plan the build wrote; `None` when it could not be read.
    pub plan: Option<Plan>,
    /// The cases of each shard's report, by the shard's entry id.
    pub reports: Vec<(String, Vec<Case>)>,
    /// An input that could not be read, each one a finding.
    pub unreadable: Vec<String>,
}

/// What the verdict job does.
#[derive(Clone, Debug)]
pub struct Outcome {
    /// What is wrong with the jobs and the inputs; empty when the jobs are in order.
    pub jobs: Vec<Finding>,
    /// The verdict of `test`: the suites `tests` and `engine`.
    pub test: Verdict,
    /// The verdict of `slow-tests`: the suite `slow`.
    pub slow: Verdict,
    /// The markdown for the job summary: the jobs and the table of every test.
    pub table: String,
    /// The status of the leg.
    pub status: Status,
}

/// The job whose result is [`Status::None`] when it is cancelled, and its name in the results.
const SHARD: &str = "shard";

fn job_finding(name: &str, result: &JobResult) -> Finding {
    Finding::new(format!("the job {name} ended with {}", result.word()))
}

/// The verdict of `inputs`, by these rules in order: a job that is `Cancelled` makes the status
/// [`Status::None`] (and the leg red); a job that is not `Success` is red, except that `shard`
/// may be `Skipped` when the plan has no entries (nothing was listed); a missing plan or an
/// unreadable input is red; `test` is the findings of the suites `tests` and `engine` and of the
/// doc tests the build ran (or not needed, with the plan's reason), `slow` those of the suite
/// `slow`. [`Status::Success`] only when all of it passes.
#[must_use]
pub fn decide(inputs: &Inputs) -> Outcome {
    let nothing_listed = inputs
        .plan
        .as_ref()
        .is_some_and(|plan| plan.entries.is_empty());
    let mut jobs: Vec<Finding> = inputs
        .jobs
        .iter()
        .filter(|(name, result)| {
            !(*result == JobResult::Success
                || (name == SHARD && *result == JobResult::Skipped && nothing_listed))
        })
        .map(|(name, result)| job_finding(name, result))
        .collect();
    jobs.extend(inputs.unreadable.iter().map(Finding::new));
    if inputs.plan.is_none() && jobs.is_empty() {
        jobs.push(Finding::new("the plan of the build is missing"));
    }
    let empty = Plan::default();
    let plan = inputs.plan.as_ref().unwrap_or(&empty);
    let mut test = suites_verdict(Check::Test, plan, &[TESTS, ENGINE], &inputs.reports);
    if !test.is_not_needed() {
        test.findings.extend(doc_test_findings(plan));
    }
    let slow = suites_verdict(Check::SlowTests, plan, &[SLOW], &inputs.reports);
    let cancelled = inputs
        .jobs
        .iter()
        .any(|(_, result)| *result == JobResult::Cancelled);
    let status = if cancelled {
        Status::None
    } else if jobs.is_empty() && test.passed() && slow.passed() {
        Status::Success
    } else {
        Status::Failure
    };
    Outcome {
        table: summary(inputs, plan, &jobs),
        jobs,
        test,
        slow,
        status,
    }
}

fn suites_verdict(
    check: Check,
    plan: &Plan,
    suites: &[&str],
    reports: &[(String, Vec<Case>)],
) -> Verdict {
    if let Some(reason) = plan.not_needed.get(check.name()) {
        return Verdict::not_needed(check, reason.clone());
    }
    // A suite the plan expects that lists no test means the listing broke.
    let mut findings: Vec<Finding> = suites
        .iter()
        .filter(|suite| plan.suites.get(**suite).is_some_and(Vec::is_empty))
        .map(|suite| Finding::new(format!("the suite {suite} lists no test")))
        .collect();
    findings.extend(tests_findings(plan, suites, reports));
    Verdict::with(check, findings)
}

/// What is wrong with the doc tests of a plan that needs them: each failure the build recorded,
/// or, when the plan has no outcome, that one is missing.
fn doc_test_findings(plan: &Plan) -> Vec<Finding> {
    match &plan.doc_tests {
        Some(failures) => failures
            .iter()
            .map(|failure| Finding::new(format!("the doc tests: {failure}")))
            .collect(),
        None => vec![Finding::new(
            "the plan has no outcome of the doc tests, which `test` needs",
        )],
    }
}

/// The job summary: the result of each job, what is wrong with them, and the tables of the tests.
fn summary(inputs: &Inputs, plan: &Plan, jobs: &[Finding]) -> String {
    let mut text = format!(
        "### Platform {}\n\n| Job | Result |\n|---|---|\n",
        inputs.platform.name
    );
    for (name, result) in &inputs.jobs {
        // Writing to a `String` cannot fail.
        let _ = writeln!(text, "| {name} | {} |", result.word());
    }
    text.push('\n');
    for finding in jobs {
        let _ = writeln!(text, "- {}", finding.message.replace(['\r', '\n'], " "));
    }
    if !jobs.is_empty() {
        text.push('\n');
    }
    if inputs.plan.is_some() {
        text.push_str(&table(plan, &[TESTS, ENGINE], &inputs.reports));
        text.push_str(&table(plan, &[SLOW], &inputs.reports).replacen(
            "### Tests",
            "### Slow tests",
            1,
        ));
    }
    text
}

/// The inputs in `root`, with the variables as `var` gives them: the platform (`PLATFORM`), the
/// results of the jobs the platform has (`BUILD_RESULT`, `SHARD_RESULT`, and `CHECKS_RESULT` when
/// it has `gate_checks`, `UI_RESULT` when it has `ui`; a missing one is not a success), and, when
/// `build` succeeded, the plan and the reports of the shards. One that cannot be read goes into
/// [`Inputs::unreadable`].
#[must_use]
pub fn gather(root: &Path, var: impl Fn(&str) -> Option<String>) -> Inputs {
    let mut unreadable = Vec::new();
    let platform = entry_from_env(&var).unwrap_or_else(|error| {
        unreadable.push(error.to_string());
        Entry::default()
    });
    let result = |name: &str| JobResult::parse(&var(name).unwrap_or_default());
    let mut jobs = vec![
        ("build".to_owned(), result("BUILD_RESULT")),
        (SHARD.to_owned(), result("SHARD_RESULT")),
    ];
    if !platform.gate_checks.is_empty() {
        jobs.push(("checks".to_owned(), result("CHECKS_RESULT")));
    }
    if platform.ui {
        jobs.push(("ui".to_owned(), result("UI_RESULT")));
    }
    let mut inputs = Inputs {
        platform,
        jobs,
        plan: None,
        reports: Vec::new(),
        unreadable,
    };
    if inputs.jobs[0].1 != JobResult::Success {
        return inputs;
    }
    match plan::read(&root.join(EXPECTED)) {
        Ok(plan) => inputs.plan = Some(plan),
        Err(error) => {
            inputs.unreadable.push(error.to_string());
            return inputs;
        }
    }
    let prefix = report_prefix(&inputs.platform.name);
    let (reports, unreadable) = read_reports(&root.join(REPORTS), &prefix);
    inputs.reports = reports;
    inputs.unreadable.extend(unreadable);
    inputs
}

/// Runs the verdict job in `root`: writes the findings, the verdicts of `test` and `slow-tests`
/// and the summary, appends `status=success|failure|none` to the step output file `output`, and
/// says whether the leg is green.
///
/// # Errors
///
/// Fails when an output cannot be written.
pub fn run(root: &Path, output: &Path, out: &mut dyn Write) -> Result<bool> {
    let outcome = decide(&gather(root, |name| std::env::var(name).ok()));
    let io = |source| Error::Io {
        path: "stdout".into(),
        source,
    };
    for finding in &outcome.jobs {
        report::write_error(out, &finding.message).map_err(io)?;
    }
    report::publish(&[outcome.test.clone(), outcome.slow.clone()], None, out)?;
    report::append_summary(&outcome.table)?;
    append_output(output, &format!("status={}", outcome.status.word()))?;
    Ok(outcome.status == Status::Success)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::checks::ac_trace::junit::CaseResult;
    use crate::git::testing::TestResult;
    use crate::platforms::PLATFORMS;
    use crate::shards::list::TestId;
    use crate::shards::matrix::Entry as ShardEntry;
    use crate::shards::verdict::REPORT_FILE;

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

    fn shard_entry(suite: &str, id: &str) -> ShardEntry {
        ShardEntry {
            id: id.to_owned(),
            name: id.to_owned(),
            suite: suite.to_owned(),
            archive: "a".to_owned(),
            profile: "ci".to_owned(),
            filter: String::new(),
            partition: String::new(),
            toolchain: false,
        }
    }

    /// A plan of one test in `tests-1` and one in `slow-1`.
    fn plan() -> Plan {
        Plan {
            suites: BTreeMap::from([
                (TESTS.to_owned(), vec![id("a")]),
                (SLOW.to_owned(), vec![id("slow_b")]),
            ]),
            entries: vec![shard_entry(TESTS, "tests-1"), shard_entry(SLOW, "slow-1")],
            not_needed: BTreeMap::new(),
            // The build ran the doc tests of `test`, and they passed.
            doc_tests: Some(Vec::new()),
        }
    }

    fn passed_reports() -> Vec<(String, Vec<Case>)> {
        vec![
            (
                "slow-1".to_owned(),
                vec![case("slow_b", CaseResult::Passed)],
            ),
            ("tests-1".to_owned(), vec![case("a", CaseResult::Passed)]),
        ]
    }

    fn entry(platform: usize) -> super::Entry {
        let json = serde_json::to_string(&PLATFORMS[platform]).unwrap_or_default();
        entry_from_env(|_| Some(json.clone())).unwrap_or_default()
    }

    fn inputs(platform: usize, results: &[(&str, JobResult)]) -> Inputs {
        Inputs {
            platform: entry(platform),
            jobs: results
                .iter()
                .map(|(name, result)| ((*name).to_owned(), result.clone()))
                .collect(),
            plan: Some(plan()),
            reports: passed_reports(),
            unreadable: Vec::new(),
        }
    }

    fn green(platform: usize) -> Inputs {
        let mut jobs = vec![("build", JobResult::Success), ("shard", JobResult::Success)];
        if !PLATFORMS[platform].gate_checks.is_empty() {
            jobs.push(("checks", JobResult::Success));
        }
        if PLATFORMS[platform].ui {
            jobs.push(("ui", JobResult::Success));
        }
        inputs(platform, &jobs)
    }

    fn set(inputs: &mut Inputs, job: &str, result: &JobResult) {
        for (name, current) in &mut inputs.jobs {
            if name == job {
                current.clone_from(result);
            }
        }
    }

    // AC: CE-08T.2
    #[test]
    fn all_green_is_success() {
        for (platform, row) in PLATFORMS.iter().enumerate() {
            let outcome = decide(&green(platform));
            assert_eq!(outcome.status, Status::Success, "{}", row.name);
            assert_eq!(outcome.jobs.len(), 0);
            assert!(outcome.test.passed() && outcome.slow.passed());
            assert!(outcome.table.contains("| build | success |"));
            assert!(outcome.table.contains("### Slow tests"));
        }
    }

    // AC: CE-08T.2
    #[test]
    fn a_cancelled_job_is_red_and_writes_no_status() {
        for job in ["build", "shard", "checks", "ui"] {
            let mut cancelled = green(0);
            set(&mut cancelled, job, &JobResult::Cancelled);
            let outcome = decide(&cancelled);
            assert_eq!(outcome.status, Status::None, "{job}");
            assert_eq!(outcome.status.word(), "none");
            assert_eq!(outcome.jobs.len(), 1, "{job}");
        }
    }

    // AC: CE-08T.2
    #[test]
    fn a_failed_checks_job_is_red() {
        for result in [
            JobResult::Failure,
            JobResult::Skipped,
            JobResult::Unknown(String::new()),
        ] {
            let mut failed = green(0);
            set(&mut failed, "checks", &result);
            let outcome = decide(&failed);
            assert_eq!(outcome.status, Status::Failure);
            assert!(outcome.jobs[0].message.contains("checks"));
        }
        let mut ui = green(1);
        set(&mut ui, "ui", &JobResult::Failure);
        assert_eq!(decide(&ui).status, Status::Failure);
    }

    // AC: CE-08T.2
    #[test]
    fn a_skipped_shard_is_red_unless_nothing_was_listed() {
        let mut skipped = green(0);
        set(&mut skipped, "shard", &JobResult::Skipped);
        assert_eq!(decide(&skipped).status, Status::Failure);
        // Nothing listed: no entries, no expected tests, no reports.
        let mut nothing = skipped.clone();
        nothing.plan = Some(Plan {
            suites: BTreeMap::new(),
            entries: Vec::new(),
            not_needed: BTreeMap::new(),
            doc_tests: Some(Vec::new()),
        });
        nothing.reports = Vec::new();
        assert_eq!(decide(&nothing).status, Status::Success);
        // Another job skipped stays red, and so does an unreadable plan.
        set(&mut nothing, "build", &JobResult::Skipped);
        assert_eq!(decide(&nothing).status, Status::Failure);
        let mut unknown = skipped;
        unknown.plan = None;
        assert_eq!(decide(&unknown).status, Status::Failure);
    }

    // The doc tests run in `build`, so `checks` is a job of the platforms with `gate-checks` only
    // (Windows, macOS); Intel macOS and the release's Linux have none, and their legs are green
    // without it. Where the platform has it, a missing result is red.
    // AC: CE-08T.2, CE-08R.6
    #[test]
    fn only_a_platform_with_gate_checks_expects_the_checks_job() -> TestResult {
        let dir = tempfile::tempdir()?;
        let gathered =
            |platform: usize, vars: &dyn Fn(&str) -> Option<String>| -> TestResult<Inputs> {
                let json = serde_json::to_string(&PLATFORMS[platform])?;
                Ok(gather(dir.path(), |name| match name {
                    "PLATFORM" => Some(json.clone()),
                    other => vars(other),
                }))
            };
        let names = |inputs: &Inputs| -> Vec<String> {
            inputs.jobs.iter().map(|(name, _)| name.clone()).collect()
        };
        let build_and_shards = |name: &str| {
            matches!(name, "BUILD_RESULT" | "SHARD_RESULT").then(|| "success".to_owned())
        };
        let intel = gathered(2, &build_and_shards)?;
        assert_eq!(names(&intel), ["build", "shard"]);
        let linux = gathered(3, &build_and_shards)?;
        assert_eq!(names(&linux), ["build", "shard", "ui"]);
        let windows = gathered(0, &build_and_shards)?;
        assert_eq!(names(&windows), ["build", "shard", "checks", "ui"]);
        let macos = gathered(1, &build_and_shards)?;
        assert_eq!(names(&macos), ["build", "shard", "checks", "ui"]);
        // On Windows the results of `build` and the shards are not enough: `checks` and `ui` are
        // required, and a missing one is not a success.
        let mut missing = windows;
        missing.plan = Some(plan());
        missing.reports = passed_reports();
        missing.unreadable.clear();
        let outcome = decide(&missing);
        assert_eq!(outcome.status, Status::Failure);
        assert!(outcome.jobs.iter().any(|f| f.message.contains("checks")));
        // Intel macOS is green on `build` and the shards alone.
        let mut intel = intel;
        intel.plan = Some(plan());
        intel.reports = passed_reports();
        // No plan file in the folder: the plan and the reports are given instead.
        intel.unreadable.clear();
        assert_eq!(decide(&intel).status, Status::Success);
        Ok(())
    }

    // Every leg runs the doc tests in its `build`; the verdict reads their outcome from the plan.
    // AC: CE-08T.2, CE-08R.6
    #[test]
    fn failed_doc_tests_fail_test_on_every_leg() {
        for (platform, row) in PLATFORMS.iter().enumerate() {
            let mut leg = green(platform);
            if let Some(plan) = leg.plan.as_mut() {
                plan.doc_tests = Some(vec![
                    "`cargo test --doc --workspace --locked` failed".to_owned(),
                ]);
            }
            let outcome = decide(&leg);
            assert_eq!(outcome.status, Status::Failure, "{}", row.name);
            assert!(outcome.jobs.is_empty(), "{}", row.name);
            assert!(outcome.slow.passed());
            assert_eq!(outcome.test.findings.len(), 1, "{}", row.name);
            assert!(
                outcome.test.findings[0]
                    .message
                    .contains("cargo test --doc")
            );
        }
    }

    // AC: CE-08T.2, CE-08R.6
    #[test]
    fn a_plan_that_needs_test_without_a_doc_test_outcome_is_red() {
        for (platform, row) in PLATFORMS.iter().enumerate() {
            let mut leg = green(platform);
            if let Some(plan) = leg.plan.as_mut() {
                plan.doc_tests = None;
            }
            let outcome = decide(&leg);
            assert_eq!(outcome.status, Status::Failure, "{}", row.name);
            assert!(outcome.test.findings[0].message.contains("doc tests"));
        }
    }

    // AC: CE-08T.2
    #[test]
    fn doc_tests_are_not_judged_when_test_is_not_needed() {
        let mut leg = green(2);
        if let Some(plan) = leg.plan.as_mut() {
            plan.suites.remove(TESTS);
            plan.entries.retain(|entry| entry.suite != TESTS);
            plan.not_needed.insert("test".to_owned(), "docs".to_owned());
            plan.doc_tests = None;
        }
        leg.reports.retain(|(shard, _)| shard != "tests-1");
        let outcome = decide(&leg);
        assert_eq!(outcome.status, Status::Success);
        assert!(outcome.test.is_not_needed() && outcome.test.passed());
    }

    // AC: CE-08T.2
    #[test]
    fn a_missing_test_fails_the_os() {
        let mut missing = green(2);
        missing.reports.pop();
        let outcome = decide(&missing);
        assert_eq!(outcome.status, Status::Failure);
        assert!(!outcome.test.passed());
        assert!(outcome.test.findings[0].message.contains("did not run"));
        // A slow test that fails fails `slow-tests` only.
        let mut failed = green(2);
        failed.reports[0].1 = vec![case("slow_b", CaseResult::Failed)];
        let outcome = decide(&failed);
        assert_eq!(outcome.status, Status::Failure);
        assert!(outcome.test.passed() && !outcome.slow.passed());
    }

    // AC: CE-08T.2
    #[test]
    fn a_suite_that_lists_no_test_is_red() {
        let mut broken = green(2);
        if let Some(plan) = broken.plan.as_mut() {
            plan.suites.insert(TESTS.to_owned(), Vec::new());
            plan.entries.retain(|entry| entry.suite != TESTS);
        }
        broken.reports.retain(|(shard, _)| shard != "tests-1");
        let outcome = decide(&broken);
        assert_eq!(outcome.status, Status::Failure);
        assert!(outcome.test.findings[0].message.contains("lists no test"));
        assert!(outcome.slow.passed());
    }

    // AC: CE-08T.2
    #[test]
    fn a_leg_without_tests_to_run_passes_with_the_reason() {
        let mut leg = green(2);
        let mut plan = Plan::default();
        plan.not_needed.insert("test".to_owned(), "docs".to_owned());
        plan.not_needed
            .insert("slow-tests".to_owned(), "no slow".to_owned());
        leg.plan = Some(plan);
        leg.reports = Vec::new();
        set(&mut leg, "shard", &JobResult::Skipped);
        let outcome = decide(&leg);
        assert_eq!(outcome.status, Status::Success);
        assert!(outcome.test.is_not_needed() && outcome.slow.is_not_needed());
    }

    // AC: CE-08T.2
    #[test]
    fn an_unreadable_plan_or_report_is_red() -> TestResult {
        let dir = tempfile::tempdir()?;
        let json = serde_json::to_string(&PLATFORMS[2])?;
        let vars = |name: &str| match name {
            "PLATFORM" => Some(json.clone()),
            "BUILD_RESULT" | "SHARD_RESULT" => Some("success".to_owned()),
            _ => None,
        };
        // No plan file.
        let no_plan = gather(dir.path(), vars);
        assert!(no_plan.plan.is_none());
        assert_eq!(decide(&no_plan).status, Status::Failure);
        // A plan, and a report folder without a report.
        plan::write(&dir.path().join(EXPECTED), &plan())?;
        std::fs::create_dir_all(dir.path().join(REPORTS).join("macos-intel-junit-tests-1"))?;
        let broken = gather(dir.path(), vars);
        assert_eq!(broken.unreadable.len(), 1, "{:?}", broken.unreadable);
        assert_eq!(decide(&broken).status, Status::Failure);
        // With the reports of both shards the leg is green.
        for (shard, name) in [("tests-1", "a"), ("slow-1", "slow_b")] {
            let folder = dir
                .path()
                .join(REPORTS)
                .join(format!("macos-intel-junit-{shard}"));
            std::fs::create_dir_all(&folder)?;
            std::fs::write(folder.join(REPORT_FILE), junit(name))?;
        }
        assert_eq!(decide(&gather(dir.path(), vars)).status, Status::Success);
        // A bad PLATFORM is unreadable too.
        let bad = gather(dir.path(), |name| {
            (name != "PLATFORM").then(|| "success".to_owned())
        });
        assert_eq!(decide(&bad).status, Status::Failure);
        Ok(())
    }

    fn junit(name: &str) -> String {
        format!(
            "<testsuites><testsuite name=\"theos-maps::maps\" tests=\"1\">\
             <testcase name=\"{name}\" classname=\"theos-maps::maps\"/></testsuite></testsuites>"
        )
    }

    #[test]
    fn the_report_folders_are_named_by_platform() {
        assert_eq!(report_prefix("macos-intel"), "macos-intel-junit-");
    }
}
