//! The gates: the arrivals (`gate-down`) and the ascents (`gate-up`).

use super::scores::Scores;
use super::{FAR_SHARE, GATE_FROM_SETTLEMENT_M, PoisParams, poi};
use crate::features::{Feature, pick};
use crate::grid::Grid;
use crate::kernels::KernelError;
use crate::kernels::num::max;
use crate::world::MapFrame;

/// The gates: `gates_down` arrivals, then `gates_up` ascents.
///
/// Both types are picked at `min_chime_sep_km` from each other (a pick of one never uses it) and
/// [`GATE_FROM_SETTLEMENT_M`] from every settlement. The ascents lie farther from the first
/// arrival than [`FAR_SHARE`] of the frame's diagonal; with `gates_down = 0` they have no far
/// rule, and when arrivals were asked for and none was placed, no ascent is placed.
///
/// # Errors
/// [`KernelError::Cancelled`] when `cancel` returns `true` while picking.
pub(super) fn gates(
    scores: &Scores,
    frame: &MapFrame,
    params: &PoisParams,
    settlements: &[[f64; 2]],
    cancel: &dyn Fn() -> bool,
) -> Result<Vec<Feature>, KernelError> {
    let mut out = Vec::new();
    let spacing = params.min_chime_sep_km * 1000.0;
    let mut first_down = None;
    if params.gates_down > 0 {
        let mut arrival = scores.base.clone();
        for (v, &p) in arrival
            .as_mut_slice()
            .iter_mut()
            .zip(scores.prominence.as_slice())
        {
            if p <= 0.0 {
                *v = 0.0;
            }
        }
        let downs = pick(
            &arrival,
            params.gates_down,
            spacing,
            settlements,
            GATE_FROM_SETTLEMENT_M,
            frame,
            cancel,
        )?;
        first_down = downs.first().map(|&(row, col)| frame.centre_m(row, col));
        out.extend(
            downs
                .iter()
                .map(|&(r, c)| poi("gate-down", frame.centre_m(r, c))),
        );
        if first_down.is_none() {
            return Ok(out);
        }
    }
    if params.gates_up == 0 {
        return Ok(out);
    }
    let [width, height] = frame.size_m();
    let far_m = FAR_SHARE * libm::sqrt(width * width + height * height);
    let mut ascent = Grid::filled(frame.rows, frame.cols, 0.0);
    for i in 0..ascent.len() {
        if !scores.inside.as_slice()[i] {
            continue;
        }
        let (row, col) = ascent.cell(i);
        let far = first_down.is_none_or(|from| {
            let [cx, cy] = frame.centre_m(row, col);
            let (dx, dy) = (cx - from[0], cy - from[1]);
            libm::sqrt(dx * dx + dy * dy) > far_m
        });
        if far {
            ascent.as_mut_slice()[i] =
                max(scores.prominence.as_slice()[i], 0.0) * scores.flat.as_slice()[i];
        }
    }
    let ups = pick(
        &ascent,
        params.gates_up,
        spacing,
        settlements,
        GATE_FROM_SETTLEMENT_M,
        frame,
        cancel,
    )?;
    out.extend(
        ups.iter()
            .map(|&(r, c)| poi("gate-up", frame.centre_m(r, c))),
    );
    Ok(out)
}
