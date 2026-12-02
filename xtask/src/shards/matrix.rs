//! The job matrix of a sharded run (spec §5.4): per suite, one job for each heavy test and
//! `slices` jobs that share the rest. Pure.

use serde::{Deserialize, Serialize};

use super::HEAVY_GROUP;
use super::list::TestId;

/// One job of the matrix.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Entry {
    /// A short id that is unique in the matrix: `<suite>-heavy-<n>`, `<suite>-<k>` or `<suite>`.
    pub id: String,
    /// The name the job shows.
    pub name: String,
    /// The suite the job belongs to.
    pub suite: String,
    /// The nextest archive the job runs from.
    pub archive: String,
    /// The nextest profile of the job.
    pub profile: String,
    /// The nextest filter expression (`-E`) of the job, empty for none.
    pub filter: String,
    /// The nextest partition (`--partition`), empty for none.
    pub partition: String,
    /// Whether the tests of the job run cargo or rustc themselves (`cargo metadata`, a test
    /// workspace), so the job installs the Rust toolchain; nextest runs the archive without one.
    pub toolchain: bool,
}

/// One suite of a run: what its archive lists.
#[derive(Clone, Copy, Debug)]
pub struct SuiteRun<'a> {
    /// The suite name, such as [`super::SLOW`].
    pub suite: &'a str,
    /// The archive file the suite runs from.
    pub archive: &'a str,
    /// The nextest profile the suite runs with.
    pub profile: &'a str,
    /// Every test the suite lists.
    pub all: &'a [TestId],
    /// The tests of the heavy group, which get a job each.
    pub heavy: &'a [TestId],
    /// How many jobs share the tests that are not heavy.
    pub slices: usize,
    /// Whether the suite's tests need the Rust toolchain at run time ([`Entry::toolchain`]).
    pub toolchain: bool,
}

