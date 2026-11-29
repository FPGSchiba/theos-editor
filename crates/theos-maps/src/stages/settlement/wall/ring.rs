//! The wall's ring (spec P29 §5.8): the least-cost closed path of cells around the centre inside
//! the wall zone, found with P08's `kernels::paths`.
//!
//! **Cost.** A step of length `len` m from cell `a` into cell `b` costs `len · (step_cost +
//! high_ground_w · (1 − domination(b)) + slope_w · slope(b) + river_cost · [b is a river] +
//! street_w · (|cos_a| + |cos_b|) / 2)`, with domination the cell's height as a share between
//! the zone's lowest and highest dry cell, and `cos_a`, `cos_b` the cosines of the angles between
//! the step and the main street through `a` and `b` (0 off a main street). The street term counts
//! both ends, so a loop costs the same both ways round. Lakes
//! and cells outside the zone are impassable. A diagonal step between two cells of which a side
//! cell is water is forbidden, so the ring never slips diagonally through a river or past a lake
//! corner, and every water cell it crosses is a cell of the ring.
//!
//! **Closing the loop.** The seam is a cut: the half-line between the centre's row `r0` and the
//! row above it, from the centre's column `c0` eastwards. A step between a cell `(r0 - 1, a)` and
//! a cell `(r0, b)` crosses it when `a + b > 2·c0`. A loop round the centre crosses the cut an
//! odd number of times, so the search runs on two copies of the grid (sheets) where a crossing
//! step moves to the other sheet: a path from a cell on sheet 0 to the same cell on sheet 1 is a
//! closed walk that crosses the cut an odd number of times. Every such walk has a crossing step
//! with an end `(r0, b)`, `b >= c0`, so the search starts from each open cell of row `r0` from
//! `c0` eastwards (west to east) and the cheapest walk wins; ties go to the first start.
//!
//! **Why this is the cheapest loop round the centre.** Every step costs more than zero
//! (`step_cost > 0`). A closed walk that crosses the cut an odd number of times and visits a
//! cell twice splits there into two closed walks, one of which crosses it an odd number of
//! times and costs less; that one has a crossing step too, so a start finds it. So the cheapest
//! walk visits no cell twice: it is a simple loop, and a simple loop that crosses the cut an odd
//! number of times goes round the cut's start, which lies within a cell of the centre (inside the
//! zone's inner edge for a zone whose inner radius is over a cell). A step's cost depends on the
//! cell it enters, its length and the angle to a street, so a loop costs the same both ways
//! round: one direction suffices. The test
//! `slow_the_ring_is_the_cheapest_simple_loop_round_the_centre` holds this against an exhaustive
//! search.

use crate::grid::Grid;
use crate::kernels::KernelError;
use crate::kernels::diff::slope;
use crate::kernels::geometry::lattice::point_m;
use crate::kernels::num;
use crate::kernels::paths::{Directions, path_to, shortest_paths};
use crate::stages::settlement::barrier::walk;
use crate::stages::settlement::graph::{StreetClass, StreetGraph};
use crate::stages::settlement::zone::ZoneArea;
use crate::world::MapFrame;

use super::WallParams;
use crate::stages::settlement::route::{is_lake, is_river};

/// The step costs of the ring.
pub(super) struct RingCost<'a> {
    frame: MapFrame,
    water: &'a Grid<u8>,
    /// Whether a cell lies in the zone and is no lake.
    open: Vec<bool>,
    /// The cost per metre of entering a cell, rivers and streets aside.
    ground: Vec<f64>,
    /// The unit direction of the main street through a cell.
    street: Vec<Option<[f64; 2]>>,
    river_cost: f64,
    street_w: f64,
}

impl<'a> RingCost<'a> {
    /// The costs of `params` over the zone `area` of `frame`.
    pub(super) fn new(
        frame: &MapFrame,
        area: &ZoneArea,
        height: &Grid<f64>,
        water: &'a Grid<u8>,
        graph: &StreetGraph,
        params: &WallParams,
    ) -> Self {
        let n = frame.rows * frame.cols;
        let open: Vec<bool> = (0..n)
            .map(|i| area.holds(frame, i) && !is_lake(water.as_slice()[i]))
            .collect();
        let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
        for (i, &h) in height.as_slice().iter().enumerate() {
            if open[i] {
                low = num::min(low, h);
                high = num::max(high, h);
            }
        }
        let range = high - low;
        let slopes = slope(height, frame.cell_m);
        let ground = (0..n)
            .map(|i| {
                let domination = if range > 0.0 {
                    (height.as_slice()[i] - low) / range
                } else {
                    1.0
                };
                params.step_cost
                    + params.high_ground_w * (1.0 - domination)
                    + params.slope_w * slopes.as_slice()[i]
            })
            .collect();
        Self {
            frame: *frame,
            water,
            open,
            ground,
            street: street_directions(frame, graph),
            river_cost: params.river_cost,
            street_w: params.street_w,
        }
    }

