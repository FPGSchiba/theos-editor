//! Steps 2, 4 and 5 of spec P29 §5.7: a candidate's least-cost way to the nearest street, and
//! the snapping of street ends after Parish & Müller 2001.
//!
//! The way is P08's `Router` over the settlement's step costs (`route`), searched only up to the
//! first street cell it reaches (`Router::route_to_nearest`, plan ruling L16), with the merge
//! discount on the streets laid so far. It never enters a wall cell outside a gate
//! ([`Barrier`]), never a lake, and crosses rivers only by bridges (the step costs of `route`).

use std::collections::BTreeSet;

use crate::grid::Grid;
use crate::kernels::KernelError;
use crate::kernels::geometry::lattice::{Point, point_m};
use crate::stages::settlement::barrier::Barrier;
use crate::stages::settlement::graph::{StreetClass, StreetGraph};
use crate::stages::settlement::route;
use crate::stages::terrain::roads::{RoadClass, Router, StepCost};
use crate::world::MapFrame;

/// P08's road class whose grade limit an organic street of `class` keeps: a street climbs as a
/// track, a lane as a trail.
pub(super) fn road_class(class: StreetClass) -> RoadClass {
    match class {
        StreetClass::Lane => RoadClass::Trail,
        StreetClass::Street | StreetClass::MainStreet => RoadClass::Track,
    }
}

/// The streets laid so far as the router sees them, and what bounds a search.
pub(super) struct Network<'a> {
    cost: &'a StepCost<'a>,
    frame: MapFrame,
    barrier: &'a Barrier,
    /// The street cells (4, a main road for the merge discount), 0 elsewhere.
    roads: Grid<u8>,
    built: BTreeSet<(u32, u32)>,
}

impl<'a> Network<'a> {
    /// The network of the cells `streets` covers (above 0).
    pub(super) fn new(
        cost: &'a StepCost<'a>,
        frame: &MapFrame,
        barrier: &'a Barrier,
        streets: &Grid<u8>,
    ) -> Self {
        Self {
            cost,
            frame: *frame,
            barrier,
            roads: streets.map(|s| if s > 0 { 4 } else { 0 }),
            built: BTreeSet::new(),
        }
    }

    /// The step costs the network routes over.
    pub(super) fn cost(&self) -> &StepCost<'a> {
        self.cost
    }

    /// Whether a street covers `cell`.
    pub(super) fn is_street(&self, cell: usize) -> bool {
        self.roads.as_slice()[cell] > 0
    }

    /// The cells of the least-cost way of a street of `class` from `from` to the first cell
    /// `is_target` holds, with the merge discount when `merge` is set; with `within`, only
    /// through cells whose centre lies within that many metres of `from`'s.
    ///
    /// # Errors
    /// The router's errors.
    pub(super) fn route(
        &self,
        from: usize,
        class: StreetClass,
        merge: bool,
        is_target: &dyn Fn(usize) -> bool,
        within: Option<f64>,
        cancel: &dyn Fn() -> bool,
    ) -> Result<Option<Vec<usize>>, KernelError> {
        let router = Router {
            cost: self.cost,
            roads: &self.roads,
            built: &self.built,
        };
        let [fx, fy] = self.frame.index_centre_m(from);
        let blocked = |c: usize| {
            self.barrier.blocks(c)
                || within.is_some_and(|r| {
                    let [x, y] = self.frame.index_centre_m(c);
                    libm::hypot(x - fx, y - fy) > r
                })
        };
        router.route_to_nearest(from, road_class(class), merge, is_target, &blocked, cancel)
    }

    /// Records a laid way: its cells and bridges count as streets from now on.
    pub(super) fn mark(&mut self, cells: &[usize]) {
        route::mark(cells, self.cost, &mut self.roads, &mut self.built);
    }

    /// Whether the straight extension `a`-`b` enters no wall cell outside a gate.
    pub(super) fn clear(&self, a: Point, b: Point) -> bool {
        self.barrier.clear(a, b)
    }
}

/// The squared distance between two lattice points, in units².
fn dist2(a: Point, b: Point) -> i128 {
    let dx = i128::from(a.x) - i128::from(b.x);
    let dy = i128::from(a.y) - i128::from(b.y);
    dx * dx + dy * dy
}

/// The node of `graph` nearest to `p` within `snap_m`, ties to the smaller point.
fn node_within(graph: &StreetGraph, p: Point, snap_m: f64) -> Option<Point> {
    graph
        .nodes
        .iter()
        .map(|n| (dist2(p, n.at), n.at))
        .filter(|&(_, q)| within_m(p, q, snap_m))
        .min()
        .map(|(_, q)| q)
}

/// Whether `a` and `b` lie within `m` metres.
fn within_m(a: Point, b: Point, m: f64) -> bool {
    let (a, b) = (point_m(a), point_m(b));
    libm::hypot(a[0] - b[0], a[1] - b[1]) <= m
}

/// Where a free end at `p` extends to (Parish & Müller): the nearest node within `snap_m`, else
/// the nearest point of a street within `snap_m`; `None` when neither is that close.
pub(super) fn snap(graph: &StreetGraph, p: Point, snap_m: f64) -> Option<Point> {
    node_within(graph, p, snap_m).or_else(|| {
        graph
            .nearest(p)
            .map(|(_, q)| q)
            .filter(|&q| within_m(p, q, snap_m))
    })
}

/// How far, in cells, the nearest street may lie from the centre of a street cell: half the
/// widest street plus a cell diagonal is far less; beyond it the graph and the street cells
/// disagree.
const JOIN_LIMIT_CELLS: f64 = 8.0;

/// Where the end at `p`, the centre of a street cell of `frame`, joins its street: the nearest
/// node within `snap_m`, else the nearest point of a street, which noding joins. `None` for an
/// empty graph, or when that point lies more than [`JOIN_LIMIT_CELLS`] cells away (the street
/// cells and the graph disagree; a debug build stops there).
pub(super) fn join(graph: &StreetGraph, frame: &MapFrame, p: Point, snap_m: f64) -> Option<Point> {
    let q = node_within(graph, p, snap_m).or_else(|| graph.nearest(p).map(|(_, q)| q))?;
    let near = within_m(p, q, JOIN_LIMIT_CELLS * frame.cell_m);
    debug_assert!(
        near,
        "the street cell at {p:?} has its street {q:?} too far away"
    );
    near.then_some(q)
}
