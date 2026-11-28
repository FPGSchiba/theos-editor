//! The wall's ring (spec P29 §5.8): the least-cost closed path of cells around the centre inside
//! the wall zone, found with P08's `kernels::paths`.
//!
//! **Cost.** A step of length `len` m into cell `b` costs `len · (step_cost + high_ground_w ·
//! (1 − domination(b)) + slope_w · slope(b) + river_cost · [b is a river] + street_w · |cos| ·
//! [b is on a main street])`, with domination the cell's height as a share between the zone's
//! lowest and highest dry cell, and `cos` the angle between the step and the main street. Lakes
//! and cells outside the zone are impassable. A diagonal step between two cells of which a side
//! cell is water is forbidden, so the ring never slips diagonally through a river or past a lake
//! corner, and every water cell it crosses is a cell of the ring.
//!
//! **Closing the loop.** The seam is the row of zone cells from the centre's cell eastwards to the
//! zone's outer edge. With the seam closed, for each seam cell `s` (west to east) the shortest
//! paths run from its north neighbour `n`; the loop is the path to one of the three south
//! neighbours `q` of `s`, then `s`, then back to `n`. Any such loop goes round the centre, as
//! the seam spans the zone. The cheapest loop wins; ties go to the first seam cell, then to the
//! first `q` west to east.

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

/// Whether a water class is a river (stream or river).
pub(super) fn is_river(w: u8) -> bool {
    w == 1 || w == 2
}

/// Whether a water class is a lake.
pub(super) fn is_lake(w: u8) -> bool {
    w >= 3
}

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
    fn step(&self, a: usize, b: usize) -> Option<f64> {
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
        if let Some([sx, sy]) = self.street[b] {
            let dx = num::to_f64(cb) - num::to_f64(ca);
            let dy = num::to_f64(rb) - num::to_f64(ra);
            let along = (dx * sx + dy * sy) / libm::hypot(dx, dy);
            per_m += self.street_w * along.abs();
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
    let (r0, c0) = (centre / cols, centre % cols);
    if r0 == 0 || r0 + 1 >= rows {
        return Ok(None);
    }
    let seam: Vec<usize> = (c0 + 1..cols)
        .map(|c| r0 * cols + c)
        .filter(|&i| cost.open(i))
        .collect();
    let mut closed = vec![false; rows * cols];
    for &s in &seam {
        closed[s] = true;
    }
    let mut best: Option<(f64, Vec<usize>)> = None;
    for &s in &seam {
        let n = s - cols;
        let Some(back) = cost.step(s, n) else {
            continue;
        };
        let tree = shortest_paths(
            rows,
            cols,
            &[n],
            Directions::Eight,
            &mut |a, b| if closed[b] { None } else { cost.step(a, b) },
            &mut |_| Vec::new(),
            cancel,
        )?;
        let c = s % cols;
        for q in (c.saturating_sub(1)..=(c + 1).min(cols - 1)).map(|qc| (r0 + 1) * cols + qc) {
            let Some(into) = cost.step(q, s) else {
                continue;
            };
            let total = tree.dist[q] + into + back;
            if total.is_finite()
                && best.as_ref().is_none_or(|(b, _)| total < *b)
                && let Some(mut cells) = path_to(&tree, q)
            {
                cells.push(s);
                best = Some((total, cells));
            }
        }
    }
    Ok(best.map(|(_, cells)| cells))
}
