//! `parcels` (spec P29 §5.10): the plots of the blocks, after Vanegas et al. 2012 with an inset
//! band instead of the straight skeleton (ruling 7).
//!
//! 1. **Strips** (`strips`): the band between the block and the block inset by the plot depth
//!    (drawn per block), cut at each convex corner along the bisector; the wider street keeps
//!    the corner.
//! 2. **House plots** (`cuts`): each strip cut across, perpendicular to its street, at drawn
//!    frontages; remnants join the neighbour they share the longest edge with.
//! 3. **Inner rest** (`core`): the core split by the oriented-box recursion; a piece with access
//!    is a house plot, one without is a yard or a garden (`block`).
//! 4. **Randomness**: each block's stream is seeded from `ctx.rng()` before any block is cut,
//!    so a change in one block leaves the others.
//!
//! An open block is one `open` parcel; the centre square is the `plaza` parcel (ruling P6: the
//! blocks have it cut out). A block takes the planned plots when its middle (the middle of its
//! outer ring's box) lies in a zone of `planned_zones`, the organic plots otherwise; the zone test
//! is exact (squared distances in `i128`).
//!
//! The stage declares `height` as a read (spec table §5.3) but this method does not use it.

mod block;
mod core;
mod cuts;
mod fronts;
mod params;
mod partition;
mod strips;
#[cfg(test)]
mod tests;

pub use params::{ParcelsParams, StyleParams};

use std::collections::BTreeMap;

use crate::kernels::geometry::lattice::{LatticeError, Point, snap};
use crate::kernels::num;
use crate::stage::{
    LayerSpec, MapKind, ParamError, Runs, StageContext, StageError, StageReport, TypedStage,
};
use crate::stages::settlement::blocks::facing::{Facing, width_units};
use crate::stages::settlement::graph::StreetGraph;
use crate::stages::settlement::values::{
    Block, Blocks, Centre, NO_BLOCK, Parcel, ParcelUse, Parcels as ParcelsValue, Zone, Zones,
};
use crate::world::{Layer, ValueType};
use block::{BlockError, Common};
use fronts::Fronts;

/// The stage `parcels`.
pub struct Parcels;

/// What the parcels are cut from.
struct Input<'a> {
    /// The blocks.
    blocks: &'a [Block],
    /// The street graph.
    graph: &'a StreetGraph,
    /// The style of each block.
    styles: Vec<&'a StyleParams>,
    /// What every block shares.
    common: Common,
    /// The seed of each block's random stream.
    seeds: Vec<u64>,
}

/// The parcels of every block of `input`, by block.
fn build(input: &Input<'_>) -> Result<Vec<Parcel>, BlockError> {
    let facing = Facing::new(input.graph)?;
    let mut widths: BTreeMap<u32, i32> = BTreeMap::new();
    for edge in &input.graph.edges {
        let width = width_units(edge.width_m)?;
        let entry = widths.entry(edge.id).or_insert(width);
        *entry = (*entry).max(width);
    }
    let mut out = Vec::new();
    for (k, block) in input.blocks.iter().enumerate() {
        let fronts = Fronts::of(block, &facing, &widths);
        out.extend(block::parcels(
            block,
            num::to_u32(k),
            &fronts,
            input.styles[k],
            input.common,
            input.seeds[k],
        )?);
    }
    Ok(out)
}

/// The radius `m` in lattice units, squared.
fn radius2(m: f64) -> Result<i128, LatticeError> {
    let r = i128::from(snap(m)?);
    Ok(r * r)
}

/// Whether `block`'s middle lies in `zone` around `centre`: at least the inner radius away and
/// less than the outer.
fn in_zone(block: &Block, zone: &Zone, centre: Point) -> Result<bool, LatticeError> {
    let ring = &block.polygon.outer;
    let span = |f: fn(&Point) -> i32| {
        let (lo, hi) = (ring.iter().map(f).min(), ring.iter().map(f).max());
        lo.zip(hi).map(|(lo, hi)| i32::midpoint(lo, hi))
    };
    let (Some(x), Some(y)) = (span(|p| p.x), span(|p| p.y)) else {
        return Ok(false);
    };
    let (dx, dy) = (
        i128::from(x) - i128::from(centre.x),
        i128::from(y) - i128::from(centre.y),
    );
    let d2 = dx * dx + dy * dy;
    let outside = match zone.outer_m {
        Some(outer) => d2 >= radius2(outer)?,
        None => false,
    };
    Ok(d2 >= radius2(zone.inner_m)? && !outside)
}

