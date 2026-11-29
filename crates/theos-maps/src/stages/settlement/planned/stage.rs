//! The stage `planned_streets` (spec P29 §5.7, after Chen 2008): streets traced along the
//! eigenvectors of a tensor field in a zone, hanging off the main streets.
//!
//! The field is built from the recipe's bases ([`TensorField::build`]); the planner lays the
//! major lines (class `street`), then the minor ones (class `lane`); finally the stubs shorter
//! than `stub_min_m` are removed and the `streets` raster is drawn again.

use crate::kernels::geometry::lattice::point_m;
use crate::kernels::num;
use crate::stage::{
    LayerSpec, MapKind, ParamError, Runs, StageContext, StageError, StageReport, TypedStage,
};
use crate::stages::settlement::barrier::Barrier;
use crate::stages::settlement::graph::{StreetGraph, rasterise};
use crate::stages::settlement::values::{Centre, Wall, Zones};
use crate::stages::settlement::zone::zone_area;
use crate::world::{Layer, ValueType};

use super::field::TensorField;
use super::ground::Ground;
use super::params::{self, PlannedStreetsParams};
use super::planner::{Planner, STAGE};
use super::separation::Family;
use super::stubs;

/// The stage `planned_streets`.
pub struct PlannedStreets;

impl TypedStage for PlannedStreets {
    type Params = PlannedStreetsParams;
    const ID: &'static str = STAGE;
    const SUMMARY: &'static str = "Planned streets traced along a tensor field in a zone.";
    const KINDS: &'static [MapKind] = &[MapKind::Settlement];
    const RUNS: Runs = Runs::Always;

    fn reads(&self, _: &PlannedStreetsParams) -> Vec<LayerSpec> {
        vec![
            LayerSpec::f64("height"),
            LayerSpec::u8("water"),
            LayerSpec::value("zones", Zones::NAME),
            LayerSpec::value("centre", Centre::NAME),
            LayerSpec::value("street_graph", StreetGraph::NAME),
            LayerSpec::value("wall", Wall::NAME).optional(),
        ]
    }

    fn writes(&self, _: &PlannedStreetsParams) -> Vec<LayerSpec> {
        vec![
            LayerSpec::value("street_graph", StreetGraph::NAME),
            LayerSpec::u8("streets"),
        ]
    }

    fn validate(&self, params: &mut PlannedStreetsParams) -> Result<(), ParamError> {
        params::validate(Self::ID, params)
    }

    fn run(
        &self,
        ctx: &mut StageContext<'_>,
        params: &PlannedStreetsParams,
    ) -> Result<StageReport, StageError> {
        let frame = *ctx.frame();
        let zone = zone_area(ctx, params.zone.as_deref())?;
        let centre = ctx.value::<Centre>("centre")?.at;
        let wall = ctx.value_opt::<Wall>("wall")?.cloned();
        let height = ctx.f64("height")?.clone();
        let water = ctx.u8("water")?.clone();
        let graph = *ctx.take_value::<StreetGraph>("street_graph")?;
        let bases: Vec<_> = params
            .bases
            .iter()
            .map(|b| b.basis(point_m(centre)))
            .collect();
        let field = TensorField::build(
            &bases,
            &height,
            &water,
            &graph,
            wall.as_ref(),
            &frame,
            params.eps,
        )
        .map_err(|e| ctx.fail(e.to_string()))?;
        let barrier = Barrier::new(wall.as_ref(), &frame);
        let ground = Ground::new(
            &frame,
            zone,
            &water,
            barrier,
            &field,
            params.degenerate_clear(),
        )
        .map_err(|e| ctx.kernel_failed(e))?;
        let base = graph.clone();
        let mut planner = Planner::new(&ground, &field, params, centre, graph);
        let token = ctx.cancel_token();
        let cancel = || token.is_cancelled();
        for family in [Family::Major, Family::Minor] {
            let seeds = planner.first_seeds(family);
            let done = planner
                .run(family, seeds, &cancel)
                .map_err(|e| ctx.fail(e.to_string()))?;
            if !done {
                ctx.check_cancel()?;
            }
        }
        let [major, minor] = planner.laid;
        let bridges = planner.bridges_laid;
        let (graph, _, removed) = stubs::remove(
            &base,
            planner.graph,
            planner.lines,
            planner.ids,
            STAGE,
            params.stub_min_m,
        )
        .map_err(|e| ctx.fail(e.to_string()))?;
        let mut report = StageReport::default();
        report.put("major_lines", num::to_f64(major));
        report.put("minor_lines", num::to_f64(minor));
        report.put("bridges", num::to_f64(bridges));
        report.put("stubs_removed", num::to_f64(removed.stubs));
        report.put("islands_removed", num::to_f64(removed.islands));
        let streets = rasterise(&graph, &frame);
        ctx.write("street_graph", Layer::Value(Box::new(graph)))?;
        ctx.write("streets", Layer::U8(streets))?;
        Ok(report)
    }
}
