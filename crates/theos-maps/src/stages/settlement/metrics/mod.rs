//! `settlement_metrics` (spec P29 §5.13): the numbers of a finished settlement, reported under
//! `summary.stages.settlement_metrics` for the recipe's constraints. It writes nothing.
//!
//! - **Counts and lengths** come from the features, the street graph and the wall.
//! - **Defects** (`defects`) are measured on the map's own grid with the definitions of the
//!   0.3.0 reference driver, so CE-78.3 compares like with like.
//! - **`grid_index`** (`grid_index`) is the street-orientation order, without trigonometry.
//! - **`landmarks_missing_required`** (ruling P7) is computed here: the required types of the
//!   `landmark_plan` (or the stage's own `required` list) without a `landmark` feature.

mod defects;
mod grid_index;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::features::{FeatureSet, Geometry};
use crate::kernels::diff::slope;
use crate::kernels::geometry::lattice::{Point, Polygon, point_m, snap, twice_area_of};
use crate::kernels::geometry::raster::cells_of;
use crate::kernels::num;
use crate::stage::{
    Check, LayerSpec, MapKind, ParamError, Runs, StageContext, StageError, StageReport, TypedStage,
};
use crate::stages::settlement::barrier::walk;
use crate::stages::settlement::graph::{StreetClass, StreetGraph};
use crate::stages::settlement::route::is_lake;
use crate::stages::settlement::values::{
    Centre, Entries, GateKind, LandmarkPlan, Wall as WallValue,
};
use crate::world::{MapFrame, ValueType};
use defects::{Ground, Parts, Rules, measure};

/// The metrics the stage reports, in the order of the spec's table (L18).
pub const METRIC_NAMES: [&str; 21] = [
    "buildings",
    "houses",
    "landmarks",
    "population_est",
    "street_km_main",
    "street_km_street",
    "street_km_lane",
    "street_components",
    "entries_connected",
    "street_access_pct",
    "buildings_on_water",
    "buildings_on_street",
    "building_overlap_cells",
    "buildings_steep",
    "landmarks_missing_required",
    "gates",
    "water_gates",
    "towers",
    "wall_lake_cells",
    "built_area_ha",
    "grid_index",
];

/// The summary paths of [`METRIC_NAMES`] (`stages.settlement_metrics.<name>`, ruling L18), in the
/// same order: what a recipe's constraints name. The settlement kind table lists them.
pub const PATHS: [&str; 21] = [
    "stages.settlement_metrics.buildings",
    "stages.settlement_metrics.houses",
    "stages.settlement_metrics.landmarks",
    "stages.settlement_metrics.population_est",
    "stages.settlement_metrics.street_km_main",
    "stages.settlement_metrics.street_km_street",
    "stages.settlement_metrics.street_km_lane",
    "stages.settlement_metrics.street_components",
    "stages.settlement_metrics.entries_connected",
    "stages.settlement_metrics.street_access_pct",
    "stages.settlement_metrics.buildings_on_water",
    "stages.settlement_metrics.buildings_on_street",
    "stages.settlement_metrics.building_overlap_cells",
    "stages.settlement_metrics.buildings_steep",
    "stages.settlement_metrics.landmarks_missing_required",
    "stages.settlement_metrics.gates",
    "stages.settlement_metrics.water_gates",
    "stages.settlement_metrics.towers",
    "stages.settlement_metrics.wall_lake_cells",
    "stages.settlement_metrics.built_area_ha",
    "stages.settlement_metrics.grid_index",
];

/// The summary path of `buildings`, which the title of the settlement renders reads.
pub const BUILDINGS_PATH: &str = PATHS[0];
/// The summary path of `population_est`.
pub const POPULATION_PATH: &str = PATHS[3];

