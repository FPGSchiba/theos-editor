//! `run`: one recipe and seed, from the catalog to the files in the output folder (spec §5.6).
//!
//! The order: find the recipe in the catalog, check the inputs, decide standalone or child (open
//! the parent of `from`), plan with the request's inputs,
//! check that the stages write every layer the outputs read (ledger ruling P3), claim the output
//! names (nothing is written when one is taken), run the pipeline, then the
//! steps `constraints`, `features`, `renders` and `package`, each with its own progress event
//! and cancel check, and with panics caught like a stage's. The outputs get their names only at
//! the end; on any error, on cancel and while a panic unwinds, the files the run created are
//! removed and nothing else.

use std::path::{Path, PathBuf};

use theos_map_format::sha256_hex;

use super::needs;
use super::outputs::{FEATURES, Outputs, PACKAGE};
use super::steps::{self, Steps};
use super::{GENERATOR, ManifestFrame, ManifestLevel, RunManifest, RunRequest, VERSION};
use crate::child::{ParentContext, feature_id};
use crate::error::RunError;
use crate::golden::GoldenRun;
use crate::package::RunRecord;
use crate::progress::{CancelToken, Progress};
use crate::recipe::{self, LoadedRecipe, Plan, Planning, RecipeError};
use crate::render;
use crate::runner::execute;
use crate::stage::{Registry, Runs};

/// Runs the recipe `request.recipe` (from the built-ins and `recipe_dirs`, later folders winning
/// by id) with `request.seed`, and writes its outputs into the existing folder `out_dir`: the
/// standard renders (`base`, `truth`, `geology`, `resources`, `inworld`), the recipe's extra
/// renders, the `features` and the `package`, named `s<seed>-<role>.png`,
/// `s<seed>-features.geojson` and `s<seed>.theosmap` (plan ruling L10).
///
/// `progress` gets a `{stage, done, total}` event before every pipeline stage, the events long
/// stages report themselves, and one at the start of each step after the pipeline
/// (`constraints`, `features`, one `renders` event per render, `package`). These events name the
/// steps in order, not the order of the work inside them: the features are already built in
/// `constraints` (the `features.<type>` counts come from their ids), and the `features` event
/// starts the writing of their file. `cancel` stops the run at its next cancel point. Request
/// notes are ignored: the generator accepts none in P08.
///
/// # Errors
/// [`RunError::Recipe`] when a recipe folder or file cannot be read, the recipe is unknown or a
/// broken file with its id hides it, `from` is set for a recipe without a `feature` input or
/// missing for a child recipe that has no standalone stage, an input is given, the recipe is invalid, or
/// its stages do not write a layer the package or a render reads (or write it as another kind);
/// [`RunError::Child`] when the parent package or its feature is refused;
/// [`RunError::OutputExists`] when an output's name or its `.part` name is taken in `out_dir`,
/// at the claim or before the final rename; [`RunError::OverBudget`]; [`RunError::Cancelled`];
/// the stage errors of the pipeline ([`RunError::StageFailed`], [`RunError::StagePanicked`],
/// [`RunError::FindingFailed`], [`RunError::NonFinite`], [`RunError::NonFiniteValue`],
/// [`RunError::NonFiniteMetric`]); [`RunError::StagePanicked`] naming the step (`constraints`,
/// `features`, `renders` or `package`) when a step after the pipeline panics;
/// [`RunError::Render`], [`RunError::Output`], [`RunError::Format`] and [`RunError::Io`] from the
/// outputs. On every error the files the run created are removed.
///
/// # Panics
/// Not on its own: a panic inside a stage or inside a step after the pipeline is caught and
/// returned as [`RunError::StagePanicked`]. Only a panic of the caller's `progress` closure on
/// the event the runner reports before a pipeline stage unwinds out of `run`; no output is
/// written while the pipeline runs, so it leaves no file behind.
pub fn run(
    request: &RunRequest,
    recipe_dirs: &[PathBuf],
    out_dir: &Path,
    progress: &mut dyn FnMut(&Progress),
    cancel: &CancelToken,
) -> Result<RunManifest, RunError> {
    run_inner(
        &Registry::builtin(),
        request,
        recipe_dirs,
        out_dir,
        progress,
        cancel,
    )
    .map(|(manifest, _)| manifest)
}

