//! The lakes of the window: the parent's lake cells outlined by marching squares, smoothed
//! without any randomness and filled again (spec P29 §5.5, ruling 6).

use crate::grid::Grid;
use crate::kernels::contour::rings;
use crate::kernels::num::{to_f64, to_index};

/// The water class of a lake, in the parent's `water` layer and in the child's.
pub(in crate::stages::settlement) const LAKE: u8 = 3;

/// Most Chaikin passes: every pass doubles the points of a ring.
const MAX_PASSES: usize = 4;

/// Marks the lake cells of `parent_water` (class 3, nearest-resampled into the child frame)
/// in `water`. The outline of each lake region is smoothed by one Chaikin pass per `cell_m` of
/// `smooth_m` (at most four), then every cell whose centre lies inside an odd number of
/// outlines is a lake cell, so an island stays dry. Nothing here draws from a random stream:
/// the shore is a function of the parent alone.
pub(super) fn mark(parent_water: &Grid<f64>, smooth_m: f64, cell_m: f64, water: &mut Grid<u8>) {
    let lake = parent_water.map(|v| v > 2.5 && v < 3.5);
    let passes = to_index(smooth_m / cell_m + 0.5, MAX_PASSES + 1);
    let outlines: Vec<Vec<[f64; 2]>> = rings(&lake, cell_m)
        .into_iter()
        .map(|mut ring| {
            ring.pop(); // contour rings repeat their first point
            (0..passes).fold(ring, |ring, _| chaikin(&ring))
        })
        .collect();
    fill(&outlines, cell_m, water);
}

/// One pass of Chaikin's corner cutting of a closed ring: each edge gives the points at its
/// quarter and three quarters.
fn chaikin(ring: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let n = ring.len();
    let mut out = Vec::with_capacity(2 * n);
    for (i, p) in ring.iter().enumerate() {
        let q = ring[(i + 1) % n];
        out.push([0.75 * p[0] + 0.25 * q[0], 0.75 * p[1] + 0.25 * q[1]]);
        out.push([0.25 * p[0] + 0.75 * q[0], 0.25 * p[1] + 0.75 * q[1]]);
    }
    out
}

/// Sets the cells of `water` whose centres lie inside an odd number of `rings` to [`LAKE`],
/// by even-odd scanlines through the cell centres.
fn fill(rings: &[Vec<[f64; 2]>], cell_m: f64, water: &mut Grid<u8>) {
    for r in 0..water.rows() {
        let y = (to_f64(r) + 0.5) * cell_m;
        let mut crossings: Vec<f64> = Vec::new();
        for ring in rings {
            for (i, p) in ring.iter().enumerate() {
                let q = ring[(i + 1) % ring.len()];
                if (p[1] <= y) != (q[1] <= y) {
                    crossings.push(p[0] + (y - p[1]) / (q[1] - p[1]) * (q[0] - p[0]));
                }
            }
        }
        crossings.sort_by(f64::total_cmp);
        let mut passed = 0;
        for c in 0..water.cols() {
            let x = (to_f64(c) + 0.5) * cell_m;
            while passed < crossings.len() && crossings[passed] <= x {
                passed += 1;
            }
            if passed % 2 == 1 {
                water.set(r, c, LAKE);
            }
        }
    }
}
