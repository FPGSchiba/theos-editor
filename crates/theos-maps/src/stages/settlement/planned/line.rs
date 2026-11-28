//! The stop rules of one planned line (spec P29 §5.7) and the line they leave.
//!
//! The tracer asks [`LineRules::stop`] before it keeps each new vertex. In order:
//!
//! 1. **Zone, wall, lake, disc**: a vertex outside the zone, a segment through a wall cell
//!    outside a gate, a lake cell or the disc around a degenerate point is refused.
//! 2. **River**: a segment into a river opens a crossing at the last dry vertex. The crossing
//!    is refused once its wet length reaches `bridge_max_m`; when it lands, the straight bridge
//!    from the dry vertex to the landing must be shorter than `bridge_max_m`, pass no lake, no
//!    wall cell outside a gate and no disc (it is laid straight), and have its middle at
//!    least `bridge_spacing_m` from every bridge (the graph's, this stage's and this line's).
//!    A crossing that is refused or still open when the line ends is cut back to its dry
//!    vertex, so the line stops at the bank.
//! 3. **Separation**: a vertex closer than `d_sep` to a street of the line's family ends the
//!    line there, as does a vertex closer than `d_sep` to the line itself more than twice
//!    `d_sep` back along it (a spiral or a closing ring, which then joins that point).
//!
//! The bridges' spacing is measured between their middles in a straight line, which is never
//! longer than the way along the river.

use crate::kernels::geometry::lattice::{Point, point_m};

use super::ground::Ground;
use super::separation::FamilyIndex;
use super::trace::{Stop, Way};

/// The distance between two lattice points, m.
pub(super) fn metres(a: Point, b: Point) -> f64 {
    let (a, b) = (point_m(a), point_m(b));
    libm::hypot(a[0] - b[0], a[1] - b[1])
}

/// The middle of the segment `a`-`b`, m.
pub(super) fn middle(a: Point, b: Point) -> [f64; 2] {
    let (a, b) = (point_m(a), point_m(b));
    [f64::midpoint(a[0], b[0]), f64::midpoint(a[1], b[1])]
}

/// The limits the rules read, m.
#[derive(Debug, Clone, Copy)]
pub(super) struct Limits {
    /// The separation of the line's family.
    pub d_sep: f64,
    /// The longest bridge.
    pub bridge_max: f64,
    /// The least distance between bridges.
    pub bridge_spacing: f64,
}

/// An open river crossing.
#[derive(Debug, Clone, Copy)]
struct Crossing {
    /// The index of the last dry vertex.
    entry: usize,
    /// The length walked in it so far, m.
    wet_m: f64,
}

/// One way of the line from its seed.
#[derive(Debug, Clone, Default)]
struct WayState {
    /// The vertices kept, from the seed, with their distance along the line from it (negative
    /// on the way back).
    points: Vec<(Point, f64)>,
    crossing: Option<Crossing>,
    /// The bridges, as (dry vertex, landing) indices.
    bridges: Vec<(usize, usize)>,
    /// How many vertices remain after a crossing was cut back.
    cut: Option<usize>,
    /// The point of the line itself this way ends at.
    join: Option<Point>,
}

impl WayState {
    /// The vertices that remain.
    fn kept(&self) -> &[(Point, f64)] {
        let n = self.cut.unwrap_or(self.points.len()).min(self.points.len());
        &self.points[..n]
    }
}

/// The stop rules of one line, and what it kept.
pub(super) struct LineRules<'a> {
    ground: &'a Ground,
    family: &'a FamilyIndex,
    bridges: &'a [[f64; 2]],
    limits: Limits,
    ways: [WayState; 2],
    /// The middles of this line's bridges so far, m.
    own_bridges: Vec<[f64; 2]>,
}

/// A traced line after the rules: its vertices from the back end through the seed to the
/// ahead end, the bridges as index ranges, and the points of the line each end joins.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Kept {
    /// The vertices.
    pub points: Vec<Point>,
    /// The bridges, as (first, last) indices into `points`.
    pub bridges: Vec<(usize, usize)>,
    /// The point of the line itself the start joins.
    pub join_start: Option<Point>,
    /// The point of the line itself the end joins.
    pub join_end: Option<Point>,
}

fn way_index(way: Way) -> usize {
    match way {
        Way::Ahead => 0,
        Way::Back => 1,
    }
}

impl<'a> LineRules<'a> {
    /// The rules of a line from `seed` against `family` (its family's streets) and the
    /// middles of the bridges laid so far.
    pub(super) fn new(
        ground: &'a Ground,
        family: &'a FamilyIndex,
        bridges: &'a [[f64; 2]],
        limits: Limits,
        seed: Point,
    ) -> Self {
        let start = WayState {
            points: vec![(seed, 0.0)],
            ..WayState::default()
        };
        Self {
            ground,
            family,
            bridges,
            limits,
            ways: [start.clone(), start],
            own_bridges: Vec::new(),
        }
    }

