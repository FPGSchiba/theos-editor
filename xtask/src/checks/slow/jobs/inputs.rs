//! The inputs of `slow-tests verdict` ([`super::verdict`]): the job results and the plan from
//! the environment, the pass marker, the expected tests (`serde_json`) and every shard's `JUnit`
//! ([`crate::shards::verdict::read_reports`], `quick-xml`), read only when the verdict needs them.

use std::path::Path;

use crate::shards::plan::{self, Plan};
use crate::shards::verdict::{JobResult, read_reports};

use super::build::EXPECTED;
use super::marker::{self, MARKER_PATH};
use super::verdict::Inputs;

/// The folder the workflow downloads the shards' reports into, one folder per shard.
pub const REPORTS: &str = "target/slow-tests/reports";
/// The prefix of a report folder (the artifact name); the rest is the shard's entry id.
pub const REPORT_PREFIX: &str = "slow-junit-";

/// The inputs in `root`, with the variables as `var` gives them. Files are read only when the
/// verdict needs them: the marker on a hit, the expected tests and the reports when the tests
/// ran. One that cannot be read goes into [`Inputs::unreadable`]; a missing reports folder means
/// no reports.
#[must_use]
pub fn gather(root: &Path, var: impl Fn(&str) -> Option<String>) -> Inputs {
    let text = |name: &str| var(name).unwrap_or_default();
    let mut inputs = Inputs {
        plan: JobResult::parse(&text("SLOW_PLAN_RESULT")),
        build: JobResult::parse(&text("SLOW_BUILD_RESULT")),
        shards: JobResult::parse(&text("SLOW_SHARD_RESULT")),
        // Only an explicit `false` skips the tests, and only an explicit `true` is a hit.
        needed: text("SLOW_NEEDED") != "false",
        reason: text("SLOW_REASON"),
        hit: text("SLOW_HIT") == "true",
        hash: Some(text("SLOW_HASH")).filter(|hash| !hash.is_empty()),
        marker: None,
        expected: Plan::default(),
        reports: Vec::new(),
        unreadable: Vec::new(),
    };
    if inputs.plan != JobResult::Success || !inputs.needed {
        return inputs;
    }
    if inputs.hit {
        match marker::read(&root.join(MARKER_PATH)) {
            Ok(pass) => inputs.marker = Some(pass),
            Err(error) => inputs.unreadable.push(error.to_string()),
        }
        return inputs;
    }
    if inputs.build != JobResult::Success || inputs.shards != JobResult::Success {
        return inputs;
    }
    match plan::read(&root.join(EXPECTED)) {
        Ok(expected) => inputs.expected = expected,
        Err(error) => inputs.unreadable.push(error.to_string()),
    }
    let (reports, unreadable) = read_reports(&root.join(REPORTS), REPORT_PREFIX);
    inputs.reports = reports;
    inputs.unreadable.extend(unreadable);
    inputs
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::checks::slow::jobs::marker::Marker;
    use crate::checks::slow::jobs::verdict::decide;
    use crate::git::testing::TestResult;
    use crate::shards::verdict::REPORT_FILE;

    fn here() -> Marker {
        Marker {
            run_url: "https://github.com/o/r/actions/runs/9".to_owned(),
            commit: "c0ffee".to_owned(),
            tests: 0,
        }
    }

    fn passed(inputs: &Inputs) -> bool {
        decide(inputs, &here()).verdict.passed()
    }

    fn vars(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: BTreeMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        move |name| map.get(name).cloned()
    }

    const RAN: [(&str, &str); 7] = [
        ("SLOW_PLAN_RESULT", "success"),
        ("SLOW_BUILD_RESULT", "success"),
        ("SLOW_SHARD_RESULT", "success"),
        ("SLOW_NEEDED", "true"),
        ("SLOW_REASON", "theos-maps changed"),
        ("SLOW_HIT", "false"),
        ("SLOW_HASH", "abc123"),
    ];

    fn write(path: &Path, text: &str) -> TestResult {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, text)?;
        Ok(())
    }

    // AC: CE-08S.3
    #[test]
    fn reports_are_read_from_their_folders() -> TestResult {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        write(
            &root.join(EXPECTED),
            r#"{"suites":{"slow":[{"binary_id":"theos-maps::maps","name":"recipes::slow_hearth_valley_omega_writes_the_omega_layer"}]},
"entries":[{"id":"slow-heavy-1","name":"n","suite":"slow","archive":"a","profile":"slow","filter":"","partition":"","toolchain":false}],
"not_needed":{}}"#,
        )?;
        write(
            &root
                .join(REPORTS)
                .join("slow-junit-slow-heavy-1")
                .join(REPORT_FILE),
            include_str!("../../../../tests/fixtures/ac-trace/slow-shard-junit.xml"),
        )?;
        let inputs = gather(root, vars(&RAN));
        assert!(inputs.unreadable.is_empty(), "{:?}", inputs.unreadable);
        assert!(inputs.needed && !inputs.hit);
        assert_eq!(inputs.hash.as_deref(), Some("abc123"));
        assert_eq!(inputs.reason, "theos-maps changed");
        assert_eq!(inputs.reports.len(), 1);
        assert_eq!(inputs.reports[0].0, "slow-heavy-1");
        let outcome = decide(&inputs, &here());
        assert!(outcome.verdict.passed(), "{:?}", outcome.verdict.findings);
        assert!(outcome.store.is_some());
        Ok(())
    }

    // AC: CE-08S.3
    #[test]
    fn no_reports_folder_means_no_reports() -> TestResult {
        let dir = tempfile::tempdir()?;
        write(
            &dir.path().join(EXPECTED),
            r#"{"suites":{"slow":[{"binary_id":"m","name":"a"}]},"entries":[],"not_needed":{}}"#,
        )?;
        let inputs = gather(dir.path(), vars(&RAN));
        assert!(inputs.unreadable.is_empty(), "{:?}", inputs.unreadable);
        assert_eq!(inputs.reports.len(), 0);
        assert_eq!(inputs.expected.suites["slow"].len(), 1);
        assert!(!passed(&inputs));
        Ok(())
    }

    // AC: CE-08S.3
    #[test]
    fn a_missing_expected_list_is_a_finding_only_after_a_good_build() -> TestResult {
        let dir = tempfile::tempdir()?;
        let inputs = gather(dir.path(), vars(&RAN));
        assert_eq!(inputs.unreadable.len(), 1, "{:?}", inputs.unreadable);
        assert!(!passed(&inputs));

        let mut failed = RAN;
        failed[1] = ("SLOW_BUILD_RESULT", "failure");
        let inputs = gather(dir.path(), vars(&failed));
        assert!(inputs.unreadable.is_empty(), "{:?}", inputs.unreadable);
        assert_eq!(inputs.build, JobResult::Failure);
        Ok(())
    }

    // AC: CE-08S.3
    #[test]
    fn a_hit_reads_the_marker_and_a_plan_without_a_hash_stores_nothing() -> TestResult {
        let dir = tempfile::tempdir()?;
        marker::write(&dir.path().join(MARKER_PATH), &here())?;
        let mut hit = RAN;
        hit[5] = ("SLOW_HIT", "true");
        let inputs = gather(dir.path(), vars(&hit));
        assert_eq!(inputs.marker, Some(here()));
        assert!(inputs.unreadable.is_empty(), "{:?}", inputs.unreadable);

        let mut no_hash = RAN;
        no_hash[6] = ("SLOW_HASH", "");
        assert_eq!(gather(dir.path(), vars(&no_hash)).hash, None);
        Ok(())
    }
}
