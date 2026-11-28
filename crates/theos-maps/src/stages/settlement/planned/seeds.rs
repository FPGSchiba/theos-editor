//! The seeds of `planned_streets` (spec P29 §5.7): a priority queue keyed by closeness to the
//! centre, then distance from degenerate points and water (farther first), ties broken by
//! lattice position; and the seeds a street gives.
//!
//! The first lines start from the main streets, so the grid hangs off them: their seeds come in
//! tier 0, ahead of every seed of tier 1 (the other streets and the lines laid since). A street
//! gives seeds every `d_sep` of its family along its length: on the street where it runs across
//! the family (a line starts from it), and at [`SEED_OFFSET`] times `d_sep` to either side
//! where it runs along the family (the next parallel line).

use std::cmp::Reverse;
use std::collections::BTreeSet;

use crate::kernels::geometry::lattice::{Point, point_m, snap};
use crate::kernels::num;

/// How far beside a street of its own family a seed lies, in `d_sep`. A line stops closer than
/// `d_sep` to its family (§5.7), so a parallel line seeded at exactly `d_sep` would stop at its
/// first wobble; Jobard and Lefer's seeds lie one and a half to two stop distances apart.
pub(super) const SEED_OFFSET: f64 = 1.5;

/// The tier of a seed: the main streets' seeds go first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Tier {
    /// From a main street.
    Main,
    /// From any other street.
    Other,
}

/// A seed in the queue, ordered by its key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Seed {
    /// The tier.
    pub tier: Tier,
    /// The squared distance from the centre, square units.
    pub centre_d2: i128,
    /// The distance from the nearest degenerate point or water, units, farther first.
    pub clearance: Reverse<i32>,
    /// The seed's lattice point (its order breaks ties).
    pub at: Point,
}

/// The queue of seeds of one family. A point is queued once.
#[derive(Debug, Clone, Default)]
pub(super) struct SeedQueue {
    queue: BTreeSet<Seed>,
    seen: BTreeSet<Point>,
}

impl SeedQueue {
    /// Queues `seed` unless its point was queued before.
    pub(super) fn push(&mut self, seed: Seed) {
        if self.seen.insert(seed.at) {
            self.queue.insert(seed);
        }
    }

    /// The first seed, removed from the queue.
    pub(super) fn pop(&mut self) -> Option<Seed> {
        self.queue.pop_first()
    }
}

/// The points of the polyline `line` every `spacing_m` along it, starting half a spacing in,
/// each with the unit direction of its segment (`[x, y]` m).
pub(super) fn along(line: &[Point], spacing_m: f64) -> Vec<([f64; 2], [f64; 2])> {
    let mut out = Vec::new();
    if spacing_m.is_nan() || spacing_m <= 0.0 {
        return out;
    }
    let mut next = 0.5 * spacing_m;
    let mut walked = 0.0;
    for pair in line.windows(2) {
        let (a, b) = (point_m(pair[0]), point_m(pair[1]));
        let len = libm::hypot(b[0] - a[0], b[1] - a[1]);
        if len <= 0.0 {
            continue;
        }
        let dir = [(b[0] - a[0]) / len, (b[1] - a[1]) / len];
        while next <= walked + len {
            let along = next - walked;
            out.push(([a[0] + along * dir[0], a[1] + along * dir[1]], dir));
            next += spacing_m;
        }
        walked += len;
    }
    out
}

/// The squared distance of two lattice points, square units.
pub(super) fn points_dist2(a: Point, b: Point) -> i128 {
    let dx = i128::from(a.x) - i128::from(b.x);
    let dy = i128::from(a.y) - i128::from(b.y);
    dx * dx + dy * dy
}

/// A clearance in metres as the queue's units (an infinite one as the largest).
pub(super) fn clearance_units(m: f64) -> Reverse<i32> {
    Reverse(snap(num::min(m, 1.0e7)).unwrap_or(i32::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seed(tier: Tier, d2: i128, clear: i32, x: i32, y: i32) -> Seed {
        Seed {
            tier,
            centre_d2: d2,
            clearance: Reverse(clear),
            at: Point::new(x, y),
        }
    }

    #[test]
    fn the_queue_orders_by_tier_centre_clearance_then_lattice_position() {
        let mut q = SeedQueue::default();
        q.push(seed(Tier::Other, 1, 9, 0, 0));
        q.push(seed(Tier::Main, 5, 1, 7, 3));
        q.push(seed(Tier::Main, 5, 1, 2, 3));
        q.push(seed(Tier::Main, 5, 4, 9, 9));
        q.push(seed(Tier::Main, 4, 0, 1, 1));
        q.push(seed(Tier::Main, 4, 0, 1, 1)); // queued once
        let order: Vec<(i32, i32)> = std::iter::from_fn(|| q.pop())
            .map(|s| (s.at.x, s.at.y))
            .collect();
        assert_eq!(order, [(1, 1), (9, 9), (2, 3), (7, 3), (0, 0)]);
    }

    #[test]
    fn a_street_gives_points_every_spacing() {
        let line = [
            Point::new(0, 0),
            Point::new(16 * 60, 0),
            Point::new(16 * 60, 16 * 40),
        ];
        let pts: Vec<[f64; 2]> = along(&line, 40.0).into_iter().map(|(p, _)| p).collect();
        assert_eq!(pts, [[20.0, 0.0], [60.0, 0.0], [60.0, 40.0]]);
        assert_eq!(along(&line, 40.0)[2].1, [0.0, 1.0]);
    }
}
