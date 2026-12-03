//! The verdict over the `JUnit` reports of the shards: which tests of a [`Plan`] did not run,
//! ran twice or failed, which ran without being expected, and the table of them all.
//!
//! Expected tests and reports are keyed by suite and test, so a test that runs in two suites
//! (the same `theos-editor` test with and without the `engine` feature) is two tests. A report
//! folder is named `<prefix><entry id>`; the entry id maps it to its suite through the plan.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use super::list::TestId;
use super::plan::Plan;
use crate::Error;
use crate::checks::ac_trace::junit::{self, Case, CaseResult};
use crate::verdict::Finding;

/// The report file in each folder.
pub const REPORT_FILE: &str = "junit.xml";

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

/// Reads every `<dir>/<folder>/junit.xml`: the cases of each shard, by the shard's entry id (the
/// folder name without `prefix`), sorted by id, and a message for everything that could not be
/// read. A missing `dir` means no reports.
#[must_use]
pub fn read_reports(dir: &Path, prefix: &str) -> (Vec<(String, Vec<Case>)>, Vec<String>) {
    let mut reports = Vec::new();
    let mut unreadable = Vec::new();
    let io = |source| {
        Error::Io {
            path: dir.to_path_buf(),
            source,
        }
        .to_string()
    };
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(source) if source.kind() == std::io::ErrorKind::NotFound => {
            return (reports, unreadable);
        }
        Err(source) => return (reports, vec![io(source)]),
    };
    for entry in entries {
        let folder = match entry {
            Ok(entry) => entry.path(),
            Err(source) => {
                unreadable.push(io(source));
                continue;
            }
        };
        let Some(name) = folder.file_name().and_then(|name| name.to_str()) else {
            unreadable.push(format!(
                "{}: the name of a report folder is not UTF-8",
                dir.display()
            ));
            continue;
        };
        let shard = name.strip_prefix(prefix).unwrap_or(name).to_owned();
        let path = folder.join(REPORT_FILE);
        let read = std::fs::read_to_string(&path)
            .map_err(|source| Error::Io {
                path: path.clone(),
                source,
            })
            .and_then(|xml| junit::cases(&xml));
        match read {
            Ok(cases) => reports.push((shard, cases)),
            Err(error) => unreadable.push(format!("the report of {shard} cannot be read: {error}")),
        }
    }
    reports.sort_by(|a, b| a.0.cmp(&b.0));
    (reports, unreadable)
}

/// A test of one suite.
type Key = (String, TestId);

/// Where each test ran: its shard and result, for every case that ran.
type Runs<'a> = BTreeMap<Key, Vec<(&'a str, CaseResult)>>;

/// The runs of the reports of `suites`, and a finding for each report of no shard of the plan.
/// A case that did not run ([`CaseResult::Skipped`]) does not count.
fn runs<'a>(
    plan: &Plan,
    suites: &[&str],
    reports: &'a [(String, Vec<Case>)],
) -> (Runs<'a>, Vec<Finding>) {
    let mut runs = Runs::new();
    let mut findings = Vec::new();
    for (shard, cases) in reports {
        let Some(entry) = plan.entries.iter().find(|entry| entry.id == *shard) else {
            findings.push(Finding::new(format!(
                "the report of {shard} belongs to no shard of the plan"
            )));
            continue;
        };
        if !suites.contains(&entry.suite.as_str()) {
            continue;
        }
        for case in cases
            .iter()
            .filter(|case| case.result != CaseResult::Skipped)
        {
            let test = TestId {
                binary_id: case.binary_id.clone(),
                name: case.name.clone(),
            };
            runs.entry((entry.suite.clone(), test))
                .or_default()
                .push((shard.as_str(), case.result));
        }
    }
    (runs, findings)
}

/// The tests `plan` expects in `suites`, as keys, in suite order.
fn expected<'p>(plan: &'p Plan, suites: &[&'p str]) -> Vec<Key> {
    suites
        .iter()
        .flat_map(|&suite| {
            plan.suites
                .get(suite)
                .into_iter()
                .flatten()
                .map(move |test| (suite.to_owned(), test.clone()))
        })
        .collect()
}

fn runs_of<'r, 'a>(runs: &'r Runs<'a>, key: &Key) -> &'r [(&'a str, CaseResult)] {
    runs.get(key).map_or(&[], Vec::as_slice)
}

