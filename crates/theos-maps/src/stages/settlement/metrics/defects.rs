//! The defect metrics of spec §5.13, measured on the rasters of the map's own grid so they mean
//! the same on 0.3.0's output (CE-78.3). The definitions are pinned to the reference driver
//! (`research/P29-settlements/settle_baseline.py`):
//!
//! - a footprint covers the cells whose centres lie inside its polygon or on its boundary
//!   (`kernels::geometry::raster::cells_of`); one with no cell counts as a building and fails
//!   access;
//! - `street_components` are the 8-connected parts of the `streets` raster;
//! - `entries_connected`: the centre and each entry map to the nearest street cell (squared
//!   distance between cell centres, ties to the smallest row, then column); an entry is joined
//!   when its street cell has the centre's street cell's label.

use crate::grid::Grid;
use crate::kernels::labels::{Connectivity, labels};
use crate::kernels::num;
use crate::world::MapFrame;

/// The rasters the footprints are measured on.
pub(super) struct Ground<'a> {
    /// The frame of the rasters.
    pub frame: MapFrame,
    /// The `streets` raster: 0 where no street is.
    pub streets: &'a Grid<u8>,
    /// The `water` classes: 0 where dry.
    pub water: &'a Grid<u8>,
    /// The slope of `height` (`kernels::diff::slope`).
    pub slope: &'a Grid<f64>,
}

/// The rules of the footprint metrics.
#[derive(Debug, Clone, Copy)]
pub(super) struct Rules {
    /// How far a street cell may lie from a footprint cell, m.
    pub access_m: f64,
    /// A footprint whose mean slope is above this is steep.
    pub max_slope: f64,
}

/// What the footprints measure.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Defects {
    /// The buildings, footprints without a cell included.
    pub buildings: usize,
    /// Buildings with a street cell within reach.
    pub accessible: usize,
    /// Buildings with a footprint cell on water.
    pub on_water: usize,
    /// Buildings with a footprint cell on a street cell.
    pub on_street: usize,
    /// Buildings whose mean slope exceeds the limit.
    pub steep: usize,
    /// Cells covered by more than one footprint.
    pub overlap_cells: usize,
}

/// The offsets `(dr, dc)` of the cells within `access_m` of a cell: the squared offset against
/// `(access_m / cell_m)²`, both counted in cells, so the comparison is exact for whole-cell
/// reaches such as 12 m on a 4 m grid.
fn reach(frame: &MapFrame, access_m: f64) -> Vec<(isize, isize)> {
    let cells = access_m / frame.cell_m;
    let limit = cells * cells;
    let widest = frame.rows.max(frame.cols) + 1;
    let r = isize::try_from(num::to_index(cells, widest)).unwrap_or(0);
    let mut out = Vec::new();
    for dr in -r..=r {
        for dc in -r..=r {
            if num::to_f64((dr * dr + dc * dc).unsigned_abs()) <= limit {
                out.push((dr, dc));
            }
        }
    }
    out
}

/// Measures `footprints` (the cells of each building) on `ground`.
pub(super) fn measure(footprints: &[Vec<usize>], ground: &Ground<'_>, rules: Rules) -> Defects {
    let offsets = reach(&ground.frame, rules.access_m);
    let mut covered = vec![0_u32; ground.frame.cells()];
    let mut out = Defects::default();
    for cells in footprints {
        out.buildings += 1;
        if cells.is_empty() {
            continue;
        }
        let near = cells.iter().any(|&i| {
            let (r, c) = ground.streets.cell(i);
            offsets.iter().any(|&d| {
                ground
                    .streets
                    .neighbour_at(r, c, d)
                    .is_some_and(|j| ground.streets.as_slice()[j] != 0)
            })
        });
        let slope: f64 = cells.iter().map(|&i| ground.slope.as_slice()[i]).sum();
        out.accessible += usize::from(near);
        out.steep += usize::from(slope / num::to_f64(cells.len()) > rules.max_slope);
        out.on_water += usize::from(cells.iter().any(|&i| ground.water.as_slice()[i] != 0));
        out.on_street += usize::from(cells.iter().any(|&i| ground.streets.as_slice()[i] != 0));
        for &i in cells {
            covered[i] += 1;
        }
    }
    out.overlap_cells = covered.iter().filter(|&&n| n > 1).count();
    out
}

/// The street cells joined into parts, 8-connected.
pub(super) struct Parts {
    /// The label of every cell, 0 off the streets.
    labels: Grid<u32>,
    /// The number of parts.
    pub count: u32,
    /// The street cells, ascending.
    cells: Vec<usize>,
}

impl Parts {
    /// The parts of the `streets` raster.
    pub fn of(streets: &Grid<u8>) -> Self {
        let (labels, count) = labels(&streets.map(|v| v != 0), Connectivity::Eight);
        let cells = (0..streets.len())
            .filter(|&i| streets.as_slice()[i] != 0)
            .collect();
        Self {
            labels,
            count,
            cells,
        }
    }

    /// The label of the street cell nearest to `cell`; `None` without streets.
    fn label_near(&self, cell: usize) -> Option<u32> {
        let (r, c) = self.labels.cell(cell);
        let mut best: Option<(usize, usize)> = None;
        for &i in &self.cells {
            let (sr, sc) = self.labels.cell(i);
            let d2 = sr.abs_diff(r).pow(2) + sc.abs_diff(c).pow(2);
            // Ascending cells: the first of equal distances has the smallest (row, col).
            if best.is_none_or(|(d, _)| d2 < d) {
                best = Some((d2, i));
            }
        }
        best.map(|(_, i)| self.labels.as_slice()[i])
    }

    /// The share of `entries` (cells) joined to `centre` (a cell) through the streets; 1 when
    /// there are no entries, 0 when there are entries and no streets.
    pub fn joined_share(&self, centre: usize, entries: &[usize]) -> f64 {
        if entries.is_empty() {
            return 1.0;
        }
        let Some(home) = self.label_near(centre) else {
            return 0.0;
        };
        let joined = entries
            .iter()
            .filter(|&&e| self.label_near(e) == Some(home))
            .count();
        num::to_f64(joined) / num::to_f64(entries.len())
    }
}
