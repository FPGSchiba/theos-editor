//! The wall's gates and towers (spec P29 §5.8).
//!
//! - **Water-gates**: one at the middle cell of each run of river cells along the ring's loop.
//! - **Gates**: one where the way of each main street to the centre crosses the ring (`routes`,
//!   `sides`), on the street at the point of its laid line nearest to the centroid of the ring
//!   cells it passes; the street is split there
//!   ([`StreetGraph::split_at`]), and the gate keeps the street's line id.
//! - **Towers**: at every gate, and evenly between two gates in a row along the ring so that no
//!   stretch is longer than `tower_spacing_m`; without gates, evenly from the ring's first point.

use crate::kernels::geometry::lattice::{LatticeError, Point, point_m, snap};
use crate::kernels::num;
use crate::stages::settlement::graph::{GraphError, StreetGraph};
use crate::stages::settlement::values::{Gate, GateKind};

use super::routes::main_ways;
use super::sides::Sides;
use crate::stages::settlement::route::is_river;

/// The most towers between two gates.
const MAX_TOWERS: usize = 1 << 20;

/// A water-gate at the middle cell of each run of river cells of the closed `cells` loop; `at`
/// gives a cell's centre.
///
/// # Errors
/// The error of `at`.
pub(super) fn water_gates(
    cells: &[usize],
    water: &[u8],
    at: impl Fn(usize) -> Result<Point, LatticeError>,
) -> Result<Vec<Gate>, LatticeError> {
    let river = |i: usize| is_river(water[cells[i % cells.len()]]);
    // Start after a dry cell, so no run wraps round the end.
    let Some(start) = (0..cells.len()).find(|&i| !river(i)) else {
        return Ok(Vec::new());
    };
    let mut gates = Vec::new();
    let mut run: Vec<usize> = Vec::new();
    for k in 1..=cells.len() {
        let i = start + k;
        if river(i) {
            run.push(cells[i % cells.len()]);
        } else if !run.is_empty() {
            gates.push(Gate {
                at: at(run[run.len() / 2])?,
                kind: GateKind::WaterGate,
                edge: None,
            });
            run.clear();
        }
    }
    Ok(gates)
}

/// Why the gates could not be placed.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub(super) enum GateError {
    /// A gate point off every street (it never is: the point comes from the street's line).
    #[error(transparent)]
    Graph(#[from] GraphError),
    /// A frame beyond the lattice.
    #[error(transparent)]
    Lattice(#[from] LatticeError),
}

/// A gate where the way of each main street to `centre` crosses the ring (`routes`), splitting
/// the street there. A way that does not reach the centre gets no gate; the checks name it.
///
/// # Errors
/// [`GateError`] as its variants say.
pub(super) fn street_gates(
    graph: &mut StreetGraph,
    sides: &Sides,
    centre: Point,
) -> Result<Vec<Gate>, GateError> {
    let mut crossings = Vec::new();
    for (_, way) in main_ways(graph, centre) {
        let Some(way) = way else { continue };
        let lines: Vec<(&[Point], u32)> = way.iter().map(|(l, id)| (l.as_slice(), *id)).collect();
        crossings.extend(sides.crossings(&lines)?);
    }
    let mut gates: Vec<Gate> = Vec::new();
    for crossing in crossings {
        let at = graph
            .nearest_on_line(crossing.line, crossing.at)
            .unwrap_or(crossing.at);
        if gates.iter().any(|g| g.at == at) {
            continue;
        }
        graph.split_at(at)?;
        gates.push(Gate {
            at,
            kind: GateKind::Gate,
            edge: Some(crossing.line),
        });
    }
    Ok(gates)
}

/// The arc position, m, of the point of the closed `ring` nearest to `p`, and the ring's
/// length.
fn arc_of(ring: &[Point], p: Point) -> (f64, f64) {
    let pp = point_m(p);
    let mut total = 0.0;
    let mut best = (f64::INFINITY, 0.0);
    for (k, &a) in ring.iter().enumerate() {
        let (pa, pb) = (point_m(a), point_m(ring[(k + 1) % ring.len()]));
        let (dx, dy) = (pb[0] - pa[0], pb[1] - pa[1]);
        let len = libm::hypot(dx, dy);
        let t = if len > 0.0 {
            num::max(
                0.0,
                num::min(
                    1.0,
                    ((pp[0] - pa[0]) * dx + (pp[1] - pa[1]) * dy) / (len * len),
                ),
            )
        } else {
            0.0
        };
        let d = libm::hypot(pa[0] + t * dx - pp[0], pa[1] + t * dy - pp[1]);
        if d < best.0 {
            best = (d, total + t * len);
        }
        total += len;
    }
    (best.1, total)
}

/// The point at arc position `s` m of the closed `ring`, snapped to the lattice.
fn point_at(ring: &[Point], s: f64) -> Result<Point, LatticeError> {
    let mut left = s;
    for (k, &a) in ring.iter().enumerate() {
        let (pa, pb) = (point_m(a), point_m(ring[(k + 1) % ring.len()]));
        let len = libm::hypot(pb[0] - pa[0], pb[1] - pa[1]);
        if left <= len && len > 0.0 {
            let t = left / len;
            return Ok(Point::new(
                snap(pa[0] + (pb[0] - pa[0]) * t)?,
                snap(pa[1] + (pb[1] - pa[1]) * t)?,
            ));
        }
        left -= len;
    }
    Ok(ring.first().copied().unwrap_or(Point::new(0, 0)))
}

/// The towers of `ring` with `gates` and `spacing_m` (see the [module docs](self)), in order
/// along the ring from the first gate.
///
/// # Errors
/// [`LatticeError`] for a ring beyond the lattice.
pub(super) fn towers(
    ring: &[Point],
    gates: &[Gate],
    spacing_m: f64,
) -> Result<Vec<Point>, LatticeError> {
    let length = arc_of(ring, ring.first().copied().unwrap_or(Point::new(0, 0))).1;
    let mut anchors: Vec<(f64, Option<Point>)> = gates
        .iter()
        .map(|g| (arc_of(ring, g.at).0, Some(g.at)))
        .collect();
    anchors.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    if anchors.is_empty() {
        anchors.push((0.0, None));
    }
    let mut out = Vec::new();
    for (k, &(s, gate)) in anchors.iter().enumerate() {
        let start = match gate {
            Some(p) => p,
            None => point_at(ring, s)?,
        };
        if !out.contains(&start) {
            out.push(start);
        }
        let next = anchors.get(k + 1).map_or(anchors[0].0 + length, |a| a.0);
        let gap = next - s;
        let pieces = libm::ceil(gap / spacing_m);
        let count = num::to_index(pieces, MAX_TOWERS);
        for j in 1..count {
            let at = s + gap * num::to_f64(j) / pieces;
            let at = if at >= length { at - length } else { at };
            let p = point_at(ring, at)?;
            if !out.contains(&p) {
                out.push(p);
            }
        }
    }
    Ok(out)
}
