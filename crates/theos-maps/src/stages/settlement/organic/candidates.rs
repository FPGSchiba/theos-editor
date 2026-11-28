//! Step 1 of spec P29 §5.7: candidate points. A fixed budget of cells is drawn from the
//! stage's random stream; each is kept with probability `interest` (clamped to [0, 1]) when it
//! lies in the zone and at least `spacing_m` from every street.

use crate::grid::Grid;
use crate::kernels::KernelError;
use crate::kernels::distance::distance;
use crate::kernels::geometry::lattice::{Point, point_m};
use crate::kernels::num;
use crate::rng::StageRng;
use crate::stages::settlement::values::Zone;
use crate::world::MapFrame;

/// One drawn cell and the uniform number that decides whether it is kept.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Draw {
    /// The cell.
    pub cell: usize,
    /// A number in `[0, 1)`; the cell is kept when it is below the cell's interest.
    pub u: f64,
}

/// The `attempts` draws over a grid of `cells` cells, in a fixed order: each a cell
/// (`below(cells)`) and then its number (`uniform`). Exactly `attempts` cells are drawn, so the
/// work of the stage is bounded whatever is kept.
pub(super) fn draw(rng: &mut StageRng, attempts: u32, cells: usize) -> Vec<Draw> {
    let n = u64::try_from(cells).unwrap_or(u64::MAX);
    (0..attempts)
        .map(|_| {
            let cell = usize::try_from(rng.below(n)).unwrap_or(0);
            let u = rng.uniform();
            Draw { cell, u }
        })
        .collect()
}

/// Whether the draw is kept on `interest`: `u` below the interest clamped to [0, 1].
pub(super) fn kept(d: Draw, interest: &Grid<f64>) -> bool {
    let p = num::min(num::max(interest.as_slice()[d.cell], 0.0), 1.0);
    d.u < p
}

/// The cells of a zone: centre distance from the zone's centre in `[inner_m, outer_m)`.
#[derive(Debug, Clone)]
pub(super) struct ZoneArea {
    /// The centre, m.
    centre: [f64; 2],
    /// The inner radius, m.
    inner: f64,
    /// The outer radius, m; infinite for the frame.
    outer: f64,
}

impl ZoneArea {
    /// The whole frame.
    pub(super) fn everywhere() -> Self {
        Self {
            centre: [0.0, 0.0],
            inner: 0.0,
            outer: f64::INFINITY,
        }
    }

    /// The ring of `zone` around `centre`.
    pub(super) fn ring(zone: &Zone, centre: Point) -> Self {
        Self {
            centre: point_m(centre),
            inner: zone.inner_m,
            outer: zone.outer_m.unwrap_or(f64::INFINITY),
        }
    }

    /// Whether the centre of `cell` lies in the zone.
    pub(super) fn holds(&self, frame: &MapFrame, cell: usize) -> bool {
        if self.outer.is_infinite() && self.inner <= 0.0 {
            return true;
        }
        let [x, y] = frame.index_centre_m(cell);
        let d = libm::hypot(x - self.centre[0], y - self.centre[1]);
        d >= self.inner && d < self.outer
    }
}

/// The cells closer than the spacing to a street, kept up to date as streets are laid.
#[derive(Debug, Clone)]
pub(super) struct Spacing {
    near: Grid<bool>,
    frame: MapFrame,
    /// The spacing, m.
    least_m: f64,
}

impl Spacing {
    /// The cells closer than `spacing_m` to a cell of `streets` (the distance transform between
    /// cell centres).
    ///
    /// # Errors
    /// The errors of the distance kernel other than an empty mask.
    pub(super) fn new(
        streets: &Grid<bool>,
        frame: &MapFrame,
        spacing_m: f64,
    ) -> Result<Self, KernelError> {
        let near = match distance(streets, frame.cell_m) {
            Ok((d, _)) => d.map(|d| d < spacing_m),
            Err(KernelError::EmptyMask) => Grid::filled(frame.rows, frame.cols, false),
            Err(e) => return Err(e),
        };
        Ok(Self {
            near,
            frame: *frame,
            least_m: spacing_m,
        })
    }

    /// Whether `cell` lies at least the spacing from every street.
    pub(super) fn clear(&self, cell: usize) -> bool {
        !self.near.as_slice()[cell]
    }

    /// Marks the cells closer than the spacing plus `half_width_m` to the cells of `street`.
    pub(super) fn mark(&mut self, street: &[usize], half_width_m: f64) {
        let reach_m = self.least_m + half_width_m;
        let cell_m = self.frame.cell_m;
        let reach = num::to_index(libm::ceil(reach_m / cell_m), usize::MAX);
        let (rows, cols) = (self.frame.rows, self.frame.cols);
        for &s in street {
            let (r, c) = (s / cols, s % cols);
            for rr in r.saturating_sub(reach)..=(r + reach).min(rows - 1) {
                for cc in c.saturating_sub(reach)..=(c + reach).min(cols - 1) {
                    let dr = num::to_f64(rr.abs_diff(r)) * cell_m;
                    let dc = num::to_f64(cc.abs_diff(c)) * cell_m;
                    if libm::hypot(dr, dc) < reach_m {
                        self.near.set(rr, cc, true);
                    }
                }
            }
        }
    }
}
