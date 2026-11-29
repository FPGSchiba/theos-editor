//! Step 2 of `parcels` (spec §5.10): strips cut across into house plots, and remnants joined.
//!
//! Frontages come from a normal distribution around the middle of `[min, max]` (sigma a quarter
//! of the range, Box-Muller through `libm`), clipped to the range and further to what lets the
//! rest of the strip stay in range ([`positions`]); a strip no longer than the widest frontage
//! is one plot. Each cut is a line perpendicular to the strip's street.
//!
//! A plot whose frontage falls short of the minimum by more than the lattice's rounding, or
//! whose area is below `min_area_m2`, is a remnant: it joins the neighbour it shares the longest
//! edge with ([`shared`]), smallest remnant first.

use super::fronts::{Fronts, TOLERANCE, shared, twice_area_of};
use super::strips::Strip;
use crate::kernels::geometry::lattice::{Point, Polygon, UNITS_PER_M};
use crate::kernels::geometry::overlay;
use crate::kernels::num;
use crate::rng::StageRng;

/// A house plot and the street it faces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct House {
    /// The plot.
    pub polygon: Polygon,
    /// The line id of the street it faces.
    pub street: u32,
}

/// One frontage from the normal distribution around the middle of `range`, clipped to it.
fn draw(range: [f64; 2], rng: &mut StageRng) -> f64 {
    let [lo, hi] = range;
    let middle = f64::midpoint(lo, hi);
    let sigma = (hi - lo) / 4.0;
    num::min(num::max(middle + sigma * rng.normal(), lo), hi)
}

/// The cut positions along a strip `length` long (same unit as `range`), from its start.
///
/// The number of plots is the one nearest `length` over the middle frontage that lets every
/// plot stay in range; each frontage is drawn and clipped to what keeps the rest feasible, and
/// the last plot takes the rest. A strip no longer than the widest frontage is one plot; a
/// length that no number of plots fits (between `n * max` and `(n + 1) * min`) is split into
/// `floor(length / min)` equal plots, each a little wider than the widest frontage.
pub(super) fn positions(length: f64, range: [f64; 2], rng: &mut StageRng) -> Vec<f64> {
    let [lo, hi] = range;
    if length <= hi {
        return Vec::new();
    }
    let count = |x: f64| num::to_index(x, usize::MAX);
    let (fewest, most) = (count(libm::ceil(length / hi)), count(length / lo).max(1));
    if fewest > most {
        return (1..most)
            .map(|k| length * num::to_f64(k) / num::to_f64(most))
            .collect();
    }
    let plots = count(num::round_half_away(length / f64::midpoint(lo, hi))).clamp(fewest, most);
    let mut cuts = Vec::with_capacity(plots);
    let mut at = 0.0;
    for k in 1..plots {
        let (rest, after) = (length - at, num::to_f64(plots - k));
        let (a, b) = (
            num::max(lo, rest - after * hi),
            num::min(hi, rest - after * lo),
        );
        at += num::min(num::max(draw(range, rng), a), b);
        cuts.push(at);
    }
    cuts
}

