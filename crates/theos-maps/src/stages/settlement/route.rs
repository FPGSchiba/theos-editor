//! Least-cost routes in a settlement window (spec P29 §5.6): P08's roads [`Router`] and
//! [`StepCost`] over the child's `height` and `water`, shared by `site_plan` and `main_streets`.
//!
//! - **Terrain** ([`settlement_terrain`]): the vegetation is zero and `flow_dir` is 0 (a crossing
//!   costs as a perpendicular one). Every water cell is crossed only by a bridge: streams and
//!   rivers (water 1 and 2) are P08's big rivers, lakes (3 and above) its lakes, so a street
//!   never fords and never slips diagonally between two water cells (Task 15).
//! - **Bridges** follow P08, at most `bridge_max_m` ([`roads`]).
//! - **Class** ([`road_class`]): a route from an entry keeps the grade limit of the parent road
//!   it continues (P08's `max_grade` of the entry's class), so a track that reached the window
//!   still reaches the centre over the child's finer relief.
//! - **Entries** ([`start`]): a route starts at the cell an entry lies in. An entry on water
//!   starts with a bridge straight inwards to the first land cell within `bridge_max_m`; without
//!   one it has no start.
//! - **Lines** ([`lines`]): a route's cells become lattice polylines through the cell centres,
//!   split where a bridge begins or ends, with collinear points dropped.

use std::collections::BTreeSet;

use crate::grid::Grid;
use crate::kernels::geometry::lattice::{LatticeError, Point, from_m, point_m};
use crate::kernels::geometry::predicates;
use crate::stage::{Check, ParamError};
use crate::stages::settlement::values::Entry;
use crate::stages::terrain::roads::{RoadClass, RoadsParams, StepCost, Terrain};
use crate::world::MapFrame;

/// The grids [`Terrain`] borrows, built from a settlement's `height` and `water`.
#[derive(Debug, Clone)]
pub(crate) struct SettlementTerrain {
    height: Grid<f64>,
    vegetation: Grid<f64>,
    river: Grid<bool>,
    big_river: Grid<bool>,
    lake: Grid<bool>,
    flow_dir: Grid<u8>,
}

impl SettlementTerrain {
    /// The terrain P08's step costs read.
    pub(crate) fn terrain(&self) -> Terrain<'_> {
        Terrain {
            height: &self.height,
            vegetation: &self.vegetation,
            river: &self.river,
            big_river: &self.big_river,
            lake: &self.lake,
            flow_dir: &self.flow_dir,
            void: None,
        }
    }
}

/// The terrain of a settlement for P08's step costs: `vegetation` and `flow_dir` all 0, `river`
/// and `big_river` the stream and river cells (water 1 and 2), `lake` water 3 and above. See the
/// [module docs](self) for why streams count as big rivers.
pub(crate) fn settlement_terrain(height: &Grid<f64>, water: &Grid<u8>) -> SettlementTerrain {
    let (rows, cols) = (height.rows(), height.cols());
    let river = water.map(is_river);
    SettlementTerrain {
        height: height.clone(),
        vegetation: Grid::filled(rows, cols, 0.0),
        big_river: river.clone(),
        river,
        lake: water.map(is_lake),
        flow_dir: Grid::filled(rows, cols, 0),
    }
}

/// Whether a water class is a river: a stream (1) or a river (2).
pub(crate) fn is_river(w: u8) -> bool {
    w == 1 || w == 2
}

/// Whether a water class is a lake (3 and above).
pub(crate) fn is_lake(w: u8) -> bool {
    w >= 3
}

/// The default longest bridge of a settlement street, m (`bridge_max_m`).
pub(crate) const BRIDGE_MAX_M: f64 = 40.0;