impl TypedStage for Parcels {
    type Params = ParcelsParams;
    const ID: &'static str = "parcels";
    const SUMMARY: &'static str = "Plots of the blocks: street-front strips cut into houses.";
    const KINDS: &'static [MapKind] = &[MapKind::Settlement];
    const RUNS: Runs = Runs::Always;

    fn reads(&self, _: &ParcelsParams) -> Vec<LayerSpec> {
        vec![
            LayerSpec::value("blocks", Blocks::NAME),
            LayerSpec::value("street_graph", StreetGraph::NAME),
            LayerSpec::f64("height"),
            LayerSpec::value("centre", Centre::NAME),
            LayerSpec::value("zones", Zones::NAME),
        ]
    }

    fn writes(&self, _: &ParcelsParams) -> Vec<LayerSpec> {
        vec![LayerSpec::value("parcels", ParcelsValue::NAME)]
    }

    fn validate(&self, params: &mut ParcelsParams) -> Result<(), ParamError> {
        params::validate(Self::ID, params)
    }

    fn run(
        &self,
        ctx: &mut StageContext<'_>,
        params: &ParcelsParams,
    ) -> Result<StageReport, StageError> {
        let blocks = ctx.value::<Blocks>("blocks")?.blocks.clone();
        let centre = ctx.value::<Centre>("centre")?.clone();
        let zones = ctx.value::<Zones>("zones")?.zones.clone();
        let planned: Vec<Zone> = params
            .planned_zones
            .iter()
            .map(|name| {
                zones
                    .iter()
                    .find(|z| &z.name == name)
                    .cloned()
                    .ok_or_else(|| {
                        ctx.fail(format!(
                            "the zone `{name}` is not one of the zones of site_plan"
                        ))
                    })
            })
            .collect::<Result<_, _>>()?;
        let mut styles = Vec::with_capacity(blocks.len());
        for block in &blocks {
            let mut is_planned = false;
            for zone in &planned {
                is_planned |=
                    in_zone(block, zone, centre.at).map_err(|e| ctx.fail(e.to_string()))?;
            }
            styles.push(if is_planned {
                &params.planned
            } else {
                &params.organic
            });
        }
        // Every block's seed is drawn before any block is cut (Vanegas).
        let seeds: Vec<u64> = blocks.iter().map(|_| ctx.rng().next_u64()).collect();
        let graph = ctx.value::<StreetGraph>("street_graph")?;
        let mut parcels = build(&Input {
            blocks: &blocks,
            graph,
            styles,
            common: Common {
                irregularity: params.irregularity,
                min_area_m2: params.min_area_m2,
            },
            seeds,
        })
        .map_err(|e| ctx.fail(e.to_string()))?;
        if !centre.square.outer.is_empty() {
            parcels.push(Parcel {
                polygon: centre.square.clone(),
                use_: ParcelUse::Plaza,
                street: None,
                block: NO_BLOCK,
            });
        }
        let count = |use_| parcels.iter().filter(|p| p.use_ == use_).count();
        let houses = count(ParcelUse::House);
        if houses == 0 {
            return Err(ctx.fail("no plot faces a street"));
        }
        let mut report = StageReport::default();
        report.put("houses", num::to_f64(houses));
        report.put("yards", num::to_f64(count(ParcelUse::Yard)));
        report.put("gardens", num::to_f64(count(ParcelUse::Garden)));
        report.put("open", num::to_f64(count(ParcelUse::Open)));
        ctx.write("parcels", Layer::Value(Box::new(ParcelsValue { parcels })))?;
        Ok(report)
    }
}