/// The house plots of `strip`, frontages drawn from `range_m` (m).
pub(super) fn cut(
    strip: &Strip,
    fronts: &Fronts,
    range_m: [f64; 2],
    rng: &mut StageRng,
) -> Vec<House> {
    let house = |polygon| House {
        polygon,
        street: strip.street,
    };
    let Some(axis) = fronts.axis(&strip.polygon, strip.street) else {
        return vec![house(strip.polygon.clone())];
    };
    let units = f64::from(UNITS_PER_M);
    let len = libm::sqrt(num::to_f64_i64(
        i64::try_from(axis.len2()).unwrap_or(i64::MAX),
    ));
    let to_f = |v: i128| num::to_f64_i64(i64::try_from(v).unwrap_or(i64::MAX));
    let (start, length) = (to_f(axis.lo) / len, to_f(axis.hi - axis.lo) / len);
    let dir = [
        num::to_f64_i64(axis.dir.0) / len,
        num::to_f64_i64(axis.dir.1) / len,
    ];
    let normal = [-dir[1], dir[0]];
    let reach = reach(&strip.polygon);
    let range = [range_m[0] * units, range_m[1] * units];
    let paths: Vec<Vec<Point>> = positions(length, range, rng)
        .into_iter()
        .map(|s| {
            let t = start + s;
            let base = [
                f64::from(axis.origin.x) + dir[0] * t,
                f64::from(axis.origin.y) + dir[1] * t,
            ];
            let end = |sign: f64| {
                Point::new(
                    num::to_i32(num::round_half_away(base[0] + sign * normal[0] * reach)),
                    num::to_i32(num::round_half_away(base[1] + sign * normal[1] * reach)),
                )
            };
            vec![end(-1.0), end(1.0)]
        })
        .collect();
    if paths.is_empty() {
        return vec![house(strip.polygon.clone())];
    }
    overlay::slice(std::slice::from_ref(&strip.polygon), &paths)
        .into_iter()
        .map(house)
        .collect()
}

/// The width plus the height of the box around `polygon`, plus a metre, in units: a cut that
/// long each way from any point in the box crosses the whole polygon.
fn reach(polygon: &Polygon) -> f64 {
    let units = f64::from(UNITS_PER_M);
    let mut xs = polygon.outer.iter().map(|p| f64::from(p.x));
    let mut ys = polygon.outer.iter().map(|p| f64::from(p.y));
    let span = |v: &mut dyn Iterator<Item = f64>| {
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for x in v {
            lo = num::min(lo, x);
            hi = num::max(hi, x);
        }
        num::max(hi - lo, 0.0)
    };
    span(&mut xs) + span(&mut ys) + units
}

/// Whether `house` is a remnant: its frontage short of `min_units` by more than
/// [`TOLERANCE`], or twice its area below `min_area2`.
fn is_remnant(house: &House, fronts: &Fronts, min_units: i128, min_area2: i128) -> bool {
    twice_area_of(&house.polygon) < min_area2
        || fronts
            .axis(&house.polygon, house.street)
            .is_none_or(|axis| axis.shorter_than(min_units - TOLERANCE))
}

/// `houses` with every remnant joined to the neighbour it shares the longest edge with,
/// smallest remnant first (by area, then outer ring); a remnant without a neighbour stays.
///
/// Whether a plot is a remnant, and its area, are computed once and again only for a plot that
/// grew by a join.
pub(super) fn join_remnants(
    mut houses: Vec<House>,
    fronts: &Fronts,
    min_units: i128,
    min_area2: i128,
) -> Vec<House> {
    let remnant = |h: &House| is_remnant(h, fronts, min_units, min_area2);
    let mut open: Vec<bool> = houses.iter().map(remnant).collect();
    let mut areas: Vec<i128> = houses.iter().map(|h| twice_area_of(&h.polygon)).collect();
    loop {
        let next = (0..houses.len()).filter(|&i| open[i]).min_by(|&a, &b| {
            (areas[a], &houses[a].polygon.outer).cmp(&(areas[b], &houses[b].polygon.outer))
        });
        let Some(r) = next else {
            return houses;
        };
        let neighbour = (0..houses.len())
            .filter(|&i| i != r)
            .map(|i| (shared(&houses[r].polygon, &houses[i].polygon), i))
            .filter(|&(len, _)| len > 0)
            .max_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)))
            .map(|(_, i)| i);
        let joined = neighbour.and_then(|n| {
            let merged = overlay::union(
                std::slice::from_ref(&houses[r].polygon),
                std::slice::from_ref(&houses[n].polygon),
            );
            (merged.len() == 1).then_some((n, merged))
        });
        match joined {
            Some((n, mut merged)) => {
                houses[n].polygon = merged.remove(0);
                open[n] = remnant(&houses[n]);
                areas[n] = twice_area_of(&houses[n].polygon);
                houses.remove(r);
                open.remove(r);
                areas.remove(r);
            }
            None => open[r] = false,
        }
    }
}
