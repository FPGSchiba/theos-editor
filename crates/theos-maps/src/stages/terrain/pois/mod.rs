//! The `pois` stage: ruins, Chimes and gates, ported from 0.3.0's `features.py::pois`.
//!
//! * `ruin`: the best cells of `max(prominence, 0) (0.4 + [hard rock]) [above the 55th height
//!   percentile] u`, at least 5 km apart, with the prominence `height - gauss(height)` and the
//!   noise `u = 1 + 0.15 r`; hard rock is granite, quartzite or basalt;
//! * `chime` (0.3.0's extraction point): the best cells of the base score `flat [below the 75th
//!   height percentile] [T > 0] [not river] [not lake] u` with `flat = exp(-gauss(slope) / 0.06)`,
//!   at least `min_chime_sep_km` apart and `chime_min_km_from_settlement` from every settlement;
//!   with `hub_chime_max_min` and a hub settlement the first Chime is the hub Chime (see `hub`);
//! * `gate-down` (0.3.0's arrival portal): the best cells of the base score where the prominence
//!   is positive, 2 km from every settlement;
//! * `gate-up` (0.3.0's ascent portal): the best cells of `max(prominence, 0) flat` farther from
//!   the first `gate-down` than 0.6 of the frame's diagonal, 2 km from every settlement (see
//!   `gates`).
//!
//! Every count is a parameter (`ruins`, `chimes`, `gates_down`, `gates_up`); a count above 0 for a
//! place type implies the constraint `features.<type>` for it. Every score is zero outside the
//! `placeable` cells: the frame's margin and off the void. A map without settlements applies no
//! distance to settlements. The features carry no properties (`docs/map-package.md` §5); 0.3.0's
//! culture and note texts are dropped.
//!
//! The lengths of 0.3.0 (cells of 62.5 m) are metres here: prominence sigma 375 m (6 cells), slope
//! smoothing sigma 250 m (4 cells).
//!
//! Draws from the stage's stream `placing`: one noise value per cell in index order, nothing
//! else. The metrics are the numbers of `ruin`, `chime`, `gate_down` and `gate_up`, and with
//! `hub_chime_max_min` the placement-time walk `hub_chime_walk_min` of the hub Chime (absent when
//! none was placed).

mod gates;
mod hub;
mod scores;

use serde::{Deserialize, Serialize};

use crate::features::{Feature, FeatureSet, clear_near, pick};
use crate::kernels::KernelError;
use crate::kernels::num::to_f64;
use crate::rng::StageRng;
use crate::stage::{
    Check, LayerSpec, MapKind, ParamError, StageContext, StageError, StageReport, TypedStage,
};
use crate::stages::terrain::walk::Walk;
use crate::stages::terrain::{add_features, feature_points, hub_point};
use crate::world::{MapFrame, ValueType};
use gates::gates;
use hub::hub_chime;
use scores::{Inputs, Scores, scores};
use std::collections::BTreeMap;

/// Sigma of the smoothing the prominence is measured against, 0.3.0's 6 cells of 62.5 m.
const PROMINENCE_SIGMA_M: f64 = 375.0;
/// Sigma of the slope smoothing, 0.3.0's 4 cells of 62.5 m.
const SLOPE_SIGMA_M: f64 = 250.0;
/// The least distance between two ruins, m.
const RUIN_SPACING_M: f64 = 5000.0;
/// The distance a gate keeps from every settlement, m.
const GATE_FROM_SETTLEMENT_M: f64 = 2000.0;
/// The share of the frame's diagonal between the first arrival and the ascents.
const FAR_SHARE: f64 = 0.6;
/// Ruins stand above this percentile of the heights.
const RUIN_HEIGHT_PERCENTILE: f64 = 55.0;
/// The metric names, in the order of the types the stage adds.
const METRICS: [&str; 4] = ["ruin", "chime", "gate_down", "gate_up"];
/// The metric of the hub Chime's placement-time walk, minutes; declared with `hub_chime_max_min`.
const HUB_CHIME_WALK_MIN: &str = "hub_chime_walk_min";

/// The types the stage places, in the order of [`METRICS`].
const TYPES: [&str; 4] = ["ruin", "chime", "gate-down", "gate-up"];

