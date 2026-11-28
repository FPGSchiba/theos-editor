//! The parcels of one block: strips, house plots, the inner rest, yards and gardens, with edges shared
//! exactly (`partition`).

use super::core::{self, Limits};
use super::cuts::{self, House};
use super::fronts::{Fronts, shared, twice_area_of};
use super::params::StyleParams;
use super::partition::partition;
use super::strips;
use crate::kernels::geometry::lattice::{LatticeError, Polygon, UNITS_PER_M, snap};
use crate::kernels::geometry::overlay::OverlayError;
use crate::kernels::num;
use crate::rng::StageRng;
use crate::stages::settlement::values::{Block, Parcel, ParcelUse};

/// The key of a block's random stream.
const KEY: &str = "parcels-block";
/// The largest yard, in the style's largest plots (widest frontage by deepest strip); a larger
/// piece without access is a garden.
const YARD_FACTOR: f64 = 1.5;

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
    // House plots first, then the pieces of the inner rest, each in a fixed order.
    let mut pieces: Vec<(Polygon, Option<u32>)> = houses
        .into_iter()
        .map(|h| (h.polygon, Some(h.street)))
        .collect();
    pieces.sort_by(|a, b| a.0.outer.cmp(&b.0.outer));
    let mut inner: Vec<(Polygon, Option<u32>)> = core::split(split.rest, fronts, limits, &mut rng)
        .into_iter()
        .map(|p| {
            let street = fronts.street(&p);
            (p, street)
        })
        .collect();
    inner.sort_by(|a, b| a.0.outer.cmp(&b.0.outer));
    pieces.extend(inner);
    let mut houses: Vec<House> = Vec::new();
    let mut without: Vec<Polygon> = Vec::new();
    for (polygon, street) in partition(&pieces, &block.polygon) {
        // A plot keeps its street while it still has an edge on it, else takes the street it
        // faces now; a plot without access goes to the yards and gardens.
        let faced = fronts.streets(&polygon);
        match street
            .filter(|s| faced.contains(s))
            .or_else(|| fronts.street(&polygon))
        {
            Some(street) => houses.push(House { polygon, street }),
            None => without.push(polygon),
        }
    }
    let yard_max2 = twice_area_units(YARD_FACTOR * style.max_area_m2());
    let mut out: Vec<Parcel> = without
        .into_iter()
        .map(|piece| {
            let use_ = yard_or_garden(&piece, &houses, yard_max2);
            parcel(piece, use_, None)
        })
        .collect();
    out.extend(
        houses
            .into_iter()
            .map(|h| parcel(h.polygon, ParcelUse::House, Some(h.street))),
    );
    out.sort_by(|a, b| a.polygon.outer.cmp(&b.polygon.outer));
    Ok(out)
}

/// A piece without access is the yard of the house plot it shares the longest edge with when it
/// touches one and is no larger than `yard_max2` (twice the area, square units); else it is one
/// garden.
fn yard_or_garden(piece: &Polygon, houses: &[House], yard_max2: i128) -> ParcelUse {
    let touches = houses.iter().any(|h| shared(piece, &h.polygon) > 0);
    if touches && twice_area_of(piece) <= yard_max2 {
        ParcelUse::Yard
    } else {
        ParcelUse::Garden
    }
}
