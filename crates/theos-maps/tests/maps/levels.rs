//! The indoor floor with levels through the public API (P30): `stacked-works` and the fixture
//! `fixture-levels` run on seeds 1 to 8 and pass their constraints.

use std::collections::BTreeSet;
use std::fs::File;
use std::io::BufReader;

use theos_map_format::Package;
use theos_maps::{CancelToken, Progress, RunManifest, run};

use crate::support::{TestResult, files, recipes, request};

/// A run's folder, package and manifest.
struct Done {
    dir: tempfile::TempDir,
    package: Package,
    manifest: RunManifest,
}

/// Runs `recipe` with `seed` and reads the package back through the format's reader.
fn done(recipe: &str, seed: u64) -> Result<Done, Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let manifest = run(
        &request(recipe, seed),
        &recipes(),
        dir.path(),
        &mut |_: &Progress| {},
        &CancelToken::new(),
    )?;
    let file = manifest.outputs.get("package").ok_or("no package")?;
    let package = theos_map_format::read(BufReader::new(File::open(dir.path().join(file))?))?;
    Ok(Done {
        dir,
        package,
        manifest,
    })
}

/// A property of a feature.
fn prop<'a>(f: &'a geojson::Feature, key: &str) -> Option<&'a serde_json::Value> {
    f.properties.as_ref()?.get(key)
}

/// A text property of a feature.
fn text<'a>(f: &'a geojson::Feature, key: &str) -> Option<&'a str> {
    prop(f, key).and_then(serde_json::Value::as_str)
}

/// The index of level `id` in the frame's list.
fn level_index(levels: &[theos_map_format::Level], id: Option<&str>) -> Option<usize> {
    levels.iter().position(|l| Some(l.id.as_str()) == id)
}

/// Every constraint passes. The package carries the analysis metrics and the features, not the
/// room graph, so the CE-79.2 checks read those back: the `rooms` metric equals the room
/// features, every drop falls from a higher level to a lower one, and the run (the `playability`
/// stage fails it on an unreached room, an unsafe drop, an `upward_drop` or an unsolvable lock)
/// finished. The graph itself is checked in `render::interior::stacked_tests`.
fn check_playable(d: &Done, at: &str) {
    assert_eq!(
        d.manifest.results.get("pass"),
        Some(&serde_json::Value::Bool(true)),
        "{at}: {:?}",
        d.manifest.results
    );
    let analysis = &d.package.manifest.summary["stages"]["playability"];
    let rooms = analysis["rooms"].as_f64().unwrap_or(-1.0);
    assert!(rooms > 0.0, "{at}: {analysis}");
    let features = &d.package.features.features;
    let room_features = features
        .iter()
        .filter(|f| text(f, "kind") == Some("room"))
        .count();
    assert!(
        (rooms - f64::from(u32::try_from(room_features).unwrap_or(u32::MAX))).abs() < 0.5,
        "{at}: {rooms} rooms, {room_features} room features"
    );
    let levels = d.package.manifest.frame.levels.as_deref().unwrap_or(&[]);
    for f in features
        .iter()
        .filter(|f| text(f, "kind") == Some("link") && text(f, "type") == Some("drop"))
    {
        let from = level_index(levels, text(f, "from_level"));
        let to = level_index(levels, text(f, "to_level"));
        assert!(
            matches!((from, to), (Some(a), Some(b)) if a > b),
            "{at}: a drop from {from:?} to {to:?} does not fall"
        );
    }
}

