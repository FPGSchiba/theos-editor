//! The cells of the map grid a lattice polygon covers (ruling P8; Task 13's rule): a cell counts
//! when its centre lies inside the polygon or on its boundary (the polygon is closed). Cell
//! centres are snapped to the lattice as the `streets` raster snaps them, so the test is exact
//! ([`contains`]); floats only pick the candidate rows and columns, with a margin of one cell.

use super::lattice::{Point, Polygon, UNITS_PER_M, snap};
use super::predicates::{Containment, contains};
use crate::kernels::num;
use crate::world::MapFrame;

/// The lattice coordinate of the centre of row or column `i` of cells `cell_m` wide; `None`
/// beyond the lattice.
#[must_use]
pub fn centre(i: usize, cell_m: f64) -> Option<i32> {
    snap((num::to_f64(i) + 0.5) * cell_m).ok()
}

/// The cell (row-major index) that holds the lattice point `p`, `None` outside the frame.
#[must_use]
pub fn cell_of(p: Point, frame: &MapFrame) -> Option<usize> {
    let cell_units = frame.cell_m * f64::from(UNITS_PER_M);
    let index = |v: i32, len: usize| {
        let i = libm::floor(f64::from(v) / cell_units);
        (i >= 0.0 && i < num::to_f64(len)).then(|| num::to_index(i, len))
    };
    Some(index(p.y, frame.rows)? * frame.cols + index(p.x, frame.cols)?)
}

/// The rows (or columns) of `len` cells whose centres may lie in `lo..=hi` lattice units, with
/// their centres; floats pick them with a margin of one cell, the caller tests exactly.
fn centres(lo: i32, hi: i32, len: usize, cell_m: f64) -> Vec<(usize, i32)> {
    if len == 0 {
        return Vec::new();
    }
    let cell_units = cell_m * f64::from(UNITS_PER_M);
    let first = num::to_index(f64::from(lo) / cell_units - 1.5, len);
    let last = num::to_index(f64::from(hi) / cell_units + 0.5, len);
    (first..=last)
        .filter_map(|i| centre(i, cell_m).map(|c| (i, c)))
        .filter(|&(_, c)| (lo..=hi).contains(&c))
        .collect()
}

/// The cells (row-major indices, ascending) whose centres lie inside `polygon` or on its
/// boundary.
#[must_use]
pub fn cells_of(polygon: &Polygon, frame: &MapFrame) -> Vec<usize> {
    let ring = &polygon.outer;
    let (Some(x0), Some(x1), Some(y0), Some(y1)) = (
        ring.iter().map(|p| p.x).min(),
        ring.iter().map(|p| p.x).max(),
        ring.iter().map(|p| p.y).min(),
        ring.iter().map(|p| p.y).max(),
    ) else {
        return Vec::new();
    };
    let cols = centres(x0, x1, frame.cols, frame.cell_m);
    let mut out = Vec::new();
    for (row, y) in centres(y0, y1, frame.rows, frame.cell_m) {
        for &(col, x) in &cols {
            if contains(polygon, Point::new(x, y)) != Containment::Outside {
                out.push(row * frame.cols + col);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests;
