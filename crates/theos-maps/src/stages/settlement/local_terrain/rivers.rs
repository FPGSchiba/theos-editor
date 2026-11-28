//! The rivers of the window: the parent's `water`/`river` lines clipped to it, and their
//! drawing into the `water` raster at their own width (spec P29 §5.5, ruling 5).

use serde_json::Value;

use super::LocalTerrainError;
use crate::child::ParentFeatureValue;
use crate::features::Geometry;
use crate::kernels::geometry::lattice::{Point, snap};
use crate::stages::settlement::clip::{at, clip};
use crate::stages::settlement::values::{RiverLine, Rivers};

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
