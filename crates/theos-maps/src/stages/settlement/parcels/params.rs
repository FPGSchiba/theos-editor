//! The parameters of `parcels` and their checks.

use serde::{Deserialize, Serialize};

use crate::stage::{Check, ParamError};

/// The plot sizes of one street style (spec §5.10).
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct StyleParams {
    /// The narrowest and the widest frontage, m.
    pub frontage_m: [f64; 2],
    /// The shallowest and the deepest street-front strip, m; each block draws its depth.
    pub depth_m: [f64; 2],
}

impl StyleParams {
    /// The narrow, deep burgage plots of the organic style.
    #[must_use]
    pub fn organic() -> Self {
        Self {
            frontage_m: [5.0, 9.0],
            depth_m: [25.0, 45.0],
        }
    }

    /// The wider, shallower plots of the planned style.
    #[must_use]
    pub fn planned() -> Self {
        Self {
            frontage_m: [10.0, 18.0],
            depth_m: [15.0, 25.0],
        }
    }

    /// The largest plot of the style, m²: the widest frontage by the deepest strip.
    #[must_use]
    pub fn max_area_m2(&self) -> f64 {
        self.frontage_m[1] * self.depth_m[1]
    }
}

/// The parameters of `parcels`.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct ParcelsParams {
    /// The zones (names of `zones`) whose blocks take the planned plots; every other block
    /// takes the organic plots.
    pub planned_zones: Vec<String>,
    /// The plots of the organic style.
    pub organic: StyleParams,
    /// The plots of the planned style.
    pub planned: StyleParams,
    /// The share of the short side by which a cut of the inner rest may leave the middle.
    pub irregularity: f64,
    /// A parcel below this area joins a neighbour, and the inner rest is not cut below it, m².
    pub min_area_m2: f64,
}

impl Default for ParcelsParams {
    fn default() -> Self {
        Self {
            planned_zones: Vec::new(),
            organic: StyleParams::organic(),
            planned: StyleParams::planned(),
            irregularity: 0.15,
            min_area_m2: 30.0,
        }
    }
}

/// Checks the style `name`.
fn check_style(check: Check<'_>, name: &str, style: &StyleParams) -> Result<(), ParamError> {
    for (field, [lo, hi]) in [("frontage_m", style.frontage_m), ("depth_m", style.depth_m)] {
        check.positive(&format!("{name}.{field}[0]"), lo)?;
        check.at_least(&format!("{name}.{field}[1]"), hi, lo)?;
    }
    Ok(())
}

/// Checks `params` of the stage `id`.
///
/// # Errors
/// [`ParamError`] naming the parameter that is wrong.
pub(super) fn validate(id: &str, params: &ParcelsParams) -> Result<(), ParamError> {
    let check = Check::of(id);
    if params.planned_zones.iter().any(String::is_empty) {
        return Err(check.refuse("planned_zones", "must name zones"));
    }
    check_style(check, "organic", &params.organic)?;
    check_style(check, "planned", &params.planned)?;
    check.in_closed("irregularity", params.irregularity, 0.0, 0.5)?;
    check.at_least("min_area_m2", params.min_area_m2, 0.0)
}
