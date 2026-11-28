//! The street fronts of a block and what a piece of it touches, decided in integers.
//!
//! A front is a side of the block (outer ring or hole) that faces a street. A piece's edge lies
//! on a front when both its ends lie within [`TOLERANCE`] of the front's line and its middle
//! within [`TOLERANCE`] of the front: the overlay rounds the points where a cut meets a side to
//! the lattice, which bends the side by up to one unit.

use std::collections::BTreeMap;

use crate::kernels::geometry::lattice::{Point, Polygon, twice_area};
use crate::stages::settlement::blocks::facing::{Facing, near_line, near_segment};
use crate::stages::settlement::values::Block;

/// How far an edge may lie from a front or a shared edge and still lie on it, lattice units.
pub(super) const TOLERANCE: i128 = 2;

/// A side of the block that faces a street.
#[derive(Debug, Clone, Copy)]
pub(super) struct Front {
    /// The side's start.
    pub a: Point,
    /// The side's end.
    pub b: Point,
    /// The line id of the street.
    pub street: u32,
}

/// A direction along a street with the extent of a piece's frontage on it.
#[derive(Debug, Clone, Copy)]
pub(super) struct Axis {
    /// The point the extent is measured from.
    pub origin: Point,
    /// The direction along the street (not normalised).
    pub dir: (i64, i64),
    /// The least `dir · (p − origin)` of the frontage's points.
    pub lo: i128,
    /// The greatest `dir · (p − origin)` of the frontage's points.
    pub hi: i128,
}

impl Axis {
    /// The squared length of `dir`.
    pub fn len2(&self) -> i128 {
        let (x, y) = (i128::from(self.dir.0), i128::from(self.dir.1));
        x * x + y * y
    }

    /// Whether the frontage is shorter than `units`: `(hi − lo)² < units² · |dir|²`.
    pub fn shorter_than(&self, units: i128) -> bool {
        let extent = self.hi - self.lo;
        extent < 0 || extent * extent < units * units * self.len2()
    }
}

/// The fronts of one block, with the width of each street.
#[derive(Debug)]
pub(super) struct Fronts {
    /// For each ring of the block (outer first, then the holes), the street each side faces.
    pub rings: Vec<Vec<Option<u32>>>,
    /// The sides that face a street.
    sides: Vec<Front>,
    /// The street widths in lattice units, by line id.
    widths: BTreeMap<u32, i32>,
}

/// The edges of every ring of `polygon`.
pub(super) fn edges(polygon: &Polygon) -> impl Iterator<Item = (Point, Point)> + '_ {
    std::iter::once(&polygon.outer)
        .chain(&polygon.holes)
        .flat_map(|ring| (0..ring.len()).map(move |k| (ring[k], ring[(k + 1) % ring.len()])))
        .filter(|(p, q)| p != q)
}

/// Twice the area of `polygon`, holes taken out.
pub(super) fn twice_area_of(polygon: &Polygon) -> i128 {
    twice_area(&polygon.outer) + polygon.holes.iter().map(|h| twice_area(h)).sum::<i128>()
}

/// `dir · (p − origin)`.
fn along(origin: Point, dir: (i64, i64), p: Point) -> i128 {
    i128::from(dir.0) * (i128::from(p.x) - i128::from(origin.x))
        + i128::from(dir.1) * (i128::from(p.y) - i128::from(origin.y))
}

/// Whether the edge `p`-`q` lies on the segment `a`-`b`, within [`TOLERANCE`].
pub(super) fn lies_on(p: Point, q: Point, a: Point, b: Point) -> bool {
    let middle = Point::new(i32::midpoint(p.x, q.x), i32::midpoint(p.y, q.y));
    a != b
        && near_line(p, a, b, TOLERANCE)
        && near_line(q, a, b, TOLERANCE)
        && near_segment(middle, a, b, TOLERANCE)
}

impl Fronts {
    /// The fronts of `block`: its outer sides as the block lists them, its holes' sides as
    /// `facing` finds them; `widths` gives each street's width in lattice units.
    pub fn of(block: &Block, facing: &Facing, widths: &BTreeMap<u32, i32>) -> Self {
        let polygon = &block.polygon;
        let mut rings = vec![block.sides.clone()];
        for hole in &polygon.holes {
            rings.push(
                (0..hole.len())
                    .map(|k| facing.find(hole[k], hole[(k + 1) % hole.len()]))
                    .collect(),
            );
        }
        let mut fronts = Vec::new();
        for (ring, sides) in std::iter::once(&polygon.outer)
            .chain(&polygon.holes)
            .zip(&rings)
        {
            for (k, side) in sides.iter().enumerate() {
                if let Some(street) = *side {
                    let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
                    if a != b {
                        fronts.push(Front { a, b, street });
                    }
                }
            }
        }
        Self {
            rings,
            sides: fronts,
            widths: widths.clone(),
        }
    }

    /// The width of `street` in lattice units, 0 for none.
    pub fn width(&self, street: Option<u32>) -> i32 {
        street
            .and_then(|s| self.widths.get(&s).copied())
            .unwrap_or(0)
    }

    /// The front the edge `p`-`q` lies on.
    fn front_of(&self, p: Point, q: Point) -> Option<&Front> {
        self.sides.iter().find(|f| lies_on(p, q, f.a, f.b))
    }

