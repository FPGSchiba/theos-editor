//! Golden hashes per generator version (CE-77.1, CE-77.2, spec §5.14).
//!
//! The file of [`VERSION`] is recorded by `cargo run -p theos-maps --example bless` in one
//! process and compared here in another, which also proves that runs in two processes give the
//! same package bytes (plan ruling L28).

use std::collections::BTreeMap;
use std::io::Write as _;

use theos_maps::golden::{
    GOLDEN_RUNS, GoldenFile, GoldenMismatch, GoldenRun, GoldenSpec, GoldenStage, compare,
    golden_path, load, record,
};
use theos_maps::{GENERATOR, VERSION};

type Key<'a> = (
    &'a str,
    u64,
    Vec<(&'a str, &'a str)>,
    Option<(&'a str, u64)>,
);

/// What identifies a recorded run: recipe, seed, inputs and parent.
fn run_key(run: &GoldenRun) -> Key<'_> {
    (
        &run.recipe,
        run.seed,
        run.inputs
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect(),
        run.from.as_ref().map(|p| (p.recipe.as_str(), p.seed)),
    )
}

/// The same key of a [`GoldenSpec`].
fn spec_key(spec: &GoldenSpec) -> Key<'_> {
    (spec.recipe, spec.seed, spec.inputs.to_vec(), spec.from)
}

use crate::support::{TestResult, golden_run};

/// The generator version before the floor frame; its golden file stays as recorded.
const PREVIOUS: &str = "1.2.0";

/// The number of parts the golden runs are split into, one `slow_golden_part_<k>` test each.
const GOLDEN_PARTS: usize = 4;
/// The part the golden run at `index` of `GOLDEN_RUNS` belongs to.
fn golden_part(index: usize) -> usize {
    index % GOLDEN_PARTS
}
/// The number of `slow_golden_part_*` tests below.
const GOLDEN_PART_TESTS: usize = 4;
const _: () = assert!(
    GOLDEN_PARTS == GOLDEN_PART_TESTS,
    "one slow_golden_part_ test per part"
);

// AC: CE-77.1
// AC: CE-78.4
#[test]
fn the_golden_file_holds_exactly_the_golden_runs() {
    let path = golden_path(VERSION);
    let file = load(&path).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(file.generator, format!("{GENERATOR}@{VERSION}"));
    let recorded: Vec<_> = file.run.iter().map(run_key).collect();
    let expected: Vec<_> = GOLDEN_RUNS.iter().map(spec_key).collect();
    assert_eq!(
        recorded,
        expected,
        "{} holds other runs than GOLDEN_RUNS; before P08 merges, delete it and run \
         `cargo run -p theos-maps --example bless` (spec ruling 41); once 1.0.0 is on main, \
         raise `VERSION` instead",
        path.display()
    );
}

// AC: CE-08S.1
#[test]
fn every_golden_run_is_in_exactly_one_part() {
    let mut seen = vec![0_usize; GOLDEN_RUNS.len()];
    for part in 0..GOLDEN_PARTS {
        let members: Vec<usize> = (0..GOLDEN_RUNS.len())
            .filter(|&i| golden_part(i) == part)
            .collect();
        assert!(!members.is_empty(), "part {part} runs nothing");
        for i in members {
            seen[i] += 1;
        }
    }
    assert!(seen.iter().all(|&n| n == 1), "{seen:?}");
}

// The hearth-valley run makes these map-scale tests (`slow_`). A mismatch names, per golden run,
// the first stage and layer that differ, and the fresh hashes go to stderr so a platform's whole
// record can be compared with the file.
fn check_golden_part(part: usize) -> TestResult {
    let path = golden_path(VERSION);
    let file = load(&path).map_err(|error| error.to_string())?;
    let mut mismatches = Vec::new();
    for (index, spec) in GOLDEN_RUNS.iter().enumerate() {
        if golden_part(index) != part {
            continue;
        }
        let expected = file.run.get(index).ok_or_else(|| {
            format!(
                "{} has no run {index}, for {} seed {}",
                path.display(),
                spec.recipe,
                spec.seed
            )
        })?;
        if run_key(expected) != spec_key(spec) {
            return Err(format!(
                "{} run {index} is not {} seed {}",
                path.display(),
                spec.recipe,
                spec.seed
            )
            .into());
        }
        let fresh = golden_run(spec)?;
        if let Err(mismatch) = compare(expected, &fresh) {
            let hashes = format!(
                "fresh hashes of {} seed {}:\n{}\n",
                fresh.recipe,
                fresh.seed,
                toml::to_string(&fresh)?
            );
            std::io::stderr().lock().write_all(hashes.as_bytes())?;
            mismatches.push(format!("{} seed {}: {mismatch}", fresh.recipe, fresh.seed));
        }
    }
    assert!(
        mismatches.is_empty(),
        "outputs differ from the golden hashes of {VERSION} ({}):\n{}",
        path.display(),
        mismatches.join("\n")
    );
    Ok(())
}

