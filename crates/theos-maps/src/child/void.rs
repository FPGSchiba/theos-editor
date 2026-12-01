//! The pre-run check of a child window against the parent's void (spec P31 §5.12).

use theos_map_format::LayerData;

use super::parent::{ChildError, ParentContext};
use crate::kernels::num;

/// Refuses a child window (`origin_m`, `size_m` in the parent's frame) that overlaps a void cell
/// of the parent with positive area; cells that only touch its edge do not count. A parent
/// without a `void` layer passes.
///
/// # Errors
/// [`ChildError::WindowOverVoid`] naming the parent feature and the first void cell found;
/// [`ChildError::LayerShape`] when the `void` layer is not bytes or does not hold the cells its
/// entry gives; [`ChildError::MissingLayer`] when the manifest names a `void` layer the package
/// holds no data for.
pub(crate) fn check_window(
    parent: &ParentContext,
    origin_m: [f64; 2],
    size_m: [f64; 2],
) -> Result<(), ChildError> {
    let package = &parent.package;
    let Some(entry) = package
        .manifest
        .layers
        .iter()
        .find(|e| e.level.is_none() && e.name == theos_map_format::VOID)
    else {
        return Ok(());
    };
    let cells = match package.layers.get(&entry.key()) {
        Some(LayerData::U8(cells)) => cells,
        Some(_) => {
            return Err(ChildError::LayerShape {
                layer: entry.name.clone(),
                rows: entry.shape[0],
                cols: entry.shape[1],
            });
        }
        None => {
            return Err(ChildError::MissingLayer {
                layer: format!("parent.{}", entry.name),
            });
        }
    };
    let [rows, cols] = entry.shape.map(num::to_usize);
    if cells.len() != rows * cols {
        return Err(ChildError::LayerShape {
            layer: entry.name.clone(),
            rows: entry.shape[0],
            cols: entry.shape[1],
        });
    }
    let cell_m = package.manifest.frame.cell_m;
    let (Some(row_span), Some(col_span)) = (
        span(origin_m[1], size_m[1], cell_m, rows),
        span(origin_m[0], size_m[0], cell_m, cols),
    ) else {
        return Ok(());
    };
    for row in row_span.0..=row_span.1 {
        for col in col_span.0..=col_span.1 {
            if cells[row * cols + col] == 1 {
                return Err(ChildError::WindowOverVoid {
                    feature: parent.feature.id.clone(),
                    row,
                    col,
                });
            }
        }
    }
    Ok(())
}

/// The first and last cell index of `len` cells that a span `origin..origin + size` overlaps
/// with positive area; `None` when it lies outside the grid.
fn span(origin: f64, size: f64, cell_m: f64, len: usize) -> Option<(usize, usize)> {
    let first = libm::floor(origin / cell_m);
    let last = libm::ceil((origin + size) / cell_m) - 1.0;
    if last < first || last < 0.0 || first >= num::to_f64(len) {
        return None;
    }
    Some((num::to_index(first, len), num::to_index(last, len)))
}
