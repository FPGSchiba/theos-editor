//! `buildings` (spec P29 §5.11): the footprints on the house parcels and the landmarks.
//!
//! 1. **Landmarks** (`landmarks`, `grow`): in the recipe's order, each by its type's rule; a
//!    landmark with a plot area merges its parcel with neighbours along the same street until
//!    the area is reached. One that finds no place is absent: a warning naming its type and
//!    reason, the `landmarks_absent` count, and the `landmark_plan` world value, from which
//!    `settlement_metrics` counts the required ones (ruling P7).
//! 2. **Footprints** (`footprints`, `houses`): a rectangle from the frontage of every house
//!    and landmark plot, intersected with the plot inset by `setback_m`; dropped on water or
//!    on steep ground (the house plot becomes a yard). Storeys by density.
//! 3. **Output** (`output`, L20): the `building` and `landmark` features, the `buildings` mask
//!    (cells whose centres lie in a footprint, `kernels::geometry::raster::cells_of`) and the
//!    parcels with the landmark merges and the yards.
//!
//! A town where no building fits fails the stage (spec §5.3, §5.13).

mod footprints;
mod grow;
mod houses;
mod landmarks;
mod output;
mod params;
mod plots;
#[cfg(test)]
mod rule_tests;
#[cfg(test)]
pub(in crate::stages::settlement) mod tests;
mod town;

pub use params::{BuildingsParams, LANDMARK_TYPES, LandmarkSpec};

use std::collections::BTreeMap;

use crate::features::FeatureSet;
use crate::kernels::geometry::lattice::Polygon;
use crate::kernels::num;
use crate::stage::{
    Finding, LayerSpec, MapKind, ParamError, Runs, StageContext, StageError, StageReport,
    TypedStage,
};
use crate::stages::settlement::graph::StreetGraph;
use crate::stages::settlement::values::{
    AbsentLandmark, Centre, Entries, GateKind, LandmarkPlan, ParcelUse, Parcels as ParcelsValue,
    Rivers, Site, Wall,
};
use crate::world::{Layer, ValueType};
use footprints::Shape;
use grow::Plots;
use houses::Rules;
use landmarks::Marks;
use output::Landmark;
use town::Town;

/// The stage `buildings`.
pub struct Buildings;

/// What the landmark rules measure from: the entries and street gates, the wall, and the river
/// vertices that carry at least `mill_q`.
fn marks(ctx: &StageContext<'_>, params: &BuildingsParams) -> Result<Marks, StageError> {
    let wall = ctx.value_opt::<Wall>("wall")?.cloned();
    let mut ways_in: Vec<_> = ctx
        .value::<Entries>("entries")?
        .entries
        .iter()
        .map(|e| e.at)
        .collect();
    ways_in.extend(
        wall.iter()
            .flat_map(|w| &w.gates)
            .filter(|g| g.kind == GateKind::Gate)
            .map(|g| g.at),
    );
    let mills = ctx.value_opt::<Rivers>("rivers")?.map(|r| {
        r.rivers
            .iter()
            .flat_map(|river| river.line.iter().zip(&river.discharge_m3s))
            .filter(|&(_, &q)| q >= params.mill_q)
            .map(|(&p, _)| p)
            .collect()
    });
    Ok(Marks {
        ways_in,
        wall,
        mills,
        mill_q: params.mill_q,
    })
}

/// The stage's report: the counts, and one warning per absent landmark naming its type and
/// reason.
fn report(
    buildings: &[houses::Building],
    landmarks: usize,
    absent: &[AbsentLandmark],
    yards_dropped: usize,
) -> StageReport {
    let mut report = StageReport::default();
    let houses = buildings.iter().filter(|b| b.use_ == "house").count();
    report.put("buildings", num::to_f64(buildings.len()));
    report.put("houses", num::to_f64(houses));
    report.put("landmarks", num::to_f64(landmarks));
    report.put("landmarks_absent", num::to_f64(absent.len()));
    report.put("yards_dropped", num::to_f64(yards_dropped));
    report.findings.extend(
        absent
            .iter()
            .map(|a| Finding::warning(format!("landmark `{}` is absent: {}", a.ty, a.reason))),
    );
    report
}

impl TypedStage for Buildings {
    type Params = BuildingsParams;
    const ID: &'static str = "buildings";
    const SUMMARY: &'static str = "Building footprints on the house plots, and the landmarks.";
    const KINDS: &'static [MapKind] = &[MapKind::Settlement];
    const RUNS: Runs = Runs::Always;

