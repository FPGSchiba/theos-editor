//! Which side of the wall each cell lies on, and where streets cross it, on the grid: shared by
//! the gates (`gates`) and the checks (`checks`), so both count crossings alike.
//!
//! The ring's cells are the cells its segments pass (`barrier::walk`, both side cells at a
//! diagonal move, so they form a 4-connected barrier). The inside is the 4-connected component of
//! the other cells that holds the centre's cell; every other cell is outside. A street's cells
//! form a 4-connected path (`barrier::walk4`), so each change between inside and outside along it
//! passes ring cells: one crossing. A way is walked as one path across the edges it follows
//! (`routes`), so a crossing at a node between two edges counts once.

use crate::grid::Grid;
use crate::kernels::geometry::lattice::{LatticeError, Point, point_m, snap};
use crate::kernels::labels::{Connectivity, labels};
use crate::stages::settlement::barrier::{walk, walk4};
use crate::stages::settlement::graph::Edge;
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
    /// The centroid of the ring cells passed.
    pub(super) at: Point,
    /// The ring cells passed, at least one.
    pub(super) cells: Vec<usize>,
    /// The line id of the edge at the middle ring cell.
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

    /// The crossings of the 4-connected cell path along the polylines `lines` (each with its
    /// line id, in order along the way): one at each change between inside and outside, at the
    /// run of ring cells between them.
    ///
    /// # Errors
    /// [`LatticeError`] for a frame beyond the lattice.
    pub(super) fn crossings(
        &self,
        lines: &[(&[Point], u32)],
    ) -> Result<Vec<Crossing>, LatticeError> {
        let mut cells: Vec<(usize, u32)> = Vec::new();
        for &(line, id) in lines {
            for pair in line.windows(2) {
                walk4(&self.frame, pair[0], pair[1], &mut |i| {
                    if cells.last().map(|c| c.0) != Some(i) {
                        cells.push((i, id));
                    }
                });
            }
        }
        let mut found = Vec::new();
        let mut last: Option<Side> = None;
        let mut run: Vec<(usize, u32)> = Vec::new();
        for &(cell, id) in &cells {
            match self.of(cell) {
                Side::Ring => run.push((cell, id)),
                side => {
                    if let Some(before) = last
                        && before != side
                    {
                        let run = if run.is_empty() {
                            vec![(cell, id)]
                        } else {
                            run.clone()
                        };
                        found.push(self.crossing(&run)?);
                    }
                    run.clear();
                    last = Some(side);
                }
            }
        }
        Ok(found)
    }

    /// The first and the last side other than the ring along `lines`, as for [`Self::crossings`].
    pub(super) fn ends(&self, lines: &[(&[Point], u32)]) -> (Option<Side>, Option<Side>) {
        let mut sides = Vec::new();
        for &(line, _) in lines {
            for pair in line.windows(2) {
                walk4(&self.frame, pair[0], pair[1], &mut |i| {
                    sides.push(self.of(i));
                });
            }
        }
        let off = |s: &&Side| **s != Side::Ring;
        (
            sides.iter().find(off).copied(),
            sides.iter().rev().find(off).copied(),
        )
    }

    /// The crossing through the ring cells `run` (not empty), each with its line id: at the
    /// centroid of their centres, found on the line of the middle cell.
    fn crossing(&self, run: &[(usize, u32)]) -> Result<Crossing, LatticeError> {
        let count = crate::kernels::num::to_f64(run.len());
        let (mut x, mut y) = (0.0, 0.0);
        for &(cell, _) in run {
            let [cx, cy] = self.frame.index_centre_m(cell);
            x += cx;
            y += cy;
        }
        Ok(Crossing {
            at: Point::new(snap(x / count)?, snap(y / count)?),
            cells: run.iter().map(|c| c.0).collect(),
            line: run[run.len() / 2].1,
        })
    }

    /// The lattice point at the centre of `cell`.
    ///
    /// # Errors
    /// [`LatticeError`] for a frame beyond the lattice.
    pub(super) fn centre(&self, cell: usize) -> Result<Point, LatticeError> {
        let [x, y] = self.frame.index_centre_m(cell);
        Ok(Point::new(snap(x)?, snap(y)?))
    }
}
