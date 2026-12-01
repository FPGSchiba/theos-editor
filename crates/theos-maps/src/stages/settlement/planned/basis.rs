//! The basis fields of the tensor field (spec P29 §5.7) and what each one hangs off.
//!
//! A basis gives, at a cell centre, a direction (the street direction it asks for) and a
//! distance to its anchor; its tensor there is `weight · exp(−d² / (2 · decay_m²)) · strength ·
//! (cos 2θ, sin 2θ)`. An infinite `decay_m` means no decay.
//!
//! | Basis | Direction | Anchor (distance `d`) |
//! | --- | --- | --- |
//! | `Grid { angle }` | `angle` | the nearest main street (none: `d = 0`) |
//! | `GridAlongMain` | the nearest main street's segment | that street (none: no tensor) |
//! | `Radial { at }` | around `at` (circles) | `at` (no tensor at `at` itself) |
//! | `Height` | along the contour, strength `min(1, slope / 0.12)` | as `Grid` |
//! | `Boundary` | along the nearest shore or wall segment | that shore or wall (none: no tensor) |
//!
//! Directions of the main streets and the wall come from rasterising their segments: each cell
//! a segment passes keeps that segment's direction (the first segment in edge order wins). The
//! nearest such cell, and the nearest water cell, come from the exact distance transform
//! (`kernels::distance`).

use crate::grid::Grid;
use crate::kernels::distance::distance;
use crate::kernels::geometry::lattice::{Point, point_m};
use crate::kernels::{diff, num};
use crate::stages::settlement::graph::{StreetClass, StreetGraph};
use crate::stages::settlement::values::Wall;
use crate::world::MapFrame;

/// The slope at which the `height` basis reaches its full strength (the probe's value, §4.3).
const HEIGHT_FULL_SLOPE: f64 = 0.12;

/// A basis field of the tensor field (spec P29 §5.7). Each comes with a weight and a decay
/// distance (`decay_m`, the deviation of its Gaussian).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Basis {
    /// Straight streets at `angle` radians (x east, y south), decaying away from the main
    /// streets.
    Grid {
        /// The street direction, radians from east towards south.
        angle: f64,
    },
    /// Streets along the nearest main street (`align = "main-street"`).
    GridAlongMain,
    /// Ring streets around a centre.
    Radial {
        /// The centre `[x, y]`, m.
        at: [f64; 2],
    },
    /// Streets along the contours, decaying away from the main streets.
    Height,
    /// Streets along water shores and the wall.
    Boundary,
}

/// The tensor `(cos 2θ, sin 2θ)` of the direction `v`, without trigonometry; `None` for a zero
/// vector.
pub(super) fn tensor_of(v: [f64; 2]) -> Option<(f64, f64)> {
    let n2 = v[0] * v[0] + v[1] * v[1];
    if n2 > 0.0 {
        Some(((v[0] * v[0] - v[1] * v[1]) / n2, 2.0 * v[0] * v[1] / n2))
    } else {
        None
    }
}

/// The Gaussian decay at distance `d_m`.
fn decay(d_m: f64, decay_m: f64) -> f64 {
    libm::exp(-(d_m * d_m) / (2.0 * decay_m * decay_m))
}

/// The nearest cell of a set, per cell: its distance and flat index.
struct Nearest {
    dist: Grid<f64>,
    index: Grid<u32>,
}

impl Nearest {
    /// The nearest `true` cell of `mask`; `None` when it has none.
    fn of(mask: &Grid<bool>, cell_m: f64) -> Option<Self> {
        distance(mask, cell_m)
            .ok()
            .map(|(dist, index)| Self { dist, index })
    }

    /// The distance from cell `i`, m, and the flat index of its nearest cell.
    fn at(&self, i: usize) -> (f64, usize) {
        (
            self.dist.as_slice()[i],
            num::to_usize(self.index.as_slice()[i]),
        )
    }
}

/// Cells passed by line segments, each with the direction of its first segment.
struct LineCells {
    mask: Grid<bool>,
    dir: Vec<[f64; 2]>,
}

impl LineCells {
    fn new(frame: &MapFrame) -> Self {
        Self {
            mask: Grid::filled(frame.rows, frame.cols, false),
            dir: vec![[0.0, 0.0]; frame.cells()],
        }
    }

    /// Marks the cells the polyline passes, walked in steps of at most a quarter cell.
    fn add(&mut self, frame: &MapFrame, line: &[Point]) {
        for pair in line.windows(2) {
            let (from, to) = (point_m(pair[0]), point_m(pair[1]));
            let delta = [to[0] - from[0], to[1] - from[1]];
            let len = libm::hypot(delta[0], delta[1]);
            if len <= 0.0 {
                continue;
            }
            let steps = num::to_index(len / (0.25 * frame.cell_m), usize::MAX) + 1;
            for k in 0..=steps {
                let frac = num::to_f64(k) / num::to_f64(steps);
                let at = [from[0] + frac * delta[0], from[1] + frac * delta[1]];
                let col = num::to_index(at[0] / frame.cell_m, frame.cols);
                let row = num::to_index(at[1] / frame.cell_m, frame.rows);
                let cell = self.mask.index(row, col);
                if !self.mask.as_slice()[cell] {
                    self.mask.as_mut_slice()[cell] = true;
                    self.dir[cell] = delta;
                }
            }
        }
    }
}

