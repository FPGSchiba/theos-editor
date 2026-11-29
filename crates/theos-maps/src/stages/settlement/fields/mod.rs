//! `fields` (spec P29 §5.12): the land use of the settlement's map, one code per cell.
//!
//! 1. **Town** (`parcels`): the cells of the garden, yard, open and plaza parcels
//!    (`kernels::geometry::raster::cells_of`), except water, street and building cells.
//! 2. **Land** (`land`): outside the parcels, 0.3.0's method: a jittered grid of Voronoi seeds
//!    (`kernels::voronoi`), each typed field, orchard or pasture by slope and distance from the
//!    buildings, painted on dry, gentle ground within `reach_m` of a building.
//!
//! Legend: 0 none, 1 field, 2 orchard, 3 pasture, 4 garden, 5 yard, 6 open ground, 7 plaza.

mod land;
mod params;
#[cfg(test)]
mod tests;
mod town;

pub use params::FieldsParams;

use crate::stage::{
    LayerSpec, MapKind, ParamError, Runs, StageContext, StageError, StageReport, TypedStage,
};
use crate::stages::settlement::graph::{StreetGraph, rasterise};
use crate::stages::settlement::values::{Centre, Parcels};
use crate::world::{Layer, ValueType};

/// The stage `fields`.
pub struct Fields;

impl TypedStage for Fields {
    type Params = FieldsParams;
    const ID: &'static str = "fields";
    const SUMMARY: &'static str = "Fields, orchards and pasture around the town, and its gardens.";
    const KINDS: &'static [MapKind] = &[MapKind::Settlement];
    const RUNS: Runs = Runs::Always;

    // `centre` is declared as in the spec's table (§5.3) but this method does not use it.
    fn reads(&self, _: &FieldsParams) -> Vec<LayerSpec> {
        vec![
            LayerSpec::f64("height"),
            LayerSpec::u8("water"),
            LayerSpec::u8("buildings"),
            LayerSpec::value("street_graph", StreetGraph::NAME),
            LayerSpec::value("centre", Centre::NAME),
            LayerSpec::value("parcels", Parcels::NAME),
        ]
    }

    fn writes(&self, _: &FieldsParams) -> Vec<LayerSpec> {
        vec![LayerSpec::u8("fields")]
    }

    fn validate(&self, params: &mut FieldsParams) -> Result<(), ParamError> {
        params::validate(Self::ID, params)
    }

    fn run(
        &self,
        ctx: &mut StageContext<'_>,
        params: &FieldsParams,
    ) -> Result<StageReport, StageError> {
        let frame = *ctx.frame();
        let streets = rasterise(ctx.value::<StreetGraph>("street_graph")?, &frame);
        let buildings = ctx.u8("buildings")?.clone();
        let water = ctx.u8("water")?.clone();
        let (mut fields, covered) =
            town::paint(&frame, &ctx.value::<Parcels>("parcels")?.parcels, |i| {
                streets.as_slice()[i] == 0
                    && buildings.as_slice()[i] == 0
                    && water.as_slice()[i] == 0
            });
        let seeds = land::seeds(&frame, params, ctx.rng()).map_err(|m| ctx.fail(m))?;
        let ground = land::Ground {
            frame,
            height: ctx.f64("height")?,
            water: &water,
            buildings: &buildings,
            streets: &streets,
            parcels: &covered,
        };
        let token = ctx.cancel_token();
        let cancel = || token.is_cancelled();
        land::paint(&ground, params, &seeds, &mut fields, &cancel)
            .map_err(|e| ctx.kernel_failed(e))?;
        let mut report = StageReport::default();
        let mut cells = [0_usize; 256];
        for &v in fields.as_slice() {
            cells[usize::from(v)] += 1;
        }
        for (name, code) in [
            ("field_cells", land::FIELD),
            ("orchard_cells", land::ORCHARD),
            ("pasture_cells", land::PASTURE),
        ] {
            report.put(name, crate::kernels::num::to_f64(cells[usize::from(code)]));
        }
        report.put("seeds", crate::kernels::num::to_f64(seeds.len()));
        ctx.write("fields", Layer::U8(fields))?;
        Ok(report)
    }
}