    /// Whether `polygon` has an edge on a front.
    pub fn has_access(&self, polygon: &Polygon) -> bool {
        edges(polygon).any(|(p, q)| self.front_of(p, q).is_some())
    }

    /// The street `polygon` faces: of the streets it has an edge on, the widest, then the one
    /// with the smallest line id (Vanegas' street-width rule).
    pub fn street(&self, polygon: &Polygon) -> Option<u32> {
        self.streets(polygon)
            .into_iter()
            .max_by_key(|&s| (self.width(Some(s)), std::cmp::Reverse(s)))
    }

    /// The streets `polygon` has an edge on, by line id.
    pub fn streets(&self, polygon: &Polygon) -> Vec<u32> {
        let mut streets: Vec<u32> = edges(polygon)
            .filter_map(|(p, q)| self.front_of(p, q))
            .map(|f| f.street)
            .collect();
        streets.sort_unstable();
        streets.dedup();
        streets
    }

    /// The axis of `polygon`'s frontage on `street`: along the front under its longest edge on
    /// that street, with the extent of all its edges on that street.
    pub fn axis(&self, polygon: &Polygon, street: u32) -> Option<Axis> {
        let on: Vec<(Point, Point, &Front)> = edges(polygon)
            .filter_map(|(p, q)| self.front_of(p, q).map(|f| (p, q, f)))
            .filter(|(_, _, f)| f.street == street)
            .collect();
        let (_, _, longest) = on.iter().max_by_key(|(p, q, _)| {
            let (dx, dy) = (
                i128::from(q.x) - i128::from(p.x),
                i128::from(q.y) - i128::from(p.y),
            );
            dx * dx + dy * dy
        })?;
        let origin = longest.a;
        let dir = (
            i64::from(longest.b.x) - i64::from(origin.x),
            i64::from(longest.b.y) - i64::from(origin.y),
        );
        let us = on
            .iter()
            .flat_map(|(p, q, _)| [along(origin, dir, *p), along(origin, dir, *q)]);
        let lo = us.clone().min()?;
        let hi = us.max()?;
        Some(Axis {
            origin,
            dir,
            lo,
            hi,
        })
    }
}

/// The length of the longest edge `a` and `b` share, squared, in square units; 0 when they share
/// none. Two edges are shared where one lies on the other's line within [`TOLERANCE`]; the
/// shared stretch runs between the two inner of their four end points (by position along the
/// line), whose squared distance is exact.
pub(super) fn shared(a: &Polygon, b: &Polygon) -> i128 {
    if !bounds(a).touches(&bounds(b)) {
        return 0;
    }
    let mut best = 0;
    for (p1, q1) in edges(a) {
        for (p2, q2) in edges(b) {
            if !(near_line(p2, p1, q1, TOLERANCE) && near_line(q2, p1, q1, TOLERANCE)) {
                continue;
            }
            let dir = (
                i64::from(q1.x) - i64::from(p1.x),
                i64::from(q1.y) - i64::from(p1.y),
            );
            let key = |p: Point| (along(p1, dir, p), p);
            let (lo1, hi1) = ordered(key(p1), key(q1));
            let (lo2, hi2) = ordered(key(p2), key(q2));
            let (from, to) = (lo1.max(lo2), hi1.min(hi2));
            if from.0 < to.0 {
                let (dx, dy) = (
                    i128::from(to.1.x) - i128::from(from.1.x),
                    i128::from(to.1.y) - i128::from(from.1.y),
                );
                best = best.max(dx * dx + dy * dy);
            }
        }
    }
    best
}

/// The box around a polygon's outer ring, in units.
#[derive(Debug, Clone, Copy)]
pub(super) struct Bounds {
    lo: (i32, i32),
    hi: (i32, i32),
}

impl Bounds {
    /// Whether the boxes meet or lie within [`TOLERANCE`] of each other.
    pub fn touches(&self, other: &Self) -> bool {
        let near = |lo: i32, hi: i32, olo: i32, ohi: i32| {
            i128::from(lo) <= i128::from(ohi) + TOLERANCE
                && i128::from(olo) <= i128::from(hi) + TOLERANCE
        };
        near(self.lo.0, self.hi.0, other.lo.0, other.hi.0)
            && near(self.lo.1, self.hi.1, other.lo.1, other.hi.1)
    }
}

impl Bounds {
    /// The box around `polygon`'s outer ring (holes lie inside it).
    pub fn of(polygon: &Polygon) -> Self {
        bounds(polygon)
    }
}

/// The box around `polygon`'s outer ring (holes lie inside it).
fn bounds(polygon: &Polygon) -> Bounds {
    let mut b = Bounds {
        lo: (i32::MAX, i32::MAX),
        hi: (i32::MIN, i32::MIN),
    };
    for p in &polygon.outer {
        b.lo = (b.lo.0.min(p.x), b.lo.1.min(p.y));
        b.hi = (b.hi.0.max(p.x), b.hi.1.max(p.y));
    }
    b
}

/// `a` and `b`, smaller first.
fn ordered<T: Ord>(a: T, b: T) -> (T, T) {
    if a <= b { (a, b) } else { (b, a) }
}
