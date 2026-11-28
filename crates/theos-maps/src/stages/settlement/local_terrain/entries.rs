//! The entries of the window: where the parent's roads reach its edge (spec P29 §5.5).
//!
//! An entry comes from the inside pieces of a road, never from single crossings, so a touch, a
//! graze of a corner or a spur gives the same answer however the vertices fall:
//! 1. consecutive duplicate vertices are dropped;
//! 2. every segment is clipped to the closed window, and its inside part snapped to the lattice;
//! 3. consecutive inside parts that meet at one lattice point are one inside piece, a polyline;
//! 4. a piece of no length (all its points equal) is a touch and is dropped;
//! 5. each end of a piece that lies on the window's edge is an entry. An end strictly inside the
//!    window is where the road itself ends, or where it only left for a moment and came back
//!    through the same point, and gives none.

use super::LocalTerrainError;
use super::clip::{at, clip};
use crate::child::ParentFeatureValue;
use crate::features::Geometry;
use crate::kernels::geometry::lattice::{LatticeError, Point, snap};
use crate::stages::settlement::values::Entry;

/// The entries of the `road` features of `features` in the window of extent `size` (metres),
/// road by road in the parent's order, each piece from its start to its end.
///
/// # Errors
/// [`LocalTerrainError::Lattice`] for a point beyond the lattice.
pub(super) fn entries(
    features: &[ParentFeatureValue],
    size: [f64; 2],
) -> Result<Vec<Entry>, LocalTerrainError> {
    let edges = Point::new(snap(size[0])?, snap(size[1])?);
    let mut out = Vec::new();
    for road in features.iter().filter(|f| f.kind == "road") {
        let Geometry::Line(line) = &road.geometry else {
            continue;
        };
        for piece in inside_pieces(line, size)? {
            let ends = [piece.first(), piece.last()];
            for end in ends.into_iter().flatten() {
                if let Some(inward) = inward(*end, edges) {
                    out.push(Entry {
                        at: *end,
                        class: road.ty.clone(),
                        road: Some(road.id.clone()),
                        inward,
                    });
                }
            }
        }
    }
    Ok(out)
}

/// The pieces of `line` inside the window, steps 1 to 4 of the module docs.
fn inside_pieces(line: &[[f64; 3]], size: [f64; 2]) -> Result<Vec<Vec<Point>>, LatticeError> {
    let mut vertices: Vec<[f64; 2]> = Vec::with_capacity(line.len());
    for v in line {
        let xy = [v[0], v[1]];
        if vertices.last().is_none_or(|last| !same(*last, xy)) {
            vertices.push(xy);
        }
    }
    let mut pieces: Vec<Vec<Point>> = Vec::new();
    let mut open: Vec<Point> = Vec::new();
    for ends in vertices.windows(2) {
        let (a, b) = (ends[0], ends[1]);
        let Some((t0, t1)) = clip(a, b, size) else {
            close(&mut open, &mut pieces);
            continue;
        };
        let (from, to) = (lattice(at(a, b, t0))?, lattice(at(a, b, t1))?);
        if open.last() != Some(&from) {
            close(&mut open, &mut pieces);
            open.push(from);
        }
        if open.last() != Some(&to) {
            open.push(to);
        }
        // A segment that leaves the window ends the piece, though the next may come back at
        // the same point: that one is joined by the test above.
    }
    close(&mut open, &mut pieces);
    Ok(pieces)
}

/// Moves the open piece to `pieces` unless it has no length.
fn close(open: &mut Vec<Point>, pieces: &mut Vec<Vec<Point>>) {
    let piece = std::mem::take(open);
    if piece.len() >= 2 {
        pieces.push(piece);
    }
}

/// Whether two points are the same bit for bit.
fn same(a: [f64; 2], b: [f64; 2]) -> bool {
    a[0].total_cmp(&b[0]).is_eq() && a[1].total_cmp(&b[1]).is_eq()
}

/// `m` metres on the lattice.
fn lattice(m: [f64; 2]) -> Result<Point, LatticeError> {
    Ok(Point::new(snap(m[0])?, snap(m[1])?))
}

/// The unit step into the window from the edge `p` lies on, `None` when `p` is not on an edge;
/// at a corner west and east win over north and south. `far` is the lattice point of the
/// window's far corner.
fn inward(p: Point, far: Point) -> Option<[i32; 2]> {
    if p.x == 0 {
        Some([1, 0])
    } else if p.x == far.x {
        Some([-1, 0])
    } else if p.y == 0 {
        Some([0, 1])
    } else if p.y == far.y {
        Some([0, -1])
    } else {
        None
    }
}
