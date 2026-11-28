//! Exact distance comparisons between a lattice point and a lattice segment, shared by the
//! simplification and the separation rule of `planned_streets`.

use std::cmp::Ordering;

use crate::kernels::geometry::lattice::Point;

/// How the distance of `p` from the segment `a`-`b` compares with `radius` units, exactly, squared
/// in `i128`: lattice differences stay below `2^31`, a cross product below `2^63`, its square
/// below `2^127`, and `radius` is a length within a window.
pub(super) fn cmp_dist(p: Point, a: Point, b: Point, radius: i128) -> Ordering {
    let d = |u: i32, v: i32| i128::from(u) - i128::from(v);
    let (dx, dy) = (d(b.x, a.x), d(b.y, a.y));
    let (px, py) = (d(p.x, a.x), d(p.y, a.y));
    let len2 = dx * dx + dy * dy;
    let r2 = radius * radius;
    let dot = px * dx + py * dy;
    if len2 == 0 || dot <= 0 {
        return (px * px + py * py).cmp(&r2);
    }
    if dot >= len2 {
        let (qx, qy) = (d(p.x, b.x), d(p.y, b.y));
        return (qx * qx + qy * qy).cmp(&r2);
    }
    let cross = px * dy - py * dx;
    (cross * cross).cmp(&(r2 * len2))
}

/// The squared distance of `p` from the segment `a`-`b`, square units, rounded down (for
/// ordering only).
pub(super) fn segment_dist2_floor(p: Point, a: Point, b: Point) -> i128 {
    let d = |u: i32, v: i32| i128::from(u) - i128::from(v);
    let (dx, dy) = (d(b.x, a.x), d(b.y, a.y));
    let (px, py) = (d(p.x, a.x), d(p.y, a.y));
    let len2 = dx * dx + dy * dy;
    let dot = px * dx + py * dy;
    if len2 == 0 || dot <= 0 {
        px * px + py * py
    } else if dot >= len2 {
        let (qx, qy) = (d(p.x, b.x), d(p.y, b.y));
        qx * qx + qy * qy
    } else {
        let cross = px * dy - py * dx;
        cross * cross / len2
    }
}
