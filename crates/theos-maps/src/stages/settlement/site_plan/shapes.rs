//! The centre, the square and the zones of `site_plan` (spec P29 §5.6).

use std::f64::consts::TAU;

use super::ZoneParams;
use crate::grid::Grid;
use crate::kernels::geometry::lattice::{LatticeError, Point, Polygon, snap, to_m};
use crate::kernels::num::to_f64;
use crate::stages::settlement::values::{Zone, ZoneSpec};
use crate::world::MapFrame;

/// The vertices of the square's outline.
const SQUARE_VERTICES: usize = 32;

/// The cell of the highest `interest` among the `reached` land cells whose centre lies within
/// `radius_m` of `site_m`; ties to the lower index (lattice order). `None` when there is none.
pub(super) fn centre_cell(
    frame: &MapFrame,
    interest: &Grid<f64>,
    reached: &Grid<bool>,
    site_m: [f64; 2],
    radius_m: f64,
) -> Option<usize> {
    let mut best: Option<(f64, usize)> = None;
    for (i, &value) in interest.as_slice().iter().enumerate() {
        if !reached.as_slice()[i] || value < 0.0 {
            continue;
        }
        let [x, y] = frame.index_centre_m(i);
        if libm::hypot(x - site_m[0], y - site_m[1]) > radius_m {
            continue;
        }
        if best.is_none_or(|(b, _)| value.total_cmp(&b).is_gt()) {
            best = Some((value, i));
        }
    }
    best.map(|(_, i)| i)
}

/// The square: a regular polygon of [`SQUARE_VERTICES`] corners on the circle of `radius_m`
/// around `at`, wound counter-clockwise in (x east, y south) so its area is positive.
///
/// # Errors
/// [`LatticeError`] for a corner beyond the lattice.
pub(super) fn square(at: Point, radius_m: f64) -> Result<Polygon, LatticeError> {
    let (cx, cy) = (to_m(at.x), to_m(at.y));
    let mut outer = Vec::with_capacity(SQUARE_VERTICES);
    for k in 0..SQUARE_VERTICES {
        let angle = TAU * to_f64(k) / to_f64(SQUARE_VERTICES);
        let p = Point::new(
            snap(cx + radius_m * libm::cos(angle))?,
            snap(cy + radius_m * libm::sin(angle))?,
        );
        if outer.last() != Some(&p) {
            outer.push(p);
        }
    }
    Ok(Polygon {
        outer,
        holes: Vec::new(),
    })
}

/// The zones of `specs` around the centre, each from the previous one's outer edge; `Err` with
/// the name of the first zone whose outer edge does not lie beyond its inner one.
pub(super) fn zones(specs: &[ZoneParams], r_built_m: f64) -> Result<Vec<Zone>, String> {
    let mut inner_m = 0.0;
    let mut out = Vec::with_capacity(specs.len());
    for spec in specs {
        let outer_m = spec.outer.and_then(|o| o.spec()).map(|o| match o {
            ZoneSpec::Metres(m) => m,
            ZoneSpec::Share(s) => s * r_built_m,
        });
        if let Some(outer) = outer_m
            && outer <= inner_m
        {
            return Err(spec.name.clone());
        }
        out.push(Zone {
            name: spec.name.clone(),
            inner_m,
            outer_m,
        });
        inner_m = outer_m.unwrap_or(inner_m);
    }
    Ok(out)
}
