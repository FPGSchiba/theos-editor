//! Footprints (spec §5.11, after Emilien 2012): a rectangle from a parcel's frontage, aligned
//! with its street, intersected with the parcel.
//!
//! The frontage is the parcel's longest edge that faces its street (the facing test of
//! `blocks`, exact in `i128`). The rectangle runs along that edge and `depth_m` into the parcel;
//! a side within `snap_m` of the parcel's extent along or across the street goes out to it, so
//! the footprint follows the parcel's side there and neighbours form rows. The footprint is the
//! rectangle intersected with the parcel inset by the setback (`overlay`): it never leaves its
//! parcel, and the setback keeps the cell centres of neighbouring footprints and of the street
//! bands apart on the raster (the closed cell rule counts a centre on an edge for both sides).
//!
//! Floats only build the rectangle's corners, which are snapped once; every decision after that
//! is the overlay's, on the lattice.

use crate::kernels::geometry::lattice::{
    Point, Polygon, point_m, snap, twice_area, twice_area_of, twice_area_units,
};
use crate::kernels::geometry::overlay;
use crate::kernels::num;
use crate::stages::settlement::blocks::facing::{near_line, near_segment};

use super::params::BuildingsParams;

/// How far a snapped side reaches past the parcel, m: the intersection then follows the
/// parcel's side, not the rectangle's.
const MARGIN_M: f64 = 1.0;

/// A segment of a street's centre line with the reach of its band.
#[derive(Debug, Clone, Copy)]
pub(super) struct Segment {
    /// The start.
    pub from: Point,
    /// The end.
    pub to: Point,
    /// The radius of the street's band plus the tolerance, lattice units.
    pub reach: i128,
}

/// How a footprint is shaped, from the stage's parameters.
#[derive(Debug, Clone, Copy)]
pub(super) struct Shape {
    /// The depth from the frontage, m.
    pub depth_m: f64,
    /// The snap distance, m.
    pub snap_m: f64,
    /// The setback from the parcel's edges, lattice units.
    pub setback: i32,
    /// The smallest footprint as twice its area, square units.
    pub min_area2: i128,
}

impl Shape {
    /// The shape `params` give; a setback beyond the lattice is no setback (validation keeps
    /// it finite).
    pub fn of(params: &BuildingsParams) -> Self {
        Self {
            depth_m: params.building_depth_m,
            snap_m: params.snap_m,
            setback: snap(params.setback_m).unwrap_or(0),
            min_area2: twice_area_units(params.min_footprint_m2),
        }
    }
}

/// The edges of every ring of `polygon`, without repeated points.
fn edges(polygon: &Polygon) -> impl Iterator<Item = (Point, Point)> + '_ {
    std::iter::once(&polygon.outer)
        .chain(&polygon.holes)
        .flat_map(|ring| (0..ring.len()).map(move |k| (ring[k], ring[(k + 1) % ring.len()])))
        .filter(|(p, q)| p != q)
}

/// The squared length of `a`-`b`.
fn len2(a: Point, b: Point) -> i128 {
    let (dx, dy) = (
        i128::from(b.x) - i128::from(a.x),
        i128::from(b.y) - i128::from(a.y),
    );
    dx * dx + dy * dy
}

/// The longest edge of `parcel` that faces one of `segments` (the first of equals), from its
/// start to its end: the parcel lies on its left (L17 winding).
pub(super) fn front(parcel: &Polygon, segments: &[Segment]) -> Option<(Point, Point)> {
    let faces = |a: Point, b: Point| {
        let middle = Point::new(i32::midpoint(a.x, b.x), i32::midpoint(a.y, b.y));
        segments.iter().any(|s| {
            near_segment(middle, s.from, s.to, s.reach)
                && near_line(a, s.from, s.to, s.reach)
                && near_line(b, s.from, s.to, s.reach)
        })
    };
    let mut best: Option<(i128, (Point, Point))> = None;
    for (a, b) in edges(parcel).filter(|&(a, b)| faces(a, b)) {
        let length = len2(a, b);
        if best.is_none_or(|(l, _)| length > l) {
            best = Some((length, (a, b)));
        }
    }
    best.map(|(_, edge)| edge)
}

/// The rectangle along `front`, in a frame of `along` (the street) and `into` (the parcel)
/// from `front.0`, sides as [`Shape`] snaps them.
fn rectangle(parcel: &Polygon, front: (Point, Point), shape: &Shape) -> Option<Polygon> {
    let (start, end) = (point_m(front.0), point_m(front.1));
    let length = libm::hypot(end[0] - start[0], end[1] - start[1]);
    if length <= 0.0 {
        return None;
    }
    let along = [(end[0] - start[0]) / length, (end[1] - start[1]) / length];
    let into = [-along[1], along[0]];
    let (mut lo, mut hi, mut deep) = (0.0_f64, length, 0.0_f64);
    for point in &parcel.outer {
        let point = point_m(*point);
        let (dx, dy) = (point[0] - start[0], point[1] - start[1]);
        lo = num::min(lo, dx * along[0] + dy * along[1]);
        hi = num::max(hi, dx * along[0] + dy * along[1]);
        deep = num::max(deep, dx * into[0] + dy * into[1]);
    }
    let first = if -lo <= shape.snap_m {
        lo - MARGIN_M
    } else {
        0.0
    };
    let last = if hi - length <= shape.snap_m {
        hi + MARGIN_M
    } else {
        length
    };
    let back = if deep - shape.depth_m <= shape.snap_m {
        deep + MARGIN_M
    } else {
        shape.depth_m
    };
    let corner = |side: f64, depth: f64| {
        Some(Point::new(
            snap(start[0] + side * along[0] + depth * into[0]).ok()?,
            snap(start[1] + side * along[1] + depth * into[1]).ok()?,
        ))
    };
    let mut outer = vec![
        corner(first, -MARGIN_M)?,
        corner(last, -MARGIN_M)?,
        corner(last, back)?,
        corner(first, back)?,
    ];
    if twice_area(&outer) < 0 {
        outer.reverse();
    }
    Some(Polygon {
        outer,
        holes: Vec::new(),
    })
}

/// The footprint on `parcel` from the frontage `front`: the largest part of the rectangle
/// intersected with the parcel inset by the setback (the first of equals), `None` when it is
/// smaller than the least footprint.
pub(super) fn footprint(parcel: &Polygon, front: (Point, Point), shape: &Shape) -> Option<Polygon> {
    let rect = rectangle(parcel, front, shape)?;
    let inset = if shape.setback > 0 {
        overlay::offset(std::slice::from_ref(parcel), -shape.setback).ok()?
    } else {
        vec![parcel.clone()]
    };
    let mut best: Option<(i128, Polygon)> = None;
    for piece in overlay::intersection(&[rect], &inset) {
        let area2 = twice_area_of(&piece);
        if best.as_ref().is_none_or(|(a, _)| area2 > *a) {
            best = Some((area2, piece));
        }
    }
    best.filter(|(area2, _)| *area2 > 0 && *area2 >= shape.min_area2)
        .map(|(_, piece)| piece)
}
