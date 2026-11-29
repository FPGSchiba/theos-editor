//! The parameters of `site_plan` and their checks.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::stage::{Check, ParamError};
use crate::stages::settlement::route::{self, BRIDGE_MAX_M};
use crate::stages::settlement::values::ZoneSpec;
use crate::stages::terrain::roads::RoadsParams;

/// How far a zone reaches: exactly one of `metres` and `share` (a table rather than an enum, so
/// an unknown key reads as every other unknown parameter).
#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct ZoneReach {
    /// A radius in metres.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metres: Option<f64>,
    /// A share of the built-up radius.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub share: Option<f64>,
}

impl ZoneReach {
    /// The reach as a [`ZoneSpec`]; `None` unless exactly one of the two is set.
    #[must_use]
    pub fn spec(&self) -> Option<ZoneSpec> {
        match (self.metres, self.share) {
            (Some(m), None) => Some(ZoneSpec::Metres(m)),
            (None, Some(s)) => Some(ZoneSpec::Share(s)),
            _ => None,
        }
    }
}

/// One zone as the recipe names it: a ring from the previous zone's outer edge (the centre for
/// the first) out to `outer`.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct ZoneParams {
    /// The zone's name.
    pub name: String,
    /// The outer edge, in metres or as a share of `r_built`; absent for the last zone, which
    /// reaches the frame's edge.
    pub outer: Option<ZoneReach>,
}

/// The parameters of `site_plan`.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct SitePlanParams {
    /// The steepest slope (rise over run) that counts as flat at all: the flatness bell is 0
    /// from here on.
    pub max_slope: f64,
    /// The weight of flatness in the interest.
    pub w_flat: f64,
    /// The weight of closeness to water.
    pub w_water: f64,
    /// The weight of closeness to the entries' least-cost paths.
    pub w_paths: f64,
    /// The weight of closeness to the site point.
    pub w_site: f64,
    /// The distance over which closeness to water falls to 1/e, m.
    pub water_m: f64,
    /// The distance over which closeness to the entries' paths falls to 1/e, m.
    pub paths_m: f64,
    /// The radius of the square around the centre, m (0.3.0: 14 for a town, 24 for a city).
    pub square_radius_m: f64,
    /// The zones, innermost first.
    pub zones: Vec<ZoneParams>,
    /// P08's road costs for the paths from the entries (as `main_streets`).
    pub route: RoadsParams,
    /// The longest bridge on those paths, m (as `main_streets`).
    pub bridge_max_m: f64,
}

impl Default for SitePlanParams {
    fn default() -> Self {
        Self {
            max_slope: 0.3,
            w_flat: 1.0,
            w_water: 0.3,
            w_paths: 0.5,
            w_site: 1.0,
            water_m: 100.0,
            paths_m: 40.0,
            square_radius_m: 14.0,
            zones: vec![
                ZoneParams {
                    name: "core".to_owned(),
                    outer: Some(ZoneReach {
                        metres: None,
                        share: Some(0.5),
                    }),
                },
                ZoneParams {
                    name: "outer".to_owned(),
                    outer: Some(ZoneReach {
                        metres: None,
                        share: Some(1.0),
                    }),
                },
            ],
            route: RoadsParams::default(),
            bridge_max_m: BRIDGE_MAX_M,
        }
    }
}

/// Checks `params` of the stage `id`.
///
/// # Errors
/// [`ParamError`] naming the parameter that is wrong.
pub(super) fn validate(id: &str, params: &SitePlanParams) -> Result<(), ParamError> {
    let check = Check::of(id);
    check.positive("max_slope", params.max_slope)?;
    for (name, w) in [
        ("w_flat", params.w_flat),
        ("w_water", params.w_water),
        ("w_paths", params.w_paths),
        ("w_site", params.w_site),
    ] {
        check.at_least(name, w, 0.0)?;
    }
    check.positive("water_m", params.water_m)?;
    check.positive("paths_m", params.paths_m)?;
    check.positive("square_radius_m", params.square_radius_m)?;
    let mut names = BTreeSet::new();
    let last = params.zones.len().saturating_sub(1);
    for (i, zone) in params.zones.iter().enumerate() {
        let path = format!("zones[{i}]");
        if zone.name.is_empty() {
            return Err(check.refuse(&path, "needs a name"));
        }
        if !names.insert(zone.name.as_str()) {
            return Err(check.refuse(&path, format!("repeats the zone `{}`", zone.name)));
        }
        match zone.outer {
            Some(reach) => match reach.spec() {
                Some(ZoneSpec::Metres(m) | ZoneSpec::Share(m)) => {
                    check.positive(&format!("{path}.outer"), m)?;
                }
                None => {
                    return Err(check.refuse(
                        &format!("{path}.outer"),
                        "needs exactly one of `metres` and `share`",
                    ));
                }
            },
            None if i != last => {
                return Err(check.refuse(&path, "needs `outer`: only the last zone has none"));
            }
            None => {}
        }
    }
    route::check(id, &params.route, params.bridge_max_m)
}