/// The findings over `reports` for the tests `plan` expects in `suites`: a report of no shard of
/// the plan, an expected test that did not run, ran more than once or failed, and a test that ran
/// without being expected. Reports of shards of other suites are left out.
#[must_use]
pub fn tests_findings(
    plan: &Plan,
    suites: &[&str],
    reports: &[(String, Vec<Case>)],
) -> Vec<Finding> {
    let (runs, mut findings) = runs(plan, suites, reports);
    let expected = expected(plan, suites);
    findings.extend(
        expected
            .iter()
            .filter_map(|key| expected_finding(key, runs_of(&runs, key))),
    );
    findings.extend(
        runs.iter()
            .filter(|(key, _)| !expected.contains(key))
            .map(|(key, shards)| {
                Finding::new(format!(
                    "{} ran in {} but is not an expected test",
                    show(key),
                    shard_list(shards)
                ))
            }),
    );
    findings
}

fn expected_finding(key: &Key, runs: &[(&str, CaseResult)]) -> Option<Finding> {
    let message = match runs {
        [] => format!("{} did not run in any shard", show(key)),
        [(shard, CaseResult::Failed)] => format!("{} failed in {shard}", show(key)),
        [_] => return None,
        several => format!(
            "{} ran {} times, in {}",
            show(key),
            several.len(),
            shard_list(several)
        ),
    };
    Some(Finding::new(message))
}

/// A test as nextest shows it, binary id and name, after its suite.
fn show((suite, test): &Key) -> String {
    format!("{suite}: {} {}", test.binary_id, test.name)
}

fn shard_list(runs: &[(&str, CaseResult)]) -> String {
    runs.iter()
        .map(|(shard, _)| *shard)
        .collect::<Vec<_>>()
        .join(", ")
}

