//! Parity with 0.3.0 for settlements (spec P29 §5.17): CE-78.3.
//!
//! `market-town` as a child of the `fixture-small` seed 1 feature `town-1` passes all its
//! constraints on at least as many of the seeds 1–8 as 0.3.0 did on the same window
//! (`tests/fixtures/parity/settlement-0.3.0.toml`, recorded by Task 13). A seed passes when the
//! run's results say so: the metrics are the generator's, the test does not recompute them.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use serde::Deserialize;
use theos_maps::RunManifest;
use theos_maps::constraints::result_key;

use crate::support::{TestResult, child_request, parent_package, run_into};

/// The reference file, relative to the crate.
const FIXTURE: &str = "tests/fixtures/parity/settlement-0.3.0.toml";

/// The prefix of a metric's constraint path in the recipe.
const METRICS: &str = "stages.settlement_metrics";

/// The seeds of the parity runs.
const SEEDS: std::ops::RangeInclusive<u64> = 1..=8;

/// What 0.3.0 recorded for one seed.
#[derive(Debug, Deserialize)]
struct SeedRow {
    seed: u64,
    passes: bool,
    #[serde(flatten)]
    metrics: BTreeMap<String, f64>,
}

/// The 0.3.0 reference.
#[derive(Debug, Deserialize)]
struct SettlementReference {
    ranges: BTreeMap<String, [f64; 2]>,
    seed: Vec<SeedRow>,
}

impl SettlementReference {
    /// Reads the fixture at `path` (relative to the crate).
    fn load(path: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
        Ok(toml::from_str(&std::fs::read_to_string(file)?)?)
    }

    /// Whether `row`'s metrics all lie inside the ranges.
    fn holds(&self, row: &SeedRow) -> bool {
        self.ranges.iter().all(|(name, [lo, hi])| {
            row.metrics
                .get(name)
                .is_some_and(|value| lo <= value && value <= hi)
        })
    }

    /// How many seeds passed with 0.3.0, by the recorded flags.
    fn passes(&self) -> usize {
        self.seed.iter().filter(|row| row.passes).count()
    }

    /// Whether the seed passed with 0.3.0.
    fn passed(&self, seed: u64) -> Option<bool> {
        self.seed.iter().find(|r| r.seed == seed).map(|r| r.passes)
    }
}

/// The constraints a run failed: the names whose `_ok` result is false.
fn failed(manifest: &RunManifest) -> Vec<String> {
    manifest
        .results
        .iter()
        .filter(|(_, v)| v.as_bool() == Some(false))
        .filter_map(|(k, _)| k.strip_suffix("_ok").map(str::to_owned))
        .collect()
}

// AC: CE-78.3
#[test]
fn slow_market_town_passes_at_least_as_often_as_0_3_0() -> TestResult {
    let reference = SettlementReference::load(FIXTURE)?;

    // The fixture agrees with itself: the flags are what the ranges give, one row per seed.
    for row in &reference.seed {
        assert_eq!(
            reference.holds(row),
            row.passes,
            "fixture seed {}: flag vs ranges",
            row.seed
        );
    }
    let rows: Vec<u64> = reference.seed.iter().map(|r| r.seed).collect();
    assert_eq!(rows, SEEDS.collect::<Vec<_>>(), "the fixture has seeds 1-8");

    let dir = tempfile::tempdir()?;
    let parent = parent_package(dir.path())?;
    let mut table = String::from("seed  0.3.0  now  failed constraints\n");
    let mut passed = 0;
    for seed in SEEDS {
        let out = tempfile::tempdir()?;
        let request = child_request("market-town", seed, &parent, "town-1");
        let (manifest, _) = run_into(&request, out.path())?;
        // market-town's constraints equal the fixture's ranges.
        for (name, [lo, hi]) in &reference.ranges {
            let key = result_key(&format!("{METRICS}.{name}"));
            assert_eq!(
                manifest
                    .results
                    .get(&format!("{key}_min"))
                    .and_then(serde_json::Value::as_f64),
                Some(*lo),
                "{name} min"
            );
            assert_eq!(
                manifest
                    .results
                    .get(&format!("{key}_max"))
                    .and_then(serde_json::Value::as_f64),
                Some(*hi),
                "{name} max"
            );
        }
        let pass = manifest
            .results
            .get("pass")
            .and_then(serde_json::Value::as_bool)
            == Some(true);
        passed += usize::from(pass);
        writeln!(
            table,
            "{seed:>4}  {:>5}  {:>3}  {}",
            reference.passed(seed).unwrap_or(false),
            pass,
            failed(&manifest).join(", ")
        )?;
    }
    assert!(
        passed >= reference.passes(),
        "{passed} seeds pass, 0.3.0 passed {}\n{table}",
        reference.passes()
    );
    Ok(())
}