/// [`run`] with the stages of `registry`, also returning the golden record: the stage hashes of
/// the pipeline, `features` = the SHA-256 of the features file's bytes and `package` = that of
/// the `.theosmap` (CE-77.1).
///
/// # Errors
/// The errors of [`run`].
pub(crate) fn run_inner(
    registry: &Registry,
    request: &RunRequest,
    recipe_dirs: &[PathBuf],
    out_dir: &Path,
    progress: &mut dyn FnMut(&Progress),
    cancel: &CancelToken,
) -> Result<(RunManifest, GoldenRun), RunError> {
    let Planned {
        loaded,
        parent,
        plan,
    } = plan_request(registry, request, recipe_dirs)?;
    let renders = needs::render_names(&plan);
    // One picture per level for a per-level render on a map with levels, named `<name>-<level>`.
    let drawn: Vec<(&str, Option<&str>, String)> = renders
        .iter()
        .flat_map(|&name| {
            render::pictures(plan.kind, name, &plan.levels)
                .into_iter()
                .map(move |(role, level)| (name, level, role))
        })
        .collect();
    let mut roles: Vec<String> = drawn.iter().map(|(_, _, role)| role.clone()).collect();
    roles.extend([FEATURES.to_owned(), PACKAGE.to_owned()]);
    let mut outputs = Outputs::claim(out_dir, request.seed, &roles)?;
    let seed = request.seed;
    let execution = execute(
        &plan,
        seed,
        registry,
        &request.options,
        parent.as_ref(),
        progress,
        cancel,
    )?;
    let world = &execution.world;
    let mut post = Steps::new(progress, cancel, execution.timing_s.clone());

    let checked = post.timed("constraints", |s| {
        s.report("constraints", 0, 1)?;
        steps::constraints(&execution, &plan, seed)
    })?;
    let features_sha = post.timed(FEATURES, |s| {
        s.report(FEATURES, 0, 1)?;
        let bytes = steps::features_bytes(&checked.features)?;
        outputs.write(FEATURES, &bytes)?;
        Ok(sha256_hex(&bytes))
    })?;
    post.timed("renders", |s| {
        for (done, (name, level, role)) in drawn.iter().enumerate() {
            s.report("renders", done, drawn.len())?;
            let png = steps::draw(name, *level, world, &plan, &checked.title, s.cancel())?;
            outputs.write(role, &png)?;
        }
        Ok(())
    })?;
    let record = RunRecord {
        raw_recipe: &loaded.raw,
        seed,
        inputs: &request.inputs,
        results: checked.results.clone(),
        summary: checked.summary,
        features: checked.features,
    };
    let package_sha = post.timed(PACKAGE, |s| {
        s.report(PACKAGE, 0, 1)?;
        let bytes = steps::package_bytes(world, &plan, record, s.cancel())?;
        outputs.write(PACKAGE, &bytes)?;
        Ok(sha256_hex(&bytes))
    })?;
    let files = outputs.commit()?;

    let manifest = RunManifest {
        generator: format!("{GENERATOR}@{VERSION}"),
        recipe: plan.recipe_id.clone(),
        seed,
        inputs: request.inputs.clone(),
        frame: ManifestFrame {
            size_m: plan.frame.size_m(),
            origin_m: plan.origin_m,
            levels: (!plan.levels.is_empty()).then(|| {
                plan.levels
                    .iter()
                    .map(|l| ManifestLevel {
                        id: l.id.clone(),
                        elevation_m: l.elevation_m,
                    })
                    .collect()
            }),
        },
        outputs: files,
        results: checked.results,
        timing: post.into_timing(),
    };
    let mut golden = execution.golden;
    golden.features = features_sha;
    golden.package = package_sha;
    Ok((manifest, golden))
}

/// A request planned up to the point where the run would claim its outputs.
pub(super) struct Planned {
    /// The recipe as loaded.
    pub(super) loaded: LoadedRecipe,
    /// The opened parent of a child run.
    pub(super) parent: Option<ParentContext>,
    /// The plan, its window and its layers checked.
    pub(super) plan: Plan,
}

