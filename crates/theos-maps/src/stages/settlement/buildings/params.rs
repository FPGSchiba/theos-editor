//! The parameters of `buildings` and their checks.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::stage::{Check, ParamError};

/// Every landmark type of spec §5.11, in the table's order.
pub const LANDMARK_TYPES: [&str; 12] = [
    "market",
    "well",
    "shrine",
    "temple",
    "keep",
    "inn",
    "smithy",
    "guardhouse",
    "granary",
    "archive",
    "mill",
    "harbour",
];

/// One landmark of the recipe's list.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct LandmarkSpec {
    /// The landmark's type, one of [`LANDMARK_TYPES`].
    #[serde(rename = "type")]
    pub ty: String,
    /// Whether a run without it fails a constraint (counted by `settlement_metrics`).
    #[serde(default)]
    pub required: bool,
}

/// The parameters of `buildings`.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct BuildingsParams {
    /// How deep a footprint grows into its parcel from the frontage, m.
    pub building_depth_m: f64,
    /// A footprint side within this distance of the parcel's side snaps to it, m.
    pub snap_m: f64,
    /// The gap a footprint keeps from its parcel's edges, m: it keeps footprints off the street
    /// cells and off each other's cells on the raster.
    pub setback_m: f64,
    /// A footprint smaller than this is dropped, m².
    pub min_footprint_m2: f64,
    /// A footprint whose mean slope exceeds this is dropped.
    pub max_slope: f64,
    /// The most storeys a building has.
    pub storeys_max: u32,
    /// The height of a storey, m.
    pub storey_m: f64,
    /// The roof allowance on top of the storeys, m.
    pub roof_m: f64,
    /// The landmarks, placed in this order.
    pub landmarks: Vec<LandmarkSpec>,
    /// The smallest plot of each landmark type, m²; a type not listed needs no merge.
    pub landmark_area_m2: BTreeMap<String, f64>,
    /// The least river discharge at which a mill stands, m³/s.
    pub mill_q: f64,
}

impl Default for BuildingsParams {
    fn default() -> Self {
        let areas = [
            ("shrine", 250.0),
            ("temple", 600.0),
            ("keep", 900.0),
            ("inn", 300.0),
            ("smithy", 200.0),
            ("guardhouse", 200.0),
            ("granary", 300.0),
            ("archive", 300.0),
            ("mill", 250.0),
            ("harbour", 400.0),
        ];
        Self {
            building_depth_m: 12.0,
            snap_m: 1.5,
            setback_m: 0.25,
            min_footprint_m2: 12.0,
            max_slope: 0.3,
            storeys_max: 4,
            storey_m: 3.0,
            roof_m: 2.5,
            landmarks: Vec::new(),
            landmark_area_m2: areas
                .into_iter()
                .map(|(ty, m2)| (ty.to_owned(), m2))
                .collect(),
            mill_q: 1.0,
        }
    }
}

impl BuildingsParams {
    /// The smallest plot of the landmark type `ty`, m² (0 for a type not listed).
    #[must_use]
    pub fn area_of(&self, ty: &str) -> f64 {
        self.landmark_area_m2.get(ty).copied().unwrap_or(0.0)
    }
}

/// Whether `ty` is a landmark type.
fn is_type(ty: &str) -> bool {
    LANDMARK_TYPES.contains(&ty)
}

/// Checks `params` of the stage `id`.
///
/// # Errors
/// [`ParamError`] naming the parameter that is wrong.
pub(super) fn validate(id: &str, params: &BuildingsParams) -> Result<(), ParamError> {
    let check = Check::of(id);
    check.positive("building_depth_m", params.building_depth_m)?;
    check.at_least("snap_m", params.snap_m, 0.0)?;
    check.at_least("setback_m", params.setback_m, 0.0)?;
    check.at_least("min_footprint_m2", params.min_footprint_m2, 0.0)?;
    check.positive("max_slope", params.max_slope)?;
    check.count_at_least("storeys_max", params.storeys_max, 1)?;
    check.positive("storey_m", params.storey_m)?;
    check.at_least("roof_m", params.roof_m, 0.0)?;
    check.at_least("mill_q", params.mill_q, 0.0)?;
    for (k, spec) in params.landmarks.iter().enumerate() {
        if !is_type(&spec.ty) {
            return Err(check.refuse(
                &format!("landmarks[{k}].type"),
                format!("`{}` is not a landmark type", spec.ty),
            ));
        }
        if params.landmarks[..k].iter().any(|s| s.ty == spec.ty) {
            return Err(check.refuse(
                &format!("landmarks[{k}].type"),
                format!("`{}` is listed twice", spec.ty),
            ));
        }
    }
    check.known_keys("landmark_area_m2", params.landmark_area_m2.keys(), is_type)?;
    for (ty, &m2) in &params.landmark_area_m2 {
        check.at_least(&format!("landmark_area_m2.{ty}"), m2, 0.0)?;
    }
    Ok(())
}
