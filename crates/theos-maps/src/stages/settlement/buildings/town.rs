//! What the rules of `buildings` share, built once per run: the street segments by line id, the
//! main streets, the slope and the domination of the ground, and the points the landmark rules
//! measure from.

use std::collections::{BTreeMap, BTreeSet};

use crate::grid::Grid;
use crate::kernels::diff::slope;
use crate::kernels::geometry::lattice::{LatticeError, Point, point_m};
use crate::kernels::geometry::raster::cell_of;
use crate::kernels::num;
use crate::stages::settlement::blocks::facing::width_units;
use crate::stages::settlement::graph::{StreetClass, StreetGraph};
use crate::world::MapFrame;

use super::footprints::Segment;

/// How far an edge may lie beyond a street band and still face it, lattice units (one unit of
/// the facing test plus the parcels' one-unit slivers).
const TOLERANCE: i128 = 2;

/// The radius of the neighbourhood domination compares a cell with, m.
const DOMINATION_RADIUS_M: f64 = 60.0;

/// The inputs every rule reads.
pub(super) struct Town {
    /// The frame.
    pub frame: MapFrame,
    /// The street segments by line id, with the reach of their band.
    pub segments: BTreeMap<u32, Vec<Segment>>,
    /// The line ids of the main streets.
    pub main: BTreeSet<u32>,
    /// The water classes.
    pub water: Grid<u8>,
    /// The slope of `height`.
    pub slope: Grid<f64>,
    /// The height of each cell above the mean of its neighbourhood (Emilien's domination).
    pub domination: Grid<f64>,
    /// The centre of the town.
    pub centre: Point,
    /// The radius of the built-up area, m.
    pub r_built_m: f64,
}

impl Town {
    /// The shared inputs of a run.
    ///
    /// # Errors
    /// [`LatticeError`] for a street width beyond the lattice.
    pub fn new(
        frame: MapFrame,
        graph: &StreetGraph,
        height: &Grid<f64>,
        water: Grid<u8>,
        centre: Point,
        r_built_m: f64,
    ) -> Result<Self, LatticeError> {
        let mut segments: BTreeMap<u32, Vec<Segment>> = BTreeMap::new();
        let mut main = BTreeSet::new();
        for edge in &graph.edges {
            let reach = i128::from((width_units(edge.width_m)? + 1) / 2) + TOLERANCE;
            if edge.class == StreetClass::MainStreet {
                main.insert(edge.id);
            }
            let list = segments.entry(edge.id).or_default();
            for pair in edge.line.windows(2).filter(|pair| pair[0] != pair[1]) {
                list.push(Segment {
                    from: pair[0],
                    to: pair[1],
                    reach,
                });
            }
        }
        Ok(Self {
            frame,
            segments,
            main,
            water,
            slope: slope(height, frame.cell_m),
            domination: domination(height, frame.cell_m),
            centre,
            r_built_m,
        })
    }

    /// The domination at `p`, `None` outside the frame.
    pub fn domination_at(&self, p: Point) -> Option<f64> {
        cell_of(p, &self.frame).map(|i| self.domination.as_slice()[i])
    }

    /// The distance from `p` to the nearest main street, m (infinite without one).
    pub fn to_main_m(&self, p: Point) -> f64 {
        let p = point_m(p);
        let mut best = f64::INFINITY;
        for id in &self.main {
            for s in self.segments.get(id).into_iter().flatten() {
                best = num::min(best, segment_distance(p, point_m(s.from), point_m(s.to)));
            }
        }
        best
    }
}

/// The distance from `p` to the segment `a`-`b`, m.
fn segment_distance(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 {
        num::max(
            0.0,
            num::min(1.0, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2),
        )
    } else {
        0.0
    };
    libm::hypot(p[0] - (a[0] + t * dx), p[1] - (a[1] + t * dy))
}

/// Each cell's height minus the mean height of the square of cells within
/// [`DOMINATION_RADIUS_M`] around it (clipped to the frame), by a summed-area table.
fn domination(height: &Grid<f64>, cell_m: f64) -> Grid<f64> {
    let (rows, cols) = (height.rows(), height.cols());
    let k = num::to_index(libm::ceil(DOMINATION_RADIUS_M / cell_m), usize::MAX);
    let mut sums = vec![0.0_f64; (rows + 1) * (cols + 1)];
    for r in 0..rows {
        for c in 0..cols {
            sums[(r + 1) * (cols + 1) + c + 1] =
                height.get(r, c) + sums[r * (cols + 1) + c + 1] + sums[(r + 1) * (cols + 1) + c]
                    - sums[r * (cols + 1) + c];
        }
    }
    let mut out = Grid::filled(rows, cols, 0.0);
    for r in 0..rows {
        let (r0, r1) = (r.saturating_sub(k), (r + k + 1).min(rows));
        for c in 0..cols {
            let (c0, c1) = (c.saturating_sub(k), (c + k + 1).min(cols));
            let total = sums[r1 * (cols + 1) + c1]
                - sums[r0 * (cols + 1) + c1]
                - sums[r1 * (cols + 1) + c0]
                + sums[r0 * (cols + 1) + c0];
            let count = num::to_f64((r1 - r0) * (c1 - c0));
            out.set(r, c, height.get(r, c) - total / count);
        }
    }
    out
}