/// The planning prefix of a run, shared by [`run_inner`] and `estimate_request`: find the recipe,
/// open the parent, plan, check the window and check that the stages write every layer the outputs
/// read. Claims no output and writes no file.
pub(super) fn plan_request(
    registry: &Registry,
    request: &RunRequest,
    recipe_dirs: &[PathBuf],
) -> Result<Planned, RunError> {
    let loaded = find(request, recipe_dirs)?;
    let parent = open_parent(&loaded, registry, request)?;
    let planning = parent
        .as_ref()
        .map_or(Planning::Standalone, Planning::Child);
    let plan = recipe::plan(&loaded, registry, &request.inputs, planning)?;
    if let (Some(parent), Some(origin_m)) = (parent.as_ref(), plan.origin_m) {
        crate::child::check_window_over_void(parent, origin_m, plan.frame.size_m())?;
    }
    needs::check(&plan)?;
    Ok(Planned {
        loaded,
        parent,
        plan,
    })
}

/// The recipe of `request` from the catalog of the built-ins and `recipe_dirs`.
fn find(request: &RunRequest, recipe_dirs: &[PathBuf]) -> Result<LoadedRecipe, RecipeError> {
    let mut catalog = recipe::catalog(recipe_dirs)?;
    let Some(loaded) = catalog.recipes.remove(&request.recipe) else {
        // A broken file that names this id hid the recipe: report its error, not "unknown".
        return Err(
            match catalog
                .problems
                .into_iter()
                .find(|p| p.id.as_deref() == Some(request.recipe.as_str()))
            {
                Some(problem) => RecipeError::Parse {
                    origin: problem.file.display().to_string(),
                    message: problem.message,
                },
                None => RecipeError::UnknownRecipe(request.recipe.clone()),
            },
        );
    };
    Ok(loaded)
}

/// Decides how the run starts (ledger ruling L5) and opens the parent of a child run.
///
/// A request with `from` needs a recipe with a `feature` input; the parent is opened and the
/// feature checked. A request without `from` for such a recipe runs standalone only when its
/// stage list names a registered `Runs::Standalone` stage and the request gives no feature
/// input; otherwise it is refused for its missing `from`.
fn open_parent(
    loaded: &LoadedRecipe,
    registry: &Registry,
    request: &RunRequest,
) -> Result<Option<ParentContext>, RunError> {
    let id = &loaded.recipe.id;
    let refuse = |parameter: &str, message: String| RecipeError::Invalid {
        recipe: id.clone(),
        stage: None,
        layer: None,
        parameter: Some(parameter.to_owned()),
        message,
    };
    let inputs = loaded.recipe.inputs();
    inputs
        .check(&request.inputs)
        .map_err(|e| refuse(&e.input, e.message))?;
    match (&request.from, inputs.feature()) {
        (Some(from), Some((input, parent_types))) => {
            let feature = feature_id(&request.inputs, input)?;
            Ok(Some(ParentContext::open(
                from,
                input,
                feature,
                parent_types,
            )?))
        }
        (Some(_), None) => Err(refuse(
            "from",
            format!("recipe `{id}` starts from no other map, so `from` must be empty"),
        )
        .into()),
        (None, Some((input, _))) => {
            // Read from the stage list, not a standalone plan: a child-only settlement recipe
            // has no frame without a parent, so planning it would fail on the frame first and
            // hide the missing `from` (P29 Task 31). A standalone recipe is planned by the run.
            let standalone = loaded.recipe.stages.iter().any(|table| {
                table
                    .get("id")
                    .and_then(toml::Value::as_str)
                    .and_then(|id| registry.get(id))
                    .is_some_and(|st| st.runs() == Runs::Standalone)
            });
            match (standalone, request.inputs.contains_key(input)) {
                (true, false) => Ok(None),
                (true, true) => Err(refuse(
                    input,
                    format!(
                        "recipe `{id}` runs standalone without `from`, so input `{input}` must be absent"
                    ),
                )
                .into()),
                (false, _) => Err(refuse(
                    "from",
                    format!("recipe `{id}` is a child recipe and needs `from`"),
                )
                .into()),
            }
        }
        (None, None) => Ok(None),
    }
}

#[cfg(test)]
mod tests;
