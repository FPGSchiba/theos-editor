//! The parameters of `main_streets` and their checks.

use serde::{Deserialize, Serialize};

use crate::stage::{Check, ParamError};
use crate::stages::settlement::route::{self, BRIDGE_MAX_M};
use crate::stages::terrain::roads::{RoadClass, RoadsParams};

/// The width of a main street by the class of the parent road it continues (P08's classes). A
/// class a recipe's table leaves out keeps its default.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct StreetWidths {
    /// After a main road, m.
    pub main: f64,
    /// After a road, m.
    pub road: f64,
    /// After a track, m.
    pub track: f64,
    /// After a trail, m.
    pub trail: f64,
}

impl Default for StreetWidths {
    fn default() -> Self {
        Self {
            main: 8.0,
            road: 7.0,
            track: 6.0,
            trail: 5.0,
        }
    }
}

impl StreetWidths {
    /// The width after a road of `class`.
    #[must_use]
    pub fn of(&self, class: RoadClass) -> f64 {
        match class {
            RoadClass::Main => self.main,
            RoadClass::Road => self.road,
            RoadClass::Track => self.track,
            RoadClass::Trail => self.trail,
        }
    }
}

/// The parameters of `main_streets`.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct MainStreetsParams {
    /// P08's road costs (`roads`' parameters and defaults); `bridge_max_m` sets the span.
    pub route: RoadsParams,
    /// The longest bridge, m.
    pub bridge_max_m: f64,
    /// The street's width by the entry's road class.
    pub width_m: StreetWidths,
}

impl Default for MainStreetsParams {
    fn default() -> Self {
        Self {
            route: RoadsParams::default(),
            bridge_max_m: BRIDGE_MAX_M,
            width_m: StreetWidths::default(),
        }
    }
}

/// Checks `params` of the stage `id`.
///
/// # Errors
/// [`ParamError`] naming the parameter that is wrong.
pub(super) fn validate(id: &str, params: &MainStreetsParams) -> Result<(), ParamError> {
    let check = Check::of(id);
    for class in RoadClass::ALL {
        check.positive(
            &format!("width_m.{}", class.name()),
            params.width_m.of(class),
        )?;
    }
    route::check(id, &params.route, params.bridge_max_m)
}
