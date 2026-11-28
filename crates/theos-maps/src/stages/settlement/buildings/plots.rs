//! Small exact facts about plots on the lattice: a plot's middle, a point inside it, whether two
//! plots share an edge, squared distances.

use std::cmp::Ordering;

use crate::kernels::geometry::lattice::{Point, Polygon};
use crate::kernels::geometry::predicates::{Containment, contains, orient};

/// The middle of the box of `polygon`'s outer ring (`None` for an empty ring).
pub(super) fn middle(polygon: &Polygon) -> Option<Point> {
    let ring = &polygon.outer;
    let span = |f: fn(&Point) -> i32| {
        let (lo, hi) = (ring.iter().map(f).min()?, ring.iter().map(f).max()?);
        Some(i32::midpoint(lo, hi))
    };
    Some(Point::new(span(|p| p.x)?, span(|p| p.y)?))
}

/// The squared distance between `a` and `b`, exact.
pub(super) fn dist2(a: Point, b: Point) -> i128 {
    let (dx, dy) = (
        i128::from(a.x) - i128::from(b.x),
        i128::from(a.y) - i128::from(b.y),
    );
    dx * dx + dy * dy
}

/// A lattice point inside `polygon` or on its boundary: the box middle when it lies there,
/// else the middle of the first stretch of the box's middle row that lies inside, else the
/// first point of the outer ring.
pub(super) fn inner_point(polygon: &Polygon) -> Option<Point> {
    let mid = middle(polygon)?;
    if contains(polygon, mid) != Containment::Outside {
        return Some(mid);
    }
    let y = i128::from(mid.y);
    let mut xs: Vec<i128> = Vec::new();
    for ring in std::iter::once(&polygon.outer).chain(&polygon.holes) {
        for (k, a) in ring.iter().enumerate() {
            let b = ring[(k + 1) % ring.len()];
            let (ay, by) = (i128::from(a.y), i128::from(b.y));
            if (ay > y) != (by > y) {
                let (ax, bx) = (i128::from(a.x), i128::from(b.x));
                xs.push(ax + (y - ay) * (bx - ax) / (by - ay));
            }
        }
    }
    xs.sort_unstable();
    let candidate = xs
        .get(..2)
        .and_then(|pair| i32::try_from(i128::midpoint(pair[0], pair[1])).ok())
        .map(|x| Point::new(x, mid.y))
        .filter(|&p| contains(polygon, p) != Containment::Outside);
    candidate.or_else(|| polygon.outer.first().copied())
}

/// The edges of every ring of `polygon`.
fn edges(polygon: &Polygon) -> impl Iterator<Item = (Point, Point)> + '_ {
    std::iter::once(&polygon.outer)
        .chain(&polygon.holes)
        .flat_map(|ring| (0..ring.len()).map(move |k| (ring[k], ring[(k + 1) % ring.len()])))
        .filter(|(p, q)| p != q)
}

/// The box of `polygon`'s outer ring as `[x0, y0, x1, y1]`.
fn bounds(polygon: &Polygon) -> Option<[i32; 4]> {
    let ring = &polygon.outer;
    Some([
        ring.iter().map(|p| p.x).min()?,
        ring.iter().map(|p| p.y).min()?,
        ring.iter().map(|p| p.x).max()?,
        ring.iter().map(|p| p.y).max()?,
    ])
}

/// `(q − p) · (r − p)`.
fn dot(p: Point, q: Point, r: Point) -> i128 {
    (i128::from(q.x) - i128::from(p.x)) * (i128::from(r.x) - i128::from(p.x))
        + (i128::from(q.y) - i128::from(p.y)) * (i128::from(r.y) - i128::from(p.y))
}

/// Whether the segments `p`-`q` and `r`-`s` (named so for the formula) lie on one line and overlap over a positive length.
fn overlap(p: Point, q: Point, r: Point, s: Point) -> bool {
    if orient(p, q, r) != Ordering::Equal || orient(p, q, s) != Ordering::Equal {
        return false;
    }
    // Positions along p→q, scaled by |pq|²: p at 0, q at `len`.
    let len = dot(p, q, q);
    let (at_r, at_s) = (dot(p, q, r), dot(p, q, s));
    at_r.min(at_s).max(0) < at_r.max(at_s).min(len)
}

/// Whether `a` and `b` share a stretch of edge (exactly: collinear edges overlapping over a
/// positive length). Neighbouring parcels of one partition share their edges exactly.
pub(super) fn touch(a: &Polygon, b: &Polygon) -> bool {
    let (Some(ba), Some(bb)) = (bounds(a), bounds(b)) else {
        return false;
    };
    if ba[0] > bb[2] || bb[0] > ba[2] || ba[1] > bb[3] || bb[1] > ba[3] {
        return false;
    }
    edges(a).any(|(p, q)| edges(b).any(|(r, s)| overlap(p, q, r, s)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(x: i32, y: i32, side: i32) -> Polygon {
        Polygon {
            outer: vec![
                Point::new(x, y),
                Point::new(x + side, y),
                Point::new(x + side, y + side),
                Point::new(x, y + side),
            ],
            holes: Vec::new(),
        }
    }

    #[test]
    fn neighbours_touch_and_corners_do_not() {
        let a = square(0, 0, 10);
        assert!(touch(&a, &square(10, 5, 10)));
        assert!(!touch(&a, &square(10, 10, 10)));
        assert!(!touch(&a, &square(11, 0, 10)));
    }

    #[test]
    fn the_inner_point_of_an_l_lies_inside() {
        let l = Polygon {
            outer: vec![
                Point::new(0, 0),
                Point::new(100, 0),
                Point::new(100, 10),
                Point::new(10, 10),
                Point::new(10, 100),
                Point::new(0, 100),
            ],
            holes: Vec::new(),
        };
        let p = inner_point(&l).unwrap();
        assert_ne!(contains(&l, p), Containment::Outside, "{p:?}");
    }
}
