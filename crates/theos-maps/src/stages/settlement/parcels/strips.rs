//! Step 1 of `parcels` (spec §5.10): the street-front strips of a block.
//!
//! The band is the block minus the block inset by the plot depth (`overlay::offset`, mitred).
//! It is cut at each convex corner of every ring (`bisector_cut`; a corner within about 0.06
//! degrees of straight gets no cut, and so does one sharper than about 29 degrees), so each
//! piece faces one street. Where the two sides of a
//! corner face streets of different widths, the wider street keeps the corner (Vanegas' street-
//! width rule): the cut runs from the corner of the inset core straight across the band to the
//! narrower side instead of along the bisector. A side that faces no street counts as width 0,
//! so a street keeps the corner it shares with the wall, the water or the square.
//!
//! A reflex corner is cut along its inward bisector when it turns by 20 degrees or more, and a
//! reflex or straight corner wherever the street changes (see [`corner_cut`]).
//!
//! Each piece faces the widest street it has an edge on ([`Fronts::street`]); a piece with no
//! edge on a street joins the core as the inner rest.
//!
//! The cut paths are the only float use: their points are built from unit vectors and snapped
//! once, like `bisector_cut`'s end point; which corner gets which cut, and which piece faces
//! which street, is decided in integers.

use std::cmp::Ordering;

use super::fronts::Fronts;
use crate::kernels::geometry::bisector::bisector_cut;
use crate::kernels::geometry::lattice::{Point, Polygon, Ring};
use crate::kernels::geometry::overlay::{self, OverlayError};
use crate::kernels::geometry::predicates::orient;
use crate::kernels::geometry::wide::{mul, nonneg};
use crate::kernels::num;

/// How far a cut reaches past the core's corner, lattice units.
const MARGIN: f64 = 4.0;
/// The longest bisector cut, in plot depths: a convex corner sharper than about 29 degrees is
/// left uncut (its cut would end inside the band, and the overlay ignores a cut that ends
/// inside), and a reflex corner's cut is capped there.
const MAX_REACH: f64 = 4.0;

/// A piece of the band that faces one street.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Strip {
    /// The piece.
    pub polygon: Polygon,
    /// The line id of the street it faces.
    pub street: u32,
}

/// A block split into its strips and its inner rest.
#[derive(Debug, Default)]
pub(super) struct Split {
    /// The strips, by the first point of their outer ring.
    pub strips: Vec<Strip>,
    /// The inner rest: the core and the band's pieces that face no street, merged.
    pub rest: Vec<Polygon>,
}

/// A float vector.
type Vec2 = [f64; 2];

fn sub(a: Point, b: Point) -> Vec2 {
    [
        f64::from(a.x) - f64::from(b.x),
        f64::from(a.y) - f64::from(b.y),
    ]
}

fn unit(v: Vec2) -> Option<Vec2> {
    let len = libm::hypot(v[0], v[1]);
    (len > 0.0).then(|| [v[0] / len, v[1] / len])
}

fn at(p: Vec2) -> Point {
    Point::new(
        num::to_i32(num::round_half_away(p[0])),
        num::to_i32(num::round_half_away(p[1])),
    )
}

fn offset(p: Point, v: Vec2, by: f64) -> Point {
    at([f64::from(p.x) + v[0] * by, f64::from(p.y) + v[1] * by])
}

/// Whether the convex corner `prev`-`corner`-`next` is sharper than `arccos(7/8)` (about 29
/// degrees), where the bisector to the core's corner is longer than [`MAX_REACH`] plot depths
/// (`1 / sin(angle / 2) > 4`). Exact: with `a`, `b` the sides from the corner, the corner is that
/// sharp when `a . b > 0` and `64 (a . b)^2 > 49 |a|^2 |b|^2`, compared in 256 bits.
pub(super) fn too_sharp(prev: Point, corner: Point, next: Point) -> bool {
    let d = |p: Point| {
        (
            i128::from(p.x) - i128::from(corner.x),
            i128::from(p.y) - i128::from(corner.y),
        )
    };
    let (a, b) = (d(prev), d(next));
    let dot = a.0 * b.0 + a.1 * b.1;
    if dot <= 0 {
        return false;
    }
    let (len_a, len_b) = (a.0 * a.0 + a.1 * a.1, b.0 * b.0 + b.1 * b.1);
    let eight_dot = nonneg(8 * dot);
    mul(eight_dot, eight_dot) > mul(nonneg(49 * len_a), nonneg(len_b))
}

/// Whether the reflex corner `prev`-`corner`-`next` turns by less than 20 degrees, the least
/// turn of a reflex corner on one street that is cut (a polyline street bending by less keeps
/// one strip round the bend): the sides from the corner meet at more than 160 degrees. Exact: with `a`, `b`
/// the sides from the corner, `a . b < 0` and `10000 (a . b)^2 > 8830 |a|^2 |b|^2`
/// (`cos^2(160 degrees) = 0.88302...`), compared in 256 bits.
fn turns_less_than_min(prev: Point, corner: Point, next: Point) -> bool {
    let d = |p: Point| {
        (
            i128::from(p.x) - i128::from(corner.x),
            i128::from(p.y) - i128::from(corner.y),
        )
    };
    let (a, b) = (d(prev), d(next));
    let dot = a.0 * b.0 + a.1 * b.1;
    if dot >= 0 {
        return false;
    }
    let (len_a, len_b) = (a.0 * a.0 + a.1 * a.1, b.0 * b.0 + b.1 * b.1);
    let scaled = nonneg(-100 * dot);
    mul(scaled, scaled) > mul(nonneg(8830 * len_a), nonneg(len_b))
}

