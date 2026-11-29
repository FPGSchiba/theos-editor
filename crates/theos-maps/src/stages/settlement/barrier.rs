//! The wall as the street stages see it (spec P29 §5.7 step 5, §5.8): the cells a street may
//! not enter, so it crosses the wall only at a street gate.
//!
//! The ring's cells are found by walking each of its segments in steps of a quarter cell; where
//! the walk moves to a diagonal neighbour both side cells are taken too, so the barrier is
//! 4-connected and no 8- or 16-direction step can slip through it (a step's corner and knight
//! cells are checked by `Router::route_to_nearest`). The cells whose centre lies within
//! [`GATE_OPEN_CELLS`] cells of a street gate are open.
//!
//! The ring's vertices must lie inside the frame (the `wall` stage builds the ring inside its
//! zone): a point outside is clamped to the edge cell, so a ring leaving the frame would block
//! the edge cells instead of its true course.

use crate::grid::Grid;
use crate::kernels::geometry::lattice::{Point, point_m};
use crate::kernels::num;
use crate::stages::settlement::values::{GateKind, Wall};
use crate::world::MapFrame;

/// How far around a street gate the wall is open, in cells (centre to gate point).
pub(crate) const GATE_OPEN_CELLS: f64 = 1.5;

/// The cells a street may not enter.
#[derive(Debug, Clone)]
pub(crate) struct Barrier {
    cells: Grid<bool>,
    frame: MapFrame,
}

impl Barrier {
    /// The barrier of `wall` on `frame`; empty without a wall.
    pub(crate) fn new(wall: Option<&Wall>, frame: &MapFrame) -> Self {
        let mut cells = Grid::filled(frame.rows, frame.cols, false);
        if let Some(wall) = wall {
            let ring = &wall.ring;
            for (k, &a) in ring.iter().enumerate() {
                let b = ring[(k + 1) % ring.len()];
                walk(frame, a, b, &mut |i| cells.as_mut_slice()[i] = true);
            }
            let open_m = GATE_OPEN_CELLS * frame.cell_m;
            for gate in wall.gates.iter().filter(|g| g.kind == GateKind::Gate) {
                let [gx, gy] = point_m(gate.at);
                for (i, blocked) in cells.as_mut_slice().iter_mut().enumerate() {
                    let [x, y] = frame.index_centre_m(i);
                    if *blocked && libm::hypot(x - gx, y - gy) <= open_m {
                        *blocked = false;
                    }
                }
            }
        }
        Self {
            cells,
            frame: *frame,
        }
    }

    /// Whether a street may not enter `cell`.
    pub(crate) fn blocks(&self, cell: usize) -> bool {
        self.cells.as_slice().get(cell).copied().unwrap_or(false)
    }

    /// Whether the straight segment `a`-`b` enters no blocked cell.
    pub(crate) fn clear(&self, a: Point, b: Point) -> bool {
        let mut clear = true;
        walk(&self.frame, a, b, &mut |i| clear &= !self.blocks(i));
        clear
    }
}

/// The most points [`walk`] takes on one segment.
const MAX_STEPS: usize = 1 << 24;

/// Calls `visit` with every cell the segment `a`-`b` passes: the cells of points a quarter cell
/// apart, and both side cells where two points in a row lie in diagonal neighbours.
pub(crate) fn walk(frame: &MapFrame, from: Point, to: Point, visit: &mut dyn FnMut(usize)) {
    let cols = frame.cols;
    sample(frame, from, to, &mut |last, (r, c)| {
        if let Some((lr, lc)) = last
            && lr != r
            && lc != c
        {
            visit(lr * cols + c);
            visit(r * cols + lc);
        }
        visit(r * cols + c);
    });
}

/// Calls `visit` with the cells of a 4-connected path along the segment `a`-`b`: the cells of
/// points a quarter cell apart and, where two points in a row lie in diagonal neighbours, the
/// side cell in the row of the first; a cell repeats only where the walk returns to it.
pub(crate) fn walk4(frame: &MapFrame, from: Point, to: Point, visit: &mut dyn FnMut(usize)) {
    let cols = frame.cols;
    let mut previous = None;
    let mut once = |i: usize| {
        if previous != Some(i) {
            visit(i);
            previous = Some(i);
        }
    };
    sample(frame, from, to, &mut |last, (r, c)| {
        if let Some((lr, lc)) = last
            && lr != r
            && lc != c
        {
            once(lr * cols + c);
        }
        once(r * cols + c);
    });
}

/// A cell as (row, column).
type Cell = (usize, usize);

/// Calls `visit` with the previous and the current cell of points a quarter cell apart along
/// the segment `a`-`b`.
fn sample(frame: &MapFrame, from: Point, to: Point, visit: &mut dyn FnMut(Option<Cell>, Cell)) {
    let (pa, pb) = (point_m(from), point_m(to));
    let length = libm::hypot(pb[0] - pa[0], pb[1] - pa[1]);
    let steps = num::to_index(libm::ceil(4.0 * length / frame.cell_m), MAX_STEPS).max(1);
    let mut last: Option<Cell> = None;
    for k in 0..=steps {
        let share = num::to_f64(k) / num::to_f64(steps);
        let cell = frame.cell_at_m(
            pa[0] + (pb[0] - pa[0]) * share,
            pa[1] + (pb[1] - pa[1]) * share,
        );
        visit(last, cell);
        last = Some(cell);
    }
}
