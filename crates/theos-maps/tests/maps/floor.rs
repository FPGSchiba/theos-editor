//! The floor frame (P31): maps without void keep the layers of the previous generator version.

use theos_maps::describe;
use theos_maps::golden::{GOLDEN_RUNS, GoldenRun, GoldenSpec, golden_path, load};

use crate::support::{TestResult, golden_run, recipes, run_package};

/// The generator version whose golden hashes maps without void must still reproduce.
const PREVIOUS: &str = "1.2.0";

/// The golden spec that identifies `run`.
fn spec_of(run: &GoldenRun) -> Option<&'static GoldenSpec> {
    GOLDEN_RUNS.iter().find(|spec| {
        spec.recipe == run.recipe
            && spec.seed == run.seed
            && spec.from.is_none()
            && spec.inputs.len() == run.inputs.len()
            && spec
                .inputs
                .iter()
                .all(|(k, v)| run.inputs.get(*k).map(String::as_str) == Some(*v))
    })
}

// A map-scale test (`slow_`): every standalone golden run is computed fresh. Only `grid#0` may
// differ: its `frame` value now records the sides and `void` is new; its `fixed` is unchanged.
// AC: CE-81.2
#[test]
fn slow_maps_without_void_keep_the_previous_layers() -> TestResult {
    let file = load(&golden_path(PREVIOUS))?;
    let mut compared = 0;
    for old in file.run.iter().filter(|run| run.from.is_none()) {
        let spec = spec_of(old).ok_or_else(|| format!("{} is not a golden run", old.recipe))?;
        let fresh = golden_run(spec)?;
        let name = format!("{} seed {}", old.recipe, old.seed);
        assert_eq!(old.stages.len(), fresh.stages.len(), "{name}: stages");
        for (before, after) in old.stages.iter().zip(&fresh.stages) {
            assert_eq!(before.key, after.key, "{name}: stage order");
            let mut expected = before.layers.clone();
            let mut actual = after.layers.clone();
            if before.key == "grid#0" {
                // `frame` differs; `void` is new.
                assert_ne!(expected.remove("frame"), actual.remove("frame"), "{name}");
                assert!(actual.remove("void").is_some(), "{name}: no void layer");
            }
            assert_eq!(expected, actual, "{name}: stage {}", before.key);
        }
        assert_eq!(old.features, fresh.features, "{name}: features");
        compared += 1;
    }
    assert!(compared >= 3, "only {compared} runs compared");
    Ok(())
}

/// The built-in `fixture-small` as the recipe `id`, without its `travel` stage when `travel` is
/// false, with `edit` applied to each of its stage tables.
fn fixture_small_as(
    id: &str,
    travel: bool,
    edit: impl Fn(&mut toml::Table),
) -> Result<tempfile::TempDir, Box<dyn std::error::Error>> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("recipes/fixture-small.toml");
    let mut table: toml::Table = std::fs::read_to_string(path)?.parse()?;
    table.insert("id".to_owned(), id.into());
    let stages = table
        .get_mut("stage")
        .and_then(toml::Value::as_array_mut)
        .ok_or("fixture-small has no stages")?;
    if !travel {
        stages.retain(|s| s.get("id").and_then(toml::Value::as_str) != Some("travel"));
    }
    stages
        .iter_mut()
        .filter_map(toml::Value::as_table_mut)
        .for_each(edit);
    let dir = tempfile::tempdir()?;
    std::fs::write(
        dir.path().join(format!("{id}.toml")),
        toml::to_string(&table)?,
    )?;
    Ok(dir)
}

// A hub Chime limit implies `stages.travel.hub_chime_min`, a path only a planned `travel` stage
// knows: without `travel` the recipe is refused.
#[test]
fn a_hub_chime_limit_without_travel_is_refused() -> TestResult {
    let limit = |stage: &mut toml::Table| {
        if stage.get("id").and_then(toml::Value::as_str) == Some("pois") {
            stage.insert("hub_chime_max_min".to_owned(), 45.0.into());
        }
    };
    let dir = fixture_small_as("limit-no-travel", false, limit)?;
    let d = describe(&[dir.path().to_owned()])?;
    assert!(d.recipes.iter().all(|r| r.id != "limit-no-travel"));
    let problem = d
        .problems
        .iter()
        .find(|p| p.id.as_deref() == Some("limit-no-travel"));
    let message = &problem.ok_or("the recipe was not refused")?.message;
    assert!(message.contains("stages.travel.hub_chime_min"), "{message}");
    Ok(())
}

