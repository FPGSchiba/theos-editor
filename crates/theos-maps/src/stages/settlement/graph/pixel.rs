//! Hot pixels and the bucket index of the noder, in exact integer arithmetic.
//!
//! A hot pixel is the lattice cell of one unit around a lattice point `c`: the half-open square
//! `[c.x - 1/2, c.x + 1/2) x [c.y - 1/2, c.y + 1/2)`. The pixels tile the plane, so every point
//! lies in exactly one, and a lattice point is the centre of its own pixel (end points never
//! move). All arithmetic is in `i128`; for coordinates within the lattice cap (`|c| <= 2^30`)
//! no product exceeds `2^70`.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use crate::kernels::geometry::lattice::Point;
use crate::kernels::geometry::predicates::PointQ;

/// The edge of an index bucket, in units (16 m).
const BUCKET: i128 = 256;

/// `v` as `i32`, saturating; callers pass values inside the bounding box of lattice points.
fn to_i32(v: i128) -> i32 {
    i32::try_from(v).unwrap_or(if v < 0 { i32::MIN } else { i32::MAX })
}

/// The centre of the hot pixel holding the rational point `q`: `floor(q + 1/2)` per axis.
pub(super) fn pixel_of(q: PointQ) -> Point {
    let round = |n: i128| to_i32((2 * n + q.den).div_euclid(2 * q.den));
    Point::new(round(q.x), round(q.y))
}

/// A bound `num / den` (`den > 0`) on the parameter `t` of a segment, open or closed.
#[derive(Debug, Clone, Copy)]
pub(super) struct Bound {
    num: i128,
    den: i128,
    open: bool,
}

impl Bound {
    fn closed(num: i128, den: i128) -> Self {
        Self {
            num,
            den,
            open: false,
        }
    }

    fn open(num: i128, den: i128) -> Self {
        Self {
            num,
            den,
            open: true,
        }
    }

    fn value_cmp(&self, other: &Self) -> Ordering {
        (self.num * other.den).cmp(&(other.num * self.den))
    }

    /// The order of entry parameters: by value, a closed bound before an open one.
    pub(super) fn entry_cmp(&self, other: &Self) -> Ordering {
        self.value_cmp(other).then(self.open.cmp(&other.open))
    }

    /// The tighter of two lower bounds.
    fn max_lower(self, other: Self) -> Self {
        match self.value_cmp(&other) {
            Ordering::Less => other,
            Ordering::Greater => self,
            Ordering::Equal => Self {
                open: self.open || other.open,
                ..self
            },
        }
    }

    /// The tighter of two upper bounds.
    fn min_upper(self, other: Self) -> Self {
        match self.value_cmp(&other) {
            Ordering::Less => self,
            Ordering::Greater => other,
            Ordering::Equal => Self {
                open: self.open || other.open,
                ..self
            },
        }
    }
}

/// Where the segment `a`-`b` enters the hot pixel of `c`: the lower end of the parameters `t`
/// in `[0, 1]` whose point lies in the pixel, or `None` when the segment misses it.
///
/// Per axis, `a + t d` lies in `[c - 1/2, c + 1/2)` iff `2c - 1 - 2a <= 2 t d < 2c + 1 - 2a`.
pub(super) fn entry(a: Point, b: Point, c: Point) -> Option<Bound> {
    let mut lower = Bound::closed(0, 1);
    let mut upper = Bound::closed(1, 1);
    for (a0, b0, c0) in [(a.x, b.x, c.x), (a.y, b.y, c.y)] {
        let d = i128::from(b0) - i128::from(a0);
        let lo = 2 * i128::from(c0) - 1 - 2 * i128::from(a0);
        let hi = lo + 2;
        match d.cmp(&0) {
            Ordering::Equal if lo <= 0 && 0 < hi => {}
            Ordering::Equal => return None,
            Ordering::Greater => {
                lower = lower.max_lower(Bound::closed(lo, 2 * d));
                upper = upper.min_upper(Bound::open(hi, 2 * d));
            }
            Ordering::Less => {
                lower = lower.max_lower(Bound::open(-hi, -2 * d));
                upper = upper.min_upper(Bound::closed(-lo, -2 * d));
            }
        }
    }
    match lower.value_cmp(&upper) {
        Ordering::Less => Some(lower),
        Ordering::Equal if !lower.open && !upper.open => Some(lower),
        _ => None,
    }
}

/// The lattice point whose hot pixel holds the point of segment `a`-`b` nearest to `p`.
pub(super) fn nearest_on_segment(p: Point, a: Point, b: Point) -> Point {
    let (dx, dy) = (
        i128::from(b.x) - i128::from(a.x),
        i128::from(b.y) - i128::from(a.y),
    );
    let dot = (i128::from(p.x) - i128::from(a.x)) * dx + (i128::from(p.y) - i128::from(a.y)) * dy;
    let len2 = dx * dx + dy * dy;
    if dot <= 0 || len2 == 0 {
        return a;
    }
    if dot >= len2 {
        return b;
    }
    pixel_of(PointQ {
        x: i128::from(a.x) * len2 + dot * dx,
        y: i128::from(a.y) * len2 + dot * dy,
        den: len2,
    })
}