/// The parameters of `pois`.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct PoisParams {
    /// How many ruins.
    pub ruins: usize,
    /// How many Chimes (default 0: a recipe states every place it wants).
    pub chimes: usize,
    /// How many `gate-down`s, the arrivals.
    pub gates_down: usize,
    /// How many `gate-up`s, the ascents.
    pub gates_up: usize,
    /// The least distance between two Chimes (and between two gates of a type), km.
    pub min_chime_sep_km: f64,
    /// The least distance of a Chime from a settlement, km.
    pub chime_min_km_from_settlement: f64,
    /// The longest off-road walk from the hub Chime to the hub settlement, minutes; needs
    /// `chimes >= 1`. Unset: no hub Chime.
    pub hub_chime_max_min: Option<f64>,
    /// The margin kept free, a share of the shorter side (spec ruling 46).
    pub edge_margin: f64,
}

impl Default for PoisParams {
    fn default() -> Self {
        Self {
            ruins: 2,
            chimes: 0,
            gates_down: 0,
            gates_up: 0,
            min_chime_sep_km: 8.0,
            chime_min_km_from_settlement: 3.0,
            hub_chime_max_min: None,
            edge_margin: 0.025,
        }
    }
}

/// A point of interest of type `ty` at `at`.
fn poi(ty: &str, at: [f64; 2]) -> Feature {
    Feature::point("poi", ty, at, BTreeMap::new())
}

/// The hub settlement and the walk to it that places the hub Chime.
struct HubRequest<'a> {
    walk: Walk<'a>,
    at: [f64; 2],
    limit_min: f64,
}

/// What the placing found.
struct Placed {
    /// Every point of interest, in the order ruins, Chimes (the hub Chime first), gates.
    features: Vec<Feature>,
    /// The placement-time walk of the hub Chime, minutes.
    hub_walk_min: Option<f64>,
}

/// The Chimes, the hub Chime first, and the walk of the hub Chime.
///
/// # Errors
/// [`KernelError::Cancelled`] when `cancel` returns `true` while picking.
fn chimes(
    scores: &Scores,
    frame: &MapFrame,
    params: &PoisParams,
    settlements: &[[f64; 2]],
    hub: Option<&HubRequest<'_>>,
    cancel: &dyn Fn() -> bool,
) -> Result<(Vec<Feature>, Option<f64>), KernelError> {
    let spacing = params.min_chime_sep_km * 1000.0;
    let far = params.chime_min_km_from_settlement * 1000.0;
    let mut out = Vec::new();
    let mut walk_min = None;
    let mut base = scores.base.clone();
    let mut count = params.chimes;
    if let Some(hub) = hub {
        let found = hub_chime(
            &hub.walk,
            hub.at,
            &base,
            &scores.inside,
            hub.limit_min,
            frame,
            cancel,
        )?;
        if let Some(found) = found {
            out.push(poi("chime", found.at));
            walk_min = Some(found.walk_min);
            clear_near(&mut base, frame, found.at, spacing);
        }
        // The hub Chime is the first of the Chimes: with no cell in reach it is missing, not
        // replaced by one of the others.
        count = count.saturating_sub(1);
    }
    let picked = pick(&base, count, spacing, settlements, far, frame, cancel)?;
    out.extend(
        picked
            .iter()
            .map(|&(r, c)| poi("chime", frame.centre_m(r, c))),
    );
    Ok((out, walk_min))
}

/// Every point of interest to add, in the order ruins, Chimes, gates.
///
/// # Errors
/// [`KernelError`] from the scores; [`KernelError::Cancelled`] when `cancel` returns `true`
/// while picking.
fn place(
    inputs: &Inputs<'_>,
    frame: &MapFrame,
    params: &PoisParams,
    settlements: &[[f64; 2]],
    hub: Option<&HubRequest<'_>>,
    rng: &mut StageRng,
    cancel: &dyn Fn() -> bool,
) -> Result<Placed, KernelError> {
    let s = scores(inputs, frame, params, rng)?;
    let ruins = pick(
        &s.ruin,
        params.ruins,
        RUIN_SPACING_M,
        &[],
        0.0,
        frame,
        cancel,
    )?;
    let mut features: Vec<Feature> = ruins
        .iter()
        .map(|&(r, c)| poi("ruin", frame.centre_m(r, c)))
        .collect();
    let (found, hub_walk_min) = chimes(&s, frame, params, settlements, hub, cancel)?;
    features.extend(found);
    features.extend(gates(&s, frame, params, settlements, cancel)?);
    Ok(Placed {
        features,
        hub_walk_min,
    })
}

/// The stage `pois`.
pub struct Pois;

impl TypedStage for Pois {
    type Params = PoisParams;
    const ID: &'static str = "pois";
    const SUMMARY: &'static str =
        "Ruins on prominent hard ridges, Chimes on flat dry ground, and the gates.";
    const KINDS: &'static [MapKind] = &[MapKind::Terrain];

