//! What the ground says about a planned street (spec P29 §5.7): the zone, the water, the wall
//! and the discs around degenerate points, prepared once per stage.
//!
//! The disc test is per cell: a point is in a disc when its cell's centre lies closer than
//! `degenerate_clear_m` to the centre of a cell near a degenerate point
//! ([`TensorField::degenerate`]), by the exact distance transform.

use crate::grid::Grid;
use crate::kernels::KernelError;
use crate::kernels::distance::distance;
use crate::kernels::geometry::lattice::{Point, point_m};
use crate::kernels::num;
use crate::stages::settlement::barrier::{Barrier, walk};
use crate::stages::settlement::route::{is_lake, is_river};
use crate::stages::settlement::zone::ZoneArea;
use crate::world::MapFrame;

use super::field::TensorField;

/// What the cells a segment passes hold.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Passed {
    /// A lake cell (water 3 and above).
    pub lake: bool,
    /// A stream or river cell (water 1 or 2).
    pub river: bool,
    /// A cell in the disc around a degenerate point.
    pub disc: bool,
}

/// The ground of a planned zone.
#[derive(Debug, Clone)]
pub(super) struct Ground {
    frame: MapFrame,
    zone: ZoneArea,
    water: Grid<u8>,
    barrier: Barrier,
    /// The distance from the nearest cell near a degenerate point, m (infinite without one).
    degenerate_m: Grid<f64>,
    /// The distance from the nearest water cell, m (infinite without one).
    water_m: Grid<f64>,
    clear_m: f64,
}

/// The distance from the nearest `true` cell of `mask`, m; infinite everywhere for an empty
/// mask.
fn distance_or_inf(mask: &Grid<bool>, frame: &MapFrame) -> Result<Grid<f64>, KernelError> {
    match distance(mask, frame.cell_m) {
        Ok((d, _)) => Ok(d),
        Err(KernelError::EmptyMask) => Ok(Grid::filled(frame.rows, frame.cols, f64::INFINITY)),
        Err(e) => Err(e),
    }
}

impl Ground {
    /// The ground of `zone` on `frame` with the water classes `water`, the wall's `barrier`,
    /// and discs of `clear_m` around the degenerate points of `field`.
    ///
    /// # Errors
    /// The distance kernel's errors other than an empty mask.
    pub(super) fn new(
        frame: &MapFrame,
        zone: ZoneArea,
        water: &Grid<u8>,
        barrier: Barrier,
        field: &TensorField,
        clear_m: f64,
    ) -> Result<Self, KernelError> {
        Ok(Self {
            frame: *frame,
            zone,
            water: water.clone(),
            barrier,
            degenerate_m: distance_or_inf(&field.degenerate(), frame)?,
            water_m: distance_or_inf(&water.map(|w| w != 0), frame)?,
            clear_m,
        })
    }

    /// The flat index of the cell holding `p`, clamped into the frame.
    fn cell(&self, p: Point) -> usize {
        self.frame.index_at_m(point_m(p))
    }

    /// Whether `p` lies in the zone.
    pub(super) fn in_zone(&self, p: Point) -> bool {
        self.zone.holds_m(point_m(p))
    }

    /// Whether `p`'s cell is a stream or river cell.
    pub(super) fn is_river(&self, p: Point) -> bool {
        matches!(self.water.as_slice()[self.cell(p)], 1 | 2)
    }

    /// Whether the straight segment `a`-`b` enters no wall cell outside a gate.
    pub(super) fn wall_clear(&self, a: Point, b: Point) -> bool {
        self.barrier.clear(a, b)
    }

    /// What the cells of the segment `a`-`b` hold.
    pub(super) fn passed(&self, a: Point, b: Point) -> Passed {
        let mut out = Passed::default();
        walk(&self.frame, a, b, &mut |i| {
            let w = self.water.as_slice()[i];
            out.lake |= is_lake(w);
            out.river |= is_river(w);
            out.disc |= self.degenerate_m.as_slice()[i] < self.clear_m;
        });
        out
    }

    /// Whether a line may start at `p`: in the zone, on dry ground outside the wall's cells and
    /// outside every disc.
    pub(super) fn seed_ok(&self, p: Point) -> bool {
        let i = self.cell(p);
        self.in_zone(p)
            && self.water.as_slice()[i] == 0
            && !self.barrier.blocks(i)
            && self.degenerate_m.as_slice()[i] >= self.clear_m
    }

    /// The distance of `p` from the nearest degenerate point or water, m.
    pub(super) fn clearance_m(&self, p: Point) -> f64 {
        let i = self.cell(p);
        num::min(self.degenerate_m.as_slice()[i], self.water_m.as_slice()[i])
    }
}
