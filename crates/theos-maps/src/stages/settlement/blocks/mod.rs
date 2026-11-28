//! `blocks` (spec P29 §5.9): the faces between the streets, inset from them.
//!
//! 1. **Ground** (`shape`): the zones the town fills (`zones`, the whole frame when empty).
//! 2. **Faces**: the ground sliced by every street centre line and the wall ring
//!    (`overlay::slice`); each face is a block.
//! 3. **Bands** (`bands`): every street centre line stroked at its width, the wall ring at its
//!    thickness (`overlay::stroke`: square caps, mitred joins), subtracted from the faces: sides
//!    are inset by half the width of what they face, dead ends and sharp corners come out right.
//! 4. **Cuts**: the centre square (ruling P6: the plaza is its own parcel later) and the water
//!    are subtracted too, which cuts a block in two where a river runs through it.
//! 5. **Open ground**: a block below `min_block_m2`, or with no street on any side.
//!
//! Each block's sides name the street they face by line id ([`Edge::id`]), decided in integers
//! by `facing` (a side lies on the edge of the street's band).
//!
//! [`Edge::id`]: crate::stages::settlement::graph::Edge::id

mod bands;
pub(super) mod facing;
mod params;
mod shape;
#[cfg(test)]
mod tests;

pub use params::BlocksParams;

use crate::grid::Grid;
use crate::kernels::geometry::lattice::{LatticeError, Point, Polygon, twice_area};
use crate::kernels::geometry::overlay;
use crate::kernels::num;
use crate::stage::{
    LayerSpec, MapKind, ParamError, Runs, StageContext, StageError, StageReport, TypedStage,
};
use crate::stages::settlement::graph::StreetGraph;
use crate::stages::settlement::values::{Block, Blocks as BlocksValue, Centre, Wall, Zones};
use crate::world::{Layer, MapFrame, ValueType};
use facing::Facing;

/// Lattice units squared in one square metre.
const UNITS2_PER_M2: f64 = 256.0;

/// The stage `blocks`.
pub struct Blocks;

/// Why the blocks could not be built.
#[derive(Debug, thiserror::Error)]
enum BuildError {
    /// A coordinate beyond the lattice.
    #[error(transparent)]
    Lattice(#[from] LatticeError),
    /// An overlay refused a geometry.
    #[error(transparent)]
    Overlay(#[from] overlay::OverlayError),
}

/// What the blocks are cut from and around.
struct Ground<'a> {
    /// The zones the town fills.
    zones: Vec<Polygon>,
    /// The street graph.
    graph: &'a StreetGraph,
    /// The wall, when there is one.
    wall: Option<&'a Wall>,
    /// What is taken out: the water and the centre square.
    cut: Vec<Polygon>,
    /// The smallest block that is not open ground, m².
    min_block_m2: f64,
}

/// The blocks of `ground`, ordered by the first point of their outer ring.
fn build(ground: &Ground<'_>) -> Result<Vec<Block>, BuildError> {
    let mut paths: Vec<Vec<Point>> = ground.graph.edges.iter().map(|e| e.line.clone()).collect();
    if let Some(wall) = ground.wall {
        let mut ring = wall.ring.clone();
        ring.extend(ring.first().copied());
        paths.push(ring);
    }
    let taken = overlay::union(&bands::bands(ground.graph, ground.wall)?, &ground.cut);
    let facing = Facing::new(ground.graph)?;
    let faces = overlay::slice(&ground.zones, &paths);
    let mut blocks: Vec<Block> = overlay::difference(&faces, &taken)
        .into_iter()
        .map(|polygon| block(polygon, &facing, ground.min_block_m2))
        .collect();
    blocks.sort_by(|a, b| a.polygon.outer.cmp(&b.polygon.outer));
    Ok(blocks)
}

/// The area of `polygon`, m².
fn area_m2(polygon: &Polygon) -> f64 {
    let twice: i128 =
        twice_area(&polygon.outer) + polygon.holes.iter().map(|h| twice_area(h)).sum::<i128>();
    num::to_f64_i64(i64::try_from(twice).unwrap_or(i64::MAX)) / (2.0 * UNITS2_PER_M2)
}

/// The block `polygon` with the street each outer side faces.
fn block(polygon: Polygon, facing: &Facing, min_block_m2: f64) -> Block {
    let ring = &polygon.outer;
    let sides: Vec<Option<u32>> = ring
        .iter()
        .enumerate()
        .map(|(k, &a)| facing.find(a, ring[(k + 1) % ring.len()]))
        .collect();
    // A street round a hole is frontage too, though `sides` lists the outer ring only.
    let on_hole = polygon.holes.iter().any(|hole| {
        hole.iter()
            .enumerate()
            .any(|(k, &a)| facing.find(a, hole[(k + 1) % hole.len()]).is_some())
    });
    let open = area_m2(&polygon) < min_block_m2 || !(on_hole || sides.iter().any(Option::is_some));
    Block {
        polygon,
        sides,
        open,
    }
}

impl TypedStage for Blocks {
    type Params = BlocksParams;
    const ID: &'static str = "blocks";
    const SUMMARY: &'static str = "Blocks between the streets, inset from them.";
    const KINDS: &'static [MapKind] = &[MapKind::Settlement];
    const RUNS: Runs = Runs::Always;

