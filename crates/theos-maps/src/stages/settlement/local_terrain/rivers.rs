//! The rivers of the window: the parent's `water`/`river` lines clipped to it, and their
//! drawing into the `water` raster at their own width (spec P29 §5.5, ruling 5).

use serde_json::Value;

use super::LocalTerrainError;
use super::clip::{at, clip};
use crate::child::ParentFeatureValue;
use crate::features::Geometry;
use crate::grid::Grid;
use crate::kernels::geometry::lattice::{Point, point_m, snap};
use crate::kernels::num::{max, to_f64, to_index};
use crate::stages::settlement::values::{RiverLine, Rivers};

/// The water class of a stream.
pub(super) const STREAM: u8 = 1;
/// The water class of a river.
pub(super) const RIVER: u8 = 2;

/// The rivers of `features` inside the window of extent `size` (metres), cut where they leave it
/// and snapped to the lattice. The widths and discharges of a piece are those of its vertices,
/// interpolated where the cut falls inside a segment.
///
/// # Errors
/// [`LocalTerrainError::RiverValues`] when a river's `width_m` or `discharge_m3s` is missing or
/// does not hold one number per vertex (L15), [`LocalTerrainError::Lattice`] beyond the lattice.
pub(super) fn clipped(
    features: &[ParentFeatureValue],
    size: [f64; 2],
) -> Result<Rivers, LocalTerrainError> {
    let mut rivers = Vec::new();
    for feature in features
        .iter()
        .filter(|f| f.kind == "water" && f.ty == "river")
    {
        let Geometry::Line(line) = &feature.geometry else {
            continue;
        };
        let width = per_vertex(feature, "width_m", line.len())?;
        let discharge = per_vertex(feature, "discharge_m3s", line.len())?;
        let mut cut = Cut::default();
        for (i, ends) in line.windows(2).enumerate() {
            let a = [ends[0][0], ends[0][1]];
            let b = [ends[1][0], ends[1][1]];
            let Some((t0, t1)) = clip(a, b, size) else {
                cut.end();
                continue;
            };
            let lerp = |v: &[f64], t: f64| v[i] + (v[i + 1] - v[i]) * t;
            let vertex = |t: f64| (at(a, b, t), lerp(&width, t), lerp(&discharge, t));
            if t0 > 0.0 {
                cut.end();
            }
            if cut.open() {
                cut.push(vertex(t1))?;
            } else {
                cut.push(vertex(t0))?;
                cut.push(vertex(t1))?;
            }
            if t1 < 1.0 {
                cut.end();
            }
        }
        cut.end();
        rivers.extend(cut.done);
    }
    Ok(Rivers { rivers })
}

/// The numbers of the property `name`, one per vertex.
fn per_vertex(
    feature: &ParentFeatureValue,
    name: &'static str,
    vertices: usize,
) -> Result<Vec<f64>, LocalTerrainError> {
    let refuse = |got: Option<usize>| LocalTerrainError::RiverValues {
        id: feature.id.clone(),
        property: name,
        got,
        vertices,
    };
    let values: Vec<f64> = feature
        .properties
        .get(name)
        .and_then(Value::as_array)
        .and_then(|a| a.iter().map(Value::as_f64).collect())
        .ok_or_else(|| refuse(None))?;
    if values.len() == vertices {
        Ok(values)
    } else {
        Err(refuse(Some(values.len())))
    }
}

/// The pieces of one river being cut.
#[derive(Default)]
struct Cut {
    current: RiverLine,
    done: Vec<RiverLine>,
}

impl Cut {
    fn open(&self) -> bool {
        !self.current.line.is_empty()
    }

    /// Adds a vertex `([x, y], width, discharge)` to the open piece; a vertex on the lattice
    /// point of the last one adds nothing.
    fn push(
        &mut self,
        (m, width, discharge): ([f64; 2], f64, f64),
    ) -> Result<(), LocalTerrainError> {
        let point = Point::new(snap(m[0])?, snap(m[1])?);
        if self.current.line.last() != Some(&point) {
            self.current.line.push(point);
            self.current.width_m.push(width);
            self.current.discharge_m3s.push(discharge);
        }
        Ok(())
    }

    /// Closes the open piece; a piece of one point is dropped.
    fn end(&mut self) {
        let piece = std::mem::take(&mut self.current);
        if piece.line.len() >= 2 {
            self.done.push(piece);
        }
    }
}

/// Draws `rivers` into `water`: every cell whose centre lies within half the width of the
/// centre line gets the class of the river there (a river where the discharge exceeds
/// `big_river_q`, a stream below), and the cells the line runs through are always marked, so a
/// stream narrower than a cell still shows. Where the line passes from a cell to one that
/// touches it only at a corner, the cell beside them is marked too, so a river is 4-connected
/// and cannot be crossed between two cells without a bridge. A river wins over a stream where
/// they meet.
pub(super) fn draw(rivers: &Rivers, big_river_q: f64, cell_m: f64, water: &mut Grid<u8>) {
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