    fn reads(&self, _: &BuildingsParams) -> Vec<LayerSpec> {
        vec![
            LayerSpec::value("parcels", ParcelsValue::NAME),
            LayerSpec::value("street_graph", StreetGraph::NAME),
            LayerSpec::f64("height"),
            LayerSpec::u8("water"),
            LayerSpec::value("centre", Centre::NAME),
            LayerSpec::value("site", Site::NAME),
            LayerSpec::value("entries", Entries::NAME),
            LayerSpec::value("wall", Wall::NAME).optional(),
            LayerSpec::value("rivers", Rivers::NAME).optional(),
            LayerSpec::value("features", FeatureSet::NAME).optional(),
        ]
    }

    fn writes(&self, _: &BuildingsParams) -> Vec<LayerSpec> {
        vec![
            LayerSpec::u8("buildings"),
            LayerSpec::value("parcels", ParcelsValue::NAME),
            LayerSpec::value("features", FeatureSet::NAME),
            LayerSpec::value("landmark_plan", LandmarkPlan::NAME),
        ]
    }

    fn validate(&self, params: &mut BuildingsParams) -> Result<(), ParamError> {
        params::validate(Self::ID, params)
    }

    fn run(
        &self,
        ctx: &mut StageContext<'_>,
        params: &BuildingsParams,
    ) -> Result<StageReport, StageError> {
        let frame = *ctx.frame();
        let parcels = ctx.value::<ParcelsValue>("parcels")?.parcels.clone();
        let marks = marks(ctx, params)?;
        let town = Town::new(
            frame,
            ctx.value::<StreetGraph>("street_graph")?,
            ctx.f64("height")?,
            ctx.u8("water")?.clone(),
            ctx.value::<Centre>("centre")?.at,
            ctx.value::<Site>("site")?.r_built_m,
        )
        .map_err(|e| ctx.fail(e.to_string()))?;

        let mut plots = Plots::new(parcels);
        let rules = Rules {
            shape: Shape::of(params),
            max_slope: params.max_slope,
            storeys_max: params.storeys_max,
        };
        let (placed, absent) = landmarks::place_all(
            &params.landmarks,
            |ty| params.area_of(ty),
            &mut plots,
            &town,
            &marks,
            &|parcel| houses::footprint_on(parcel, &town, &rules).is_some(),
        );
        let (mut parcels, index) = plots.finish();
        let mut uses = BTreeMap::new();
        let mut found = Vec::new();
        for p in &placed {
            let Some(parcel) = index[p.parcel] else {
                continue;
            };
            if p.builds {
                uses.insert(parcel, p.ty.clone());
            }
            found.push(Landmark {
                ty: p.ty.clone(),
                parcel,
            });
        }
        let before = parcels.iter().filter(|q| q.use_ == ParcelUse::Yard).count();
        let buildings = houses::build(&mut parcels, &uses, &town, &rules);
        if buildings.is_empty() {
            return Err(ctx.fail(
                "no building fits: every plot's footprint is on water, too steep or too small",
            ));
        }
        let yards = parcels.iter().filter(|q| q.use_ == ParcelUse::Yard).count();

        let mut set = *ctx.take_value_or_default::<FeatureSet>("features")?;
        let outlines: Vec<Polygon> = parcels.iter().map(|q| q.polygon.clone()).collect();
        let mut names = ctx.sub_rng("names");
        output::add_features(
            &mut set,
            &buildings,
            &found,
            &outlines,
            (params.storey_m, params.roof_m),
            &mut names,
        );
        let report = report(&buildings, found.len(), &absent, yards - before);
        let plan = LandmarkPlan {
            landmarks: params.landmarks.iter().map(|l| l.ty.clone()).collect(),
            required: params
                .landmarks
                .iter()
                .filter(|l| l.required)
                .map(|l| l.ty.clone())
                .collect(),
            absent,
        };
        ctx.write("buildings", Layer::U8(output::mask(&frame, &buildings)))?;
        ctx.write("parcels", Layer::Value(Box::new(ParcelsValue { parcels })))?;
        ctx.write("features", Layer::Value(Box::new(set)))?;
        ctx.write("landmark_plan", Layer::Value(Box::new(plan)))?;
        Ok(report)
    }
}
