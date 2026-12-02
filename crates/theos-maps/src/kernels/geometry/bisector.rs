//! The cut along the inner bisector of a convex ring corner.

use std::cmp::Ordering;

use super::lattice::Point;
use super::predicates::orient;
use super::wide::{mul, nonneg};
use crate::kernels::num;

/// A corner is straight when `|cross| * 1000 <= |a| * |b|` (about 0.06 degrees).
const STRAIGHT_RATIO: i128 = 1000;

/// The cut line at the convex corner `ring[i]` along its inner bisector, as a lattice segment
/// from the corner reaching `reach` units into the polygon; `None` for a reflex corner, one
/// within about 0.06 degrees of 180 degrees (or of a spike), an index out of range, a ring of
/// fewer than three points, or `reach <= 0`.
///
/// The ring is wound with positive area in (x east, y south), so a corner is convex when the
/// turn from the previous point through the corner to the next is positive ([`orient`]). The
/// straightness test is exact (`i128` and 256-bit products, no floats). The direction is the
/// sum of the two unit edge directions; the lengths use `libm::sqrt` and the end point is
/// snapped once, which is the only float use.
///
/// `ring` must be lattice-validated (`|c| <= 2^30`, see [`super::lattice::snap`]). The end point
/// is not clamped: it may lie up to `reach` beyond that cap (and `i32` saturates beyond it).
#[must_use]
pub fn bisector_cut(ring: &[Point], i: usize, reach: i32) -> Option<(Point, Point)> {
    let n = ring.len();
    if n < 3 || i >= n || reach <= 0 {
        return None;
    }
    let (prev, corner, next) = (ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]);
    if orient(prev, corner, next) != Ordering::Greater || is_straight(prev, corner, next) {
        return None;
    }
    // Edge vectors pointing away from the corner; each component is below 2^32 in magnitude.
    let to_prev = away(corner, prev);
    let to_next = away(corner, next);
    let (len_prev, len_next) = (length(to_prev), length(to_next));
    let dir_x = num::to_f64_i64(to_prev.0) / len_prev + num::to_f64_i64(to_next.0) / len_next;
    let dir_y = num::to_f64_i64(to_prev.1) / len_prev + num::to_f64_i64(to_next.1) / len_next;
    let norm = libm::sqrt(dir_x * dir_x + dir_y * dir_y);
    if norm == 0.0 {
        return None;
    }
    let scale = f64::from(reach) / norm;
    let end = Point::new(
        num::to_i32(num::round_half_away(f64::from(corner.x) + dir_x * scale)),
        num::to_i32(num::round_half_away(f64::from(corner.y) + dir_y * scale)),
    );
    Some((corner, end))
}

fn away(from: Point, to: Point) -> (i64, i64) {
    (
        i64::from(to.x) - i64::from(from.x),
        i64::from(to.y) - i64::from(from.y),
    )
}

fn length(v: (i64, i64)) -> f64 {
    let (x, y) = (num::to_f64_i64(v.0), num::to_f64_i64(v.1));
    libm::sqrt(x * x + y * y)
}

/// `|cross| * 1000 <= |a| * |b|` for the edges `a` and `b` at `corner`, squared on both sides:
/// `(|cross| * 1000)^2 <= |a|^2 * |b|^2`. A cross product is below `2^65` and a squared length
/// below `2^65`, so the sides are compared as 256-bit products.
fn is_straight(prev: Point, corner: Point, next: Point) -> bool {
    let (a, b) = (away(corner, prev), away(corner, next));
    let (a, b) = (
        (i128::from(a.0), i128::from(a.1)),
        (i128::from(b.0), i128::from(b.1)),
    );
    let cross = nonneg((a.0 * b.1 - a.1 * b.0).abs()) * nonneg(STRAIGHT_RATIO);
    let (len_a, len_b) = (nonneg(a.0 * a.0 + a.1 * a.1), nonneg(b.0 * b.0 + b.1 * b.1));
    mul(cross, cross) <= mul(len_a, len_b)
}

#[cfg(test)]
mod tests;