/// Checks the routing parameters `route` (P08's road costs) and `bridge_max_m` of `stage`.
///
/// # Errors
/// [`ParamError`] of `stage` naming the first value out of range (P08's names under `route.`),
/// also a `route.max_bridge_span_m` that is set: in a settlement `bridge_max_m` sets the span.
pub(crate) fn check(stage: &str, route: &RoadsParams, bridge_max_m: f64) -> Result<(), ParamError> {
    route.check(stage).map_err(|mut e| {
        e.parameter = e.parameter.map(|p| format!("route.{p}"));
        e
    })?;
    let check = Check::of(stage);
    let default = RoadsParams::default().max_bridge_span_m;
    if route.max_bridge_span_m.total_cmp(&default).is_ne() {
        return Err(check.refuse(
            "route.max_bridge_span_m",
            "is set by `bridge_max_m` in a settlement",
        ));
    }
    check.at_least("bridge_max_m", bridge_max_m, 0.0)
}

/// P08's road parameters `route` with the span `bridge_max_m`.
pub(crate) fn roads(route: &RoadsParams, bridge_max_m: f64) -> RoadsParams {
    RoadsParams {
        max_bridge_span_m: bridge_max_m,
        ..route.clone()
    }
}

/// Where a route from an entry starts.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Start {
    /// The land cell the route starts at.
    pub cell: usize,
    /// For an entry on water, the cell centre of `cell`, reached by a bridge from the entry.
    pub bridge_to: Option<Point>,
}

/// P08's road class named `name` (`trail`, `track`, `road`, `main`).
pub(crate) fn road_class(name: &str) -> Option<RoadClass> {
    RoadClass::ALL.into_iter().find(|c| c.name() == name)
}

/// The entry `entry`, number `i` of the list, as an error message names it: its place, its
/// parent road and its point.
pub(crate) fn label(i: usize, entry: &Entry) -> String {
    let [x, y] = point_m(entry.at);
    let road = entry.road.as_deref().unwrap_or("no road id");
    format!("entry {i} ({road}, at [{x}, {y}] m)")
}

/// The message for an entry whose road class is none of P08's.
pub(crate) fn unknown_class(i: usize, entry: &Entry) -> String {
    format!(
        "{} has the road class `{}`, which is none of trail, track, road, main",
        label(i, entry),
        entry.class
    )
}

/// The lattice point at the centre of cell `i`.
///
/// # Errors
/// [`LatticeError`] for a frame beyond the lattice.
pub(crate) fn centre(frame: &MapFrame, i: usize) -> Result<Point, LatticeError> {
    let [x, y] = frame.index_centre_m(i);
    from_m([x, y])
}

/// The cell the lattice point `p` lies in, clamped into the grid.
pub(crate) fn cell_of(frame: &MapFrame, p: Point) -> usize {
    frame.index_at_m(point_m(p))
}

/// The start of a route from `entry` over `cost` with the longest bridge `bridge_max_m`: the
/// entry's cell when it is land, else the first land cell straight inwards whose centre lies
/// within `bridge_max_m` of the entry; `None` when there is none.
///
/// # Errors
/// [`LatticeError`] for a frame beyond the lattice.
pub(crate) fn start(
    entry: &Entry,
    cost: &StepCost<'_>,
    frame: &MapFrame,
    bridge_max_m: f64,
) -> Result<Option<Start>, LatticeError> {
    let first = cell_of(frame, entry.at);
    if !cost.is_water(first) {
        return Ok(Some(Start {
            cell: first,
            bridge_to: None,
        }));
    }
    let shape = Grid::filled(frame.rows, frame.cols, ());
    let step = (
        isize::try_from(entry.inward[1]).unwrap_or(0),
        isize::try_from(entry.inward[0]).unwrap_or(0),
    );
    let [ex, ey] = point_m(entry.at);
    let mut at = first;
    while let Some(next) = shape.neighbour(at, step) {
        let [x, y] = frame.index_centre_m(next);
        if libm::hypot(x - ex, y - ey) > bridge_max_m {
            return Ok(None);
        }
        if !cost.is_water(next) {
            return Ok(Some(Start {
                cell: next,
                bridge_to: Some(centre(frame, next)?),
            }));
        }
        at = next;
    }
    Ok(None)
}

/// A polyline of a route and whether it is a bridge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RouteLine {
    /// The points on the lattice, at least two, no two in a row equal, none collinear with
    /// its neighbours.
    pub points: Vec<Point>,
    /// Whether the line is a bridge.
    pub bridge: bool,
}

