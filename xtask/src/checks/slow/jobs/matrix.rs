//! The job matrix of the slow-test shards (spec §5.4): one job for each heavy test and
//! [`SLICES`] jobs that share the rest. Pure: it reads the JSON of `cargo nextest list
//! --message-format json` (with `serde_json`) and builds the entries.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{Error, Result};

/// How many slice jobs share the tests that are not heavy.
pub const SLICES: usize = 2;

/// The nextest test group of the heavy tests (`gate/nextest.toml`).
pub const HEAVY_GROUP: &str = "slow-heavy";

/// One test: its binary and its name, as nextest names them.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct TestId {
    /// The binary id, such as `theos-maps::maps`.
    pub binary_id: String,
    /// The test name, such as `parity::slow_parity_hearth_valley`.
    pub name: String,
}

/// One job of the matrix.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Entry {
    /// A short id that is unique in the matrix: `heavy-<n>` or `slice-<k>`.
    pub id: String,
    /// The name the job shows.
    pub name: String,
    /// The nextest filter expression (`-E`) of the job.
    pub filter: String,
    /// The nextest partition (`--partition`), empty for none.
    pub partition: String,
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

/// `heavy-1…` one per heavy test (filter `binary_id(=B) & test(=N)`, partition ""), then
/// `slice-1…slice-SLICES` (filter `not group(slow-heavy)`, partition `slice:k/SLICES`); no slices
/// when every listed test is heavy, and `[]` when nothing is listed.
#[must_use]
pub fn matrix(all: &[TestId], heavy: &[TestId]) -> Vec<Entry> {
    let mut heavy = heavy.to_vec();
    heavy.sort();
    heavy.dedup();
    let mut entries: Vec<Entry> = heavy
        .iter()
        .enumerate()
        .map(|(index, test)| Entry {
            id: format!("heavy-{}", index + 1),
            name: format!("{} {}", test.binary_id, test.name),
            filter: format!("binary_id(={}) & test(={})", test.binary_id, test.name),
            partition: String::new(),
        })
        .collect();
    if all.iter().any(|test| !heavy.contains(test)) {
        entries.extend((1..=SLICES).map(|k| Entry {
            id: format!("slice-{k}"),
            name: format!("slice {k}/{SLICES}"),
            filter: format!("not group({HEAVY_GROUP})"),
            partition: format!("slice:{k}/{SLICES}"),
        }));
    }
    entries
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
    fn each_heavy_test_gets_an_entry_of_its_own() {
        let heavy = [
            id("m::maps", "golden::part_1"),
            id("m::maps", "golden::part_0"),
        ];
        let all = heavy.to_vec();
        let entries = matrix(&all, &heavy);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].id, "heavy-1");
        assert_eq!(
            entries[0].filter,
            "binary_id(=m::maps) & test(=golden::part_0)"
        );
        assert_eq!(entries[0].partition, "");
        assert_eq!(entries[1].id, "heavy-2");
        assert_eq!(
            entries[1].filter,
            "binary_id(=m::maps) & test(=golden::part_1)"
        );
    }

    // AC: CE-08S.2
    #[test]
    fn the_light_tests_are_sliced() {
        let heavy = [id("m::maps", "parity::big")];
        let all = [heavy[0].clone(), id("m", "a::light"), id("m", "b::light")];
        let entries = matrix(&all, &heavy);
        assert_eq!(entries.len(), 1 + SLICES);
        let slices: Vec<&Entry> = entries
            .iter()
            .filter(|e| e.id.starts_with("slice-"))
            .collect();
        assert_eq!(slices.len(), SLICES);
        for (k, slice) in slices.iter().enumerate() {
            assert_eq!(slice.id, format!("slice-{}", k + 1));
            assert_eq!(slice.filter, "not group(slow-heavy)");
            assert_eq!(slice.partition, format!("slice:{}/{SLICES}", k + 1));
        }
    }

    // AC: CE-08S.2
    #[test]
    fn a_name_in_two_binaries_gets_one_entry_per_binary() {
        let heavy = [id("m::maps", "parity::big"), id("m::other", "parity::big")];
        let entries = matrix(&heavy, &heavy);
        let filters: Vec<&str> = entries.iter().map(|e| e.filter.as_str()).collect();
        assert_eq!(
            filters,
            [
                "binary_id(=m::maps) & test(=parity::big)",
                "binary_id(=m::other) & test(=parity::big)"
            ]
        );
        assert_ne!(entries[0].id, entries[1].id);
    }

    // AC: CE-08S.2
    #[test]
    fn no_light_tests_means_no_slices() {
        let heavy = [id("m::maps", "parity::big")];
        let entries = matrix(&heavy, &heavy);
        assert_eq!(entries.len(), 1);
        assert!(entries.iter().all(|e| !e.id.starts_with("slice-")));
    }

    // AC: CE-08S.2
    #[test]
    fn nothing_listed_means_an_empty_matrix() {
        assert_eq!(matrix(&[], &[]), Vec::new());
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
        let entries = matrix(&all, &heavy);
        assert_eq!(entries.len(), 3 + SLICES);
        Ok(())
    }

    #[test]
    fn text_that_is_not_the_list_is_an_error() {
        assert!(listed("{}").is_err());
    }
}