// AC: CE-79.1
#[test]
fn stacked_works_levels_follow_the_format() -> TestResult {
    for seed in 1..=8 {
        let at = format!("seed {seed}");
        let d = done("stacked-works", seed)?;
        let m = &d.package.manifest;
        let levels = m.frame.levels.as_ref().ok_or(format!("{at}: no levels"))?;
        let listed: Vec<(&str, f64)> = levels
            .iter()
            .map(|l| (l.id.as_str(), l.elevation_m))
            .collect();
        assert_eq!(
            listed,
            [("lower", -6.0), ("ground", 0.0), ("upper", 6.0)],
            "{at}"
        );
        let ids: BTreeSet<&str> = levels.iter().map(|l| l.id.as_str()).collect();
        for layer in &m.layers {
            let level = layer
                .level
                .as_deref()
                .ok_or(format!("{at}: {}", layer.name))?;
            assert!(ids.contains(level), "{at}: {level}");
            assert!(
                layer.file.starts_with(&format!("layers/{level}/")),
                "{at}: {}",
                layer.file
            );
        }
        let features = &d.package.features.features;
        assert!(
            features
                .iter()
                .all(|f| text(f, "level").is_some_and(|l| ids.contains(l))),
            "{at}: a feature without a listed level"
        );
        let step = |a: &str, b: &str| {
            let at = |id: &str| levels.iter().position(|l| l.id == id);
            matches!((at(a), at(b)), (Some(x), Some(y)) if x.abs_diff(y) == 1)
        };
        for ty in ["stair", "ladder", "lift", "drop"] {
            let links: Vec<_> = features
                .iter()
                .filter(|f| text(f, "kind") == Some("link") && text(f, "type") == Some(ty))
                .collect();
            assert!(!links.is_empty(), "{at}: no {ty} link");
            for f in links {
                let (from, to) = (text(f, "from_level"), text(f, "to_level"));
                assert!(
                    matches!((from, to), (Some(a), Some(b)) if step(a, b)),
                    "{at}: {ty} {from:?} to {to:?}"
                );
            }
        }
        let [rows, cols] = m.frame.grid;
        for level in ["lower", "ground", "upper"] {
            let file = d
                .manifest
                .outputs
                .get(&format!("base-{level}"))
                .ok_or(format!("{at}: no base-{level}"))?;
            let decoder = png::Decoder::new(BufReader::new(File::open(d.dir.path().join(file))?));
            let info = decoder.read_info()?;
            assert_eq!(
                (info.info().width, info.info().height),
                (2 * cols, 2 * rows),
                "{at}: base-{level}"
            );
        }
    }
    Ok(())
}

// AC: CE-79.2
#[test]
fn stacked_works_is_playable_on_seeds_1_to_8() -> TestResult {
    for seed in 1..=8 {
        check_playable(&done("stacked-works", seed)?, &format!("seed {seed}"));
    }
    Ok(())
}

// AC: CE-79.2
#[test]
fn fixture_levels_is_playable_on_seeds_1_to_8() -> TestResult {
    for seed in 1..=8 {
        check_playable(&done("fixture-levels", seed)?, &format!("seed {seed}"));
    }
    Ok(())
}

#[test]
fn fixture_levels_repeats() -> TestResult {
    let (a, b) = (done("fixture-levels", 3)?, done("fixture-levels", 3)?);
    assert_eq!(files(a.dir.path())?, files(b.dir.path())?);
    Ok(())
}

/// The manifest's frame lists the levels of a levelled map, bottom to top.
#[test]
fn a_levelled_run_reports_its_levels() -> TestResult {
    // AC: CE-29.2
    let d = done("fixture-levels", 1)?;
    let levels = d.manifest.frame.levels.as_ref().ok_or("no levels")?;
    let ids: Vec<&str> = levels.iter().map(|l| l.id.as_str()).collect();
    assert_eq!(ids, ["ground", "upper"]);
    assert!(levels[0].elevation_m < levels[1].elevation_m);
    Ok(())
}

/// A map without levels has no `levels` key in its frame.
#[test]
fn a_terrain_run_has_no_levels() -> TestResult {
    // AC: CE-29.2
    let d = done("fixture-small", 1)?;
    assert!(d.manifest.frame.levels.is_none());
    assert!(
        serde_json::to_value(&d.manifest)?["frame"]
            .get("levels")
            .is_none()
    );
    Ok(())
}
