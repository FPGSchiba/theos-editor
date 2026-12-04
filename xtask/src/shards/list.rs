//! The tests of `cargo nextest list --message-format json`, read with `serde_json`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{Error, Result};

/// One test: its binary and its name, as nextest names them.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct TestId {
    /// The binary id, such as `theos-maps::maps`.
    pub binary_id: String,
    /// The test name, such as `parity::slow_parity_hearth_valley`.
    pub name: String,
}

/// The parts of `nextest list --message-format json` that are read; everything else is ignored.
#[derive(Deserialize)]
struct List {
    #[serde(rename = "rust-suites")]
    suites: BTreeMap<String, Suite>,
}

#[derive(Deserialize)]
struct Suite {
    #[serde(rename = "binary-id")]
    binary_id: String,
    testcases: BTreeMap<String, Case>,
}

#[derive(Deserialize)]
struct Case {
    #[serde(rename = "filter-match")]
    filter_match: FilterMatch,
}

#[derive(Deserialize)]
struct FilterMatch {
    status: String,
}

/// The tests whose filter-match status is `matches`, from one `nextest list` JSON, sorted.
///
/// # Errors
///
/// Fails when the text is not the JSON of `nextest list`.
pub fn listed(json: &str) -> Result<Vec<TestId>> {
    let list: List = serde_json::from_str(json).map_err(|error| Error::Parse {
        what: "the JSON of `cargo nextest list`".to_owned(),
        message: error.to_string(),
    })?;
    let mut tests: Vec<TestId> = list
        .suites
        .into_values()
        .flat_map(|suite| {
            let binary_id = suite.binary_id;
            suite
                .testcases
                .into_iter()
                .filter(|(_, case)| case.filter_match.status == "matches")
                .map(move |(name, _)| TestId {
                    binary_id: binary_id.clone(),
                    name,
                })
        })
        .collect();
    tests.sort();
    Ok(tests)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::testing::TestResult;

    fn id(binary_id: &str, name: &str) -> TestId {
        TestId {
            binary_id: binary_id.to_owned(),
            name: name.to_owned(),
        }
    }

    fn fixture(name: &str) -> TestResult<String> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/slow-jobs")
            .join(name);
        Ok(std::fs::read_to_string(path)?)
    }

    // AC: CE-08S.2
    #[test]
    fn listed_reads_the_nextest_json() -> TestResult {
        let all = listed(&fixture("list-all.json")?)?;
        assert_eq!(
            all,
            [
                id(
                    "theos-maps",
                    "features::settlement::tests::slow_town_1_run_writes_resolved_features"
                ),
                id(
                    "theos-maps::maps",
                    "golden::slow_a_changed_parent_hash_of_a_child_run_is_named"
                ),
                id("theos-maps::maps", "golden::slow_golden_part_0"),
                id("theos-maps::maps", "parity::slow_parity_fixture_small"),
                id("theos-maps::replay", "parity::slow_parity_fixture_small"),
            ]
        );
        let heavy = listed(&fixture("list-heavy.json")?)?;
        assert_eq!(
            heavy,
            [
                id("theos-maps::maps", "golden::slow_golden_part_0"),
                id("theos-maps::maps", "parity::slow_parity_fixture_small"),
                id("theos-maps::replay", "parity::slow_parity_fixture_small"),
            ]
        );
        Ok(())
    }

    #[test]
    fn text_that_is_not_the_list_is_an_error() {
        assert!(listed("{}").is_err());
    }
}
