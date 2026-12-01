//! The runs of one planned stage (P30 spec §5.2 items 13, 17, 18): an `EachLevel` stage on a map
//! with levels runs once per level, bottom to top, every other stage once. Each run has its own
//! context key, name and metric label; the golden record keeps one stage per planned stage.

use std::time::Instant;

use theos_map_format::LayerKey;

use super::{Execution, hash_writes, label, record, run_stage};
use crate::error::RunError;
use crate::golden::GoldenStage;
use crate::kernels::num::to_u32;
use crate::kernels::walk::WalkModel;
use crate::progress::{CancelToken, Progress};
use crate::recipe::PlannedStage;
use crate::stage::{LevelRuns, Registry, Scope, StageError};
use crate::world::World;

/// What every planned stage of one run shares.
pub(super) struct Pipeline<'a> {
    /// The stages by id.
    pub registry: &'a Registry,
    /// The run seed.
    pub seed: u64,
    /// The run's cancel token.
    pub cancel: &'a CancelToken,
    /// The number of planned stages, for progress events.
    pub total: u32,
    /// The plan's walk model, given to every run of every stage: it is map-scoped (P31 spec
    /// §6.1), so it is the same on every level.
    pub walk_model: Option<WalkModel>,
}

/// Runs the planned stage at `index` once per [`Run`] (each with progress, a cancel check, its
/// own context, `catch_unwind`, checks and metrics), then hashes its writes into one golden stage
/// and records its wall time, summed over its runs, under its label.
///
/// # Errors
/// [`RunError::Cancelled`]; an unregistered stage; what [`run_stage`], [`record`] and
/// [`hash_writes`] return, naming the run.
pub(super) fn run_planned(
    world: &mut World,
    pipeline: &Pipeline<'_>,
    index: usize,
    planned: &PlannedStage,
    progress: &mut dyn FnMut(&Progress),
    out: &mut Execution,
) -> Result<(), RunError> {
    let started = Instant::now();
    let label = label(planned);
    for run in runs(world, planned, &label) {
        progress(&Progress {
            stage: run.name.clone(),
            done: to_u32(index),
            total: pipeline.total,
        });
        if pipeline.cancel.is_cancelled() {
            return Err(RunError::Cancelled);
        }
        let stage = pipeline
            .registry
            .get(planned.id)
            .ok_or_else(|| unregistered(planned))?;
        let report = run_stage(world, stage, planned, &run, pipeline, progress)?;
        record(world, stage, planned, &run, report, out)?;
    }
    out.golden.stages.push(GoldenStage {
        key: planned.key.clone(),
        layers: hash_writes(world, planned)?,
    });
    out.timing_s.insert(label, started.elapsed().as_secs_f64());
    Ok(())
}

fn unregistered(planned: &PlannedStage) -> RunError {
    RunError::StageFailed {
        stage: planned.id.to_owned(),
        source: StageError::Failed {
            stage: planned.id.to_owned(),
            message: "the stage is not registered".to_owned(),
        },
    }
}

/// One run of a planned stage: on one level, or once for the whole map.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Run {
    /// The level the run is bound to; `None` for a run once for the whole map.
    pub level: Option<String>,
    /// The key of the run's random streams: `<key>@<L>` on level L, else the planned key.
    pub key: String,
    /// The name in progress events, findings and errors: `<id>@<L>` on level L, else the id.
    pub name: String,
    /// The label of the run's metrics and report: `<label>.<L>` on level L, else the label, so
    /// the metrics land under `stages.<label>.<L>.<metric>` in the summary.
    pub label: String,
}

/// The runs of `planned` over `world`, in order: one per level of the world, bottom to top, for
/// an `EachLevel` stage on a map with levels; one run without a level otherwise.
pub(super) fn runs(world: &World, planned: &PlannedStage, label: &str) -> Vec<Run> {
    if planned.levels == LevelRuns::EachLevel && !world.levels().is_empty() {
        world
            .levels()
            .iter()
            .map(|level| Run {
                level: Some(level.id.clone()),
                key: format!("{}@{}", planned.key, level.id),
                name: format!("{}@{}", planned.id, level.id),
                label: format!("{label}.{}", level.id),
            })
            .collect()
    } else {
        vec![Run {
            level: None,
            key: planned.key.clone(),
            name: planned.id.to_owned(),
            label: label.to_owned(),
        }]
    }
}

/// The keys of the layers a declared write of `scope` and `name` stands for in `world`: one per
/// level for a level-scoped write on a map with levels (also for a stage that runs once), the
/// map layer otherwise.
pub(super) fn write_keys(world: &World, scope: Scope, name: &str) -> Vec<LayerKey> {
    if scope == Scope::Level && !world.levels().is_empty() {
        world
            .levels()
            .iter()
            .map(|level| LayerKey {
                level: Some(level.id.clone()),
                name: name.to_owned(),
            })
            .collect()
    } else {
        vec![LayerKey {
            level: None,
            name: name.to_owned(),
        }]
    }
}

/// The golden key of the layer `key`: `<L>/<name>` for a level layer (its path in the package),
/// `name` for a map layer.
pub(super) fn golden_name(key: &LayerKey) -> String {
    match &key.level {
        Some(level) => format!("{level}/{}", key.name),
        None => key.name.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // AC: CE-79.4
    #[test]
    fn golden_names_carry_the_level_only_on_level_layers() {
        let key = |level: Option<&str>| LayerKey {
            level: level.map(str::to_owned),
            name: "walkable".to_owned(),
        };
        assert_eq!(golden_name(&key(Some("upper"))), "upper/walkable");
        assert_eq!(golden_name(&key(None)), "walkable");
    }
}
