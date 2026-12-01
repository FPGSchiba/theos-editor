//! The table of terrain maps: P08's layers, renders, types and metrics.

use serde_json::Value;
use theos_map_format::FormatError;

use super::{Capability, FrameRule, IdScheme, KindTable, no_recipe_types};
use crate::features::TYPES;
use crate::features::output;
use crate::metrics;
use crate::package::{OMEGA_LAYER, TERRAIN_LAYERS, VOID_LAYER};
use crate::render::{self, RENDERS};
use crate::stage::{MapKind, Metrics, TypedStage};
use crate::stages::terrain::travel::Travel;
use crate::world::World;

/// The terrain entry.
pub(super) const TABLE: KindTable = KindTable {
    kind: MapKind::Terrain,
    layers: TERRAIN_LAYERS,
    optional_layers: &[OMEGA_LAYER],
    level_layers: &[],
    capabilities: &[Capability {
        name: theos_map_format::VOID,
        layer: VOID_LAYER,
        used: has_void_cell,
    }],
    renders: RENDERS,
    types: TYPES,
    level_types: &[],
    recipe_types: no_recipe_types,
    ids: IdScheme::ByType,
    summary_paths: metrics::PATHS,
    metrics: terrain_metrics,
    features: output::build,
    title: render::title_line,
    frame: FrameRule::Recipe,
    own_seeds: &[],
    levels: false,
    check_frame: None,
    check_plan: None,
};

/// Whether a cell of the mask `void` is true.
fn has_void_cell(world: &World) -> bool {
    world
        .mask("void")
        .is_some_and(|mask| mask.as_slice().iter().any(|&on| on))
}

/// The parity metrics; the Chime walk comes from the `travel` stage's metrics.
fn terrain_metrics(world: &World, stages: &[(String, Metrics)]) -> Result<Value, FormatError> {
    let travel = stages
        .iter()
        .find(|(id, _)| id == Travel::ID)
        .map(|(_, metrics)| metrics);
    metrics::compute(world, travel)
}
