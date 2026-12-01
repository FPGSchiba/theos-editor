//! The `travel` stage: the walking time in minutes from every cell to the nearest Chime, ported
//! from 0.3.0's `features.py::travel`.
//!
//! **Graph:** the 16 directions of [`crate::grid::D16`]. A step of horizontal length `L` and
//! signed slope `s = Δh / L` is walked at Tobler's speed `6·exp(−3.5·|s + 0.05|)` km/h (1993),
//! peaking on a gentle downhill of −5 %.
//!
//! **Roads:** a step between two cells that a road passes goes at
//! `max(speed, road_min_speed_ms) × road_speedup` (0.3.0: `max(speed, 1.2 m/s) × 1.3`); every
//! other step at `speed × off_path_factor` (spec §5.9: 0.6; 0.3.0 had none). A bridge of the
//! network is an edge between its banks at the road speed on the level, with no ford penalty.
//!
//! **Water:** each river or big-river cell a step passes after its first cell (those between its
//! ends, then its end; the crossed-cell set of `roads`) costs `ford_penalty_s` (120 s). 0.3.0
//! charged every step with an end in a big river that was not on a road, because its roads
//! bridged every river; here roads ford streams, so the fee is also paid on roads, and only
//! bridges avoid it. Every step that passes or ends in a lake cell costs `lake_penalty_s`
//! (900 s), as 0.3.0's `lake[a] | lake[b]` with the crossed cells added, so wading across `n`
//! lake cells costs `n + 1` penalties.
//!
//! **Outputs:** `reach_min`, a raster of minutes from the nearest Chime (multi-source Dijkstra),
//! −1 where a cell cannot be reached and everywhere when the map has no Chime (spec ruling 36:
//! layers are finite). The metrics are `chime_to_chime_min`, the walk from the first Chime to the
//! second by handle (only with two or more Chimes, and omitted should the second be unreachable:
//! a step costs infinite time only where Tobler's speed underflows to 0, on a slope of more than
//! about 200), `hub_chime_min`, `reach_min` at the hub settlement's cell (present only when a
//! hub exists and its cell is reached, never −1), and `floor_pct_within_15_min`, the percent of
//! floor cells with `0 ≤ reach_min ≤ 15`.
//!
//! **Void:** the layer `void` is read; void cells are never entered or passed, so their
//! `reach_min` is −1, and they do not count for the floor share.

#[cfg(test)]
mod tests;

/// The metric of the walk from the first Chime to the second, in minutes; the summary also
/// holds it as the parity path [`crate::metrics::CHIME_WALK`].
pub(crate) const CHIME_TO_CHIME_MIN: &str = "chime_to_chime_min";

/// The metric of the walking time from the nearest Chime to the hub settlement, minutes, after
/// roads. Declared always (`pois` implies a constraint on it), reported only when a settlement is
/// the hub and its cell can be reached, so maps without a hub keep their summaries.
pub(crate) const HUB_CHIME_MIN: &str = "hub_chime_min";

/// The metric of the share of floor cells within 15 minutes of a Chime, percent.
const FLOOR_PCT_WITHIN_15_MIN: &str = "floor_pct_within_15_min";

use crate::features::FeatureSet;
use crate::features::floor::floor_count;
use crate::grid::Grid;
use crate::kernels::KernelError;
use crate::kernels::num::to_f64;
use crate::kernels::walk::{Direction, WalkModel};
use crate::stage::{
    Check, LayerSpec, MapKind, ParamError, StageContext, StageError, StageReport, TypedStage,
};
use crate::stages::terrain::roads::RoadNetwork;
use crate::stages::terrain::walk::Walk;
use crate::stages::terrain::{feature_points, hub_point};
use crate::world::{Layer, ValueType};

/// The minutes a cell may be from a Chime to count for the floor share.
const NEAR_MIN: f64 = 15.0;

/// The parameters of `travel`: the terms of a walk (ruling L3).
pub type TravelParams = WalkModel;

/// The stage `travel`.
pub struct Travel;

