//! The buildings of the plots (spec §5.11): a footprint on every house and landmark plot,
//! dropped on water or on steep ground (a house plot then becomes a yard), with storeys by a
//! density that falls off with the distance from the centre and from the main streets.

use std::collections::BTreeMap;

use crate::kernels::geometry::lattice::{Polygon, point_m};
use crate::kernels::geometry::raster::{cell_of, cells_of};
use crate::kernels::num;
use crate::stages::settlement::values::{Parcel, ParcelUse};

use super::footprints::{Shape, footprint, front};
use super::plots::inner_point;
use super::town::Town;

/// The share of the density that comes from the distance to the centre; the rest comes from
/// the distance to the main streets.
const CENTRE_SHARE: f64 = 0.7;

/// The distance from a main street at which its share of the density is gone, m.
const MAIN_REACH_M: f64 = 30.0;

/// A building on a plot.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Building {
    /// The index of its parcel.
    pub parcel: usize,
    /// Its footprint.
    pub footprint: Polygon,
    /// The cells its footprint covers (centres inside or on the boundary).
    pub cells: Vec<usize>,
    /// `house` or the landmark type.
    pub use_: String,
    /// Its storeys, 1 to `storeys_max`.
    pub storeys: u32,
}

/// What shapes the buildings.
pub(super) struct Rules {
    /// The footprint's shape.
    pub shape: Shape,
    /// The steepest mean slope a footprint may stand on.
    pub max_slope: f64,
    /// The most storeys.
    pub storeys_max: u32,
}

/// Whether the ground under `cells` (or under the cell of `polygon`'s inner point when it
/// covers no centre) takes a building: no water, mean slope at most `max_slope`.
fn fits(polygon: &Polygon, cells: &[usize], town: &Town, max_slope: f64) -> bool {
    let fallback: Vec<usize>;
    let cells = if cells.is_empty() {
        fallback = inner_point(polygon)
            .and_then(|p| cell_of(p, &town.frame))
            .into_iter()
            .collect();
        &fallback
    } else {
        cells
    };
    if cells.is_empty() || cells.iter().any(|&i| town.water.as_slice()[i] != 0) {
        return false;
    }
    let total: f64 = cells.iter().map(|&i| town.slope.as_slice()[i]).sum();
    total / num::to_f64(cells.len()) <= max_slope
}

/// The storeys at a plot whose inner point lies at `p`.
fn storeys(polygon: &Polygon, town: &Town, storeys_max: u32) -> u32 {
    let Some(p) = inner_point(polygon) else {
        return 1;
    };
    let (a, c) = (point_m(p), point_m(town.centre));
    let to_centre = libm::hypot(a[0] - c[0], a[1] - c[1]);
    let near_centre = num::max(0.0, 1.0 - to_centre / num::max(town.r_built_m, 1.0));
    let near_main = num::max(0.0, 1.0 - town.to_main_m(p) / MAIN_REACH_M);
    let density = CENTRE_SHARE * near_centre + (1.0 - CENTRE_SHARE) * near_main;
    let levels = libm::ceil(density * f64::from(storeys_max));
    u32::try_from(num::to_i32(levels).clamp(1, i32::try_from(storeys_max).unwrap_or(i32::MAX)))
        .unwrap_or(1)
}

/// The footprint on `parcel` with the cells it covers, when one fits: a frontage on its street,
/// a footprint of at least the least size, on dry ground no steeper than `max_slope`.
pub(super) fn footprint_on(
    parcel: &Parcel,
    town: &Town,
    rules: &Rules,
) -> Option<(Polygon, Vec<usize>)> {
    let segments = parcel
        .street
        .and_then(|s| town.segments.get(&s))
        .map_or(&[][..], Vec::as_slice);
    front(&parcel.polygon, segments)
        .and_then(|edge| footprint(&parcel.polygon, edge, &rules.shape))
        .map(|f| {
            let cells = cells_of(&f, &town.frame);
            (f, cells)
        })
        .filter(|(f, cells)| fits(f, cells, town, rules.max_slope))
}

/// The buildings on `parcels`, in parcel order; `uses` names the landmark of a landmark plot.
/// A house plot whose footprint does not fit becomes a yard.
pub(super) fn build(
    parcels: &mut [Parcel],
    uses: &BTreeMap<usize, String>,
    town: &Town,
    rules: &Rules,
) -> Vec<Building> {
    let mut out = Vec::new();
    for (k, parcel) in parcels.iter_mut().enumerate() {
        if !matches!(parcel.use_, ParcelUse::House | ParcelUse::Landmark) {
            continue;
        }
        let Some((footprint, cells)) = footprint_on(parcel, town, rules) else {
            if parcel.use_ == ParcelUse::House {
                parcel.use_ = ParcelUse::Yard;
            }
            continue;
        };
        out.push(Building {
            parcel: k,
            storeys: storeys(&footprint, town, rules.storeys_max),
            footprint,
            cells,
            use_: uses.get(&k).cloned().unwrap_or_else(|| "house".to_owned()),
        });
    }
    out
}