    /// Refuses the vertex, cutting an open crossing back to its dry vertex.
    fn halt(&mut self, w: usize) -> Stop {
        let state = &mut self.ways[w];
        if let Some(c) = state.crossing.take() {
            state.cut = Some(c.entry + 1);
        }
        Stop::Halt
    }

    /// Whether a bridge with its middle at `mid` keeps the spacing.
    fn spaced(&self, mid: [f64; 2]) -> bool {
        self.bridges
            .iter()
            .chain(&self.own_bridges)
            .all(|b| libm::hypot(b[0] - mid[0], b[1] - mid[1]) >= self.limits.bridge_spacing)
    }

    /// The point of the line itself, more than twice `d_sep` back along it, that `q` (at
    /// `arc` along the line) lies closer than `d_sep` to; the first such point of the way
    /// ahead, then of the way back.
    fn own_near(&self, q: Point, arc: f64) -> Option<Point> {
        let d = self.limits.d_sep;
        self.ways
            .iter()
            .flat_map(WayState::kept)
            .find(|&&(p, a)| libm::fabs(arc - a) > 2.0 * d && metres(p, q) < d)
            .map(|&(p, _)| p)
    }

    /// The rule for the new segment `last`-`q` of `way` (see the module docs).
    pub(super) fn stop(&mut self, way: Way, last: Point, q: Point) -> Stop {
        let w = way_index(way);
        if way == Way::Back && self.ways[0].join.is_some() {
            // The way ahead closed the line on itself: there is no way back.
            return Stop::Halt;
        }
        let ground = self.ground;
        if !ground.in_zone(q) || !ground.wall_clear(last, q) {
            return self.halt(w);
        }
        let passed = ground.passed(last, q);
        if passed.lake || passed.disc {
            return self.halt(w);
        }
        let len = metres(last, q);
        let index = self.ways[w].points.len();
        if passed.river || self.ways[w].crossing.is_some() {
            let mut c = self.ways[w].crossing.unwrap_or(Crossing {
                entry: index - 1,
                wet_m: 0.0,
            });
            c.wet_m += len;
            self.ways[w].crossing = Some(c);
            if c.wet_m >= self.limits.bridge_max {
                return self.halt(w);
            }
            if !ground.is_river(q) {
                let dry = self.ways[w].points[c.entry].0;
                let mid = middle(dry, q);
                let chord = ground.passed(dry, q);
                if metres(dry, q) >= self.limits.bridge_max
                    || chord.lake
                    || chord.disc
                    || !ground.wall_clear(dry, q)
                    || !self.spaced(mid)
                {
                    return self.halt(w);
                }
                self.own_bridges.push(mid);
                let state = &mut self.ways[w];
                state.bridges.push((c.entry, index));
                state.crossing = None;
            }
        }
        let sign = if way == Way::Ahead { 1.0 } else { -1.0 };
        let arc = self.ways[w].points[index - 1].1 + sign * len;
        let mut verdict = Stop::Go;
        if self.family.too_close(q) {
            verdict = Stop::HaltAndJoin;
        } else if let Some(p) = self.own_near(q, arc) {
            self.ways[w].join = Some(p);
            verdict = Stop::HaltAndJoin;
        }
        if verdict == Stop::HaltAndJoin && self.ways[w].crossing.is_some() {
            self.ways[w].join = None;
            return self.halt(w);
        }
        self.ways[w].points.push((q, arc));
        verdict
    }

    /// The line the rules kept, once the tracer is done: an open crossing is cut back to its
    /// dry vertex.
    pub(super) fn finish(mut self) -> Kept {
        for w in 0..2 {
            let state = &mut self.ways[w];
            if let Some(c) = state.crossing.take() {
                state.cut = Some(c.entry + 1);
                state.join = None;
            }
        }
        let [ahead, back] = &self.ways;
        let (back_kept, ahead_kept) = (back.kept(), ahead.kept());
        let nb = back_kept.len();
        let mut points: Vec<Point> = back_kept.iter().rev().map(|&(p, _)| p).collect();
        points.extend(ahead_kept.iter().skip(1).map(|&(p, _)| p));
        let mut bridges: Vec<(usize, usize)> = back
            .bridges
            .iter()
            .filter(|&&(_, land)| land < nb)
            .map(|&(dry, land)| (nb - 1 - land, nb - 1 - dry))
            .collect();
        bridges.extend(
            ahead
                .bridges
                .iter()
                .filter(|&&(_, land)| land < ahead_kept.len())
                .map(|&(dry, land)| (nb - 1 + dry, nb - 1 + land)),
        );
        bridges.sort_unstable();
        let cut_back = back.cut.is_some_and(|n| n < back.points.len());
        let cut_ahead = ahead.cut.is_some_and(|n| n < ahead.points.len());
        Kept {
            points,
            bridges,
            join_start: back.join.filter(|_| !cut_back),
            join_end: ahead.join.filter(|_| !cut_ahead),
        }
    }
}
