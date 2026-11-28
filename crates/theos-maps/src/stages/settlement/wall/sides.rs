//! Which side of the wall each cell lies on, and where streets cross it, on the grid: shared by
//! the gates (`gates`) and the checks (`checks`), so both count crossings alike.
//!
//! The ring's cells are the cells its segments pass (`barrier::walk`, both side cells at a
//! diagonal move, so they form a 4-connected barrier). The inside is the 4-connected component of
//! the other cells that holds the centre's cell; every other cell is outside. A street's cells
//! form a 4-connected path (`barrier::walk4`), so each change between inside and outside along it
//! passes ring cells: one crossing. Where an edge ends on a ring cell at a node, the crossing is
//! counted at the node from the sides of the edges that meet there.

use std::collections::{BTreeMap, BTreeSet};

use crate::grid::Grid;
use crate::kernels::geometry::lattice::{Point, point_m};
use crate::kernels::labels::{Connectivity, labels};
use crate::stages::settlement::barrier::{walk, walk4};
use crate::stages::settlement::graph::{Edge, StreetGraph};
use crate::world::MapFrame;

/// Where a cell lies against the wall.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Side {
    /// Inside the ring.
    In,
    /// Outside the ring.
    Out,
    /// On the ring.
    Ring,
}

/// The sides of the cells of a frame.
#[derive(Debug, Clone)]
pub(super) struct Sides {
    frame: MapFrame,
    side: Vec<Side>,
}

/// A street the crossings are counted for: its parent road, or its line id without one.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Street {
    /// The parent road the main street continues.
    Entry(String),
    /// A street without an entry, by its line id.
    Line(u32),
}

impl Street {
    /// The street of `edge`.
    pub(super) fn of(edge: &Edge) -> Self {
        edge.entry.clone().map_or(Self::Line(edge.id), Self::Entry)
    }
}

impl std::fmt::Display for Street {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Entry(road) => write!(f, "the main street `{road}`"),
            Self::Line(id) => write!(f, "the street of line {id}"),
        }
    }
}

/// One place where a street crosses the ring.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Crossing {
    /// A point of the crossing: the centre of the middle ring cell passed, or the node.
    pub(super) at: Point,
    /// The cells of the ring passed (empty at a node).
    pub(super) cells: Vec<usize>,
    /// The line id of the edge it was found on (the smallest at a node).
    pub(super) line: u32,
}

impl Sides {
    /// The sides of the cells of `frame` against `ring`, inside being the part holding the
    /// cell of `centre`. `None` when that cell is a ring cell or its part reaches the frame's
    /// edge (the ring does not close round it).
    pub(super) fn new(frame: &MapFrame, ring: &[Point], centre: Point) -> Option<Self> {
        let n = frame.rows * frame.cols;
        let mut on_ring = Grid::filled(frame.rows, frame.cols, false);
        for (k, &a) in ring.iter().enumerate() {
            let b = ring[(k + 1) % ring.len()];
            walk(frame, a, b, &mut |i| on_ring.as_mut_slice()[i] = true);
        }
        let (parts, _) = labels(&on_ring.map(|r| !r), Connectivity::Four);
        let inside = parts.as_slice()[frame.index_at_m(point_m(centre))];
        if inside == 0 {
            return None;
        }
        let (rows, cols) = (frame.rows, frame.cols);
        let edge_part = (0..n).any(|i| {
            let (r, c) = (i / cols, i % cols);
            (r == 0 || c == 0 || r + 1 == rows || c + 1 == cols) && parts.as_slice()[i] == inside
        });
        if edge_part {
            return None;
        }
        let side = (0..n)
            .map(|i| match parts.as_slice()[i] {
                0 => Side::Ring,
                p if p == inside => Side::In,
                _ => Side::Out,
            })
            .collect();
        Some(Self {
            frame: *frame,
            side,
        })
    }

    /// The side of `cell`.
    pub(super) fn of(&self, cell: usize) -> Side {
        self.side.get(cell).copied().unwrap_or(Side::Out)
    }

    /// The crossings of the ring by the edges that `keep` accepts, by street (see the
    /// [module docs](self)).
    pub(super) fn crossings(
        &self,
        graph: &StreetGraph,
        keep: impl Fn(&Edge) -> bool,
    ) -> BTreeMap<Street, Vec<Crossing>> {
        let mut out: BTreeMap<Street, Vec<Crossing>> = BTreeMap::new();
        // The sides the edges of each street show at each ring node, with their line ids.
        let mut at_nodes: BTreeMap<(Street, u32), (BTreeSet<Side>, u32)> = BTreeMap::new();
        for edge in graph.edges.iter().filter(|e| keep(e)) {
            let street = Street::of(edge);
            let cells = self.cells(&edge.line);
            let found = out.entry(street.clone()).or_default();
            let mut last: Option<Side> = None;
            let mut run: Vec<usize> = Vec::new();
            for &cell in &cells {
                match self.of(cell) {
                    Side::Ring => run.push(cell),
                    side => {
                        if let Some(before) = last
                            && before != side
                        {
                            let middle = run.get(run.len() / 2).copied().unwrap_or(cell);
                            found.push(Crossing {
                                at: self.centre(middle),
                                cells: std::mem::take(&mut run),
                                line: edge.id,
                            });
                        }
                        run.clear();
                        last = Some(side);
                    }
                }
            }
            let first = cells.iter().map(|&c| self.of(c)).find(|s| *s != Side::Ring);
            let end = cells
                .iter()
                .rev()
                .map(|&c| self.of(c))
                .find(|s| *s != Side::Ring);
            for (node, cell, side) in [(edge.a, cells.first(), first), (edge.b, cells.last(), end)]
            {
                if let (Some(&cell), Some(side)) = (cell, side)
                    && self.of(cell) == Side::Ring
                {
                    let entry = at_nodes
                        .entry((street.clone(), node))
                        .or_insert((BTreeSet::new(), edge.id));
                    entry.0.insert(side);
                    entry.1 = entry.1.min(edge.id);
                }
            }
        }
        for ((street, node), (sides, line)) in at_nodes {
            if sides.contains(&Side::In)
                && sides.contains(&Side::Out)
                && let Some(n) = graph.nodes.iter().find(|n| n.id == node)
            {
                out.entry(street).or_default().push(Crossing {
                    at: n.at,
                    cells: Vec::new(),
                    line,
                });
            }
        }
        out.retain(|_, c| !c.is_empty());
        out
    }

    /// The cells of the 4-connected path along `line`, without repeats in a row.
    fn cells(&self, line: &[Point]) -> Vec<usize> {
        let mut cells: Vec<usize> = Vec::new();
        for pair in line.windows(2) {
            walk4(&self.frame, pair[0], pair[1], &mut |i| {
                if cells.last() != Some(&i) {
                    cells.push(i);
                }
            });
        }
        cells
    }

    /// The lattice point at the centre of `cell`.
    pub(super) fn centre(&self, cell: usize) -> Point {
        let [x, y] = self.frame.index_centre_m(cell);
        let snap = |m: f64| crate::kernels::geometry::lattice::snap(m).unwrap_or_default();
        Point::new(snap(x), snap(y))
    }
}
