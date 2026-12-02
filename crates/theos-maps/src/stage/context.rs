//! The context a stage runs in: its declared layers, its random streams, the cancel token and
//! the progress callback.

mod layers;
mod levels;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;

use theos_map_format::LayerKey;

use super::{Access, Finding, LayerSpec, Stage, StageError, StageParams, StageReport};
use crate::grid::Grid;
use crate::kernels::KernelError;
use crate::kernels::walk::WalkModel;
use crate::progress::{CancelToken, Progress};
use crate::rng::StageRng;
use crate::world::{Layer, LayerKind, MapFrame, World};
use levels::Sel;

/// Where a per-step process is in the time loop of the stage that runs it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StepInfo {
    /// The step, from 0.
    pub step: u32,
    /// The number of steps.
    pub steps: u32,
    /// The length of one step in years.
    pub dt_yr: f64,
}

/// What a stage reaches the world through. It hands out only the layers the stage declared for
/// its parameters: a read needs a declared read, a write a declared write of the same kind, and
/// [`StageContext::finish`] checks that every required write happened (spec §5.3).
///
/// Reads borrow the context and writes borrow it mutably, so a stage reads, computes an owned
/// result and writes it. An in-place update takes the layer out (`take_*`, which needs the layer
/// declared as both a read and a write) and writes it back.
///
/// # Reading and taking layers
///
/// Every read ([`StageContext::f64`], [`StageContext::value`], ...) fails with
/// [`StageError::Undeclared`] when the layer is not a declared read, and with
/// [`StageError::WrongKind`] when it is declared, or held by the world, as another kind. A
/// required read fails with [`StageError::Missing`] when the world does not hold the layer; an
/// optional read (`*_opt`) returns `None` instead. A take (`take_*`) also needs a declared write
/// of the same kind. It removes the layer from the world until the stage writes it back, and a
/// refused take leaves the layer in place.
pub struct StageContext<'w> {
    world: &'w mut World,
    /// The name in errors and progress events: the stage id, `<parent>/<process id>` in a child.
    stage: String,
    /// The key of the random streams: `<id>#<occurrence>`, longer in a child.
    key: String,
    reads: Vec<LayerSpec>,
    writes: Vec<LayerSpec>,
    /// The level this run is bound to; `None` for a run once for the whole map.
    level: Option<String>,
    written: BTreeSet<LayerKey>,
    /// The written sets of the contexts this one is a child of, nearest first.
    ancestors: Vec<&'w mut BTreeSet<LayerKey>>,
    rng: StageRng,
    run_seed: u64,
    cancel: CancelToken,
    progress: &'w mut dyn FnMut(&Progress),
    step: Option<StepInfo>,
    walk_model: Option<WalkModel>,
}

impl<'w> StageContext<'w> {
    /// The context of `stage` with `params` over `world`: its declaration comes from the stage,
    /// its random stream is `StageRng::for_key(run_seed, key)`. The runner builds one per
    /// pipeline stage; [`StageContext::child`] builds those of per-step processes the same way.
    pub(crate) fn new(
        world: &'w mut World,
        stage: &dyn Stage,
        params: &dyn StageParams,
        key: &str,
        run_seed: u64,
        cancel: &CancelToken,
        progress: &'w mut dyn FnMut(&Progress),
    ) -> Self {
        Self {
            world,
            stage: stage.id().to_owned(),
            key: key.to_owned(),
            reads: stage.reads(params),
            writes: stage.writes(params),
            level: None,
            written: BTreeSet::new(),
            ancestors: Vec::new(),
            rng: StageRng::for_key(run_seed, key),
            run_seed,
            cancel: cancel.clone(),
            progress,
            step: None,
            walk_model: None,
        }
    }

    /// The context with the plan's walk model, which [`StageContext::walk_model`] hands out.
    #[must_use]
    pub(crate) fn with_walk_model(mut self, model: Option<WalkModel>) -> Self {
        self.walk_model = model;
        self
    }

    /// The terms of every walk of this run: the parameters of the plan's `travel` stage, `None`
    /// when the recipe has none.
    #[must_use]
    pub fn walk_model(&self) -> Option<&WalkModel> {
        self.walk_model.as_ref()
    }

