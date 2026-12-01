//! What the interior stages share: lengths in cells at run time, and the rasters of `space` read
//! back from the world.

use crate::grid::Grid;
use crate::rooms::RoomGraph;
use crate::stage::{LayerSpec, StageContext, StageError};
use crate::stages::interior::space_core::{Doors, SpaceOut, room_centres};
use crate::stages::interior::units;
use crate::world::ValueType;

/// The layers `space` writes on every level, as the later stages read them back.
pub(super) const SPACE_LAYERS: [LayerSpec; 5] = [
    LayerSpec::u32("rooms").per_level(),
    LayerSpec::mask("walkable").per_level(),
    LayerSpec::mask("walls").per_level(),
    LayerSpec::mask("corridors").per_level(),
    LayerSpec::value("doors", Doors::NAME).per_level(),
];

/// The link classes `space` writes per level on a map with levels (P30 spec §5.9); absent on a
/// map without levels, where it reads as all 0.
pub(super) const LINKS: LayerSpec = LayerSpec::u8("links").optional().per_level();

/// The room graph's declaration, as `mission` writes it and the later stages read it.
pub(super) const ROOM_GRAPH: LayerSpec = LayerSpec::value("room_graph", RoomGraph::NAME);

/// The fixture interior on two levels, `ground` and `upper` (synthetic, not canon): the stages
/// of the interior, `playability` across both levels included, with a stair up from the ground
/// floor and `extra_rules` appended to the mission's rules.
#[cfg(test)]
pub(super) fn two_level_fixture(extra_rules: &str) -> String {
    include_str!("../../../tests/fixtures/recipes/fixture-interior.toml")
        .replace(
            "size_km = [0.04, 0.04]\n",
            "size_km = [0.04, 0.04]\n\n[[levels]]\nid = \"ground\"\nelevation_m = 0.0\n\n\
             [[levels]]\nid = \"upper\"\nelevation_m = 6.0\n",
        )
        .replace(
            "  rule = \"leaf\"\n  role = \"exit\"\n",
            &format!(
                "  rule = \"leaf\"\n  role = \"exit\"\n  [[stage.rule]]\n  rule = \"stair\"\n  direction = \"up\"\n\
                 {extra_rules}"
            ),
        )
}

/// Plans `text` (a recipe) with `registry`, for the tests of plan-time refusals.
///
/// # Errors
/// The refusal of the plan.
#[cfg(test)]
pub(super) fn plan_recipe(text: &str) -> Result<crate::recipe::Plan, crate::RunError> {
    use crate::recipe::{Planning, RecipeOrigin, parse, plan};
    let loaded = parse(text, RecipeOrigin::Builtin)?;
    Ok(plan(
        &loaded,
        &crate::stage::Registry::builtin(),
        &serde_json::Map::new(),
        Planning::Standalone,
    )?)
}

/// Plans `text` (a recipe) with `registry` and runs it with seed `seed`, for the tests that need
/// the world of a run.
#[cfg(test)]
pub(super) fn execute_recipe(
    text: &str,
    registry: &crate::stage::Registry,
    seed: u64,
) -> Result<crate::runner::Execution, crate::RunError> {
    use crate::recipe::{Planning, RecipeOrigin, parse, plan};
    let loaded = parse(text, RecipeOrigin::Builtin)?;
    let planned = plan(
        &loaded,
        registry,
        &serde_json::Map::new(),
        Planning::Standalone,
    )?;
    crate::runner::execute(
        &planned,
        seed,
        registry,
        &crate::runner::RunOptions::default(),
        None,
        &mut |_| {},
        &crate::CancelToken::new(),
    )
}

/// `metres` of `parameter` in raster cells at run time. The plan has checked it with the same
/// [`units::cells`], so an error here means the frame changed after planning.
///
/// # Errors
/// [`StageError::Failed`] naming the stage and the parameter.
pub(super) fn cells(
    ctx: &StageContext<'_>,
    parameter: &str,
    metres: f64,
) -> Result<u32, StageError> {
    units::cells(ctx.stage(), parameter, metres, ctx.frame()).map_err(|e| ctx.fail(e.to_string()))
}

/// The rasters and doors `space` wrote on the run's level ([`read_space_at`] of the run's level).
///
/// # Errors
/// As [`read_space_at`].
pub(super) fn read_space(ctx: &StageContext<'_>, n: usize) -> Result<SpaceOut, StageError> {
    read_space_at(ctx, ctx.level(), n)
}

/// The rasters and doors `space` wrote on `level` (`None`: a map without levels), with the room
/// centres computed from `rooms` for the graph's `n` rooms (the same centres `space` used,
/// [`room_centres`]) and the `links` classes (all 0 when absent). The patches themselves are not
/// read back; their cells are the non-zero `links` cells.
///
/// # Errors
/// [`StageError`] when a layer of [`SPACE_LAYERS`] or [`LINKS`] is not declared, or one of
/// [`SPACE_LAYERS`] is missing, or `level` is not one the map can address.
pub(super) fn read_space_at(
    ctx: &StageContext<'_>,
    level: Option<&str>,
    n: usize,
) -> Result<SpaceOut, StageError> {
    let rooms = ctx.u32_at(level, "rooms")?.clone();
    let centres = room_centres(&rooms, n);
    let links = match ctx.u8_opt_at(level, LINKS.name)? {
        Some(links) => links.clone(),
        None => Grid::filled(rooms.rows(), rooms.cols(), 0),
    };
    Ok(SpaceOut {
        walkable: ctx.mask_at(level, "walkable")?.clone(),
        walls: ctx.mask_at(level, "walls")?.clone(),
        corridors: ctx.mask_at(level, "corridors")?.clone(),
        doors: ctx.value_at::<Doors>(level, "doors")?.clone(),
        rooms,
        centres,
        links,
        patches: Vec::new(),
    })
}