// AC: CE-77.1
// AC: CE-78.4
// AC: CE-08S.1
#[test]
fn slow_golden_part_0() -> TestResult {
    check_golden_part(0)
}

// AC: CE-77.1
// AC: CE-78.4
#[test]
fn slow_golden_part_1() -> TestResult {
    check_golden_part(1)
}

// AC: CE-77.1
// AC: CE-78.4
#[test]
fn slow_golden_part_2() -> TestResult {
    check_golden_part(2)
}

// AC: CE-77.1
// AC: CE-78.4
#[test]
fn slow_golden_part_3() -> TestResult {
    check_golden_part(3)
}

// The interior runs (a standalone one and a child of a terrain ruin) are recorded and fresh
// runs reproduce them; a changed interior output fails with the stage and layer named.
// AC: CE-80.5
#[test]
fn interior_runs_match_the_golden_hashes() -> TestResult {
    let file = load(&golden_path(VERSION)).unwrap_or_else(|error| panic!("{error}"));
    let interiors: Vec<_> = GOLDEN_RUNS
        .iter()
        .filter(|s| matches!(s.recipe, "choir-hall-ruin" | "ruin-undercroft"))
        .collect();
    assert_eq!(
        interiors.len(),
        2,
        "both interior recipes have a golden run"
    );
    for spec in interiors {
        let expected = file
            .run
            .iter()
            .find(|r| run_key(r) == spec_key(spec))
            .ok_or_else(|| format!("{} seed {} is not recorded", spec.recipe, spec.seed))?;
        let fresh = golden_run(spec)?;
        if let Err(mismatch) = compare(expected, &fresh) {
            return Err(format!("{} seed {}: {mismatch}", spec.recipe, spec.seed).into());
        }
    }
    Ok(())
}

// AC: CE-78.4
#[test]
fn the_golden_runs_cover_a_settlement_and_a_child_map() {
    let settlements: Vec<_> = GOLDEN_RUNS
        .iter()
        .filter(|s| matches!(s.recipe, "village" | "market-town" | "grid-town"))
        .collect();
    assert!(settlements.iter().any(|s| s.from.is_none()));
    assert!(settlements.iter().any(|s| s.from.is_some()));
    assert_eq!(settlements.len(), 3);
}

// A changed parent hash of a child run is named `parent#0` (CE-78.4: the child's recorded
// parent output is part of its golden run).
// AC: CE-78.4
#[test]
fn slow_a_changed_parent_hash_of_a_child_run_is_named() -> TestResult {
    let spec = GOLDEN_RUNS
        .iter()
        .find(|s| s.recipe == "market-town")
        .ok_or("no market-town run")?;
    let golden = golden_run(spec)?;
    let mut changed = golden.clone();
    let stage = changed
        .stages
        .iter_mut()
        .find(|s| s.key == "parent#0")
        .ok_or("the child run has no parent#0 stage")?;
    let (layer, hash) = stage
        .layers
        .iter_mut()
        .next()
        .ok_or("parent#0 wrote no layer")?;
    let layer = layer.clone();
    *hash = "0".repeat(64);
    let message = compare(&golden, &changed)
        .err()
        .ok_or("the change was not seen")?
        .to_string();
    assert!(
        message.contains("stage `parent#0`") && message.contains(&format!("layer `{layer}`")),
        "{message}"
    );
    Ok(())
}

