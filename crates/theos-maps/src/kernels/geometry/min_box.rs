//! The minimum-area oriented box of a ring, by rotating calipers on the convex hull.
//!
//! One side of a minimum-area box lies on a hull edge, so each hull edge `d` is tried as the
//! base. With `a` the edge's start, `u(p) = d . (p - a)` and `v(p) = d x (p - a)` are the
//! unnormalised coordinates along and across the edge; the box spans `[u_lo, u_hi] x [0, v_hi]`
//! and has area `U * V / |d|^2` with `U = u_hi - u_lo`, `V = v_hi`.
//!
//! Overflow bounds (rule P2, all arithmetic exact): points come from the lattice, whose cap is
//! `|c| <= 2^30` ([`super::lattice::snap`]), so a difference of two points is at most `2^31` per
//! axis. Then `|d|^2 <= 2^63`, `|u|, |v| <= 2 * 2^31 * 2^31 = 2^63` and `U, V <= 2^63`, so
//! `U * V <= 2^126` fits `u128` (and every `i128` intermediate fits). Areas are compared as
//! fractions `U * V / |d|^2` by cross-multiplying in 256 bits (`wide`), which cannot
//! overflow. No floats.

use super::hull::convex_hull;
use super::lattice::Point;
use super::predicates::PointQ;
use super::wide::{mul, nonneg};

/// An oriented rectangle around a ring.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrientedBox {
    /// The corners, wound with positive area in (x east, y south), in lowest terms. The
    /// corners of a degenerate (collinear or tiny) input repeat its points.
    pub corners: [PointQ; 4],
    /// An integer vector along the long side (not normalised; the sign is arbitrary).
    pub long_axis: (i64, i64),
    /// Twice the box area in square lattice units, rounded down.
    pub twice_area: i128,
}

/// A candidate box on one hull edge, in the unnormalised frame of that edge.
#[derive(Clone, Copy)]
struct Candidate {
    start: Point,
    d: (i64, i64),
    u_lo: i128,
    u_hi: i128,
    v_hi: i128,
}

impl Candidate {
    fn len_sq(&self) -> u128 {
        let (dx, dy) = (i128::from(self.d.0), i128::from(self.d.1));
        nonneg(dx * dx + dy * dy)
    }

    fn area_numerator(&self) -> u128 {
        nonneg(self.u_hi - self.u_lo) * nonneg(self.v_hi)
    }

    /// Whether this box has strictly less area than `other`.
    fn smaller_than(&self, other: &Self) -> bool {
        mul(self.area_numerator(), other.len_sq()) < mul(other.area_numerator(), self.len_sq())
    }
}

fn dot(d: (i64, i64), a: Point, b: Point) -> i128 {
    i128::from(d.0) * (i128::from(b.x) - i128::from(a.x))
        + i128::from(d.1) * (i128::from(b.y) - i128::from(a.y))
}

fn cross(d: (i64, i64), a: Point, b: Point) -> i128 {
    i128::from(d.0) * (i128::from(b.y) - i128::from(a.y))
        - i128::from(d.1) * (i128::from(b.x) - i128::from(a.x))
}

/// The minimum-area oriented box of `ring`'s convex hull; the first hull edge wins a tie.
///
/// A hull with fewer than three points gives a flat box of zero area.
///
/// `ring` must be lattice-validated (`|c| <= 2^30`, see [`super::lattice::snap`]): the overflow
/// bounds in the module docs assume it. `twice_area` is floored, so decisions where a difference
/// below one square unit matters must use `corners`, not that field.
#[must_use]
pub fn min_area_box(ring: &[Point]) -> OrientedBox {
    let hull = convex_hull(ring);
    let n = hull.len();
    if n < 3 {
        return flat_box(&hull);
    }
    let at = |i: usize| hull[i % n];
    // Unwrapped indices of the three calipers: farthest along the edge, farthest across it,
    // farthest against it. Each only moves forward as the edge direction turns left.
    let (mut right, mut top, mut left) = (1_usize, 1_usize, 1_usize);
    let mut best: Option<Candidate> = None;
    for i in 0..n {
        let (a, b) = (at(i), at(i + 1));
        let d = (
            i64::from(b.x) - i64::from(a.x),
            i64::from(b.y) - i64::from(a.y),
        );
        right = right.max(i + 1);
        while right < i + n && dot(d, at(right), at(right + 1)) > 0 {
            right += 1;
        }
        top = top.max(right);
        while top < i + n && cross(d, at(top), at(top + 1)) > 0 {
            top += 1;
        }
        left = left.max(top);
        while left < i + n && dot(d, at(left), at(left + 1)) < 0 {
            left += 1;
        }
        let candidate = Candidate {
            start: a,
            d,
            u_lo: dot(d, a, at(left)),
            u_hi: dot(d, a, at(right)),
            v_hi: cross(d, a, at(top)),
        };
        if best.as_ref().is_none_or(|b| candidate.smaller_than(b)) {
            best = Some(candidate);
        }
    }
    best.map_or_else(|| flat_box(&hull), |c| build(&c))
}

fn build(c: &Candidate) -> OrientedBox {
    let (dx, dy) = (i128::from(c.d.0), i128::from(c.d.1));
    let l = dx * dx + dy * dy;
    // The point at frame coordinates (u, v) is `start + (u * d + v * n) / |d|^2` with
    // `n = (-dy, dx)`, which turns the same way as `d`.
    let corner = |u: i128, v: i128| {
        PointQ::new(
            i128::from(c.start.x) * l + u * dx - v * dy,
            i128::from(c.start.y) * l + u * dy + v * dx,
            l,
        )
    };
    let long_axis = if c.u_hi - c.u_lo >= c.v_hi {
        c.d
    } else {
        (-c.d.1, c.d.0)
    };
    let twice = 2 * c.area_numerator() / c.len_sq().max(1);
    OrientedBox {
        corners: [
            corner(c.u_lo, 0),
            corner(c.u_hi, 0),
            corner(c.u_hi, c.v_hi),
            corner(c.u_lo, c.v_hi),
        ],
        long_axis,
        twice_area: i128::try_from(twice).unwrap_or(i128::MAX),
    }
}

/// The box of zero, one or two distinct points.
fn flat_box(hull: &[Point]) -> OrientedBox {
    let q = |p: Point| PointQ::new(i128::from(p.x), i128::from(p.y), 1);
    let first = hull.first().copied().unwrap_or(Point::new(0, 0));
    let last = hull.last().copied().unwrap_or(first);
    OrientedBox {
        corners: [q(first), q(last), q(last), q(first)],
        long_axis: (
            i64::from(last.x) - i64::from(first.x),
            i64::from(last.y) - i64::from(first.y),
        ),
        twice_area: 0,
    }
}

#[cfg(test)]
mod tests;
