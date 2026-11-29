//! The parameters of `planned_streets` and their checks.

use serde::{Deserialize, Serialize};

use crate::stage::{Check, ParamError};
use crate::stages::settlement::organic::OrganicWidths;
use crate::stages::settlement::route::BRIDGE_MAX_M;

use super::basis::Basis;

/// What a `grid` basis aligns with when it gives no angle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Align {
    /// The direction of the nearest main street.
    MainStreet,
}

/// The weight of a basis when the recipe gives none.
fn one() -> f64 {
    1.0
}

/// The kind of a basis field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum BasisType {
    /// Straight streets at `angle_deg`, or along the nearest main street.
    Grid,
    /// Ring streets around `at`.
    Radial,
    /// Streets along the contours.
    Height,
    /// Streets along water shores and the wall.
    Boundary,
}

/// A basis field as a recipe gives it (`bases = [{ type = "grid", align = "main-street" }]`).
/// A `grid` takes exactly one of `angle_deg` and `align`; a `radial` may take `at`; no other
/// type takes these. Each takes a `weight` (default 1) and a `decay_m`, the deviation of its
/// Gaussian decay (absent: no decay). One flat table, so an unknown key is named like every
/// other unknown parameter.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct BasisSpec {
    /// The kind.
    #[serde(rename = "type")]
    pub kind: BasisType,
    /// For a grid: the street direction, degrees from east towards south.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub angle_deg: Option<f64>,
    /// For a grid: what the streets align with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align: Option<Align>,
    /// For a radial basis: the centre `[x, y]` m (absent: the settlement's centre).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<[f64; 2]>,
    /// The weight.
    #[serde(default = "one")]
    pub weight: f64,
    /// The decay distance, m; absent for none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decay_m: Option<f64>,
}

impl BasisSpec {
    /// A basis of `kind` with weight 1, no decay and nothing else set.
    #[must_use]
    pub fn of(kind: BasisType) -> Self {
        Self {
            kind,
            angle_deg: None,
            align: None,
            at: None,
            weight: 1.0,
            decay_m: None,
        }
    }

    /// The basis of the tensor field, with its weight and decay (infinite for none); a radial
    /// basis without `at` turns around `centre` (`[x, y]` m).
    #[must_use]
    pub fn basis(&self, centre: [f64; 2]) -> (Basis, f64, f64) {
        let basis = match (self.kind, self.angle_deg) {
            (BasisType::Grid, Some(deg)) => Basis::Grid {
                angle: deg * std::f64::consts::PI / 180.0,
            },
            (BasisType::Grid, None) => Basis::GridAlongMain,
            (BasisType::Radial, _) => Basis::Radial {
                at: self.at.unwrap_or(centre),
            },
            (BasisType::Height, _) => Basis::Height,
            (BasisType::Boundary, _) => Basis::Boundary,
        };
        (basis, self.weight, self.decay_m.unwrap_or(f64::INFINITY))
    }
}

/// The parameters of `planned_streets` (spec P29 §5.7).
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct PlannedStreetsParams {
    /// The zone the streets fill (a name of `zones`); absent for the whole frame.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zone: Option<String>,
    /// The basis fields of the tensor field.
    pub bases: Vec<BasisSpec>,
    /// The fixed step of the tracer, m.
    pub step_m: f64,
    /// A tensor whose norm is below this is degenerate.
    pub eps: f64,
    /// The separation of the major lines (streets), m.
    pub d_sep_major: f64,
    /// The separation of the minor lines (lanes), m.
    pub d_sep_minor: f64,
    /// How far a finished line looks ahead from each end to join a street, m.
    pub lookahead_m: f64,
    /// The longest line, m.
    pub max_len_m: f64,
    /// The longest bridge, m.
    pub bridge_max_m: f64,
    /// The least distance between two bridges, m.
    pub bridge_spacing_m: f64,
    /// No seed lies within this distance of a degenerate point, and a line entering it stops,
    /// m; absent: `d_sep_major`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub degenerate_clear_m: Option<f64>,
    /// The tolerance of the Douglas–Peucker simplification of a finished line, m.
    pub simplify_m: f64,
    /// A dangling stub shorter than this after noding is removed, m.
    pub stub_min_m: f64,
    /// The width by class (`street` for major lines, `lane` for minor ones).
    pub width_m: OrganicWidths,
}