    fn reads(&self, params: &PoisParams) -> Vec<LayerSpec> {
        let mut reads = vec![
            LayerSpec::f64("height"),
            LayerSpec::f64("slope"),
            LayerSpec::f64("temperature"),
            LayerSpec::u8("rock"),
            LayerSpec::mask("river"),
            LayerSpec::mask("lake"),
            LayerSpec::mask("void"),
            LayerSpec::value("features", FeatureSet::NAME).optional(),
        ];
        if params.hub_chime_max_min.is_some() {
            reads.push(LayerSpec::mask("big_river"));
        }
        reads
    }

    fn writes(&self, _: &PoisParams) -> Vec<LayerSpec> {
        vec![LayerSpec::value("features", FeatureSet::NAME)]
    }

    fn metric_names(&self, params: &PoisParams) -> Vec<&'static str> {
        let mut names = METRICS.to_vec();
        if params.hub_chime_max_min.is_some() {
            names.push(HUB_CHIME_WALK_MIN);
        }
        names
    }

    fn implied_constraints(&self, params: &PoisParams) -> Vec<(String, [f64; 2])> {
        let counts = [
            ("chime", params.chimes),
            ("gate-down", params.gates_down),
            ("gate-up", params.gates_up),
        ];
        let mut implied: Vec<(String, [f64; 2])> = counts
            .into_iter()
            .filter(|&(_, n)| n > 0)
            .map(|(ty, n)| (format!("features.{ty}"), [to_f64(n), to_f64(n)]))
            .collect();
        if let Some(limit) = params.hub_chime_max_min {
            implied.push(("stages.travel.hub_chime_min".to_owned(), [0.0, limit]));
        }
        implied
    }

    fn validate(&self, params: &mut PoisParams) -> Result<(), ParamError> {
        let check = Check::of(Self::ID);
        check.positive("min_chime_sep_km", params.min_chime_sep_km)?;
        let far = params.chime_min_km_from_settlement;
        check.at_least("chime_min_km_from_settlement", far, 0.0)?;
        if let Some(limit) = params.hub_chime_max_min {
            check.positive("hub_chime_max_min", limit)?;
            if params.chimes == 0 {
                return Err(check.refuse("hub_chime_max_min", "needs chimes >= 1"));
            }
        }
        check.in_closed_open("edge_margin", params.edge_margin, 0.0, 0.5)
    }

    fn run(
        &self,
        ctx: &mut StageContext<'_>,
        params: &PoisParams,
    ) -> Result<StageReport, StageError> {
        let frame = *ctx.frame();
        let mut rng = ctx.sub_rng("placing");
        let settlements = feature_points(ctx, "settlement", None)?;
        let hub_at = match params.hub_chime_max_min {
            Some(_) => hub_point(ctx)?,
            None => None,
        };
        let found = {
            let inputs = Inputs {
                height: ctx.f64("height")?,
                slope: ctx.f64("slope")?,
                temperature: ctx.f64("temperature")?,
                rock: ctx.u8("rock")?,
                river: ctx.mask("river")?,
                lake: ctx.mask("lake")?,
                void: ctx.mask("void")?,
            };
            let hub = match (params.hub_chime_max_min, hub_at) {
                (Some(limit_min), Some(at)) => {
                    let model = ctx.walk_model().ok_or_else(|| {
                        ctx.fail("hub_chime_max_min needs a travel stage in the recipe")
                    })?;
                    let walk = Walk::new(
                        inputs.height,
                        [inputs.river, ctx.mask("big_river")?],
                        inputs.lake,
                        Some(inputs.void),
                        None,
                        model,
                        frame,
                    );
                    Some(HubRequest {
                        walk,
                        at,
                        limit_min,
                    })
                }
                _ => None,
            };
            place(
                &inputs,
                &frame,
                params,
                &settlements,
                hub.as_ref(),
                &mut rng,
                &|| ctx.is_cancelled(),
            )
            .map_err(|e| ctx.kernel_failed(e))?
        };
        let mut report = StageReport::default();
        for (name, ty) in METRICS.into_iter().zip(TYPES) {
            report.put(name, to_f64(Feature::count_of(&found.features, ty)));
        }
        if let Some(minutes) = found.hub_walk_min {
            report.put(HUB_CHIME_WALK_MIN, minutes);
        }
        add_features(ctx, found.features)?;
        Ok(report)
    }
}

#[cfg(test)]
mod tests;
