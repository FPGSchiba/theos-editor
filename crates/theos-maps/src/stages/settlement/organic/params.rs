//! The parameters of `organic_streets` and their checks.

use serde::{Deserialize, Serialize};

use crate::stage::{Check, ParamError};
use crate::stages::settlement::graph::StreetClass;
use crate::stages::settlement::route::{self, BRIDGE_MAX_M};
use crate::stages::terrain::roads::RoadsParams;

/// The width of an organic street by its class. A class a recipe's table leaves out keeps its
/// default.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct OrganicWidths {
    /// A street, m.
    pub street: f64,
    /// A lane, m.
    pub lane: f64,
}

impl Default for OrganicWidths {
    fn default() -> Self {
        Self {
            street: 6.0,
            lane: 4.0,
        }
    }
}

impl OrganicWidths {
    /// The width of `class` (a main street counts as a street).
    #[must_use]
    pub fn of(&self, class: StreetClass) -> f64 {
        match class {
            StreetClass::Lane => self.lane,
            StreetClass::Street | StreetClass::MainStreet => self.street,
        }
    }
}

/// The parameters of `organic_streets`.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct OrganicStreetsParams {
    /// The zone the streets fill (a name of `zones`); absent for the whole frame.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zone: Option<String>,
    /// How many cells are drawn as candidate points.
    pub attempts: u32,
    /// The least distance of a candidate point from every street, m.
    pub spacing_m: f64,
    /// The street length of the town, km, from which new streets are lanes.
    pub street_km: f64,
    /// The full opening angle of the cone a loop looks into, degrees.
    pub loop_angle: f64,
    /// How far a loop looks, m.
    pub loop_reach_m: f64,
    /// The probability that a new street's end closes a loop.
    pub loop_p: f64,
    /// An end within this distance of a node or street extends to it, m.
    pub snap_m: f64,
    /// The width by class.
    pub width_m: OrganicWidths,
    /// P08's road costs (`roads`' parameters and defaults); `bridge_max_m` sets the span.
    pub route: RoadsParams,
    /// The longest bridge, m.
    pub bridge_max_m: f64,
}

impl Default for OrganicStreetsParams {
    fn default() -> Self {
        Self {
            zone: None,
            attempts: 2000,
            spacing_m: 30.0,
            street_km: 1.5,
            loop_angle: 60.0,
            loop_reach_m: 80.0,
            loop_p: 0.75,
            snap_m: 6.0,
            width_m: OrganicWidths::default(),
            route: RoadsParams::default(),
            bridge_max_m: BRIDGE_MAX_M,
        }
    }
}

/// Checks `params` of the stage `id`.
///
/// # Errors
/// [`ParamError`] naming the parameter that is wrong.
pub(super) fn validate(id: &str, params: &OrganicStreetsParams) -> Result<(), ParamError> {
    let check = Check::of(id);
    if params.zone.as_deref().is_some_and(str::is_empty) {
        return Err(check.refuse("zone", "must name a zone"));
    }
    check.positive("spacing_m", params.spacing_m)?;
    check.at_least("street_km", params.street_km, 0.0)?;
    check.in_open_closed("loop_angle", params.loop_angle, 0.0, 180.0)?;
    check.positive("loop_reach_m", params.loop_reach_m)?;
    check.in_closed("loop_p", params.loop_p, 0.0, 1.0)?;
    check.at_least("snap_m", params.snap_m, 0.0)?;
    check.positive("width_m.street", params.width_m.street)?;
    check.positive("width_m.lane", params.width_m.lane)?;
    route::check(id, &params.route, params.bridge_max_m)
}
