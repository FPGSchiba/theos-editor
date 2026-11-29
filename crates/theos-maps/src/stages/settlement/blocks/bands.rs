//! The bands of the streets and the wall (spec §5.9): each centre line stroked at its width.
//!
//! Street lines are chained from their edges first (the parts of one line that meet end to end),
//! so a bend inside a line is a mitred join; a line's end has a square cap, so a dead end is
//! covered up to half a width beyond its end; a line that returns to its start is stroked closed.
//! The wall band is stroked here from the wall's `ring` at `thickness_m`, closed; the wall value's
//! `band` field is not used.

use std::collections::{BTreeMap, BTreeSet};

use super::BuildError;
use super::facing::width_units;
use crate::kernels::geometry::lattice::{Point, Polygon};
use crate::kernels::geometry::overlay;
use crate::kernels::num;
use crate::stages::settlement::graph::{Edge, StreetGraph};
use crate::stages::settlement::values::Wall;

/// A line to stroke: its points and the greatest width of its parts, m.
struct Chain {
    points: Vec<Point>,
    width_m: f64,
}

/// The chains of the edges of one line, parts in order, joined where they meet.
fn chains(parts: &[&Edge]) -> Vec<Chain> {
    let mut out: Vec<Chain> = Vec::new();
    for edge in parts {
        let mut line = edge.line.clone();
        let joined = out.last_mut().is_some_and(|chain| {
            let end = chain.points.last().copied();
            if end != line.first().copied() {
                if end != line.last().copied() {
                    return false;
                }
                line.reverse();
            }
            chain.points.extend(line.iter().skip(1).copied());
            chain.width_m = num::max(chain.width_m, edge.width_m);
            true
        });
        if !joined {
            out.push(Chain {
                points: edge.line.clone(),
                width_m: edge.width_m,
            });
        }
    }
    out
}

/// Whether `points` is a simple loop: at least four points, the last equal to the first, and the
/// points before the repeat pairwise distinct.
pub(super) fn is_loop(points: &[Point]) -> bool {
    let Some((last, ring)) = points.split_last() else {
        return false;
    };
    let distinct: BTreeSet<&Point> = ring.iter().collect();
    points.len() >= 4 && ring.first() == Some(last) && distinct.len() == ring.len()
}

/// The union of the bands of every street of `graph` and of the wall ring.
///
/// # Errors
/// [`BuildError`] for a band beyond the lattice.
pub(super) fn bands(graph: &StreetGraph, wall: Option<&Wall>) -> Result<Vec<Polygon>, BuildError> {
    let mut lines: BTreeMap<u32, Vec<&Edge>> = BTreeMap::new();
    for edge in &graph.edges {
        lines.entry(edge.id).or_default().push(edge);
    }
    let mut out = Vec::new();
    for parts in lines.values_mut() {
        parts.sort_by_key(|e| e.part);
        for chain in chains(parts) {
            // A simple loop is stroked closed, so its seam is mitred; any other line, a spur that
            // doubles back included, is open and keeps the caps of its tips.
            let closed = is_loop(&chain.points);
            let points = if closed {
                &chain.points[..chain.points.len() - 1]
            } else {
                &chain.points[..]
            };
            let band = overlay::stroke(points, width_units(chain.width_m)?, closed)?;
            out = overlay::union(&out, &band);
        }
    }
    if let Some(wall) = wall {
        let band = overlay::stroke(&wall.ring, width_units(wall.thickness_m)?, true)?;
        out = overlay::union(&out, &band);
    }
    Ok(out)
}