/// The outward normal of the side along `dir` (pointing from `prev` to `next` around the ring):
/// rings are wound with positive area, so the interior lies to the left of each side.
fn outward(dir: Vec2) -> Vec2 {
    [dir[1], -dir[0]]
}

/// The cut path at corner `i` of `ring`, whose sides face `sides`, for strips `depth` units
/// deep; `None` where the corner gets no cut.
///
/// A convex corner is cut along its bisector, or across to the narrower side when the widths
/// differ; a convex corner sharper than about 29 degrees ([`too_sharp`]) is not cut. A reflex
/// corner is cut along its inward bisector when it turns by at least 20 degrees
/// ([`turns_less_than_min`]), so an L-shaped strip on one street is split at its inner corner. Where
/// the street changes, every reflex corner is cut, and a straight one (within `bisector_cut`'s
/// 0.06 degrees) square to its sides, so no piece runs along two streets. A corner between two sides that face no street gets no cut. Which cut a
/// corner gets is decided exactly; only the cut's points are built in floats.
pub(super) fn corner_cut(
    ring: &Ring,
    sides: &[Option<u32>],
    i: usize,
    depth: i32,
    fronts: &Fronts,
) -> Option<Vec<Point>> {
    let n = ring.len();
    if n < 3 || sides.len() != n {
        return None;
    }
    let (before, after) = (sides[(i + n - 1) % n], sides[i]);
    if before.is_none() && after.is_none() {
        return None;
    }
    let (prev, corner, next) = (ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]);
    let to_prev = unit(sub(prev, corner))?;
    let to_next = unit(sub(next, corner))?;
    let sin_half = libm::hypot(to_prev[0] - to_next[0], to_prev[1] - to_next[1]) / 2.0;
    let depth_f = f64::from(depth);
    let reach = num::min(
        depth_f / num::max(sin_half, f64::MIN_POSITIVE),
        MAX_REACH * depth_f,
    );
    let turn = orient(prev, corner, next);
    let Some((_, core)) = bisector_cut(ring, i, num::to_i32(libm::ceil(reach))) else {
        // A reflex corner is cut when it turns by at least 20 degrees, a reflex or
        // straight corner also wherever the street changes.
        let reflex_cut = turn == Ordering::Less && !turns_less_than_min(prev, corner, next);
        if before == after && !reflex_cut {
            return None;
        }
        let square = unit(outward(sub(next, prev))).map(|v| [-v[0], -v[1]])?;
        let (dir, by) = match turn {
            Ordering::Less => (
                unit([-(to_prev[0] + to_next[0]), -(to_prev[1] + to_next[1])])?,
                reach,
            ),
            _ => (square, depth_f),
        };
        return Some(vec![corner, offset(corner, dir, by + MARGIN)]);
    };
    if too_sharp(prev, corner, next) {
        return None;
    }
    // A point just inside the core.
    let (_, inside) = bisector_cut(ring, i, num::to_i32(libm::ceil(reach + MARGIN)))?;
    let (w_before, w_after) = (fronts.width(before), fronts.width(after));
    if w_before == w_after {
        return Some(vec![corner, inside]);
    }
    // The narrower side loses the corner: cut from the core's corner across to that side.
    let side = if w_after < w_before {
        to_next
    } else {
        [-to_prev[0], -to_prev[1]]
    };
    Some(vec![
        inside,
        core,
        offset(core, outward(side), depth_f + MARGIN),
    ])
}

/// The strips of `block` for strips `depth` units deep.
///
/// # Errors
/// [`OverlayError`] when the inset leaves the overlay's coordinate range.
pub(super) fn strips(block: &Polygon, fronts: &Fronts, depth: i32) -> Result<Split, OverlayError> {
    let block = std::slice::from_ref(block);
    let core = overlay::offset(block, -depth)?;
    let band = overlay::difference(block, &core);
    let mut paths = Vec::new();
    for (ring, sides) in std::iter::once(&block[0].outer)
        .chain(&block[0].holes)
        .zip(&fronts.rings)
    {
        paths.extend((0..ring.len()).filter_map(|i| corner_cut(ring, sides, i, depth, fronts)));
    }
    let mut split = Split::default();
    let mut rest = core;
    for piece in overlay::slice(&band, &paths) {
        match fronts.street(&piece) {
            Some(street) => split.strips.push(Strip {
                polygon: piece,
                street,
            }),
            None => rest.push(piece),
        }
    }
    split.rest = overlay::union(&rest, &[]);
    Ok(split)
}
