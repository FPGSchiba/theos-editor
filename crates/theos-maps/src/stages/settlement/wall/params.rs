//! The parameters of `wall` and their checks.

use serde::{Deserialize, Serialize};

use crate::stage::{Check, ParamError};

/// The parameters of `wall`. Every cost is per metre of ring.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct WallParams {
    /// The ring zone the wall runs in (a name of `zones`).
    pub zone: String,
    /// The constant cost of each metre.
    pub step_cost: f64,
    /// The weight of low ground: a cell costs `high_ground_w · (1 − domination)` more, where
    /// domination is its height's share between the zone's lowest and highest cell.
    pub high_ground_w: f64,
    /// The weight of slope (rise over run).
    pub slope_w: f64,
    /// The extra cost of a river cell.
    pub river_cost: f64,
    /// The weight of running along a main street: a step costs `street_w · |cos| / 2` more per
    /// end on a main street, with the angle between the step and the street, so the ring
    /// crosses a main street square to it.
    pub street_w: f64,
    /// The wall's thickness, m.
    pub thickness_m: f64,
    /// The wall's height, m.
    pub height_m: f64,
    /// The longest stretch of wall between two towers, m.
    pub tower_spacing_m: f64,
}

impl Default for WallParams {
    fn default() -> Self {
        Self {
            zone: "wall".to_owned(),
            step_cost: 1.0,
            high_ground_w: 1.0,
            slope_w: 10.0,
            river_cost: 50.0,
            street_w: 4.0,
            thickness_m: 2.5,
            height_m: 8.0,
            tower_spacing_m: 60.0,
        }
    }
}

/// Checks `params` of the stage `id`.
///
/// # Errors
/// [`ParamError`] naming the parameter that is wrong.
pub(super) fn validate(id: &str, params: &WallParams) -> Result<(), ParamError> {
    let check = Check::of(id);
    if params.zone.is_empty() {
        return Err(check.refuse("zone", "must name a zone"));
    }
    check.positive("step_cost", params.step_cost)?;
    for (name, w) in [
        ("high_ground_w", params.high_ground_w),
        ("slope_w", params.slope_w),
        ("river_cost", params.river_cost),
        ("street_w", params.street_w),
    ] {
        check.at_least(name, w, 0.0)?;
    }
    check.positive("thickness_m", params.thickness_m)?;
    check.positive("height_m", params.height_m)?;
    check.positive("tower_spacing_m", params.tower_spacing_m)
}