impl Default for PlannedStreetsParams {
    fn default() -> Self {
        Self {
            zone: None,
            bases: vec![BasisSpec {
                align: Some(Align::MainStreet),
                ..BasisSpec::of(BasisType::Grid)
            }],
            step_m: 2.0,
            eps: 0.01,
            d_sep_major: 40.0,
            d_sep_minor: 60.0,
            lookahead_m: 30.0,
            max_len_m: 800.0,
            bridge_max_m: BRIDGE_MAX_M,
            bridge_spacing_m: 120.0,
            degenerate_clear_m: None,
            simplify_m: 0.5,
            stub_min_m: 12.0,
            width_m: OrganicWidths::default(),
        }
    }
}

impl PlannedStreetsParams {
    /// The radius of the disc around a degenerate point, m.
    #[must_use]
    pub fn degenerate_clear(&self) -> f64 {
        self.degenerate_clear_m.unwrap_or(self.d_sep_major)
    }
}

/// Checks `params` of the stage `id`.
///
/// # Errors
/// [`ParamError`] naming the parameter that is wrong.
pub(super) fn validate(id: &str, params: &PlannedStreetsParams) -> Result<(), ParamError> {
    let check = Check::of(id);
    if params.zone.as_deref().is_some_and(str::is_empty) {
        return Err(check.refuse("zone", "must name a zone"));
    }
    if params.bases.is_empty() {
        return Err(check.refuse("bases", "must name at least one basis"));
    }
    for (i, spec) in params.bases.iter().enumerate() {
        check_basis(check, i, spec)?;
    }
    check.positive("step_m", params.step_m)?;
    check.positive("eps", params.eps)?;
    check.positive("d_sep_major", params.d_sep_major)?;
    check.positive("d_sep_minor", params.d_sep_minor)?;
    check.at_least("lookahead_m", params.lookahead_m, 0.0)?;
    check.positive("max_len_m", params.max_len_m)?;
    check.at_least("bridge_max_m", params.bridge_max_m, 0.0)?;
    check.at_least("bridge_spacing_m", params.bridge_spacing_m, 0.0)?;
    if let Some(clear) = params.degenerate_clear_m {
        check.at_least("degenerate_clear_m", clear, 0.0)?;
    }
    check.at_least("simplify_m", params.simplify_m, 0.0)?;
    check.at_least("stub_min_m", params.stub_min_m, 0.0)?;
    check.positive("width_m.street", params.width_m.street)?;
    check.positive("width_m.lane", params.width_m.lane)
}

/// Checks basis number `i`.
fn check_basis(check: Check<'_>, i: usize, spec: &BasisSpec) -> Result<(), ParamError> {
    let key = |k: &str| format!("bases[{i}].{k}");
    check.at_least(&key("weight"), spec.weight, 0.0)?;
    if let Some(decay) = spec.decay_m {
        check.positive(&key("decay_m"), decay)?;
    }
    let grid = spec.kind == BasisType::Grid;
    match (spec.angle_deg, spec.align) {
        (Some(deg), None) if grid => check.in_closed(&key("angle_deg"), deg, -360.0, 360.0)?,
        (None, Some(_)) if grid => {}
        _ if grid => {
            return Err(check.refuse(
                &format!("bases[{i}]"),
                "a grid basis takes exactly one of `angle_deg` and `align`",
            ));
        }
        (Some(_), _) => return Err(check.refuse(&key("angle_deg"), "only a grid takes it")),
        (_, Some(_)) => return Err(check.refuse(&key("align"), "only a grid takes it")),
        (None, None) => {}
    }
    match spec.at {
        Some(p) if spec.kind == BasisType::Radial => {
            for (k, v) in p.iter().enumerate() {
                check.at_least(&format!("bases[{i}].at[{k}]"), *v, 0.0)?;
            }
            Ok(())
        }
        Some(_) => Err(check.refuse(&key("at"), "only a radial basis takes it")),
        None => Ok(()),
    }
}
