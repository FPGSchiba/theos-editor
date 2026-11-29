//! The interest of each cell for building (spec P29 §5.6, after Emilien 2012 with own weights).
//!
//! On land, `w_flat·flat + w_water·near_water + w_paths·near_paths + w_site·near_site`:
//! - `flat`: a bell on the slope (`kernels::diff::slope`), `(1 − (s / max_slope)²)²`, 0 from
//!   `max_slope` on;
//! - `near_water`, `near_paths`: `exp(−d / water_m)` and `exp(−d / paths_m)` with `d` the
//!   distance to the nearest water cell and to the nearest cell of an entry's least-cost path
//!   (`kernels::distance`); 0 everywhere when there is none;
//! - `near_site`: `exp(−d / (0.35·r_built))` with `d` the distance to the site point.
//!
//! Water cells are −1, so no centre and no street seed lies on water.

use super::SitePlanParams;
use crate::grid::Grid;
use crate::kernels::KernelError;
use crate::kernels::diff::slope;
use crate::kernels::distance::distance;
use crate::world::MapFrame;

/// The share of `r_built` within which the centre lies; also the decay length of `near_site`.
pub(super) const CENTRE_SHARE: f64 = 0.35;

/// What the interest is computed from.
pub(super) struct Ground<'a> {
    /// The frame.
    pub frame: &'a MapFrame,
    /// The height, m.
    pub height: &'a Grid<f64>,
    /// The water classes; above 0 is water.
    pub water: &'a Grid<u8>,
    /// The cells of the entries' least-cost paths.
    pub paths: &'a Grid<bool>,
    /// The site point `[x, y]`, m.
    pub site_m: [f64; 2],
    /// The built-up radius, m.
    pub r_built_m: f64,
}

/// `exp(−d / scale)` of the distance to the nearest `true` cell of `mask`; 0 everywhere when
/// there is none.
fn closeness(mask: &Grid<bool>, cell_m: f64, scale: f64) -> Result<Grid<f64>, KernelError> {
    if !mask.as_slice().iter().any(|&b| b) {
        return Ok(Grid::filled(mask.rows(), mask.cols(), 0.0));
    }
    let (d, _) = distance(mask, cell_m)?;
    Ok(d.map(|d| libm::exp(-d / scale)))
}

/// The interest of every cell; see the [module docs](self).
///
/// # Errors
/// The errors of the distance kernel.
pub(super) fn interest(
    params: &SitePlanParams,
    ground: &Ground<'_>,
) -> Result<Grid<f64>, KernelError> {
    let frame = ground.frame;
    let wet = ground.water.map(|w| w > 0);
    let near_water = closeness(&wet, frame.cell_m, params.water_m)?;
    let near_paths = closeness(ground.paths, frame.cell_m, params.paths_m)?;
    let slopes = slope(ground.height, frame.cell_m);
    let site_scale = CENTRE_SHARE * ground.r_built_m;
    let mut out = Grid::filled(frame.rows, frame.cols, 0.0);
    for (i, value) in out.as_mut_slice().iter_mut().enumerate() {
        if wet.as_slice()[i] {
            *value = -1.0;
            continue;
        }
        let s = slopes.as_slice()[i] / params.max_slope;
        let flat = if s < 1.0 {
            let bell = 1.0 - s * s;
            bell * bell
        } else {
            0.0
        };
        let [x, y] = frame.index_centre_m(i);
        let d_site = libm::hypot(x - ground.site_m[0], y - ground.site_m[1]);
        let near_site = libm::exp(-d_site / site_scale);
        *value = params.w_flat * flat
            + params.w_water * near_water.as_slice()[i]
            + params.w_paths * near_paths.as_slice()[i]
            + params.w_site * near_site;
    }
    Ok(out)
}