// `hub = true` alone implies only `stages.settlements.hub`: no `travel` needed.
#[test]
fn a_hub_without_travel_plans() -> TestResult {
    let hub = |stage: &mut toml::Table| {
        if stage.get("id").and_then(toml::Value::as_str) == Some("settlements") {
            stage.insert("hub".to_owned(), true.into());
        }
    };
    let dir = fixture_small_as("hub-no-travel", false, hub)?;
    let d = describe(&[dir.path().to_owned()])?;
    assert!(d.problems.is_empty(), "{:?}", d.problems);
    assert!(d.recipes.iter().any(|r| r.id == "hub-no-travel"));
    Ok(())
}

// AC: CE-81.3
#[test]
fn a_shortfall_of_each_place_type_fails_its_constraint() -> TestResult {
    let text = std::fs::read_to_string(recipes()[0].join("places-short.toml"))?;
    let table: toml::Table = text.parse()?;
    assert!(
        !table.contains_key("constraints"),
        "the recipe asks for none"
    );
    let (_, manifest) = run_package("places-short", 1, &recipes()).map_err(|e| e.to_string())?;
    let results = &manifest.results;
    for (key, asked) in [
        ("features_chime", 3.0),
        ("features_gate_down", 2.0),
        ("features_gate_up", 2.0),
    ] {
        assert_eq!(
            results[&format!("{key}_min")].as_f64(),
            Some(asked),
            "{key}"
        );
        assert_eq!(
            results[&format!("{key}_ok")].as_bool(),
            Some(false),
            "{key}"
        );
        let found = results[key].as_f64().ok_or("a count")?;
        assert!(found < asked, "{key}: {found}");
    }
    assert_eq!(results["pass"].as_bool(), Some(false));
    Ok(())
}

// With `travel`, a hub and `hub_chime_max_min` the recipe validates and runs: the implied
// constraint `stages.travel.hub_chime_min` is known and met.
// AC: CE-81.4
#[test]
fn a_hub_with_a_chime_limit_and_travel_runs() -> TestResult {
    let edit = |stage: &mut toml::Table| match stage.get("id").and_then(toml::Value::as_str) {
        Some("settlements") => {
            stage.insert("hub".to_owned(), true.into());
        }
        Some("pois") => {
            stage.insert("hub_chime_max_min".to_owned(), 600.0.into());
        }
        _ => {}
    };
    let dir = fixture_small_as("hub-with-travel", true, edit)?;
    let d = describe(&[dir.path().to_owned()])?;
    assert!(d.problems.is_empty(), "{:?}", d.problems);
    let (_, manifest) =
        run_package("hub-with-travel", 1, &[dir.path().to_owned()]).map_err(|e| e.to_string())?;
    let minutes = manifest
        .results
        .iter()
        .find(|(k, _)| k.contains("hub_chime_min") && !k.ends_with("_ok"))
        .ok_or_else(|| format!("no hub_chime_min result in {:?}", manifest.results))?;
    assert!(minutes.1.as_f64().is_some_and(|m| m >= 0.0), "{minutes:?}");
    assert_eq!(manifest.results["pass"].as_bool(), Some(true));
    Ok(())
}

// AC: CE-81.2
#[test]
fn frame_edges_hold_the_recipes_side_kinds() -> TestResult {
    use theos_map_format::SideKind::{Open, Wall};
    let (package, _) = run_package("api-small", 1, &recipes()).map_err(|e| e.to_string())?;
    let frame = &package.manifest.frame;
    let edges = frame.edges.ok_or("the package has no frame.edges")?;
    assert_eq!(
        (edges.north, edges.east, edges.south, edges.west),
        (Wall, Wall, Open, Wall)
    );
    assert!(frame.outline.is_none() && frame.hole.is_none());
    assert_eq!(package.manifest.requires, Vec::<String>::new());
    assert!(package.manifest.layers.iter().all(|l| l.name != "void"));
    Ok(())
}