/// The parameters of `settlement_metrics`.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct MetricsParams {
    /// People per house, for `population_est`.
    pub persons_per_house: f64,
    /// How far a street cell may lie from a footprint cell for `street_access_pct`, m.
    pub access_m: f64,
    /// A footprint whose mean slope is above this counts in `buildings_steep`.
    pub max_slope: f64,
    /// The required landmark types; unset, the required list of the `buildings` stage
    /// (`landmark_plan`) is used.
    pub required: Option<Vec<String>>,
}

impl Default for MetricsParams {
    fn default() -> Self {
        Self {
            persons_per_house: 5.0,
            access_m: 8.0,
            max_slope: 0.3,
            required: None,
        }
    }
}

/// The stage `settlement_metrics`.
pub struct SettlementMetrics;

/// The footprints of the `building` features, as lattice polygons.
fn footprints(set: &FeatureSet) -> Result<Vec<Polygon>, String> {
    let mut out = Vec::new();
    for (_, f) in set.of_kind("building") {
        let Geometry::Polygon(rings) = &f.geometry else {
            continue;
        };
        let mut lattice = Vec::new();
        for ring in rings {
            let mut points = ring
                .iter()
                .map(|&[x, y]| Ok(Point::new(snap(x)?, snap(y)?)))
                .collect::<Result<Vec<_>, crate::kernels::geometry::lattice::LatticeError>>()
                .map_err(|e| format!("a building footprint is off the lattice: {e}"))?;
            // GeoJSON rings repeat their first point at the end.
            if points.len() > 1 && points.first() == points.last() {
                points.pop();
            }
            lattice.push(points);
        }
        let mut rings = lattice.into_iter();
        if let Some(outer) = rings.next() {
            out.push(Polygon {
                outer,
                holes: rings.collect(),
            });
        }
    }
    Ok(out)
}

/// The cell holding the lattice point `p`, clamped into the frame.
fn cell_at(frame: &MapFrame, p: Point) -> usize {
    frame.index_at_m(point_m(p))
}

/// The lake cells the closed `ring` passes.
fn lake_cells(frame: &MapFrame, ring: &[Point], water: &[u8]) -> usize {
    let mut cells = BTreeSet::new();
    for (k, &a) in ring.iter().enumerate() {
        walk(frame, a, ring[(k + 1) % ring.len()], &mut |i| {
            if is_lake(water[i]) {
                cells.insert(i);
            }
        });
    }
    cells.len()
}

/// The area of the polygons, ha.
fn area_ha(polygons: &[Polygon]) -> f64 {
    let twice: i128 = polygons.iter().map(twice_area_of).sum();
    // Twice the area in square lattice units: 16 units a metre, 10 000 m² a hectare.
    let units = num::to_f64_i64(i64::try_from(twice).unwrap_or(i64::MAX));
    units / (2.0 * 256.0 * 10_000.0)
}

impl TypedStage for SettlementMetrics {
    type Params = MetricsParams;
    const ID: &'static str = "settlement_metrics";
    const SUMMARY: &'static str =
        "The counts, lengths and defects of a finished settlement, for its constraints.";
    const KINDS: &'static [MapKind] = &[MapKind::Settlement];
    const RUNS: Runs = Runs::Always;

    fn reads(&self, _: &MetricsParams) -> Vec<LayerSpec> {
        vec![
            LayerSpec::f64("height"),
            LayerSpec::u8("water"),
            LayerSpec::u8("streets"),
            LayerSpec::value("street_graph", StreetGraph::NAME),
            LayerSpec::value("entries", Entries::NAME),
            LayerSpec::value("centre", Centre::NAME),
            LayerSpec::value("features", FeatureSet::NAME),
            LayerSpec::value("landmark_plan", LandmarkPlan::NAME),
            LayerSpec::value("wall", WallValue::NAME).optional(),
        ]
    }

    fn writes(&self, _: &MetricsParams) -> Vec<LayerSpec> {
        Vec::new()
    }

