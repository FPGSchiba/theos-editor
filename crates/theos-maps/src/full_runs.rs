//! Full runs for the slow unit tests (P29 Task 31): `fixture-small` seed 1 as the parent and a
//! built-in settlement recipe as its child, both through [`crate::run`]. Every slow test that
//! needs a whole child run uses these, so the setup lives in one place.

use std::path::{Path, PathBuf};

use crate::progress::CancelToken;
use crate::runner::RunOptions;
use crate::{RunManifest, RunRequest};

/// A finished run: its output folder (kept while the value lives) and its manifest.
pub(crate) struct FullRun {
    /// The folder the run wrote into.
    pub(crate) dir: tempfile::TempDir,
    /// What the run returned.
    pub(crate) manifest: RunManifest,
}

impl FullRun {
    /// The path of the output `role` (`package`, `features`, `base`, `plan`, …).
    pub(crate) fn output(&self, role: &str) -> PathBuf {
        self.dir.path().join(&self.manifest.outputs[role])
    }
}

/// A request of `recipe`, `seed` and `feature` (as the input `feature`) from `from`.
fn request(recipe: &str, seed: u64, from: Option<PathBuf>, feature: Option<&str>) -> RunRequest {
    let mut inputs = serde_json::Map::new();
    if let Some(id) = feature {
        inputs.insert("feature".to_owned(), id.into());
    }
    RunRequest {
        recipe: recipe.to_owned(),
        seed,
        inputs,
        from,
        notes: Vec::new(),
        options: RunOptions::default(),
    }
}

/// Runs `request` with the built-in recipes into a new temporary folder.
fn run(request: &RunRequest) -> FullRun {
    let dir = tempfile::tempdir().unwrap();
    let manifest = crate::run(request, &[], dir.path(), &mut |_| {}, &CancelToken::new())
        .unwrap_or_else(|e| panic!("{} seed {}: {e}", request.recipe, request.seed));
    FullRun { dir, manifest }
}

/// The package of `fixture-small` seed 1, run into `dir`.
pub(crate) fn parent_package(dir: &Path) -> PathBuf {
    let manifest = crate::run(
        &request("fixture-small", 1, None, None),
        &[],
        dir,
        &mut |_| {},
        &CancelToken::new(),
    )
    .unwrap();
    dir.join(&manifest.outputs["package"])
}

/// The built-in `recipe` with `seed` as a child of `fixture-small` seed 1 on `feature`.
pub(crate) fn child_run(recipe: &str, feature: &str, seed: u64) -> FullRun {
    let parent = tempfile::tempdir().unwrap();
    let from = parent_package(parent.path());
    run(&request(recipe, seed, Some(from), Some(feature)))
}
