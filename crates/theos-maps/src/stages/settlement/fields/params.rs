//! The parameters of `fields` and their checks.

use serde::{Deserialize, Serialize};

use crate::stage::{Check, ParamError};

/// The parameters of `fields`; the defaults are 0.3.0's.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct FieldsParams {
    /// The edge of the area one Voronoi seed stands for, m.
    pub parcel_m: f64,
    /// How far from the nearest building a field can lie, m.
    pub reach_m: f64,
    /// Ground at least this steep (rise over run) carries no field.
    pub max_slope: f64,
    /// A seed on ground steeper than this is an orchard.
    pub orchard_slope: f64,
    /// A seed closer to a building than this is pasture, m.
    pub pasture_m: f64,
    /// The share of seeds that become orchards whatever the ground.
    pub orchard_share: f64,
    /// The margin kept free around buildings and streets, m.
    pub margin_m: f64,
}

impl Default for FieldsParams {
    fn default() -> Self {
        Self {
            parcel_m: 55.0,
            reach_m: 700.0,
            max_slope: 0.3,
            orchard_slope: 0.15,
            pasture_m: 60.0,
            orchard_share: 0.15,
            margin_m: 6.0,
        }
    }
}

/// Checks `params` of the stage `id`.
///
/// # Errors
/// [`ParamError`] naming the parameter that is wrong.
pub(super) fn validate(id: &str, params: &FieldsParams) -> Result<(), ParamError> {
    let check = Check::of(id);
    // Below 5 m a seed per parcel would number millions on a map of a few km.
    check.at_least("parcel_m", params.parcel_m, 5.0)?;
    check.positive("reach_m", params.reach_m)?;
    check.positive("max_slope", params.max_slope)?;
    check.positive("orchard_slope", params.orchard_slope)?;
    check.at_least("pasture_m", params.pasture_m, 0.0)?;
    check.in_closed("orchard_share", params.orchard_share, 0.0, 1.0)?;
    check.at_least("margin_m", params.margin_m, 0.0)
}
