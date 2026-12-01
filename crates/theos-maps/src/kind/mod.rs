//! One table per kind of map (spec P29 §5.2): everything that differs between terrain,
//! settlement and interior maps and that the runner, the outputs and the plan look up by
//! [`MapKind`]. A new kind is one module with one [`KindTable`] and one line in [`KINDS`].

mod interior;
mod settlement;
mod terrain;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;

use geojson::FeatureCollection;
use serde_json::Value;
use theos_map_format::{FormatError, Level};

use crate::child::{FrameRule, ParentContext};
use crate::error::RunError;
use crate::features::output::FeaturesError;
use crate::package::PackageLayer;
use crate::recipe::{Plan, PlannedStage};
use crate::render::Render;
use crate::stage::{LayerSpec, MapKind, Metrics, ParamError};
use crate::world::{Layer, MapFrame, World};

/// How the ids of a kind's features are numbered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdScheme {
    /// `<type>-<n>`, numbered per type from 1.
    ByType,
    /// `<kind>-<n>`, numbered per feature kind from 1.
    ByKind,
}

/// Builds a value a kind seeds into the world, from the plan and the parent of a child run.
pub(crate) type SeedFn = fn(&Plan, Option<&ParentContext>) -> Result<Layer, RunError>;

/// A world value a kind offers before the first stage besides `parent.*`: its declaration and
/// the function that builds it.
pub(crate) struct OwnSeed {
    /// The name, kind and optionality of the value.
    pub spec: LayerSpec,
    /// Builds the value.
    pub build: SeedFn,
}

/// Refuses a frame a kind cannot use, with the reason.
pub(crate) type FrameCheck = fn(&MapFrame) -> Result<(), String>;

/// Refuses planned stages whose parameters do not fit together, naming the stage and the
/// parameter to blame.
/// It also gets the map's levels (empty for a map without levels).
pub(crate) type PlanCheck = fn(&[PlannedStage], &MapFrame, &[Level]) -> Result<(), ParamError>;

/// The top-level metrics of the summary, from the world and the stages' metrics.
pub(crate) type MetricsFn = fn(&World, &[(String, Metrics)]) -> Result<Value, FormatError>;

/// The features output and how many features each id key has.
pub(crate) type FeaturesFn =
    fn(&World, IdScheme) -> Result<(FeatureCollection, BTreeMap<String, usize>), FeaturesError>;

/// The feature types a recipe adds to its kind's static ones, from its planned stages (an
/// interior's room types).
pub(crate) type RecipeTypesFn = fn(&[PlannedStage]) -> Vec<String>;

/// The title line of the people renders, from the recipe id, the seed and the summary metrics.
pub(crate) type TitleFn = fn(recipe: &str, seed: u64, summary: &Value) -> String;

/// A capability a package names in `requires` when the world uses it (ruling L21): its layer
/// is written with it.
pub(crate) struct Capability {
    /// The capability name in `requires`.
    pub name: &'static str,
    /// The layer written when the capability is used.
    pub layer: PackageLayer,
    /// Whether the world uses the capability.
    pub used: fn(&World) -> bool,
}

/// Everything that differs between the kinds of map.
pub(crate) struct KindTable {
    /// The kind this entry describes.
    pub kind: MapKind,
    /// The package layers, in order.
    pub layers: &'static [PackageLayer],
    /// Package layers written when the world holds them.
    pub optional_layers: &'static [PackageLayer],
    /// Package layers written once per level, after [`KindTable::layers`], only on a map with
    /// levels.
    pub level_layers: &'static [PackageLayer],
    /// The capabilities the kind may use.
    pub capabilities: &'static [Capability],
    /// The standard and extra renders of the kind.
    pub renders: &'static [Render],
    /// The feature types as `(kind, type)`; the paths `features.<type>` of constraints.
    pub types: &'static [(&'static str, &'static str)],
    /// The feature types a map with levels adds to [`KindTable::types`], so that a map without
    /// levels keeps its summary, and with it its package bytes.
    pub level_types: &'static [(&'static str, &'static str)],
    /// The feature types a recipe adds to [`KindTable::types`].
    pub recipe_types: RecipeTypesFn,
    /// How feature ids are numbered.
    pub ids: IdScheme,
    /// The summary paths a constraint may name besides `features.*` and `stages.*`.
    pub summary_paths: &'static [&'static str],
    /// The top-level summary metrics.
    pub metrics: MetricsFn,
    /// Builds the features output.
    pub features: FeaturesFn,
    /// The title line of the people renders.
    pub title: TitleFn,
    /// What decides the frame.
    pub frame: FrameRule,
    /// The world values the kind offers besides `parent.*`, available before the first stage.
    pub own_seeds: &'static [OwnSeed],
    /// Refuses a frame the kind cannot use, with the reason; the plan names `size_km`. `None`
    /// for a kind that takes every frame the recipe checks allow.
    pub check_frame: Option<FrameCheck>,
    /// Whether the kind accepts `[[levels]]` in a recipe.
    pub levels: bool,
    /// Refuses planned stages whose parameters do not fit together (an interior's walls and its
    /// lattice); `None` for a kind whose stages are checked one by one only.
    pub check_plan: Option<PlanCheck>,
}

impl KindTable {
    /// Every feature type a recipe of this kind with the planned `stages` knows: the static
    /// types, those of a map with levels when `with_levels`, then the recipe's own.
    pub(crate) fn known_types(&self, stages: &[PlannedStage], with_levels: bool) -> Vec<String> {
        let levels: &[(&str, &str)] = if with_levels { self.level_types } else { &[] };
        let mut out: Vec<String> = self
            .types
            .iter()
            .chain(levels)
            .map(|(_, t)| (*t).to_owned())
            .collect();
        out.extend((self.recipe_types)(stages));
        out
    }
}

/// One entry per [`MapKind`].
pub(crate) const KINDS: &[KindTable] = &[terrain::TABLE, settlement::TABLE, interior::TABLE];

/// The table of `kind`; a test checks that every kind has one.
pub(crate) fn table(kind: MapKind) -> &'static KindTable {
    KINDS
        .iter()
        .find(|t| t.kind == kind)
        .unwrap_or(&terrain::TABLE)
}

/// The metrics of a kind that has none: an empty object.
pub(super) fn no_metrics(_: &World, _: &[(String, Metrics)]) -> Result<Value, FormatError> {
    theos_map_format::json::to_checked_value(&BTreeMap::<String, f64>::new())
}

/// The recipe types of a kind whose types are all static: none.
pub(super) fn no_recipe_types(_: &[PlannedStage]) -> Vec<String> {
    Vec::new()
}

/// The title line of a kind without numbers of its own: recipe and seed.
pub(super) fn plain_title(recipe: &str, seed: u64, _: &Value) -> String {
    format!("{recipe} \u{b7} seed {seed}")
}
