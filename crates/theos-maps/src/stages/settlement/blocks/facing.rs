//! What a side of a block faces: the street whose band it borders (spec §5.9), decided in
//! integers.
//!
//! A side faces street `S` when its middle lies within `radius + 1` unit of one of `S`'s centre
//! line segments and both its end points within `radius + 1` unit of that segment's line, where
//! `radius` is half the street's width in lattice units rounded up (the radius of its band): a
//! side of a block cut by the band lies on the band's edge. The end points are tested against the
//! line, not the segment, because a mitre corner or a square cap corner lies beyond the radius
//! from the segment. The distance tests are exact (`i128`, no division).
//! A side near several streets faces the one with the smallest line id.
//! A side on the wall, the water, the square or the zone's edge faces none.

use crate::kernels::geometry::lattice::{LatticeError, Point, snap};
use crate::stages::settlement::graph::StreetGraph;

/// The width of a street in lattice units, as its band is stroked.
///
/// # Errors
/// [`LatticeError`] for a width beyond the lattice.
pub(in crate::stages::settlement) fn width_units(width_m: f64) -> Result<i32, LatticeError> {
    snap(width_m)
}

/// A segment of a street's centre line.
#[derive(Debug, Clone, Copy)]
struct Segment {
    id: u32,
    from: Point,
    to: Point,
    /// Radius of the street's band plus one unit.
    reach: i128,
}

/// The street segments sides can face, in order of line id.
#[derive(Debug)]
pub(in crate::stages::settlement) struct Facing {
    segments: Vec<Segment>,
}

/// The vector `from`-`to` and `from`-`p` as `i128`.
fn vectors(p: Point, from: Point, to: Point) -> ((i128, i128), (i128, i128)) {
    (
        (
            i128::from(to.x) - i128::from(from.x),
            i128::from(to.y) - i128::from(from.y),
        ),
        (
            i128::from(p.x) - i128::from(from.x),
            i128::from(p.y) - i128::from(from.y),
        ),
    )
}

/// Whether `p` lies within `reach` of the segment `from`-`to` (not a point).
pub(in crate::stages::settlement) fn near_segment(
    p: Point,
    from: Point,
    to: Point,
    reach: i128,
) -> bool {
    let ((dx, dy), (px, py)) = vectors(p, from, to);
    let (len2, along) = (dx * dx + dy * dy, px * dx + py * dy);
    let limit = reach * reach;
    if along <= 0 {
        px * px + py * py <= limit
    } else if along >= len2 {
        let (qx, qy) = (px - dx, py - dy);
        qx * qx + qy * qy <= limit
    } else {
        let cross = px * dy - py * dx;
        cross * cross <= limit * len2
    }
}

/// Whether `p` lies within `reach` of the line through `from` and `to` (not a point).
pub(in crate::stages::settlement) fn near_line(
    p: Point,
    from: Point,
    to: Point,
    reach: i128,
) -> bool {
    let ((dx, dy), (px, py)) = vectors(p, from, to);
    let cross = px * dy - py * dx;
    cross * cross <= reach * reach * (dx * dx + dy * dy)
}

impl Facing {
    /// The centre lines of `graph`.
    ///
    /// # Errors
    /// [`LatticeError`] for a street width beyond the lattice.
    pub(in crate::stages::settlement) fn new(graph: &StreetGraph) -> Result<Self, LatticeError> {
        let mut segments = Vec::new();
        for edge in &graph.edges {
            let reach = i128::from((width_units(edge.width_m)? + 1) / 2) + 1;
            for pair in edge.line.windows(2).filter(|pair| pair[0] != pair[1]) {
                segments.push(Segment {
                    id: edge.id,
                    from: pair[0],
                    to: pair[1],
                    reach,
                });
            }
        }
        segments.sort_by_key(|s| s.id);
        Ok(Self { segments })
    }

    /// The line id of the street the side `a`-`b` faces.
    pub(in crate::stages::settlement) fn find(&self, a: Point, b: Point) -> Option<u32> {
        let middle = Point::new(i32::midpoint(a.x, b.x), i32::midpoint(a.y, b.y));
        self.segments
            .iter()
            .find(|s| {
                near_segment(middle, s.from, s.to, s.reach)
                    && near_line(a, s.from, s.to, s.reach)
                    && near_line(b, s.from, s.to, s.reach)
            })
            .map(|s| s.id)
    }
}
