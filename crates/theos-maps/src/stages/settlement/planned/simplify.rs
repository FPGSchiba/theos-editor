//! Douglas–Peucker simplification on the lattice (spec P29 §5.7, from the probe): a finished
//! line keeps its end points and every vertex needed so that no dropped vertex lies farther
//! than the tolerance from the kept polyline. Own code, as the comparisons are exact in `i128`
//! (no crate in the tree simplifies integer polylines; `geo` was ruled out in §4.3).
//!
//! A simplified line keeps its end points and the vertices the stage pins (bridge ends, joins),
//! but between them it may cut a corner by up to the tolerance, so at 0.5 m it may clip the
//! edge of a wall or water cell that the traced vertices kept clear of.

use std::cmp::Ordering;

use crate::kernels::geometry::lattice::{Point, snap};

use super::reach::{cmp_dist, segment_dist2_floor};

/// `line` simplified by Douglas–Peucker at `tol_m` metres (snapped to the lattice): the end
/// points stay; where several vertices lie equally far, the first is kept. Repeats in a row
/// are dropped first.
#[must_use]
pub fn douglas_peucker(line: &[Point], tol_m: f64) -> Vec<Point> {
    let mut pts = line.to_vec();
    pts.dedup();
    if pts.len() <= 2 {
        return pts;
    }
    let tol = i128::from(snap(tol_m).unwrap_or(0).max(0));
    let mut keep = vec![false; pts.len()];
    keep[0] = true;
    keep[pts.len() - 1] = true;
    let mut stack = vec![(0, pts.len() - 1)];
    while let Some((lo, hi)) = stack.pop() {
        if hi <= lo + 1 {
            continue;
        }
        // The vertex farthest from the chord, found by exact comparisons.
        let mut far: Option<usize> = None;
        for k in lo + 1..hi {
            if cmp_dist(pts[k], pts[lo], pts[hi], tol) == Ordering::Greater
                && far.is_none_or(|f| further(pts[k], pts[f], pts[lo], pts[hi]))
            {
                far = Some(k);
            }
        }
        if let Some(k) = far {
            keep[k] = true;
            stack.push((lo, k));
            stack.push((k, hi));
        }
    }
    pts.into_iter()
        .zip(keep)
        .filter_map(|(p, k)| k.then_some(p))
        .collect()
}

/// Whether `p` lies farther than `q` from the segment `a`-`b` (squared distances in whole
/// square units: the perpendicular case rounds down, which only orders vertices whose distances
/// differ by less than a square unit; either choice keeps the tolerance).
fn further(p: Point, q: Point, a: Point, b: Point) -> bool {
    segment_dist2_floor(p, a, b) > segment_dist2_floor(q, a, b)
}
