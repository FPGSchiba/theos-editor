//! The floor frame (P31): maps without void keep the layers of the previous generator version.

use theos_maps::golden::{GOLDEN_RUNS, GoldenRun, GoldenSpec, golden_path, load};

use crate::support::{TestResult, golden_run};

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