impl TypedStage for Travel {
    type Params = TravelParams;
    const ID: &'static str = "travel";
    const SUMMARY: &'static str =
        "Walking minutes from the nearest Chime by Tobler's hiking function, faster on roads.";
    const KINDS: &'static [MapKind] = &[MapKind::Terrain];

    fn reads(&self, _: &TravelParams) -> Vec<LayerSpec> {
        vec![
            LayerSpec::f64("height"),
            LayerSpec::mask("river"),
            LayerSpec::mask("big_river"),
            LayerSpec::mask("lake"),
            LayerSpec::mask("void"),
            LayerSpec::value("road_network", RoadNetwork::NAME).optional(),
            LayerSpec::value("features", FeatureSet::NAME).optional(),
        ]
    }

    fn writes(&self, _: &TravelParams) -> Vec<LayerSpec> {
        vec![LayerSpec::f64("reach_min")]
    }

    fn metric_names(&self, _: &TravelParams) -> Vec<&'static str> {
        vec![CHIME_TO_CHIME_MIN, HUB_CHIME_MIN, FLOOR_PCT_WITHIN_15_MIN]
    }

    fn validate(&self, params: &mut TravelParams) -> Result<(), ParamError> {
        let check = Check::of(Self::ID);
        for (name, v) in [
            ("ford_penalty_s", params.ford_penalty_s),
            ("lake_penalty_s", params.lake_penalty_s),
            ("road_min_speed_ms", params.road_min_speed_ms),
        ] {
            check.at_least(name, v, 0.0)?;
        }
        check.positive("road_speedup", params.road_speedup)?;
        check.positive("off_path_factor", params.off_path_factor)?;
        check.at_least("road_speedup", params.road_speedup, params.off_path_factor)
    }

    fn run(
        &self,
        ctx: &mut StageContext<'_>,
        params: &TravelParams,
    ) -> Result<StageReport, StageError> {
        let frame = *ctx.frame();
        let chimes: Vec<usize> = feature_points(ctx, "poi", Some("chime"))?
            .into_iter()
            .map(|at| frame.index_at_m(at))
            .collect();
        let void = ctx.mask("void")?;
        let mut reach = Grid::filled(frame.rows, frame.cols, -1.0);
        let mut report = StageReport::default();
        if !chimes.is_empty() {
            let cancel = || ctx.is_cancelled();
            let walk = Walk::new(
                ctx.f64("height")?,
                [ctx.mask("river")?, ctx.mask("big_river")?],
                ctx.mask("lake")?,
                void,
                ctx.value_opt::<RoadNetwork>("road_network")?,
                params,
                frame,
            );
            let failed = |e: KernelError| ctx.kernel_failed(e);
            let tree = walk
                .tree(&chimes, Direction::FromSources, &cancel)
                .map_err(failed)?;
            for (out, &d) in reach.as_mut_slice().iter_mut().zip(&tree.dist) {
                if d.is_finite() {
                    *out = d / 60.0;
                }
            }
            if let [first, second, ..] = chimes[..] {
                let from_first = walk
                    .tree(&[first], Direction::FromSources, &cancel)
                    .map_err(failed)?;
                let seconds = from_first.dist[second];
                if seconds.is_finite() {
                    report.put(CHIME_TO_CHIME_MIN, seconds / 60.0);
                }
            }
        }
        if let Some(at) = hub_point(ctx)? {
            let minutes = reach.as_slice()[frame.index_at_m(at)];
            if minutes >= 0.0 {
                report.put(HUB_CHIME_MIN, minutes);
            }
        }
        let near = reach
            .as_slice()
            .iter()
            .filter(|&&v| (0.0..=NEAR_MIN).contains(&v))
            .count();
        let floor = floor_count(void);
        report.put(
            FLOOR_PCT_WITHIN_15_MIN,
            100.0 * to_f64(near) / to_f64(floor.max(1)),
        );
        ctx.write("reach_min", Layer::F64(reach))?;
        Ok(report)
    }
}