/// The lines of a route from `from` (a lattice point in the first cell, or the entry of a
/// bridge start) through the centres of `cells`: one line per run of steps that are all
/// bridges or all not ([`StepCost::is_bridge`]); a bridge start gives a first bridge line from
/// `from` to the first cell's centre.
///
/// # Errors
/// [`LatticeError`] for a frame beyond the lattice.
pub(crate) fn lines(
    from: Point,
    start: &Start,
    cells: &[usize],
    cost: &StepCost<'_>,
    frame: &MapFrame,
) -> Result<Vec<RouteLine>, LatticeError> {
    lines_to(from, start, cells, None, cost, frame)
}

/// The lines of [`lines`], extended at the end from the last cell's centre to `to` when it is
/// given (a street's end joining the graph); after a bridge the extension is a line of its
/// own, so a bridge never runs onto land.
///
/// # Errors
/// [`LatticeError`] for a frame beyond the lattice.
pub(crate) fn lines_to(
    from: Point,
    start: &Start,
    cells: &[usize],
    to: Option<Point>,
    cost: &StepCost<'_>,
    frame: &MapFrame,
) -> Result<Vec<RouteLine>, LatticeError> {
    let centres = cells
        .iter()
        .map(|&c| centre(frame, c))
        .collect::<Result<Vec<_>, _>>()?;
    let mut out = Vec::new();
    let mut push = |points: Vec<Point>, bridge: bool| {
        let points = simplify(points);
        if points.len() >= 2 {
            out.push(RouteLine { points, bridge });
        }
    };
    let mut current = vec![from];
    if let Some(bank) = start.bridge_to {
        push(vec![from, bank], true);
        current = vec![bank];
    }
    current.extend(centres.first().copied());
    let mut bridge = false;
    for (k, pair) in cells.windows(2).enumerate() {
        let step_bridge = cost.is_bridge(pair[0], pair[1]);
        if step_bridge != bridge {
            push(std::mem::replace(&mut current, vec![centres[k]]), bridge);
            bridge = step_bridge;
        }
        current.push(centres[k + 1]);
    }
    if let Some(to) = to {
        if bridge {
            let last = current.last().copied().unwrap_or(from);
            push(current, true);
            current = vec![last];
            bridge = false;
        }
        current.push(to);
    }
    push(current, bridge);
    Ok(out)
}

/// `points` without repeats in a row and without points collinear with their neighbours
/// (exact, in `i64`).
fn simplify(mut points: Vec<Point>) -> Vec<Point> {
    points.dedup();
    let mut out: Vec<Point> = Vec::with_capacity(points.len());
    for p in points {
        while out.len() >= 2 {
            let (a, b) = (out[out.len() - 2], out[out.len() - 1]);
            if predicates::orient(a, b, p).is_eq() && between(a, b, p) {
                out.pop();
            } else {
                break;
            }
        }
        out.push(p);
    }
    out
}

/// Whether `b` lies on the segment `a`-`c` of three collinear points (so dropping `b` keeps the
/// path; a turn back keeps it).
fn between(a: Point, b: Point, c: Point) -> bool {
    let dot = (i64::from(b.x) - i64::from(a.x)) * (i64::from(c.x) - i64::from(b.x))
        + (i64::from(b.y) - i64::from(a.y)) * (i64::from(c.y) - i64::from(b.y));
    dot >= 0
}

/// Marks the cells of a laid route in `roads` (code 4, a main road for the merge discount),
/// with the cells under its bridges, and adds its bridges to `built`.
pub(crate) fn mark(
    cells: &[usize],
    cost: &StepCost<'_>,
    roads: &mut Grid<u8>,
    built: &mut BTreeSet<(u32, u32)>,
) {
    use crate::stages::terrain::roads::bridge_key;
    let slice = roads.as_mut_slice();
    for &c in cells {
        slice[c] = 4;
    }
    for pair in cells.windows(2) {
        if cost.is_bridge(pair[0], pair[1]) {
            built.insert(bridge_key(pair[0], pair[1]));
            for c in cost.under(pair[0], pair[1]) {
                slice[c] = 4;
            }
        }
    }
}

#[cfg(test)]
mod tests;
