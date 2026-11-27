//! The convex hull of lattice points.

use std::cmp::Ordering;

use super::lattice::{Point, Ring};
use super::predicates::orient;

/// The convex hull of `points` by Andrew's monotone chain: no collinear points, wound with
/// positive area in (x east, y south), starting at the lowest point by [`Point`] order.
///
/// Duplicates are dropped. Fewer than three distinct points, or all of them collinear, give the
/// distinct points (zero, one, or the two extremes).
///
/// Every decision is [`orient`], exact in `i128`.
///
/// The points must be lattice-validated (`|c| <= 2^30`, see [`super::lattice::snap`]); the
/// overflow bounds of [`super::min_box`] assume it.
#[must_use]
pub fn convex_hull(points: &[Point]) -> Ring {
    let mut pts = points.to_vec();
    pts.sort_unstable();
    pts.dedup();
    if pts.len() < 3 {
        return pts;
    }
    let mut hull: Ring = Vec::with_capacity(pts.len() + 1);
    for &p in &pts {
        push_turning_left(&mut hull, 2, p);
    }
    let lower_len = hull.len() + 1;
    for &p in pts.iter().rev().skip(1) {
        push_turning_left(&mut hull, lower_len, p);
    }
    hull.pop(); // the start point, pushed again by the upper chain
    hull
}

/// Pushes `p` after popping every point that does not make a strict left turn into it; the
/// chain keeps at least `keep` points.
fn push_turning_left(hull: &mut Ring, keep: usize, p: Point) {
    while hull.len() >= keep
        && orient(hull[hull.len() - 2], hull[hull.len() - 1], p) != Ordering::Greater
    {
        hull.pop();
    }
    hull.push(p);
}

#[cfg(test)]
mod tests;