/// The markdown table of the job summary: one row per expected test of `suites` with its shard
/// and result.
#[must_use]
pub fn table(plan: &Plan, suites: &[&str], reports: &[(String, Vec<Case>)]) -> String {
    let (runs, _) = runs(plan, suites, reports);
    let expected = expected(plan, suites);
    let mut text = format!(
        "### Tests\n\n{} tests\n\n| Suite | Test | Shard | Result |\n|---|---|---|---|\n",
        expected.len()
    );
    for key in &expected {
        let (shard, result) = match runs_of(&runs, key) {
            [] => ("-".to_owned(), "not run".to_owned()),
            [(shard, CaseResult::Failed)] => ((*shard).to_owned(), "failed".to_owned()),
            [(shard, _)] => ((*shard).to_owned(), "passed".to_owned()),
            several => (shard_list(several), format!("ran {} times", several.len())),
        };
        // Writing to a `String` cannot fail.
        let _ = writeln!(
            text,
            "| {} | `{}` | {} | {result} |",
            cell(&key.0),
            cell(&format!("{} {}", key.1.binary_id, key.1.name)),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shards::matrix::Entry;
    use crate::shards::{SLOW, TESTS};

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

    fn entry(suite: &str, id: &str) -> Entry {
        Entry {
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

    fn plan(suites: &[(&str, &[&str])], entries: &[(&str, &str)]) -> Plan {
        Plan {
            suites: suites
                .iter()
                .map(|(suite, names)| {
                    (
                        (*suite).to_owned(),
                        names.iter().map(|name| id(name)).collect(),
                    )
                })
                .collect(),
            entries: entries.iter().map(|(s, i)| entry(s, i)).collect(),
            not_needed: BTreeMap::new(),
            doc_tests: None,
        }
    }

    fn report(shard: &str, cases: Vec<Case>) -> (String, Vec<Case>) {
        (shard.to_owned(), cases)
    }

    fn messages(findings: &[Finding]) -> String {
        findings
            .iter()
            .map(|finding| finding.message.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }

    // AC: CE-08T.2
    #[test]
    fn a_test_in_two_suites_is_two_tests() {
        let plan = plan(
            &[(TESTS, &["a::t"]), ("engine", &["a::t"])],
            &[(TESTS, "tests-1"), ("engine", "engine")],
        );
        let reports = [
            report("tests-1", vec![case("a::t", CaseResult::Passed)]),
            report("engine", vec![case("a::t", CaseResult::Passed)]),
        ];
        let suites = [TESTS, "engine"];
        let findings = tests_findings(&plan, &suites, &reports);
        assert!(findings.is_empty(), "{}", messages(&findings));
        let table = table(&plan, &suites, &reports);
        assert!(table.contains("| tests | `theos-maps::maps a::t` | tests-1 | passed |"));
        assert!(table.contains("| engine | `theos-maps::maps a::t` | engine | passed |"));
        // Left out of the engine run, the test is missing there only.
        let findings = tests_findings(&plan, &suites, &reports[..1]);
        assert_eq!(findings.len(), 1, "{}", messages(&findings));
        assert!(messages(&findings).contains("engine"));
    }

    // AC: CE-08T.2
    #[test]
    fn a_slice_partition_covers_every_test_once() {
        let plan = plan(
            &[(TESTS, &["a::t", "b::t", "c::t"])],
            &[(TESTS, "tests-1"), (TESTS, "tests-2")],
        );
        let reports = [
            report(
                "tests-1",
                vec![
                    case("a::t", CaseResult::Passed),
                    case("c::t", CaseResult::Passed),
                ],
            ),
            report("tests-2", vec![case("b::t", CaseResult::Passed)]),
        ];
        let findings = tests_findings(&plan, &[TESTS], &reports);
        assert!(findings.is_empty(), "{}", messages(&findings));
        let skipped = [
            reports[0].clone(),
            report("tests-2", vec![case("b::t", CaseResult::Skipped)]),
        ];
        assert_eq!(tests_findings(&plan, &[TESTS], &skipped).len(), 1);
    }

    // AC: CE-08T.2
    #[test]
    fn a_missing_test_a_duplicate_and_a_failure_are_findings() {
        let plan = plan(
            &[(SLOW, &["p::a", "p::b", "p::c", "p::d"])],
            &[(SLOW, "slow-heavy-1"), (SLOW, "slow-1"), (SLOW, "slow-2")],
        );
        let reports = [
            report(
                "slow-heavy-1",
                vec![
                    case("p::a", CaseResult::Failed),
                    case("p::b", CaseResult::Passed),
                ],
            ),
            report(
                "slow-1",
                vec![
                    case("p::b", CaseResult::Passed),
                    case("p::stray", CaseResult::Passed),
                ],
            ),
        ];
        let text = messages(&tests_findings(&plan, &[SLOW], &reports));
        assert!(text.contains("p::a failed in slow-heavy-1"), "{text}");
        assert!(
            text.contains("p::b ran 2 times, in slow-heavy-1, slow-1"),
            "{text}"
        );
        assert!(text.contains("p::c did not run in any shard"), "{text}");
        assert!(text.contains("p::d did not run in any shard"), "{text}");
        assert!(
            text.contains("p::stray ran in slow-1 but is not an expected test"),
            "{text}"
        );
    }

    // AC: CE-08T.2
    #[test]
    fn a_report_of_an_unknown_shard_is_a_finding() {
        let plan = plan(&[(TESTS, &["a::t"])], &[(TESTS, "tests-1")]);
        let reports = [
            report("tests-1", vec![case("a::t", CaseResult::Passed)]),
            report("tests-9", vec![case("a::t", CaseResult::Passed)]),
        ];
        let findings = tests_findings(&plan, &[TESTS], &reports);
        assert_eq!(findings.len(), 1, "{}", messages(&findings));
        assert!(messages(&findings).contains("tests-9"));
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

    // AC: CE-08S.3
    #[test]
    fn reports_are_read_from_their_folders() -> crate::git::testing::TestResult {
        let dir = tempfile::tempdir()?;
        let folder = dir.path().join("slow-junit-slow-heavy-1");
        std::fs::create_dir_all(&folder)?;
        std::fs::write(
            folder.join(REPORT_FILE),
            include_str!("../../tests/fixtures/ac-trace/slow-shard-junit.xml"),
        )?;
        std::fs::create_dir_all(dir.path().join("slow-junit-slow-1"))?;
        let (reports, unreadable) = read_reports(dir.path(), "slow-junit-");
        assert_eq!(reports.len(), 1);
        assert_eq!(reports[0].0, "slow-heavy-1");
        assert_eq!(unreadable.len(), 1, "{unreadable:?}");
        assert!(unreadable[0].contains("slow-1"));
        let (none, unreadable) = read_reports(&dir.path().join("missing"), "x-");
        assert!(none.is_empty() && unreadable.is_empty());
        Ok(())
    }
}