    /// The context of the per-step `process` with `params` inside this stage, keyed `key`
    /// (`<this key>/<process id>#<occurrence>`), at `step`.
    ///
    /// It hands out only the process's declared layers and names itself
    /// `<this stage>/<process id>`. Its writes count as writes of this context too, so
    /// [`StageContext::finish`] and [`StageContext::written`] of this stage see them.
    pub fn child(
        &mut self,
        process: &dyn Stage,
        params: &dyn StageParams,
        key: &str,
        step: StepInfo,
    ) -> StageContext<'_> {
        let mut ancestors = Vec::with_capacity(self.ancestors.len() + 1);
        ancestors.push(&mut self.written);
        ancestors.extend(self.ancestors.iter_mut().map(|set| &mut **set));
        let mut child = StageContext::new(
            &mut *self.world,
            process,
            params,
            key,
            self.run_seed,
            &self.cancel,
            &mut *self.progress,
        )
        .with_walk_model(self.walk_model);
        child.stage = format!("{}/{}", self.stage, process.id());
        child.ancestors = ancestors;
        child.level.clone_from(&self.level);
        child.step = Some(step);
        child
    }

    /// The frame (cell size, grid, extent).
    #[must_use]
    pub fn frame(&self) -> &MapFrame {
        self.world.frame()
    }

    /// The findings of `process`'s checks with `params` and `report` against the world, for a
    /// stage that checks its nested processes the way the runner checks a pipeline stage. The
    /// world itself stays behind the declared accessors.
    #[must_use]
    pub(crate) fn checks_of(
        &self,
        process: &dyn Stage,
        params: &dyn StageParams,
        report: &StageReport,
    ) -> Vec<Finding> {
        process.checks(self.world, params, report)
    }

    /// Swaps this context's own random stream with `stream`. A stage that runs a nested process
    /// every step hands the process the one stream it keeps for the whole run (plan ruling L12)
    /// and takes it back after the step.
    pub(crate) fn swap_rng(&mut self, stream: &mut StageRng) {
        std::mem::swap(&mut self.rng, stream);
    }

    /// The name in errors and progress events: the stage id, `<parent>/<process id>` in a child.
    #[must_use]
    pub fn stage(&self) -> &str {
        &self.stage
    }

    /// The key of the random streams, `<id>#<occurrence>` for a pipeline stage.
    #[must_use]
    pub fn key(&self) -> &str {
        &self.key
    }

    /// The time step of a per-step process; `None` for a pipeline stage.
    #[must_use]
    pub fn step(&self) -> Option<StepInfo> {
        self.step
    }

    /// The time step of a per-step process, for a stage that runs only as one.
    ///
    /// # Errors
    /// [`StageError::Failed`] ("runs only as a process of `landscape_evolution`") when the stage
    /// runs as a pipeline stage.
    pub fn process_step(&self) -> Result<StepInfo, StageError> {
        self.step
            .ok_or_else(|| self.fail("runs only as a process of landscape_evolution"))
    }

    /// The stage's own random stream.
    pub fn rng(&mut self) -> &mut StageRng {
        &mut self.rng
    }

    /// A random stream for one `purpose` of the stage, `for_key(seed, "<key>/<purpose>")`. It
    /// starts afresh at every call and does not depend on the stage's own stream.
    #[must_use]
    pub fn sub_rng(&self, purpose: &str) -> StageRng {
        StageRng::for_key(self.run_seed, &format!("{}/{purpose}", self.key))
    }

    /// A random stream for one `purpose` that every level's run of the stage shares:
    /// `for_key(seed, "<key without @<L>>/<purpose>")`. A run without a level gets the stream of
    /// [`StageContext::sub_rng`]. For draws that must come out the same on every level, such as
    /// the place of a link patch both levels carve (P30 spec §5.9).
    #[must_use]
    pub fn map_sub_rng(&self, purpose: &str) -> StageRng {
        let key = self
            .level
            .as_deref()
            .and_then(|level| self.key.strip_suffix(&format!("@{level}")))
            .unwrap_or(&self.key);
        StageRng::for_key(self.run_seed, &format!("{key}/{purpose}"))
    }

    /// Whether the run was cancelled.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.cancel.is_cancelled()
    }

    /// The run's cancel token, for a kernel's cancel callback while the context itself is
    /// borrowed (by [`StageContext::rng`], say).
    #[must_use]
    pub fn cancel_token(&self) -> CancelToken {
        self.cancel.clone()
    }

    /// A cancel point.
    ///
    /// # Errors
    /// [`StageError::Cancelled`] when the run was cancelled.
    pub fn check_cancel(&self) -> Result<(), StageError> {
        if self.is_cancelled() {
            Err(StageError::Cancelled)
        } else {
            Ok(())
        }
    }

    /// Reports `done` of `total` steps under this context's name.
    pub fn progress(&mut self, done: u32, total: u32) {
        (self.progress)(&Progress {
            stage: self.stage.clone(),
            done,
            total,
        });
    }

    /// [`StageError::Failed`] naming this stage.
    #[must_use]
    pub fn fail(&self, message: impl Into<String>) -> StageError {
        StageError::Failed {
            stage: self.stage.clone(),
            message: message.into(),
        }
    }

    /// The optional `f64` layer `name`, taken out of the world to be written back; `None` when
    /// the world holds none.
    ///
    /// # Errors
    /// [`StageError`] as [`StageContext::f64_opt`] and [`StageContext::take_f64`].
    pub fn take_f64_opt(&mut self, name: &str) -> Result<Option<Grid<f64>>, StageError> {
        self.take_f64_opt_sel(Sel::Bound, name)
    }

    /// The stage error for a kernel's `err`: [`KernelError::Cancelled`] stays a cancel, any
    /// other error fails this stage with the kernel's message.
    #[must_use]
    pub fn kernel_failed(&self, err: KernelError) -> StageError {
        self.kernel_failed_in("", err)
    }

    /// [`StageContext::kernel_failed`] for a kernel that worked on `what` (`provinces`,
    /// `source[2]`): the message reads `<what>: <kernel message>`; an empty `what` adds nothing.
    #[must_use]
    pub fn kernel_failed_in(&self, what: &str, err: KernelError) -> StageError {
        match err {
            KernelError::Cancelled => StageError::Cancelled,
            other if what.is_empty() => self.fail(other.to_string()),
            other => self.fail(format!("{what}: {other}")),
        }
    }

    /// Stores `layer` under `name`, replacing the layer of that name.
    ///
    /// # Errors
    /// [`StageError::Undeclared`] when `name` is not a declared write,
    /// [`StageError::WrongKind`] when `layer` is not of the declared kind,
    /// [`StageError::NoLevel`] for a level layer in a run without a level, and
    /// [`StageError::World`] when a raster does not have the frame's shape.
    pub fn write(&mut self, name: &str, layer: Layer) -> Result<(), StageError> {
        self.write_sel(Sel::Bound, name, layer)
    }

    /// The layers written through this context or its children, by level and name.
    #[must_use]
    pub fn written(&self) -> &BTreeSet<LayerKey> {
        &self.written
    }

    /// Checks that every declared write that is not optional was written and is still held: a
    /// map layer once, a level layer on the run's level, or on every level in a run without one.
    ///
    /// # Errors
    /// [`StageError::NotWritten`] naming the first missing layer.
    pub fn finish(&self) -> Result<(), StageError> {
        let missing = self
            .writes
            .iter()
            .filter(|spec| !spec.optional)
            .find(|spec| {
                !self
                    .finish_keys(spec)
                    .iter()
                    .all(|key| self.written.contains(key) && self.holds(key))
            });
        match missing {
            Some(spec) => Err(StageError::NotWritten {
                stage: self.stage.clone(),
                layer: spec.name.to_owned(),
            }),
            None => Ok(()),
        }
    }

    /// Checks that `name` is declared for `access` as `kind`, and returns its declaration.
    fn check_declared(
        &self,
        name: &str,
        access: Access,
        kind: LayerKind,
    ) -> Result<LayerSpec, StageError> {
        let specs = match access {
            Access::Read => &self.reads,
            Access::Write => &self.writes,
        };
        match specs.iter().find(|spec| spec.name == name) {
            None => Err(StageError::Undeclared {
                stage: self.stage.clone(),
                layer: name.to_owned(),
                access,
            }),
            Some(spec) if spec.kind != kind => Err(self.wrong_kind(name, spec.kind, kind)),
            Some(spec) => Ok(*spec),
        }
    }

    /// [`StageError::WrongKind`] for `name`.
    fn wrong_kind(&self, name: &str, expected: LayerKind, found: LayerKind) -> StageError {
        StageError::WrongKind {
            stage: self.stage.clone(),
            layer: name.to_owned(),
            expected,
            found,
        }
    }

    /// [`StageError::Missing`] for `name`.
    fn missing(&self, name: &str) -> StageError {
        StageError::Missing {
            stage: self.stage.clone(),
            layer: name.to_owned(),
        }
    }
}