// AC: CE-77.2
#[test]
fn a_changed_output_fails_the_golden_comparison() -> TestResult {
    let golden = golden_run(&GOLDEN_RUNS[0])?;
    let mut changed = golden.clone();
    let stage = changed
        .stages
        .iter_mut()
        .find(|s| s.key == "hydrology#0")
        .ok_or("fixture-small has no hydrology stage")?;
    let hash = stage
        .layers
        .get_mut("discharge")
        .ok_or("hydrology wrote no discharge")?;
    let before = hash.clone();
    *hash = "0".repeat(64);
    assert_ne!(before, *hash);

    let mismatch = compare(&golden, &changed)
        .err()
        .ok_or("the change was not seen")?;
    assert_eq!(
        mismatch,
        GoldenMismatch::Layer {
            stage: "hydrology#0".to_owned(),
            layer: "discharge".to_owned(),
            expected: Some(before),
            actual: Some("0".repeat(64)),
        }
    );
    let message = mismatch.to_string();
    assert!(
        message.contains("stage `hydrology#0`, layer `discharge`"),
        "{message}"
    );

    let mut package = golden.clone();
    package.package = "0".repeat(64);
    assert!(
        matches!(
            compare(&golden, &package),
            Err(GoldenMismatch::Output {
                output: "package",
                ..
            })
        ),
        "a changed package was not seen"
    );
    // The features output too (final review round 4, A2).
    let mut features = golden.clone();
    features.features = "0".repeat(64);
    assert!(
        matches!(
            compare(&golden, &features),
            Err(GoldenMismatch::Output {
                output: "features",
                ..
            })
        ),
        "a changed features output was not seen"
    );
    Ok(())
}

// A `void` hash that changes in `ring-floor`'s `grid#0` is named (CE-77.2).
// AC: CE-77.2
#[test]
fn a_changed_void_hash_of_the_ring_floor_is_named() -> TestResult {
    let file = load(&golden_path(VERSION))?;
    let golden = file
        .run
        .iter()
        .find(|r| r.recipe == "ring-floor" && r.seed == 1)
        .ok_or("ring-floor seed 1 is not recorded")?;
    let mut changed = golden.clone();
    let stage = changed
        .stages
        .iter_mut()
        .find(|s| s.key == "grid#0")
        .ok_or("no grid#0 stage")?;
    let hash = stage.layers.get_mut("void").ok_or("grid#0 has no void")?;
    *hash = "0".repeat(64);
    let message = compare(golden, &changed)
        .err()
        .ok_or("the change was not seen")?
        .to_string();
    assert!(
        message.contains("stage `grid#0`, layer `void`"),
        "{message}"
    );
    Ok(())
}

// AC: CE-77.1
#[test]
fn the_golden_runs_cover_a_floor_with_void() -> TestResult {
    assert!(
        GOLDEN_RUNS
            .iter()
            .any(|s| s.recipe == "ring-floor" && s.seed == 1),
        "GOLDEN_RUNS has no ring-floor seed 1"
    );
    let file = load(&golden_path(VERSION))?;
    let run = file
        .run
        .iter()
        .find(|r| r.recipe == "ring-floor" && r.seed == 1)
        .ok_or("ring-floor seed 1 is not recorded")?;
    let grid = run
        .stages
        .iter()
        .find(|s| s.key == "grid#0")
        .ok_or("no grid#0 stage")?;
    assert!(grid.layers.contains_key("void"), "no void hash in grid#0");
    Ok(())
}

// Both files are read, no run: the generator and format versions are in the manifest, so every
// package hash differs from the previous version's.
// AC: CE-77.1
#[test]
fn every_package_hash_changes_with_the_version() -> TestResult {
    let old = load(&golden_path(PREVIOUS))?;
    let new = load(&golden_path(VERSION))?;
    assert_eq!(old.run.len(), 8, "the 1.2.0 file holds eight runs");
    for before in &old.run {
        let after = new
            .run
            .iter()
            .find(|r| run_key(r) == run_key(before))
            .ok_or_else(|| format!("{} seed {} is not recorded", before.recipe, before.seed))?;
        assert_ne!(
            before.package, after.package,
            "{} seed {}",
            before.recipe, before.seed
        );
    }
    Ok(())
}

// AC: CE-77.2
#[test]
fn bless_refuses_to_overwrite_an_existing_version() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("golden").join(format!("{VERSION}.toml"));
    let first = GoldenFile {
        generator: format!("{GENERATOR}@{VERSION}"),
        run: vec![GoldenRun {
            recipe: "fixture-small".to_owned(),
            seed: 1,
            inputs: BTreeMap::new(),
            from: None,
            features: "a".repeat(64),
            package: "b".repeat(64),
            stages: vec![GoldenStage {
                key: "grid#0".to_owned(),
                layers: BTreeMap::from([("height".to_owned(), "c".repeat(64))]),
            }],
        }],
    };
    record(&path, &first)?;
    let written = std::fs::read(&path)?;

    let mut second = first.clone();
    second.run[0].package = "d".repeat(64);
    let refused = record(&path, &second);
    assert!(
        matches!(refused, Err(theos_maps::golden::GoldenError::Exists { .. })),
        "{refused:?}"
    );
    assert_eq!(std::fs::read(&path)?, written, "the file changed");
    assert_eq!(load(&path)?, first);
    Ok(())
}

