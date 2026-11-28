//! `wall` (spec P29 §5.8, own design): the town wall, its gates and towers.
//!
//! 1. **Zone**: the recipe's ring zone (`zone`, a name of `zones`). A zone without an outer edge,
//!    or narrower than one cell, fails the stage naming it.
//! 2. **Ring** (`ring`): the least-cost closed loop of cells around the centre inside the zone,
//!    through the cell centres with collinear points dropped, wound with positive area. No loop
//!    (a lake across the zone) fails the stage naming the zone.
//! 3. **Gates** (`gates`): a `water-gate` on each river the loop crosses; a `gate` where each
//!    main street crosses the ring (`sides`), the street split there.
//! 4. **Towers** at the gates and at most `tower_spacing_m` apart along the ring.
//! 5. **Band**: the ring offset outwards and inwards by half of `thickness_m`
//!    (`overlay::offset`), the inner taken from the outer (`overlay::difference`).
//!
//! The checks (`checks`) run after the stage and fail it with an error.

mod checks;
mod gates;
mod params;
mod ring;
mod routes;
mod sides;
#[cfg(test)]
mod tests;

pub use params::WallParams;

use crate::kernels::geometry::lattice::{Point, Polygon, Ring, snap, twice_area};
use crate::kernels::geometry::overlay;
use crate::kernels::geometry::predicates::orient;
use crate::stage::{
    Finding, LayerSpec, MapKind, ParamError, Runs, StageContext, StageError, StageReport,
    TypedStage,
};
use crate::stages::settlement::graph::StreetGraph;
use crate::stages::settlement::route::{cell_of, centre};
use crate::stages::settlement::values::{Centre, Wall as WallValue, Zones};
use crate::stages::settlement::zone::ZoneArea;
use crate::world::{Layer, MapFrame, ValueType, World};
use ring::RingCost;
use sides::Sides;

/// The stage `wall`.
pub struct Wall;

impl TypedStage for Wall {
    type Params = WallParams;
    const ID: &'static str = "wall";
    const SUMMARY: &'static str = "A town wall around the centre with gates and towers.";
    const KINDS: &'static [MapKind] = &[MapKind::Settlement];
    const RUNS: Runs = Runs::Always;

    fn reads(&self, _: &WallParams) -> Vec<LayerSpec> {
        vec![
            LayerSpec::f64("height"),
            LayerSpec::u8("water"),
            LayerSpec::value("street_graph", StreetGraph::NAME),
            LayerSpec::value("centre", Centre::NAME),
            LayerSpec::value("zones", Zones::NAME),
        ]
    }

    fn writes(&self, _: &WallParams) -> Vec<LayerSpec> {
        vec![
            LayerSpec::value("wall", WallValue::NAME),
            LayerSpec::value("street_graph", StreetGraph::NAME),
        ]
    }

    fn validate(&self, params: &mut WallParams) -> Result<(), ParamError> {
        params::validate(Self::ID, params)
    }

