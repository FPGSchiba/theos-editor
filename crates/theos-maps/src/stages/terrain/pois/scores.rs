//! The rasters `pois` reads and the scores its picks share.

use super::{PROMINENCE_SIGMA_M, PoisParams, RUIN_HEIGHT_PERCENTILE, SLOPE_SIGMA_M};
use crate::features::floor::floor_percentile;
use crate::features::placeable;
use crate::grid::Grid;
use crate::kernels::KernelError;
use crate::kernels::filters::gaussian;
use crate::kernels::num::max;
use crate::rng::StageRng;
use crate::stages::terrain::rocks::Rock;
use crate::world::MapFrame;

/// Chimes and the arrival lie below this percentile of the floor heights.
const LOW_HEIGHT_PERCENTILE: f64 = 75.0;

/// The rasters the placing reads.
pub(super) struct Inputs<'a> {
    pub height: &'a Grid<f64>,
    pub slope: &'a Grid<f64>,
    pub temperature: &'a Grid<f64>,
    pub rock: &'a Grid<u8>,
    pub river: &'a Grid<bool>,
    pub lake: &'a Grid<bool>,
    pub void: &'a Grid<bool>,
}

/// The scores the picks share.
pub(super) struct Scores {
    /// The cells a place may stand on: inside the frame's margin and off the void.
    pub inside: Grid<bool>,
    /// `height - gauss(height)`.
    pub prominence: Grid<f64>,
    /// `exp(-gauss(slope) / 0.06)`.
    pub flat: Grid<f64>,
    /// The base score of Chimes and the arrival.
    pub base: Grid<f64>,
    /// The ruin score.
    pub ruin: Grid<f64>,
}

/// Builds the scores; draws one noise value per cell.
///
/// # Errors
/// [`KernelError`] of the placeable cells, the smoothing or the percentiles.
pub(super) fn scores(
    inputs: &Inputs<'_>,
    frame: &MapFrame,
    params: &PoisParams,
    rng: &mut StageRng,
) -> Result<Scores, KernelError> {
    let mut noise = Grid::filled(frame.rows, frame.cols, 1.0);
    for n in noise.as_mut_slice() {
        *n = 1.0 + 0.15 * rng.uniform();
    }
    let inside = placeable(frame, inputs.void, params.edge_margin)?;
    let smooth = gaussian(inputs.height, PROMINENCE_SIGMA_M, frame.cell_m);
    let mut prominence = inputs.height.clone();
    for (p, s) in prominence.as_mut_slice().iter_mut().zip(smooth.as_slice()) {
        *p -= s;
    }
    let flat = gaussian(inputs.slope, SLOPE_SIGMA_M, frame.cell_m).map(|s| libm::exp(-s / 0.06));
    let high = floor_percentile(inputs.height, inputs.void, RUIN_HEIGHT_PERCENTILE)?;
    let low = floor_percentile(inputs.height, inputs.void, LOW_HEIGHT_PERCENTILE)?;
    let mut base = Grid::filled(frame.rows, frame.cols, 0.0);
    let mut ruin = Grid::filled(frame.rows, frame.cols, 0.0);
    for i in 0..base.len() {
        if !inside.as_slice()[i] {
            continue;
        }
        let z = inputs.height.as_slice()[i];
        let n = noise.as_slice()[i];
        if z > high {
            let hard = Rock::from_code(inputs.rock.as_slice()[i]).is_some_and(Rock::is_hard);
            let rock = 0.4 + if hard { 1.0 } else { 0.0 };
            ruin.as_mut_slice()[i] = max(prominence.as_slice()[i], 0.0) * rock * n;
        }
        let dry = !inputs.river.as_slice()[i] && !inputs.lake.as_slice()[i];
        if z < low && inputs.temperature.as_slice()[i] > 0.0 && dry {
            base.as_mut_slice()[i] = flat.as_slice()[i] * n;
        }
    }
    Ok(Scores {
        inside,
        prominence,
        flat,
        base,
        ruin,
    })
}