    fn reads(&self, _: &BlocksParams) -> Vec<LayerSpec> {
        vec![
            LayerSpec::u8("water"),
            LayerSpec::value("street_graph", StreetGraph::NAME),
            LayerSpec::value("centre", Centre::NAME),
            LayerSpec::value("zones", Zones::NAME),
            LayerSpec::value("wall", Wall::NAME).optional(),
        ]
    }

    fn writes(&self, _: &BlocksParams) -> Vec<LayerSpec> {
        vec![LayerSpec::value("blocks", BlocksValue::NAME)]
    }

    fn validate(&self, params: &mut BlocksParams) -> Result<(), ParamError> {
        params::validate(Self::ID, params)
    }

    fn run(
        &self,
        ctx: &mut StageContext<'_>,
        params: &BlocksParams,
    ) -> Result<StageReport, StageError> {
        let frame = *ctx.frame();
        let centre = ctx.value::<Centre>("centre")?;
        let (centre_at, square) = (centre.at, centre.square.clone());
        let zones = ctx.value::<Zones>("zones")?;
        let chosen = chosen_zones(ctx, zones, &params.zones)?;
        let graph = ctx.value::<StreetGraph>("street_graph")?;
        let wall = ctx.value_opt::<Wall>("wall")?;
        let blocks = ground(&frame, &chosen, centre_at, ctx.u8("water")?, &square)
            .and_then(|(zones, cut)| {
                build(&Ground {
                    zones,
                    graph,
                    wall,
                    cut,
                    min_block_m2: params.min_block_m2,
                })
            })
            .map_err(|e| ctx.fail(e.to_string()))?;
        let built = blocks.iter().filter(|b| !b.open).count();
        if built == 0 {
            return Err(ctx.fail("no block is left between the streets"));
        }
        let mut report = StageReport::default();
        report.put("blocks", num::to_f64(built));
        report.put("open", num::to_f64(blocks.len() - built));
        ctx.write("blocks", Layer::Value(Box::new(BlocksValue { blocks })))?;
        Ok(report)
    }
}

/// The zones named in `names` (all zones' union is the whole frame when empty).
fn chosen_zones(
    ctx: &StageContext<'_>,
    zones: &Zones,
    names: &[String],
) -> Result<Vec<crate::stages::settlement::values::Zone>, StageError> {
    names
        .iter()
        .map(|name| {
            zones
                .zones
                .iter()
                .find(|z| &z.name == name)
                .cloned()
                .ok_or_else(|| {
                    ctx.fail(format!(
                        "the zone `{name}` is not one of the zones of site_plan"
                    ))
                })
        })
        .collect()
}

/// The ground to fill and what to cut from it.
fn ground(
    frame: &MapFrame,
    chosen: &[crate::stages::settlement::values::Zone],
    centre: Point,
    water: &Grid<u8>,
    square: &Polygon,
) -> Result<(Vec<Polygon>, Vec<Polygon>), BuildError> {
    let zones = if chosen.is_empty() {
        vec![shape::frame_polygon(frame)?]
    } else {
        let refs: Vec<_> = chosen.iter().collect();
        shape::zones_polygons(frame, &refs, centre)?
    };
    let mut cut = shape::water_polygons(frame, water)?;
    if !square.outer.is_empty() {
        cut = overlay::union(&cut, std::slice::from_ref(square));
    }
    Ok((zones, cut))
}
