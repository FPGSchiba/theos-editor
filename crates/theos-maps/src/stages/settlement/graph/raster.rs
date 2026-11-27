//! The `streets` raster: each cell a street covers, marked with the street's class code.
//!
//! A cell is covered when its centre, snapped to the lattice, lies within `width_m / 2` (snapped)
//! of an edge's centreline. The test is exact in `i128`; floats only pick the candidate cells
//! around each segment, with a margin of one cell.

use super::{StreetGraph, pixel};
use crate::grid::Grid;
use crate::kernels::geometry::lattice::{Point, UNITS_PER_M, snap};
use crate::kernels::num;
use crate::world::MapFrame;

/// Marks each cell a street covers (cells within width/2 of the centreline) with its class,
/// the higher class where streets overlap. Cells no street covers are 0.
#[must_use]
pub fn rasterise(graph: &StreetGraph, frame: &MapFrame) -> Grid<u8> {
    let mut grid = Grid::filled(frame.rows, frame.cols, 0_u8);
    if grid.is_empty() {
        return grid;
    }
    for edge in &graph.edges {
        let Ok(radius) = snap(edge.width_m / 2.0) else {
            continue;
        };
        for pair in edge.line.windows(2) {
            mark(
                &mut grid,
                frame,
                (pair[0], pair[1]),
                radius,
                edge.class.code(),
            );
        }
    }
    grid
}

/// Raises every cell within `radius` units of the segment to `code`.
fn mark(grid: &mut Grid<u8>, frame: &MapFrame, (a, b): (Point, Point), radius: i32, code: u8) {
    let cell_units = frame.cell_m * f64::from(UNITS_PER_M);
    let span = |lo: i32, hi: i32, len: usize| {
        let r = f64::from(radius);
        (
            num::to_index((f64::from(lo) - r) / cell_units - 1.0, len),
            num::to_index((f64::from(hi) + r) / cell_units + 1.0, len),
        )
    };
    let (r0, r1) = span(a.y.min(b.y), a.y.max(b.y), frame.rows);
    let (c0, c1) = span(a.x.min(b.x), a.x.max(b.x), frame.cols);
    let centre = |i: usize| snap((num::to_f64(i) + 0.5) * frame.cell_m);
    for row in r0..=r1 {
        let Ok(y) = centre(row) else { continue };
        for col in c0..=c1 {
            let Ok(x) = centre(col) else { continue };
            if grid.get(row, col) < code && within(Point::new(x, y), a, b, radius) {
                grid.set(row, col, code);
            }
        }
    }
}

/// Whether `p` lies within `radius` units of the segment `a`-`b`, exactly.
fn within(p: Point, a: Point, b: Point, radius: i32) -> bool {
    let r2 = i128::from(radius) * i128::from(radius);
    let (dx, dy) = (
        i128::from(b.x) - i128::from(a.x),
        i128::from(b.y) - i128::from(a.y),
    );
    let (px, py) = (
        i128::from(p.x) - i128::from(a.x),
        i128::from(p.y) - i128::from(a.y),
    );
    let (dot, len2) = (px * dx + py * dy, dx * dx + dy * dy);
    if dot <= 0 {
        return pixel::dist2(p, a) <= r2;
    }
    if dot >= len2 {
        return pixel::dist2(p, b) <= r2;
    }
    // Over the segment's span the squared distance is cross^2 / len^2.
    let cross = dx * py - dy * px;
    cross * cross <= r2 * len2
}