/// Everything the bases read, prepared once per field.
pub(super) struct Anchors {
    frame: MapFrame,
    /// The main streets' cells and their directions, and the nearest one per cell.
    main: Option<(LineCells, Nearest)>,
    /// The wall's cells and directions (the water cells have none), and the nearest shore or
    /// wall cell per cell.
    boundary: Option<(LineCells, Nearest)>,
    /// The height gradient `(d/dy, d/dx)`.
    slope: (Grid<f64>, Grid<f64>),
}

impl Anchors {
    /// Prepares the anchors of `frame` from the terrain, the street graph and the wall.
    pub(super) fn new(
        height: &Grid<f64>,
        water: &Grid<u8>,
        graph: &StreetGraph,
        wall: Option<&Wall>,
        frame: &MapFrame,
    ) -> Self {
        let mut main = LineCells::new(frame);
        for edge in graph
            .edges
            .iter()
            .filter(|e| e.class == StreetClass::MainStreet)
        {
            main.add(frame, &edge.line);
        }
        let main = Nearest::of(&main.mask, frame.cell_m).map(|n| (main, n));
        let mut boundary = LineCells::new(frame);
        if let Some(wall) = wall {
            let mut ring = wall.ring.clone();
            ring.extend(wall.ring.first().copied());
            boundary.add(frame, &ring);
        }
        for (i, cell) in boundary.mask.as_mut_slice().iter_mut().enumerate() {
            *cell |= water.as_slice().get(i).is_some_and(|&w| w != 0);
        }
        let boundary = Nearest::of(&boundary.mask, frame.cell_m).map(|n| (boundary, n));
        Self {
            frame: *frame,
            main,
            boundary,
            slope: diff::gradient(height, frame.cell_m),
        }
    }

    /// The tensor of `basis` at cell `cell`, before its weight and decay, and the distance to
    /// its anchor; `None` where it gives no tensor.
    fn tensor(&self, basis: Basis, cell: usize) -> Option<((f64, f64), f64)> {
        let here = self.centre(cell);
        let main_dist = self.main.as_ref().map_or(0.0, |(_, near)| near.at(cell).0);
        match basis {
            Basis::Grid { angle } => {
                Some(((libm::cos(2.0 * angle), libm::sin(2.0 * angle)), main_dist))
            }
            Basis::GridAlongMain => {
                let (cells, near) = self.main.as_ref()?;
                let (dist, nearest) = near.at(cell);
                Some((tensor_of(cells.dir[nearest])?, dist))
            }
            Basis::Radial { at } => {
                let out = [here[0] - at[0], here[1] - at[1]];
                Some((tensor_of([-out[1], out[0]])?, libm::hypot(out[0], out[1])))
            }
            Basis::Height => {
                let gy = self.slope.0.as_slice().get(cell).copied().unwrap_or(0.0);
                let gx = self.slope.1.as_slice().get(cell).copied().unwrap_or(0.0);
                let strength = num::min(1.0, libm::hypot(gx, gy) / HEIGHT_FULL_SLOPE);
                let (ta, tb) = tensor_of([-gy, gx])?;
                Some(((strength * ta, strength * tb), main_dist))
            }
            Basis::Boundary => {
                let (cells, near) = self.boundary.as_ref()?;
                let (dist, nearest) = near.at(cell);
                let wall_dir = cells.dir[nearest];
                if wall_dir != [0.0, 0.0] {
                    return Some((tensor_of(wall_dir)?, dist));
                }
                let shore = self.centre(nearest);
                let normal = [here[0] - shore[0], here[1] - shore[1]];
                Some((tensor_of([-normal[1], normal[0]])?, dist))
            }
        }
    }

    /// The centre of the cell with flat index `cell`, m.
    fn centre(&self, cell: usize) -> [f64; 2] {
        self.frame
            .centre_m(cell / self.frame.cols, cell % self.frame.cols)
    }

    /// The weighted sum of `bases` at cell `i`, as `(a, b)`.
    pub(super) fn sum(&self, bases: &[(Basis, f64, f64)], i: usize) -> (f64, f64) {
        let (mut a, mut b) = (0.0, 0.0);
        for &(basis, weight, decay_m) in bases {
            if let Some(((ta, tb), d)) = self.tensor(basis, i) {
                let w = weight * decay(d, decay_m);
                a += w * ta;
                b += w * tb;
            }
        }
        (num::canonical(a), num::canonical(b))
    }
}
