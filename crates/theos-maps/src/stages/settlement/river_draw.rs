//! Drawing rivers into a `water` raster at their own width (spec P29 §5.5, ruling 5); shared by
//! `local_terrain` and `site_terrain`.

use crate::grid::Grid;
use crate::kernels::geometry::lattice::point_m;
use crate::kernels::num::{max, to_f64, to_index};
use crate::stages::settlement::clip::at;
use crate::stages::settlement::values::Rivers;

/// The water class of a stream.
pub(in crate::stages::settlement) const STREAM: u8 = 1;
/// The water class of a river.
pub(in crate::stages::settlement) const RIVER: u8 = 2;

/// Draws `rivers` into `water`: every cell whose centre lies within half the width of the
/// centre line gets the class of the river there (a river where the discharge exceeds
/// `big_river_q`, a stream below), and the cells the line runs through are always marked, so a
/// stream narrower than a cell still shows. Where the line passes from a cell to one that
/// touches it only at a corner, the cell beside them is marked too, so a river is 4-connected
/// and cannot be crossed between two cells without a bridge. A river wins over a stream where
/// they meet.
pub(in crate::stages::settlement) fn draw(
    rivers: &Rivers,
    big_river_q: f64,
    cell_m: f64,
    water: &mut Grid<u8>,
) {
    let step = cell_m / 4.0;
    for river in &rivers.rivers {
        let mut previous: Option<(usize, usize)> = None;
        for (i, ends) in river.line.windows(2).enumerate() {
            let (from, to) = (point_m(ends[0]), point_m(ends[1]));
            let (dx, dy) = (to[0] - from[0], to[1] - from[1]);
            let length = (dx * dx + dy * dy).sqrt();
            let steps = to_index((length / step).ceil(), usize::MAX).max(1);
            for k in 0..=steps {
                let t = to_f64(k) / to_f64(steps);
                let lerp = |v: &[f64]| v[i] + (v[i + 1] - v[i]) * t;
                let class = if lerp(&river.discharge_m3s) > big_river_q {
                    RIVER
                } else {
                    STREAM
                };
                let pos = at(from, to, t);
                let radius = max(lerp(&river.width_m), 0.0) / 2.0;
                stamp(water, pos, radius, cell_m, class);
                let own = (
                    to_index(pos[1] / cell_m, water.rows()),
                    to_index(pos[0] / cell_m, water.cols()),
                );
                if let Some(before) = previous
                    && before.0 != own.0
                    && before.1 != own.1
                {
                    mark(water, before.0, own.1, class);
                }
                previous = Some(own);
            }
        }
    }
}

/// Raises the class of the cell `(r, c)` to at least `class`.
fn mark(water: &mut Grid<u8>, r: usize, c: usize, class: u8) {
    if water.get(r, c) < class {
        water.set(r, c, class);
    }
}

/// Marks the cells within `radius` of `p`, and the cell of `p`, with at least `class`.
fn stamp(water: &mut Grid<u8>, p: [f64; 2], radius: f64, cell_m: f64, class: u8) {
    let (rows, cols) = (water.rows(), water.cols());
    let r0 = to_index(((p[1] - radius) / cell_m).floor(), rows);
    let r1 = to_index(((p[1] + radius) / cell_m).floor(), rows);
    let c0 = to_index(((p[0] - radius) / cell_m).floor(), cols);
    let c1 = to_index(((p[0] + radius) / cell_m).floor(), cols);
    let inside = p[0] >= 0.0
        && p[1] >= 0.0
        && p[0] <= to_f64(cols) * cell_m
        && p[1] <= to_f64(rows) * cell_m;
    let (own_r, own_c) = (to_index(p[1] / cell_m, rows), to_index(p[0] / cell_m, cols));
    for r in r0..=r1 {
        for c in c0..=c1 {
            let (dx, dy) = (
                (to_f64(c) + 0.5) * cell_m - p[0],
                (to_f64(r) + 0.5) * cell_m - p[1],
            );
            let hit = dx * dx + dy * dy <= radius * radius || (inside && (r, c) == (own_r, own_c));
            if hit {
                mark(water, r, c, class);
            }
        }
    }
}