    fn run(
        &self,
        ctx: &mut StageContext<'_>,
        params: &WallParams,
    ) -> Result<StageReport, StageError> {
        let frame = *ctx.frame();
        let name = &params.zone;
        let zones = ctx.value::<Zones>("zones")?;
        let zone = zones
            .zones
            .iter()
            .find(|z| &z.name == name)
            .ok_or_else(|| {
                ctx.fail(format!(
                    "the zone `{name}` is not one of the zones of site_plan"
                ))
            })?
            .clone();
        let Some(outer_m) = zone.outer_m else {
            return Err(ctx.fail(format!("the wall zone `{name}` has no outer edge")));
        };
        if outer_m - zone.inner_m < frame.cell_m {
            return Err(ctx.fail(format!(
                "the wall zone `{name}` is narrower than one cell ({} m < {} m)",
                outer_m - zone.inner_m,
                frame.cell_m
            )));
        }
        let centre_at = ctx.value::<Centre>("centre")?.at;
        let area = ZoneArea::ring(&zone, centre_at);
        let water = ctx.u8("water")?.clone();
        let mut graph = *ctx.take_value::<StreetGraph>("street_graph")?;
        let cost = RingCost::new(&frame, &area, ctx.f64("height")?, &water, &graph, params);
        let token = ctx.cancel_token();
        let cancel = || token.is_cancelled();
        let cells = ring::least_cost_ring(&cost, cell_of(&frame, centre_at), &cancel)
            .map_err(|e| ctx.kernel_failed(e))?
            .ok_or_else(|| ctx.fail(format!("no closed ring fits in the wall zone `{name}`")))?;
        let lattice = |e: crate::kernels::geometry::lattice::LatticeError| ctx.fail(e.to_string());
        let ring = ring_of(&frame, &cells).map_err(lattice)?;
        let sides = Sides::new(&frame, &ring, centre_at).ok_or_else(|| {
            ctx.fail(format!(
                "the ring in the wall zone `{name}` does not enclose the centre"
            ))
        })?;
        let mut gates =
            gates::water_gates(&cells, water.as_slice(), |i| sides.centre(i)).map_err(lattice)?;
        gates.extend(
            gates::street_gates(&mut graph, &sides, centre_at)
                .map_err(|e| ctx.fail(e.to_string()))?,
        );
        let towers = gates::towers(&ring, &gates, params.tower_spacing_m).map_err(lattice)?;
        let band = band(&ring, params.thickness_m)
            .map_err(|message| ctx.fail(format!("{message} in the wall zone `{name}`")))?;
        let mut report = StageReport::default();
        report.put("gates", crate::kernels::num::to_f64(gates.len()));
        report.put("towers", crate::kernels::num::to_f64(towers.len()));
        let wall = WallValue {
            ring,
            band,
            thickness_m: params.thickness_m,
            height_m: params.height_m,
            gates,
            towers,
        };
        ctx.write("wall", Layer::Value(Box::new(wall)))?;
        ctx.write("street_graph", Layer::Value(Box::new(graph)))?;
        Ok(report)
    }

    fn checks(&self, world: &World, _: &WallParams, _: &StageReport) -> Vec<Finding> {
        checks::check(world)
    }
}

/// The ring through the centres of the loop `cells`, collinear points dropped, wound with
/// positive area and starting at its smallest point.
fn ring_of(
    frame: &MapFrame,
    cells: &[usize],
) -> Result<Ring, crate::kernels::geometry::lattice::LatticeError> {
    let points = cells
        .iter()
        .map(|&i| centre(frame, i))
        .collect::<Result<Vec<Point>, _>>()?;
    let n = points.len();
    let mut ring: Ring = (0..n)
        .filter(|&k| {
            let (a, b, c) = (points[(k + n - 1) % n], points[k], points[(k + 1) % n]);
            orient(a, b, c) != std::cmp::Ordering::Equal
        })
        .map(|k| points[k])
        .collect();
    if twice_area(&ring) < 0 {
        ring.reverse();
    }
    if let Some(first) = ring
        .iter()
        .enumerate()
        .min_by_key(|(_, p)| **p)
        .map(|(k, _)| k)
    {
        ring.rotate_left(first);
    }
    Ok(ring)
}

/// The band of `thickness_m` around `ring`: the ring offset outwards by half of it, less the
/// ring offset inwards by half of it.
///
/// # Errors
/// A message when the offsets fail or the band is not one polygon with one hole.
fn band(ring: &Ring, thickness_m: f64) -> Result<Polygon, String> {
    let half = snap(thickness_m / 2.0).map_err(|e| e.to_string())?.max(1);
    let polygon = [Polygon {
        outer: ring.clone(),
        holes: Vec::new(),
    }];
    let outer = overlay::offset(&polygon, half).map_err(|e| e.to_string())?;
    let inner = overlay::offset(&polygon, -half).map_err(|e| e.to_string())?;
    let mut band = overlay::difference(&outer, &inner);
    match (band.pop(), band.is_empty()) {
        (Some(polygon), true) if polygon.holes.len() == 1 => Ok(polygon),
        _ => Err(format!(
            "the wall band of {thickness_m} m is not one ring-shaped polygon"
        )),
    }
}
