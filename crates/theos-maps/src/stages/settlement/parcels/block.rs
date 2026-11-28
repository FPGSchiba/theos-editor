//! The parcels of one block: strips, house plots, the inner rest, yards and gardens.

use super::core::{self, Limits};
use super::cuts::{self, House};
use super::fronts::{Fronts, shared, twice_area_of};
use super::params::StyleParams;
use super::strips;
use crate::kernels::geometry::lattice::{LatticeError, Polygon, UNITS_PER_M, snap};
use crate::kernels::geometry::overlay::OverlayError;
use crate::kernels::num;
use crate::rng::StageRng;
use crate::stages::settlement::values::{Block, Parcel, ParcelUse};

/// The key of a block's random stream.
const KEY: &str = "parcels-block";

/// Why the parcels of a block could not be cut.
#[derive(Debug, thiserror::Error)]
pub(super) enum BlockError {
    /// A length beyond the lattice.
    #[error(transparent)]
    Lattice(#[from] LatticeError),
    /// The inset left the overlay's range.
    #[error(transparent)]
    Overlay(#[from] OverlayError),
}

/// What every block shares.
#[derive(Debug, Clone, Copy)]
pub(super) struct Common {
    /// The share of the short side a cut of the inner rest may leave the middle by.
    pub irregularity: f64,
    /// The smallest parcel, m².
    pub min_area_m2: f64,
}

/// Twice `m2` square metres in square lattice units, rounded up; saturates at `i32::MAX`
/// (about 4 km²), far beyond any plot.
fn twice_area_units(m2: f64) -> i128 {
    let units2 = f64::from(UNITS_PER_M * UNITS_PER_M);
    let twice = num::min(libm::ceil(2.0 * m2 * units2), f64::from(i32::MAX));
    i128::from(num::to_i32(twice))
}

/// The parcels of `block` (index `index`) in `style`, with the random stream seeded by `seed`.
///
/// # Errors
/// [`BlockError`] for a depth beyond the lattice or an inset beyond the overlay's range.
pub(super) fn parcels(
    block: &Block,
    index: u32,
    fronts: &Fronts,
    style: &StyleParams,
    common: Common,
    seed: u64,
) -> Result<Vec<Parcel>, BlockError> {
    let parcel = |polygon, use_, street| Parcel {
        polygon,
        use_,
        street,
        block: index,
    };
    if block.open {
        return Ok(vec![parcel(block.polygon.clone(), ParcelUse::Open, None)]);
    }
    let mut rng = StageRng::for_key(seed, KEY);
    let [lo, hi] = style.depth_m;
    let depth = snap(rng.range(lo, hi))?.max(1);
    let split = strips::strips(&block.polygon, fronts, depth)?;
    let mut houses: Vec<House> = Vec::new();
    for strip in &split.strips {
        houses.extend(cuts::cut(strip, fronts, style.frontage_m, &mut rng));
    }
    let min_area2 = twice_area_units(common.min_area_m2);
    let min_units = i128::from(snap(style.frontage_m[0])?);
    let houses = cuts::join_remnants(houses, fronts, min_units, min_area2);
    let limits = Limits {
        max_area2: twice_area_units(style.max_area_m2()),
        min_area2,
        irregularity: common.irregularity,
    };
    let mut out: Vec<Parcel> = Vec::new();
    let mut inner: Vec<Polygon> = Vec::new();
    for piece in core::split(split.rest, fronts, limits, &mut rng) {
        match fronts.street(&piece) {
            Some(street) => out.push(parcel(piece, ParcelUse::House, Some(street))),
            None => inner.push(piece),
        }
    }
    for piece in inner {
        let use_ = yard_or_garden(&piece, &houses);
        out.push(parcel(piece, use_, None));
    }
    out.extend(
        houses
            .into_iter()
            .map(|h| parcel(h.polygon, ParcelUse::House, Some(h.street))),
    );
    out.sort_by(|a, b| a.polygon.outer.cmp(&b.polygon.outer));
    Ok(out)
}

/// A piece without access is the yard of the house plot it shares the longest edge with when it
/// is no larger than that plot, else a garden.
fn yard_or_garden(piece: &Polygon, houses: &[House]) -> ParcelUse {
    let owner = houses
        .iter()
        .map(|h| (shared(piece, &h.polygon), h))
        .filter(|(len, _)| *len > 0)
        .max_by(|a, b| {
            a.0.cmp(&b.0)
                .then(b.1.polygon.outer.cmp(&a.1.polygon.outer))
        });
    match owner {
        Some((_, house)) if twice_area_of(piece) <= twice_area_of(&house.polygon) => {
            ParcelUse::Yard
        }
        _ => ParcelUse::Garden,
    }
}
