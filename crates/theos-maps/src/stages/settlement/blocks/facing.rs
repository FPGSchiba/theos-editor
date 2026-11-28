//! What a side of a block faces: the street whose centre line it runs along, or the wall.
//!
//! Distances are in lattice units. A side lies along a segment when its middle and both its ends
//! are the expected distance from the segment's line, within [`TOLERANCE`]: zero for a side of a
//! face cut along the centre line, half the width for a side of an inset block.

use crate::kernels::geometry::lattice::{Point, UNITS_PER_M};
use crate::kernels::num;
use crate::stages::settlement::graph::StreetGraph;
use crate::stages::settlement::values::Wall;

/// How far a side may lie from where it should, units: lattice rounding of cuts and corners.
const TOLERANCE: f64 = 3.0;

/// A segment of a street's centre line or of the wall's ring.
#[derive(Debug, Clone, Copy)]
struct Segment {
    from: [f64; 2],
    to: [f64; 2],
    /// Half the width of the street or of the wall, units.
    half: f64,
    /// The street's line id; `None` for the wall.
    street: Option<u32>,
}

/// What a side faces.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Side {
    /// The line id of the street it faces.
    pub street: Option<u32>,
    /// Half the width of what it faces (street or wall), units; zero when it faces neither.
    pub half: f64,
}

/// The street and wall segments sides can face.
#[derive(Debug)]
pub(super) struct Facing {
    segments: Vec<Segment>,
}

fn coords(p: Point) -> [f64; 2] {
    [f64::from(p.x), f64::from(p.y)]
}

fn units(m: f64) -> f64 {
    m * f64::from(UNITS_PER_M)
}

/// The distance from `p` to the line through `a` and `b`, and to the segment `a`-`b`.
fn distances(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> (f64, f64) {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let length = libm::hypot(dx, dy);
    let (px, py) = (p[0] - a[0], p[1] - a[1]);
    let line = libm::fabs(px * dy - py * dx) / length;
    let along = num::min(num::max((px * dx + py * dy) / (length * length), 0.0), 1.0);
    let segment = libm::hypot(px - along * dx, py - along * dy);
    (line, segment)
}

impl Facing {
    /// The centre lines of `graph` and the ring of `wall`.
    pub(super) fn new(graph: &StreetGraph, wall: Option<&Wall>) -> Self {
        let mut segments = Vec::new();
        for edge in &graph.edges {
            for pair in edge.line.windows(2).filter(|pair| pair[0] != pair[1]) {
                segments.push(Segment {
                    from: coords(pair[0]),
                    to: coords(pair[1]),
                    half: units(edge.width_m / 2.0),
                    street: Some(edge.id),
                });
            }
        }
        if let Some(wall) = wall {
            let ring = &wall.ring;
            for (k, &a) in ring.iter().enumerate() {
                if a == ring[(k + 1) % ring.len()] {
                    continue;
                }
                segments.push(Segment {
                    from: coords(a),
                    to: coords(ring[(k + 1) % ring.len()]),
                    half: units(wall.thickness_m / 2.0),
                    street: None,
                });
            }
        }
        Self { segments }
    }

    /// What the side `a`-`b` faces. With `inset` false the side lies on the centre line, with
    /// true it lies half a width away from it (the side of an inset block). The segment the side
    /// fits best wins, the first on a tie.
    pub(super) fn find(&self, a: Point, b: Point, inset: bool) -> Side {
        let (a, b) = (coords(a), coords(b));
        let middle = [f64::midpoint(a[0], b[0]), f64::midpoint(a[1], b[1])];
        let mut best: Option<(f64, Side)> = None;
        for s in &self.segments {
            let want = if inset { s.half } else { 0.0 };
            let (m_line, m_segment) = distances(middle, s.from, s.to);
            let (a_line, _) = distances(a, s.from, s.to);
            let (b_line, _) = distances(b, s.from, s.to);
            let off = [m_segment, m_line, a_line, b_line]
                .map(|d| libm::fabs(d - want))
                .into_iter()
                .fold(0.0, num::max);
            if off <= TOLERANCE && best.is_none_or(|(worst, _)| off < worst) {
                best = Some((
                    off,
                    Side {
                        street: s.street,
                        half: s.half,
                    },
                ));
            }
        }
        best.map_or(
            Side {
                street: None,
                half: 0.0,
            },
            |(_, side)| side,
        )
    }
}
