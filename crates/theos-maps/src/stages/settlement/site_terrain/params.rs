//! The parameters of `site_terrain` and their checks.

use serde::{Deserialize, Serialize};

use crate::stage::{Check, ParamError};
use crate::stages::settlement::class::CLASSES;

/// The river of a standalone settlement map.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct RiverParams {
    /// The centre line as frame fractions `[fx, fy]`, x east and y south, each in 0 to 1.
    pub path: Vec<[f64; 2]>,
    /// The width along the whole river, m.
    pub width_m: f64,
    /// The discharge along the whole river, m³/s.
    pub discharge_m3s: f64,
}

/// One entry: a point on the frame's edge and the class of the road that comes in there.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct EntryParams {
    /// Where, as frame fractions `[fx, fy]`; on the edge, so one of them is 0 or 1.
    pub at: [f64; 2],
    /// The road class.
    pub class: String,
}

/// The parameters of `site_terrain`.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct SiteTerrainParams {
    /// The settlement class, one of the class table's four; the frame rule reads it too (L8).
    pub class: Option<String>,
    /// The settlement's name; a generated one, not canon, when absent.
    pub name: Option<String>,
    /// Its population, when known.
    pub population: Option<i64>,
    /// The slope of the ground `[dx, dy]` in m per m, x east and y south; the plane is 0 m at the
    /// north-west corner.
    pub tilt: [f64; 2],
    /// The deviation of the fine relief, m.
    pub relief_m: f64,
    /// The shortest wavelength of the relief, m.
    pub relief_length_m: f64,
    /// The spectral exponent of the relief.
    pub beta: f64,
    /// The discharge above which the river is a river and not a stream, m³/s (P4).
    pub big_river_q: f64,
    /// The river, when there is one.
    pub river: Option<RiverParams>,
    /// The entries, at least one.
    pub entries: Vec<EntryParams>,
}

impl Default for SiteTerrainParams {
    fn default() -> Self {
        Self {
            class: None,
            name: None,
            population: None,
            tilt: [0.0, 0.0],
            relief_m: 1.2,
            relief_length_m: 24.0,
            beta: 2.5,
            big_river_q: 2.0,
            river: None,
            entries: Vec::new(),
        }
    }
}

/// Whether a fraction is exactly `v`.
fn is(f: f64, v: f64) -> bool {
    f.total_cmp(&v).is_eq()
}

/// Checks `params` of the stage `id`.
///
/// # Errors
/// [`ParamError`] naming the parameter that is wrong.
pub(super) fn validate(id: &str, params: &SiteTerrainParams) -> Result<(), ParamError> {
    let check = Check::of(id);
    let class = params
        .class
        .as_deref()
        .ok_or_else(|| check.refuse("class", "is required"))?;
    if !CLASSES.iter().any(|(name, _)| *name == class) {
        let names: Vec<&str> = CLASSES.iter().map(|(n, _)| *n).collect();
        return Err(check.refuse(
            "class",
            format!(
                "`{class}` is no settlement class (known: {})",
                names.join(", ")
            ),
        ));
    }
    if params.name.as_deref().is_some_and(str::is_empty) {
        return Err(check.refuse("name", "must not be empty"));
    }
    if params.population.is_some_and(|p| p < 0) {
        return Err(check.refuse("population", "must not be negative"));
    }
    check.finite("tilt[0]", params.tilt[0])?;
    check.finite("tilt[1]", params.tilt[1])?;
    check.at_least("relief_m", params.relief_m, 0.0)?;
    check.positive("relief_length_m", params.relief_length_m)?;
    check.at_least("beta", params.beta, 0.0)?;
    check.at_least("big_river_q", params.big_river_q, 0.0)?;
    if let Some(river) = &params.river {
        if river.path.len() < 2 {
            return Err(check.refuse("river.path", "needs at least two points"));
        }
        for (i, p) in river.path.iter().enumerate() {
            for f in p {
                check.in_closed(&format!("river.path[{i}]"), *f, 0.0, 1.0)?;
            }
        }
        check.positive("river.width_m", river.width_m)?;
        check.at_least("river.discharge_m3s", river.discharge_m3s, 0.0)?;
    }
    if params.entries.is_empty() {
        return Err(check.refuse("entries", "needs at least one entry"));
    }
    for (i, entry) in params.entries.iter().enumerate() {
        let name = format!("entries[{i}]");
        for f in entry.at {
            check.in_closed(&name, f, 0.0, 1.0)?;
        }
        let on_edge = entry.at.iter().any(|f| is(*f, 0.0) || is(*f, 1.0));
        if !on_edge {
            return Err(check.refuse(&name, "must lie on the frame edge (a fraction of 0 or 1)"));
        }
        if entry.class.is_empty() {
            return Err(check.refuse(&name, "needs a road class"));
        }
    }
    Ok(())
}
