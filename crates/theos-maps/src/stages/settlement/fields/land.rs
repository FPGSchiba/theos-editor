//! The land outside the town: 0.3.0's Voronoi parcels typed field, orchard or pasture.
//!
//! The seeds are a grid of `parcel_m` squares with one seed jittered in each (0.3.0 scattered
//! them at random; the grid keeps the cells of one size). A seed on ground steeper than
//! `orchard_slope` is an orchard, one closer to a building than `pasture_m` is pasture, the rest
//! are fields, and `orchard_share` of all seeds become orchards besides. A cell takes its
//! nearest seed's type when it is dry, gentle, outside the parcels, off the buildings and
//! streets (and the margin around them) and within `reach_m` of a building.

use super::FieldsParams;
use crate::grid::Grid;
use crate::kernels::KernelError;
use crate::kernels::diff::slope;
use crate::kernels::distance::distance;
use crate::kernels::morphology::{Structure, dilate};
use crate::kernels::num;
use crate::kernels::voronoi::nearest_seed;
use crate::rng::StageRng;
use crate::world::MapFrame;

/// The code of a field.
pub(super) const FIELD: u8 = 1;
/// The code of an orchard.
pub(super) const ORCHARD: u8 = 2;
/// The code of pasture.
pub(super) const PASTURE: u8 = 3;

/// The most seeds a map gets; more means `parcel_m` is far too small for the map.
const MAX_SEEDS: usize = 1_000_000;

/// What the land is typed from.
pub(super) struct Ground<'a> {
    /// The map's frame.
    pub frame: MapFrame,
    /// The terrain height.
    pub height: &'a Grid<f64>,
    /// The water classes, 0 dry.
    pub water: &'a Grid<u8>,
    /// The building mask, non-zero under a footprint.
    pub buildings: &'a Grid<u8>,
    /// The street raster, non-zero on a street.
    pub streets: &'a Grid<u8>,
    /// The cells any parcel covers.
    pub parcels: &'a Grid<bool>,
}

/// A Voronoi seed.
pub(super) struct Seed {
    /// Its position `[east, south]`, m.
    pub at: [f64; 2],
    /// The draw that decides whether it is an orchard whatever the ground.
    pub roll: f64,
}

/// The seeds of `frame`, row by row, drawn from `rng`.
///
/// # Errors
/// A message when `parcel_m` would give more than a million seeds.
pub(super) fn seeds(
    frame: &MapFrame,
    params: &FieldsParams,
    rng: &mut StageRng,
) -> Result<Vec<Seed>, String> {
    let [width, height] = frame.size_m();
    let count = |extent: f64| num::to_index(libm::ceil(extent / params.parcel_m), usize::MAX);
    let (cols, rows) = (count(width).max(1), count(height).max(1));
    if rows.saturating_mul(cols) > MAX_SEEDS {
        return Err(format!(
            "parcel_m = {} m gives {rows} x {cols} seeds on this map; use a larger value",
            params.parcel_m
        ));
    }
    let mut out = Vec::with_capacity(rows * cols);
    for row in 0..rows {
        for col in 0..cols {
            let east = (num::to_f64(col) + rng.uniform()) * params.parcel_m;
            let south = (num::to_f64(row) + rng.uniform()) * params.parcel_m;
            out.push(Seed {
                at: [east, south],
                roll: rng.uniform(),
            });
        }
    }
    Ok(out)
}

/// Types the free land of `fields` (the cells still 0 and not under a parcel).
///
/// # Errors
/// [`KernelError`] when there is no building to measure from, or on cancel.
pub(super) fn paint(
    ground: &Ground<'_>,
    params: &FieldsParams,
    seeds: &[Seed],
    fields: &mut Grid<u8>,
    cancel: &dyn Fn() -> bool,
) -> Result<(), KernelError> {
    let frame = &ground.frame;
    let cell = frame.cell_m;
    let steep = slope(ground.height, cell);
    let built = ground.buildings.map(|v| v > 0);
    let (near, _) = distance(&built, cell)?;
    let occupied = Grid::from_vec(
        frame.rows,
        frame.cols,
        built
            .as_slice()
            .iter()
            .zip(ground.streets.as_slice())
            .map(|(&b, &s)| b || s > 0)
            .collect(),
    )
    .map_err(|_| KernelError::Shape {
        rows: frame.rows,
        cols: frame.cols,
        len: built.len(),
    })?;
    let rings = num::to_index(libm::floor(params.margin_m / cell), 4096).max(1);
    let kept_free = dilate(&occupied, Structure::Cross, cell, rings);

    let centres = |along: &dyn Fn(usize, usize) -> usize| {
        let data = (0..frame.rows * frame.cols)
            .map(|i| (num::to_f64(along(i / frame.cols, i % frame.cols)) + 0.5) * cell)
            .collect();
        Grid::from_vec(frame.rows, frame.cols, data)
    };
    let shape = |_| KernelError::Shape {
        rows: frame.rows,
        cols: frame.cols,
        len: frame.rows * frame.cols,
    };
    let x = centres(&|_, c| c).map_err(shape)?;
    let y = centres(&|r, _| r).map_err(shape)?;
    let points: Vec<[f64; 2]> = seeds.iter().map(|s| s.at).collect();
    let labels = nearest_seed(&points, &x, &y, cancel)?;

    let kinds: Vec<u8> = seeds
        .iter()
        .map(|seed| {
            let row = num::to_index(seed.at[1] / cell, frame.rows);
            let col = num::to_index(seed.at[0] / cell, frame.cols);
            let at = row * frame.cols + col;
            if seed.roll < params.orchard_share || steep.as_slice()[at] > params.orchard_slope {
                ORCHARD
            } else if near.as_slice()[at] < params.pasture_m {
                PASTURE
            } else {
                FIELD
            }
        })
        .collect();

    for (i, &label) in labels.as_slice().iter().enumerate() {
        let free = fields.as_slice()[i] == 0
            && !ground.parcels.as_slice()[i]
            && !kept_free.as_slice()[i]
            && ground.water.as_slice()[i] == 0
            && steep.as_slice()[i] < params.max_slope
            && near.as_slice()[i] < params.reach_m;
        if let (true, Some(&kind)) = (free, kinds.get(num::to_usize(label))) {
            fields.as_mut_slice()[i] = kind;
        }
    }
    Ok(())
}
