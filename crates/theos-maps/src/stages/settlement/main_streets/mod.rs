//! `main_streets` (spec P29 §5.6): one street of class `main-street` from each entry to the
//! centre, in entry order, routed by P08's `Router` over the settlement's terrain with the grade
//! limit of the entry's road class (`route`).
//!
//! Each route after the first reuses the roads laid before it at P08's merge discount, and the
//! bridges built before it, so main streets join before the square as old roads do. A route
//! becomes lines through its cell centres from the entry point to the centre, split at bridges
//! (`route::lines`), each laid with the entry's road id and the width its road class gives
//! (`width_m`); the graph nodes them all at once (`StreetGraph::add_lines`) and the `streets`
//! raster marks what they cover. An entry no route joins to the centre, or whose road class is
//! none of P08's, fails the stage naming it. A window without entries lays no street.

mod params;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;

pub use params::{MainStreetsParams, StreetWidths};

use crate::grid::Grid;
use crate::kernels::geometry::lattice::LatticeError;
use crate::stage::{
    LayerSpec, MapKind, ParamError, Runs, StageContext, StageError, StageReport, TypedStage,
};
use crate::stages::settlement::graph::{Line, StreetClass, StreetGraph, rasterise};
use crate::stages::settlement::route::{self, cell_of, road_class, settlement_terrain};
use crate::stages::settlement::values::{Centre, Entries};
use crate::stages::terrain::roads::{Router, StepCost};
use crate::world::{Layer, ValueType};

/// The stage `main_streets`.
pub struct MainStreets;

impl TypedStage for MainStreets {
    type Params = MainStreetsParams;
    const ID: &'static str = "main_streets";
    const SUMMARY: &'static str = "One main street from each entry to the centre.";
    const KINDS: &'static [MapKind] = &[MapKind::Settlement];
    const RUNS: Runs = Runs::Always;

    fn reads(&self, _: &MainStreetsParams) -> Vec<LayerSpec> {
        vec![
            LayerSpec::f64("height"),
            LayerSpec::u8("water"),
            LayerSpec::value("entries", Entries::NAME),
            LayerSpec::value("centre", Centre::NAME),
        ]
    }

    fn writes(&self, _: &MainStreetsParams) -> Vec<LayerSpec> {
        vec![
            LayerSpec::value("street_graph", StreetGraph::NAME),
            LayerSpec::u8("streets"),
        ]
    }

    fn validate(&self, params: &mut MainStreetsParams) -> Result<(), ParamError> {
        params::validate(Self::ID, params)
    }

    fn run(
        &self,
        ctx: &mut StageContext<'_>,
        params: &MainStreetsParams,
    ) -> Result<StageReport, StageError> {
        let frame = *ctx.frame();
        let entries = ctx.value::<Entries>("entries")?;
        let centre = ctx.value::<Centre>("centre")?;
        let owned = settlement_terrain(ctx.f64("height")?, ctx.u8("water")?);
        let roads_params = route::roads(&params.route, params.bridge_max_m);
        let cost = StepCost::new(owned.terrain(), &roads_params, &frame);
        let token = ctx.cancel_token();
        let cancel = || token.is_cancelled();
        let target = cell_of(&frame, centre.at);
        let mut roads = Grid::filled(frame.rows, frame.cols, 0_u8);
        let mut built = BTreeSet::new();
        let mut lines = Vec::new();
        for (i, entry) in entries.entries.iter().enumerate() {
            let class =
                road_class(&entry.class).ok_or_else(|| ctx.fail(route::unknown_class(i, entry)))?;
            let unreached = || {
                ctx.fail(format!(
                    "{} does not reach the centre",
                    route::label(i, entry)
                ))
            };
            let lattice = |e: LatticeError| ctx.fail(e.to_string());
            let start = route::start(entry, &cost, &frame, params.bridge_max_m)
                .map_err(lattice)?
                .ok_or_else(unreached)?;
            let router = Router {
                cost: &cost,
                roads: &roads,
                built: &built,
            };
            let cells = router
                .route(&[start.cell], target, class, &cancel)
                .map_err(|e| ctx.kernel_failed(e))?
                .ok_or_else(unreached)?;
            let pieces = route::lines(entry.at, &start, &cells, &cost, &frame).map_err(lattice)?;
            route::mark(&cells, &cost, &mut roads, &mut built);
            for piece in pieces {
                lines.push(Line {
                    points: piece.points,
                    class: StreetClass::MainStreet,
                    width_m: params.width_m.of(class),
                    bridge: piece.bridge,
                    stage: Self::ID.to_owned(),
                    entry: entry.road.clone(),
                });
            }
        }
        let mut graph = StreetGraph::new();
        graph
            .add_lines(&lines)
            .map_err(|e| ctx.fail(e.to_string()))?;
        let streets = rasterise(&graph, &frame);
        ctx.write("street_graph", Layer::Value(Box::new(graph)))?;
        ctx.write("streets", Layer::U8(streets))?;
        Ok(StageReport::default())
    }
}