    fn metric_names(&self, _: &MetricsParams) -> Vec<&'static str> {
        METRIC_NAMES.to_vec()
    }

    fn validate(&self, params: &mut MetricsParams) -> Result<(), ParamError> {
        let check = Check::of(Self::ID);
        check.at_least("persons_per_house", params.persons_per_house, 0.0)?;
        check.positive("access_m", params.access_m)?;
        check.positive("max_slope", params.max_slope)
    }

    fn run(
        &self,
        ctx: &mut StageContext<'_>,
        params: &MetricsParams,
    ) -> Result<StageReport, StageError> {
        let frame = *ctx.frame();
        let features = ctx.value::<FeatureSet>("features")?;
        let polygons = footprints(features).map_err(|m| ctx.fail(m))?;
        let cells: Vec<Vec<usize>> = polygons.iter().map(|p| cells_of(p, &frame)).collect();
        let houses = features
            .of_kind("building")
            .filter(|(_, f)| {
                f.props
                    .get("use")
                    .is_some_and(|u| matches!(u, crate::features::Prop::Text(t) if t == "house"))
            })
            .count();
        let placed: BTreeSet<&str> = features
            .of_kind("landmark")
            .map(|(_, f)| f.ty.as_str())
            .collect();
        let landmarks = features.of_kind("landmark").count();
        let plan = ctx.value::<LandmarkPlan>("landmark_plan")?;
        let required = params.required.as_ref().unwrap_or(&plan.required);
        let missing = required
            .iter()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .filter(|ty| !placed.contains(ty.as_str()))
            .count();

        let streets = ctx.u8("streets")?;
        let height = ctx.f64("height")?;
        let slope = slope(height, frame.cell_m);
        let water = ctx.u8("water")?;
        let ground = Ground {
            frame,
            streets,
            water,
            slope: &slope,
        };
        let found = measure(
            &cells,
            &ground,
            Rules {
                access_m: params.access_m,
                max_slope: params.max_slope,
            },
        );
        let parts = Parts::of(streets);
        let entries: Vec<usize> = ctx
            .value::<Entries>("entries")?
            .entries
            .iter()
            .map(|e| cell_at(&frame, e.at))
            .collect();
        let joined =
            parts.joined_share(cell_at(&frame, ctx.value::<Centre>("centre")?.at), &entries);

        let graph = ctx.value::<StreetGraph>("street_graph")?;
        let wall = ctx.value_opt::<WallValue>("wall")?;
        let gates = |kind| wall.map_or(0, |w| w.gates.iter().filter(|g| g.kind == kind).count());
        let lake = wall.map_or(0, |w| lake_cells(&frame, &w.ring, water.as_slice()));

        let count = |n: usize| num::to_f64(n);
        let share = if found.buildings == 0 {
            0.0
        } else {
            100.0 * count(found.accessible) / count(found.buildings)
        };
        let mut report = StageReport::default();
        for (name, value) in [
            ("buildings", count(found.buildings)),
            ("houses", count(houses)),
            ("landmarks", count(landmarks)),
            ("population_est", count(houses) * params.persons_per_house),
            (
                "street_km_main",
                graph.length_m(StreetClass::MainStreet) / 1000.0,
            ),
            (
                "street_km_street",
                graph.length_m(StreetClass::Street) / 1000.0,
            ),
            ("street_km_lane", graph.length_m(StreetClass::Lane) / 1000.0),
            ("street_components", f64::from(parts.count)),
            ("entries_connected", joined),
            ("street_access_pct", share),
            ("buildings_on_water", count(found.on_water)),
            ("buildings_on_street", count(found.on_street)),
            ("building_overlap_cells", count(found.overlap_cells)),
            ("buildings_steep", count(found.steep)),
            ("landmarks_missing_required", count(missing)),
            ("gates", count(gates(GateKind::Gate))),
            ("water_gates", count(gates(GateKind::WaterGate))),
            ("towers", count(wall.map_or(0, |w| w.towers.len()))),
            ("wall_lake_cells", count(lake)),
            ("built_area_ha", area_ha(&polygons)),
            ("grid_index", grid_index::grid_index(graph)),
        ] {
            report.put(name, value);
        }
        Ok(report)
    }
}