// AC: CE-79.4
#[test]
fn the_golden_runs_cover_an_indoor_floor_with_levels() -> TestResult {
    let spec = GOLDEN_RUNS
        .iter()
        .find(|s| s.recipe == "stacked-works" && s.seed == 1)
        .ok_or("GOLDEN_RUNS has no stacked-works seed 1")?;
    let file = load(&golden_path(VERSION)).unwrap_or_else(|error| panic!("{error}"));
    let run = file
        .run
        .iter()
        .find(|r| run_key(r) == spec_key(spec))
        .ok_or("stacked-works seed 1 is not recorded")?;
    let recipe: toml::Table = include_str!("../../recipes/stacked-works.toml").parse()?;
    let levels: Vec<&str> = recipe["levels"]
        .as_array()
        .ok_or("the recipe lists no levels")?
        .iter()
        .filter_map(|l| l["id"].as_str())
        .collect();
    assert!(levels.len() >= 2, "{levels:?}");
    let keys: Vec<&str> = run
        .stages
        .iter()
        .flat_map(|s| s.layers.keys().map(String::as_str))
        .collect();
    for wanted in ["ground/walkable", "upper/envelope"] {
        assert!(keys.contains(&wanted), "no layer key `{wanted}`");
    }
    for key in keys.iter().filter(|k| k.contains('/')) {
        let (level, name) = key.split_once('/').ok_or("no slash")?;
        assert!(
            levels.contains(&level) && !name.is_empty(),
            "`{key}` is not `<listed level id>/<name>`"
        );
    }
    Ok(())
}

/// The version of a golden file name `<major>.<minor>.<patch>.toml`.
fn file_version(name: &str) -> Option<(u64, u64, u64)> {
    let mut parts = name.strip_suffix(".toml")?.split('.');
    let version = (
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
    );
    parts.next().is_none().then_some(version)
}

/// The stages of `run` without the two layers that carry the parent package's hash.
fn hashes_without_parent_package(run: &GoldenRun) -> Vec<GoldenStage> {
    let mut stages = run.stages.clone();
    if run.from.is_some() {
        for stage in &mut stages {
            stage.layers.remove("parent.feature");
            stage.layers.remove("parent.features");
        }
    }
    stages
}

// Across versions the package bytes differ (they hold the version), so only the per-stage layer
// hashes and the `features` hash of runs in both files are compared (spec §5.3, §5.15).
// AC: CE-79.4
#[test]
fn earlier_runs_keep_their_layer_and_feature_hashes() -> TestResult {
    let current = file_version(&format!("{VERSION}.toml")).ok_or("VERSION is not x.y.z")?;
    let folder = golden_path(VERSION);
    let folder = folder.parent().ok_or("golden path has no folder")?;
    let mut previous = None;
    for entry in std::fs::read_dir(folder)? {
        let name = entry?.file_name().to_string_lossy().into_owned();
        if let Some(version) = file_version(&name).filter(|v| *v < current) {
            previous = previous.max(Some((version, name)));
        }
    }
    let (_, name) = previous.ok_or("no earlier golden file")?;
    let earlier = load(&folder.join(&name)).unwrap_or_else(|error| panic!("{error}"));
    let now = load(&golden_path(VERSION)).unwrap_or_else(|error| panic!("{error}"));
    let mut shared = 0;
    for old in &earlier.run {
        let Some(new) = now.run.iter().find(|r| run_key(r) == run_key(old)) else {
            continue;
        };
        shared += 1;
        assert_eq!(
            old.features, new.features,
            "{} seed {}: features",
            old.recipe, old.seed
        );
        // `parent.feature(s)` of a child run embed the SHA-256 of the parent package, which holds
        // the generator version, so they differ across versions by construction.
        assert_eq!(
            hashes_without_parent_package(old),
            hashes_without_parent_package(new),
            "{} seed {}: stage layer hashes differ from {name}",
            old.recipe,
            old.seed
        );
    }
    assert!(shared > 0, "no run is in both {name} and this version");
    Ok(())
}
