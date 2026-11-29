//! Step 3 of `parcels` (spec §5.10): the inner rest split by the oriented-box recursion.
//!
//! A piece with street access that is larger than the style's largest plot is cut across the
//! long side of its minimum-area box (`min_area_box`), through the middle shifted by a random
//! share `irregularity` of the short side. A cut that would leave a piece below `min_area_m2`,
//! or a piece without access, is tried the other way (along the long side, through the middle:
//! Vanegas' omega = 1); when neither cut holds, the piece stays whole. As in Vanegas, the seeds of
//! the children's random streams are drawn before the recursion enters them.
//!
//! **Stop rule.** A piece without access is never cut: the recursion stops when area and
//! frontage are in range, and frontage is undefined without access. Such a piece becomes a yard
//! or a garden whole (`block`).
//!
//! Areas and access are decided in integers; only the cut lines are built in floats and
//! snapped, like every other cut.

use super::fronts::{Fronts, twice_area_of};
use crate::kernels::geometry::lattice::{Point, Polygon, UNITS_PER_M};
use crate::kernels::geometry::min_box::min_area_box;
use crate::kernels::geometry::overlay;
use crate::kernels::geometry::predicates::PointQ;
use crate::kernels::num;
use crate::rng::StageRng;

/// The key of the random stream of a piece of the inner rest.
const KEY: &str = "parcels-core";
/// The deepest recursion; a piece is left whole below it.
const MAX_DEPTH: u32 = 24;

/// When the recursion stops.
#[derive(Debug, Clone, Copy)]
pub(super) struct Limits {
    /// Twice the largest plot's area, square units: a piece no larger is not cut.
    pub max_area2: i128,
    /// Twice the smallest area a cut may leave, square units.
    pub min_area2: i128,
    /// The share of the short side the cut may leave the middle by.
    pub irregularity: f64,
}

fn to_f(q: i128) -> f64 {
    num::to_f64_i64(i64::try_from(q).unwrap_or(if q < 0 { i64::MIN } else { i64::MAX }))
}

fn point_f(q: PointQ) -> [f64; 2] {
    [to_f(q.x) / to_f(q.den), to_f(q.y) / to_f(q.den)]
}

/// The two cut lines of `polygon`: across the long side (shifted by `shift`, a share of the
/// short side) and along it, each as a path long enough to cross the polygon.
fn cut_lines(polygon: &Polygon, shift: f64) -> Option<[Vec<Point>; 2]> {
    let mbox = min_area_box(&polygon.outer);
    let corners = mbox.corners.map(point_f);
    let side = |a: [f64; 2], b: [f64; 2]| libm::hypot(b[0] - a[0], b[1] - a[1]);
    let (l1, l2) = (side(corners[0], corners[1]), side(corners[1], corners[2]));
    let (long_len, short_len) = (num::max(l1, l2), num::min(l1, l2));
    let (ax, ay) = (
        num::to_f64_i64(mbox.long_axis.0),
        num::to_f64_i64(mbox.long_axis.1),
    );
    let axis_len = libm::hypot(ax, ay);
    if short_len <= 0.0 || axis_len <= 0.0 {
        return None;
    }
    let along = [ax / axis_len, ay / axis_len];
    let across = [-along[1], along[0]];
    let centre = [
        f64::midpoint(corners[0][0], corners[2][0]),
        f64::midpoint(corners[0][1], corners[2][1]),
    ];
    let reach = long_len + short_len + f64::from(UNITS_PER_M);
    let line = |through: [f64; 2], dir: [f64; 2]| {
        [-1.0, 1.0]
            .map(|sign| {
                Point::new(
                    num::to_i32(num::round_half_away(through[0] + sign * dir[0] * reach)),
                    num::to_i32(num::round_half_away(through[1] + sign * dir[1] * reach)),
                )
            })
            .to_vec()
    };
    let offset = shift * short_len;
    let shifted = [centre[0] + along[0] * offset, centre[1] + along[1] * offset];
    Some([line(shifted, across), line(centre, along)])
}

/// The pieces `polygon` (which has access) is cut into by `path`, when the cut holds: at least
/// two pieces, none below the minimum and none without access.
fn try_cut(
    polygon: &Polygon,
    path: &[Point],
    fronts: &Fronts,
    limits: Limits,
) -> Option<Vec<Polygon>> {
    let pieces = overlay::slice(std::slice::from_ref(polygon), &[path.to_vec()]);
    let holds = pieces.len() >= 2
        && pieces
            .iter()
            .all(|p| twice_area_of(p) >= limits.min_area2 && fronts.has_access(p));
    holds.then_some(pieces)
}

fn split_one(
    polygon: Polygon,
    fronts: &Fronts,
    limits: Limits,
    mut rng: StageRng,
    depth: u32,
    out: &mut Vec<Polygon>,
) {
    let access = fronts.has_access(&polygon);
    if !access || depth >= MAX_DEPTH || twice_area_of(&polygon) <= limits.max_area2 {
        out.push(polygon);
        return;
    }
    let shift = (2.0 * rng.uniform() - 1.0) * limits.irregularity;
    let pieces = cut_lines(&polygon, shift).and_then(|[across, along]| {
        try_cut(&polygon, &across, fronts, limits)
            .or_else(|| try_cut(&polygon, &along, fronts, limits))
    });
    let Some(pieces) = pieces else {
        out.push(polygon);
        return;
    };
    let seeds: Vec<u64> = pieces.iter().map(|_| rng.next_u64()).collect();
    for (piece, seed) in pieces.into_iter().zip(seeds) {
        split_one(
            piece,
            fronts,
            limits,
            StageRng::for_key(seed, KEY),
            depth + 1,
            out,
        );
    }
}

/// The pieces of the inner rest `rest`, each split until it is no larger than the largest plot.
pub(super) fn split(
    rest: Vec<Polygon>,
    fronts: &Fronts,
    limits: Limits,
    rng: &mut StageRng,
) -> Vec<Polygon> {
    let seeds: Vec<u64> = rest.iter().map(|_| rng.next_u64()).collect();
    let mut out = Vec::new();
    for (polygon, seed) in rest.into_iter().zip(seeds) {
        split_one(
            polygon,
            fronts,
            limits,
            StageRng::for_key(seed, KEY),
            0,
            &mut out,
        );
    }
    out
}
