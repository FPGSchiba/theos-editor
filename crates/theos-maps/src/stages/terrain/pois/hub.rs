//! The hub Chime: the best Chime cell within a walking time of the hub settlement.

use crate::features::pick;
use crate::grid::Grid;
use crate::kernels::KernelError;
use crate::kernels::walk::Direction;
use crate::stages::terrain::walk::Walk;
use crate::world::MapFrame;

/// The hub Chime and its walk to the hub.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct HubChime {
    /// The centre of its cell, m.
    pub at: [f64; 2],
    /// The off-road walking time from the Chime to the hub, minutes.
    pub walk_min: f64,
}

/// The cell with the highest `base` score among the `placeable` cells whose walk to `hub` (metres)
/// takes at most `limit_min` minutes, `None` when no such cell has a score.
///
/// One search over reversed steps from the hub gives the walk of every cell to it, in the
/// direction `travel` measures (Chime to hub).
///
/// # Errors
/// [`KernelError::Cancelled`] when `cancel` returns `true`.
pub(super) fn hub_chime(
    walk: &Walk<'_>,
    hub: [f64; 2],
    base: &Grid<f64>,
    placeable: &Grid<bool>,
    limit_min: f64,
    frame: &MapFrame,
    cancel: &dyn Fn() -> bool,
) -> Result<Option<HubChime>, KernelError> {
    let tree = walk.tree(&[frame.index_at_m(hub)], Direction::ToTargets, cancel)?;
    let mut candidates = Grid::filled(frame.rows, frame.cols, 0.0);
    for (i, score) in candidates.as_mut_slice().iter_mut().enumerate() {
        if placeable.as_slice()[i] && tree.dist[i] / 60.0 <= limit_min {
            *score = base.as_slice()[i];
        }
    }
    let picked = pick(&candidates, 1, frame.cell_m, &[], 0.0, frame, cancel)?;
    Ok(picked.first().map(|&(row, col)| HubChime {
        at: frame.centre_m(row, col),
        walk_min: tree.dist[row * frame.cols + col] / 60.0,
    }))
}
