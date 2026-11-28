//! The inset of a block with a width per side (spec §5.9).
//!
//! `i_overlay` offsets a polygon by one distance, and a block's sides face streets of different
//! widths. Each side `i` gets a strip: the quadrilateral between the side and its offset line,
//! cut at each end along the line from the corner to the mitre point (where the offset lines of
//! the two sides meet). The strips of all sides are subtracted from the block, which gives the
//! mitred inset of every side by its own distance (for one distance the same as the offset).
//! A mitre longer than [`MITRE_LIMIT`] times the larger half width is bevelled.

use super::facing::Facing;
use crate::kernels::geometry::lattice::{LatticeError, Point, Polygon, Ring, snap, twice_area};
use crate::kernels::geometry::overlay;
use crate::kernels::num;

/// The longest mitre, in half widths.
const MITRE_LIMIT: f64 = 4.0;

type Vec2 = [f64; 2];

/// A side of a ring: its end points, unit direction and half width, all in units.
struct SideLine {
    from: Vec2,
    dir: Vec2,
    /// The unit normal pointing into the block.
    normal: Vec2,
    half: f64,
}

fn cross(a: Vec2, b: Vec2) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn unit_point(v: Vec2) -> Result<Point, LatticeError> {
    // `snap` takes metres and multiplies by 16: pass units / 16.
    let m = |u: f64| snap(u / f64::from(crate::kernels::geometry::lattice::UNITS_PER_M));
    Ok(Point::new(m(v[0])?, m(v[1])?))
}

/// The sides of `ring`; none when two points coincide.
fn side_lines(ring: &[Point], facing: &Facing) -> Option<Vec<SideLine>> {
    let mut out = Vec::with_capacity(ring.len());
    for (k, &a) in ring.iter().enumerate() {
        let b = ring[(k + 1) % ring.len()];
        let (from, to) = (
            [f64::from(a.x), f64::from(a.y)],
            [f64::from(b.x), f64::from(b.y)],
        );
        let length = libm::hypot(to[0] - from[0], to[1] - from[1]);
        if length == 0.0 {
            return None;
        }
        let dir = [(to[0] - from[0]) / length, (to[1] - from[1]) / length];
        out.push(SideLine {
            from,
            dir,
            // Left of the direction: the block lies on the left of every ring, holes included.
            normal: [-dir[1], dir[0]],
            half: facing.find(a, b, false).half,
        });
    }
    Some(out)
}

/// The point the offset lines of `before` and `after` meet at around `corner`, or the two
/// offset points of the bevel when the sides are parallel or the mitre too long.
fn corner_points(corner: Vec2, before: &SideLine, after: &SideLine) -> (Vec2, Vec2) {
    let shift =
        |s: &SideLine, at: Vec2| [at[0] + s.normal[0] * s.half, at[1] + s.normal[1] * s.half];
    let bevel = (shift(before, corner), shift(after, corner));
    let turn = cross(before.dir, after.dir);
    if libm::fabs(turn) < 1e-9 {
        return bevel;
    }
    let (q0, q1) = (shift(before, before.from), shift(after, after.from));
    let t = cross([q1[0] - q0[0], q1[1] - q0[1]], after.dir) / turn;
    let meet = [q0[0] + before.dir[0] * t, q0[1] + before.dir[1] * t];
    let reach = libm::hypot(meet[0] - corner[0], meet[1] - corner[1]);
    if reach > MITRE_LIMIT * num::max(before.half, after.half) {
        bevel
    } else {
        (meet, meet)
    }
}

/// The strips along the sides of `ring`.
fn strips(ring: &[Point], facing: &Facing) -> Result<Vec<Polygon>, LatticeError> {
    let Some(sides) = side_lines(ring, facing) else {
        return Ok(Vec::new());
    };
    let n = sides.len();
    // `ends[k]` are the points at the corner `k`: for the side before it and the side after it.
    let ends: Vec<(Vec2, Vec2)> = (0..n)
        .map(|k| {
            let before = &sides[(k + n - 1) % n];
            corner_points(sides[k].from, before, &sides[k])
        })
        .collect();
    let mut out = Vec::new();
    for (k, side) in sides.iter().enumerate() {
        if side.half <= 0.0 {
            continue;
        }
        let next = (k + 1) % n;
        let mut quad: Ring = vec![
            ring[k],
            ring[next],
            unit_point(ends[next].0)?,
            unit_point(ends[k].1)?,
        ];
        let area = twice_area(&quad);
        if area == 0 {
            continue;
        }
        if area < 0 {
            quad.reverse();
        }
        out.push(Polygon {
            outer: quad,
            holes: Vec::new(),
        });
    }
    Ok(out)
}

/// `polygon` with every side inset by half the width of what it faces (a street or the wall; no
/// inset for a side on neither).
///
/// # Errors
/// [`LatticeError`] when a corner of the inset lies beyond the lattice.
pub(super) fn inset(polygon: &Polygon, facing: &Facing) -> Result<Vec<Polygon>, LatticeError> {
    let mut cut = strips(&polygon.outer, facing)?;
    for hole in &polygon.holes {
        cut.extend(strips(hole, facing)?);
    }
    Ok(overlay::difference(std::slice::from_ref(polygon), &cut))
}