    /// Whether the ring may enter `cell`.
    fn open(&self, cell: usize) -> bool {
        self.open.get(cell).copied().unwrap_or(false)
    }

    /// The cost of the step from `a` to its neighbour `b`; `None` when it is forbidden.
    pub(super) fn step(&self, a: usize, b: usize) -> Option<f64> {
        if !self.open(b) {
            return None;
        }
        let cols = self.frame.cols;
        let (ra, ca, rb, cb) = (a / cols, a % cols, b / cols, b % cols);
        let diagonal = ra != rb && ca != cb;
        if diagonal
            && (self.water.as_slice()[ra * cols + cb] > 0
                || self.water.as_slice()[rb * cols + ca] > 0)
        {
            return None;
        }
        let len = if diagonal {
            self.frame.cell_m * core::f64::consts::SQRT_2
        } else {
            self.frame.cell_m
        };
        let mut per_m = self.ground[b];
        if is_river(self.water.as_slice()[b]) {
            per_m += self.river_cost;
        }
        let dx = num::to_f64(cb) - num::to_f64(ca);
        let dy = num::to_f64(rb) - num::to_f64(ra);
        for end in [a, b] {
            if let Some([sx, sy]) = self.street[end] {
                let along = (dx * sx + dy * sy) / libm::hypot(dx, dy);
                per_m += 0.5 * self.street_w * along.abs();
            }
        }
        Some(len * per_m)
    }
}

/// The unit direction of the first main-street segment through each cell (edges in their
/// canonical order).
fn street_directions(frame: &MapFrame, graph: &StreetGraph) -> Vec<Option<[f64; 2]>> {
    let mut out = vec![None; frame.rows * frame.cols];
    for edge in graph
        .edges
        .iter()
        .filter(|e| e.class == StreetClass::MainStreet)
    {
        for pair in edge.line.windows(2) {
            let (a, b) = (point_m(pair[0]), point_m(pair[1]));
            let len = libm::hypot(b[0] - a[0], b[1] - a[1]);
            if len <= 0.0 {
                continue;
            }
            let dir = [(b[0] - a[0]) / len, (b[1] - a[1]) / len];
            walk(frame, pair[0], pair[1], &mut |i| {
                if let Some(slot) = out.get_mut(i)
                    && slot.is_none()
                {
                    *slot = Some(dir);
                }
            });
        }
    }
    out
}

/// The cheapest closed loop of cells around the cell `centre` (see the [module docs](self)), in
/// order; `None` when there is none.
///
/// # Errors
/// [`KernelError::Cancelled`] when `cancel` returns `true`.
pub(super) fn least_cost_ring(
    cost: &RingCost<'_>,
    centre: usize,
    cancel: &dyn Fn() -> bool,
) -> Result<Option<Vec<usize>>, KernelError> {
    let frame = cost.frame;
    let (rows, cols) = (frame.rows, frame.cols);
    let n = rows * cols;
    let (r0, c0) = (centre / cols, centre % cols);
    if r0 == 0 || r0 >= rows {
        return Ok(None);
    }
    let crosses = |a: usize, b: usize| {
        let (ra, rb) = (a / cols, b / cols);
        ra.min(rb) + 1 == r0 && ra.max(rb) == r0 && a % cols + b % cols > 2 * c0
    };
    let grid = Grid::filled(rows, cols, ());
    let mut best: Option<(f64, Vec<usize>)> = None;
    for start in (c0..cols).map(|c| r0 * cols + c).filter(|&i| cost.open(i)) {
        let tree = shortest_paths(
            2 * rows,
            cols,
            &[start],
            Directions::Eight,
            &mut |x, y| {
                let (a, b) = (x % n, y % n);
                if x / n != y / n || crosses(a, b) {
                    None
                } else {
                    cost.step(a, b)
                }
            },
            &mut |x| {
                let (a, sheet) = (x % n, x / n);
                crate::grid::D8
                    .iter()
                    .filter_map(|&d| grid.neighbour(a, d))
                    .filter(|&b| crosses(a, b))
                    .filter_map(|b| cost.step(a, b).map(|c| (b + (1 - sheet) * n, c)))
                    .collect()
            },
            cancel,
        )?;
        let total = tree.dist[start + n];
        if total.is_finite()
            && best.as_ref().is_none_or(|(b, _)| total < *b)
            && let Some(mut cells) = path_to(&tree, start + n)
        {
            cells.pop();
            for cell in &mut cells {
                *cell %= n;
            }
            best = Some((total, cells));
        }
    }
    Ok(best.map(|(_, cells)| cells))
}

#[cfg(test)]
mod tests;