/// The entries of every run, suite after suite. Per suite: `<suite>-heavy-<n>` one per heavy test
/// (filter `binary_id(=B) & test(=N)`, no partition); then, when a listed test is not heavy,
/// `slices` entries `<suite>-<k>` (partition `slice:k/n`, filter `not group(slow-heavy)` when the
/// suite has heavy tests, else none); with one slice and no heavy test, one entry `<suite>`.
/// A suite that lists nothing has no entry.
#[must_use]
pub fn matrix(runs: &[SuiteRun<'_>]) -> Vec<Entry> {
    runs.iter().flat_map(suite_entries).collect()
}

fn suite_entries(run: &SuiteRun<'_>) -> Vec<Entry> {
    let mut heavy = run.heavy.to_vec();
    heavy.sort();
    heavy.dedup();
    let entry = |id: String, name: String, filter: String, partition: String| Entry {
        id,
        name,
        suite: run.suite.to_owned(),
        archive: run.archive.to_owned(),
        profile: run.profile.to_owned(),
        filter,
        partition,
        toolchain: run.toolchain,
    };
    let mut entries: Vec<Entry> = heavy
        .iter()
        .enumerate()
        .map(|(index, test)| {
            entry(
                format!("{}-heavy-{}", run.suite, index + 1),
                format!("{} {}", test.binary_id, test.name),
                format!("binary_id(={}) & test(={})", test.binary_id, test.name),
                String::new(),
            )
        })
        .collect();
    if !run.all.iter().any(|test| !heavy.contains(test)) {
        return entries;
    }
    let filter = if heavy.is_empty() {
        String::new()
    } else {
        format!("not group({HEAVY_GROUP})")
    };
    if run.slices <= 1 && heavy.is_empty() {
        entries.push(entry(
            run.suite.to_owned(),
            run.suite.to_owned(),
            filter,
            String::new(),
        ));
        return entries;
    }
    let slices = run.slices.max(1);
    entries.extend((1..=slices).map(|k| {
        entry(
            format!("{}-{k}", run.suite),
            format!("{} {k}/{slices}", run.suite),
            filter.clone(),
            format!("slice:{k}/{slices}"),
        )
    }));
    entries
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shards::{SLICES, SLOW, TESTS};

    fn id(binary_id: &str, name: &str) -> TestId {
        TestId {
            binary_id: binary_id.to_owned(),
            name: name.to_owned(),
        }
    }

    fn run<'a>(
        suite: &'a str,
        all: &'a [TestId],
        heavy: &'a [TestId],
        slices: usize,
    ) -> SuiteRun<'a> {
        SuiteRun {
            suite,
            archive: "a.tar.zst",
            profile: if suite == SLOW { "slow" } else { "ci" },
            all,
            heavy,
            slices,
            toolchain: suite != SLOW,
        }
    }

    // AC: CE-08S.2
    #[test]
    fn each_heavy_test_gets_an_entry_of_its_own() {
        let heavy = [
            id("m::maps", "golden::part_1"),
            id("m::maps", "golden::part_0"),
        ];
        let entries = matrix(&[run(SLOW, &heavy, &heavy, SLICES)]);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].id, "slow-heavy-1");
        assert_eq!(
            entries[0].filter,
            "binary_id(=m::maps) & test(=golden::part_0)"
        );
        assert_eq!(entries[0].partition, "");
        assert_eq!(entries[1].id, "slow-heavy-2");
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
        let entries = matrix(&[run(SLOW, &all, &heavy, SLICES)]);
        assert_eq!(entries.len(), 1 + SLICES);
        let slices: Vec<&Entry> = entries.iter().filter(|e| !e.id.contains("heavy")).collect();
        assert_eq!(slices.len(), SLICES);
        for (k, slice) in slices.iter().enumerate() {
            assert_eq!(slice.id, format!("slow-{}", k + 1));
            assert_eq!(slice.name, format!("slow {}/{SLICES}", k + 1));
            assert_eq!(slice.filter, "not group(slow-heavy)");
            assert_eq!(slice.partition, format!("slice:{}/{SLICES}", k + 1));
        }
    }

    // AC: CE-08S.2
    #[test]
    fn a_name_in_two_binaries_gets_one_entry_per_binary() {
        let heavy = [id("m::maps", "parity::big"), id("m::other", "parity::big")];
        let entries = matrix(&[run(SLOW, &heavy, &heavy, SLICES)]);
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
        let entries = matrix(&[run(SLOW, &heavy, &heavy, SLICES)]);
        assert_eq!(entries.len(), 1);
        assert!(entries.iter().all(|e| e.id.contains("heavy")));
    }

    // AC: CE-08S.2
    #[test]
    fn nothing_listed_means_an_empty_matrix() {
        assert_eq!(matrix(&[run(SLOW, &[], &[], SLICES)]), Vec::new());
        assert_eq!(matrix(&[]), Vec::new());
    }

    // AC: CE-08T.2
    #[test]
    fn heavy_tests_get_an_entry_each_per_suite() {
        let heavy = [id("m::maps", "parity::big")];
        let slow_all = [heavy[0].clone(), id("m", "a::light")];
        let tests_all = [id("m", "a::t"), id("m", "b::t")];
        let entries = matrix(&[
            run(TESTS, &tests_all, &[], SLICES),
            run(SLOW, &slow_all, &heavy, SLICES),
        ]);
        let ids: Vec<&str> = entries.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(
            ids,
            ["tests-1", "tests-2", "slow-heavy-1", "slow-1", "slow-2"]
        );
        assert_eq!(entries[0].filter, "", "no heavy test, no group filter");
        assert_eq!(entries[0].partition, "slice:1/2");
        assert_eq!(entries[0].suite, TESTS);
        assert_eq!(entries[0].profile, "ci");
        assert_eq!(entries[0].archive, "a.tar.zst");
        assert_eq!(entries[2].name, "m::maps parity::big");
        assert_eq!(entries[2].suite, SLOW);
        assert_eq!(entries[2].profile, "slow");
        assert_eq!(entries[3].filter, "not group(slow-heavy)");
        // Every entry carries the toolchain need of its suite.
        assert!(entries[..2].iter().all(|entry| entry.toolchain));
        assert!(entries[2..].iter().all(|entry| !entry.toolchain));
    }

    // AC: CE-08T.2
    #[test]
    fn a_whole_suite_is_one_entry() {
        let all = [id("m", "a"), id("m", "b")];
        let entries = matrix(&[run("engine", &all, &[], 1)]);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].id, "engine");
        assert_eq!(entries[0].filter, "");
        assert_eq!(entries[0].partition, "");
    }
}