/// The squared distance of two lattice points, in square units.
pub(super) fn dist2(p: Point, q: Point) -> i128 {
    let (dx, dy) = (
        i128::from(p.x) - i128::from(q.x),
        i128::from(p.y) - i128::from(q.y),
    );
    dx * dx + dy * dy
}

/// The buckets (row, column) a segment may touch, widened by `pad` units on every side. A point
/// within `pad` units (per axis) of the segment lies in one of them.
fn buckets_along(a: Point, b: Point, pad: i128) -> Vec<(i128, i128)> {
    let (ax, ay, bx, by) = (
        i128::from(a.x),
        i128::from(a.y),
        i128::from(b.x),
        i128::from(b.y),
    );
    let (min_y, max_y) = (ay.min(by), ay.max(by));
    let (min_x, max_x) = (ax.min(bx), ax.max(bx));
    let mut cells = Vec::new();
    for row in (min_y - pad).div_euclid(BUCKET)..=(max_y + pad).div_euclid(BUCKET) {
        // The segment's points with y in this row's band (widened by `pad`).
        let y0 = (row * BUCKET - pad).max(min_y);
        let y1 = ((row + 1) * BUCKET + pad).min(max_y);
        if y0 > y1 {
            continue;
        }
        let (x0, x1) = if ay == by {
            (min_x, max_x)
        } else {
            // x(y) = ax + (y - ay) dx / dy, with a positive denominator.
            let (num_dx, den) = if by > ay {
                (bx - ax, by - ay)
            } else {
                (ax - bx, ay - by)
            };
            let at = |y: i128| (ax * den + (y - ay) * num_dx, den);
            let ((n0, d0), (n1, d1)) = (at(y0), at(y1));
            let floor = n0.div_euclid(d0).min(n1.div_euclid(d1));
            let ceil = (-(-n0).div_euclid(d0)).max(-(-n1).div_euclid(d1));
            (floor.max(min_x), ceil.min(max_x))
        };
        for col in (x0 - pad).div_euclid(BUCKET)..=(x1 + pad).div_euclid(BUCKET) {
            cells.push((row, col));
        }
    }
    cells
}

/// A uniform grid of buckets over the lattice, holding indices.
#[derive(Debug, Clone, Default)]
pub(super) struct Index {
    buckets: BTreeMap<(i128, i128), Vec<usize>>,
}

impl Index {
    /// Files item `i` under the bucket of point `p`.
    pub(super) fn add_point(&mut self, i: usize, p: Point) {
        let key = (
            i128::from(p.y).div_euclid(BUCKET),
            i128::from(p.x).div_euclid(BUCKET),
        );
        self.buckets.entry(key).or_default().push(i);
    }

    /// Files item `i` under every bucket the segment `a`-`b` touches.
    pub(super) fn add_segment(&mut self, i: usize, a: Point, b: Point) {
        for key in buckets_along(a, b, 0) {
            self.buckets.entry(key).or_default().push(i);
        }
    }

    /// The items filed within one unit of the segment `a`-`b`, sorted, without repeats: every
    /// segment meeting it and every hot pixel it passes through.
    pub(super) fn near(&self, a: Point, b: Point) -> Vec<usize> {
        let mut found: Vec<usize> = buckets_along(a, b, 1)
            .iter()
            .filter_map(|key| self.buckets.get(key))
            .flatten()
            .copied()
            .collect();
        found.sort_unstable();
        found.dedup();
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixels_are_half_open_around_lattice_points() {
        let q = |x, y, den| PointQ { x, y, den };
        assert_eq!(pixel_of(q(3, 3, 2)), Point::new(2, 2)); // (1.5, 1.5) -> upper pixel
        assert_eq!(pixel_of(q(-3, -3, 2)), Point::new(-1, -1)); // (-1.5, -1.5)
        assert_eq!(pixel_of(q(7, 0, 1)), Point::new(7, 0));
        // The diagonal passes the pixel corners (k + 1/2, k + 1/2), which belong to the pixel
        // up and right of them, never to the pixels beside the diagonal.
        let (a, b) = (Point::new(0, 0), Point::new(10, 10));
        assert!(entry(a, b, Point::new(1, 0)).is_none());
        assert!(entry(a, b, Point::new(0, 1)).is_none());
        let first = entry(a, b, a).expect("start");
        let second = entry(a, b, Point::new(1, 1)).expect("next");
        assert_eq!((first.num, first.open), (0, false));
        // (1, 1)'s pixel is entered at t = 1/20, closed.
        assert_eq!(second.value_cmp(&Bound::closed(1, 20)), Ordering::Equal);
        assert!(!second.open);
        assert_eq!(first.entry_cmp(&second), Ordering::Less);
        let (a, b) = (Point::new(0, 0), Point::new(10, 1));
        assert!(entry(a, b, Point::new(5, 0)).is_some());
        assert!(entry(a, b, Point::new(5, 1)).is_some());
        assert!(entry(a, b, Point::new(0, 1)).is_none());
    }

    #[test]
    fn the_index_finds_points_near_long_diagonals() {
        let (a, b) = (Point::new(-1000, -900), Point::new(3000, 2100));
        let mut index = Index::default();
        let on = Point::new(1000, 600); // on the segment
        let off = Point::new(1000, 2000);
        index.add_point(0, on);
        index.add_point(1, off);
        assert_eq!(index.near(a, b), [0]);
    }
}
