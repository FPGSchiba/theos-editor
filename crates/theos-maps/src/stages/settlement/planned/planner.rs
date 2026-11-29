//! The laying of planned streets (spec P29 §5.7): the seed queue of each family, the tracing of
//! each seed under the stop rules ([`LineRules`]), the lookahead joins, the simplification, and
//! the lines laid in the graph.
//!
//! The existing streets are sorted into the two families by the field: a segment within 45° of
//! the major eigenvector at its middle is of the major family. They count for the separation
//! rule and give the first seeds, the main streets ahead of all others. Major lines (class
//! `street`) come first, then minor ones (class `lane`), whose first seeds lie on every street
//! laid so far.

use crate::kernels::geometry::lattice::{Point, point_m, snap};
use crate::stages::settlement::graph::{GraphError, Line, StreetClass, StreetGraph};

use super::field::TensorField;
use super::ground::Ground;
use super::join;
use super::line::{Kept, Limits, LineRules, middle};
use super::params::PlannedStreetsParams;
use super::seeds::{self, SEED_OFFSET, Seed, SeedQueue, Tier};
use super::separation::{Family, FamilyIndex};
use super::simplify::douglas_peucker;
use super::trace::trace_both_ways;

/// The id of the stage the lines carry.
pub(super) const STAGE: &str = "planned_streets";

/// The planner of one stage run.
pub(super) struct Planner<'a> {
    ground: &'a Ground,
    field: &'a TensorField,
    params: &'a PlannedStreetsParams,
    centre: Point,
    /// The graph, with every line laid so far.
    pub graph: StreetGraph,
    major: FamilyIndex,
    minor: FamilyIndex,
    /// The middles of all bridges, m.
    bridges: Vec<[f64; 2]>,
    /// The lines this stage laid, in order, with their ids in the graph.
    pub lines: Vec<Line>,
    /// The ids of `lines` in the graph.
    pub ids: Vec<u32>,
    /// How many lines of each family were laid (major, minor).
    pub laid: [usize; 2],
    /// How many bridges this stage laid.
    pub bridges_laid: usize,
}

/// The unit direction of a segment, `[0, 0]` for a point.
fn unit(a: Point, b: Point) -> [f64; 2] {
    let (a, b) = (point_m(a), point_m(b));
    let d = [b[0] - a[0], b[1] - a[1]];
    let l = libm::hypot(d[0], d[1]);
    if l > 0.0 {
        [d[0] / l, d[1] / l]
    } else {
        [0.0, 0.0]
    }
}

/// `[x, y]` m on the lattice; `None` off it.
fn lattice(m: [f64; 2]) -> Option<Point> {
    Some(Point::new(snap(m[0]).ok()?, snap(m[1]).ok()?))
}

impl<'a> Planner<'a> {
    /// A planner on `graph`, its streets sorted into the families by `field`.
    pub(super) fn new(
        ground: &'a Ground,
        field: &'a TensorField,
        params: &'a PlannedStreetsParams,
        centre: Point,
        graph: StreetGraph,
    ) -> Self {
        let mut planner = Self {
            ground,
            field,
            params,
            centre,
            major: FamilyIndex::new(params.d_sep_major),
            minor: FamilyIndex::new(params.d_sep_minor),
            bridges: Vec::new(),
            lines: Vec::new(),
            ids: Vec::new(),
            laid: [0, 0],
            bridges_laid: 0,
            graph,
        };
        let mut sorted = Vec::new();
        for edge in &planner.graph.edges {
            if edge.bridge
                && let (Some(&a), Some(&b)) = (edge.line.first(), edge.line.last())
            {
                planner.bridges.push(middle(a, b));
            }
            for pair in edge.line.windows(2) {
                let mid = middle(pair[0], pair[1]);
                if let Some(f) = planner.family_of(mid, unit(pair[0], pair[1])) {
                    sorted.push((f, pair[0], pair[1]));
                }
            }
        }
        for (f, a, b) in sorted {
            planner.index_mut(f).add_segment(a, b);
        }
        planner
    }

    /// The family a street heading `u` at `at` (m) runs along; `None` where the field gives no
    /// direction.
    fn family_of(&self, at: [f64; 2], u: [f64; 2]) -> Option<Family> {
        let v = self.field.major(at[0], at[1], u)?;
        let along = libm::fabs(u[0] * v[0] + u[1] * v[1]);
        Some(if along >= std::f64::consts::FRAC_1_SQRT_2 {
            Family::Major
        } else {
            Family::Minor
        })
    }

    fn index(&self, f: Family) -> &FamilyIndex {
        match f {
            Family::Major => &self.major,
            Family::Minor => &self.minor,
        }
    }

    fn index_mut(&mut self, f: Family) -> &mut FamilyIndex {
        match f {
            Family::Major => &mut self.major,
            Family::Minor => &mut self.minor,
        }
    }

    fn d_sep(&self, f: Family) -> f64 {
        match f {
            Family::Major => self.params.d_sep_major,
            Family::Minor => self.params.d_sep_minor,
        }
    }

    /// Queues `p` as a seed of `tier` when a line may start there.
    pub(super) fn push(&self, queue: &mut SeedQueue, p: Point, tier: Tier) {
        if self.ground.seed_ok(p) {
            queue.push(Seed {
                tier,
                centre_d2: seeds::points_dist2(p, self.centre),
                clearance: seeds::clearance_units(self.ground.clearance_m(p)),
                at: p,
            });
        }
    }

    /// Queues the seeds of family `f` the street `line` gives (of family `of` where known, else
    /// sorted by the field at each seed).
    fn seeds_from(
        &self,
        queue: &mut SeedQueue,
        line: &[Point],
        of: Option<Family>,
        f: Family,
        tier: Tier,
    ) {
        let d = self.d_sep(f);
        for (p, u) in seeds::along(line, d) {
            let Some(family) = of.or_else(|| self.family_of(p, u)) else {
                continue;
            };
            if family == f {
                let n = [-u[1], u[0]];
                for side in [-1.0, 1.0] {
                    let off = side * SEED_OFFSET * d;
                    if let Some(q) = lattice([p[0] + off * n[0], p[1] + off * n[1]]) {
                        self.push(queue, q, tier);
                    }
                }
            } else if let Some(q) = lattice(p) {
                self.push(queue, q, tier);
            }
        }
    }

    /// The first seeds of family `f`: from every street of the graph, the main streets in the
    /// first tier.
    pub(super) fn first_seeds(&self, f: Family) -> SeedQueue {
        let mut queue = SeedQueue::default();
        for edge in &self.graph.edges {
            let tier = if edge.class == StreetClass::MainStreet {
                Tier::Main
            } else {
                Tier::Other
            };
            let of = (edge.stage == STAGE).then_some(if edge.class == StreetClass::Lane {
                Family::Minor
            } else {
                Family::Major
            });
            self.seeds_from(&mut queue, &edge.line, of, f, tier);
        }
        queue
    }

    /// Lays the lines of family `f` from the seeds of `queue` until it is empty; every line
    /// laid queues the seeds beside it.
    ///
    /// # Errors
    /// The graph's errors.
    pub(super) fn run(
        &mut self,
        f: Family,
        mut queue: SeedQueue,
        cancel: &dyn Fn() -> bool,
    ) -> Result<bool, GraphError> {
        while let Some(seed) = queue.pop() {
            if cancel() {
                return Ok(false);
            }
            if self.index(f).too_close(seed.at) {
                continue;
            }
            let Some(pieces) = self.trace(seed.at, f) else {
                continue;
            };
            let class = match f {
                Family::Major => StreetClass::Street,
                Family::Minor => StreetClass::Lane,
            };
            let width_m = self.params.width_m.of(class);
            let lines: Vec<Line> = pieces
                .iter()
                .map(|(points, bridge)| Line {
                    points: points.clone(),
                    class,
                    width_m,
                    bridge: *bridge,
                    stage: STAGE.to_owned(),
                    entry: None,
                })
                .collect();
            let ids = self.graph.add_lines(&lines)?;
            for (points, bridge) in &pieces {
                self.index_mut(f).add_line(points);
                if *bridge && let [a, b] = points[..] {
                    self.bridges.push(middle(a, b));
                    self.bridges_laid += 1;
                }
            }
            for (points, _) in &pieces {
                self.seeds_from(&mut queue, points, Some(f), f, Tier::Other);
            }
            self.lines.extend(lines);
            self.ids.extend(ids);
            self.laid[usize::from(f == Family::Minor)] += 1;
        }
        Ok(true)
    }

    /// The line of family `f` from `seed` as pieces to lay (land pieces simplified, bridges as
    /// straight segments, each with its bridge flag); `None` when it is shorter than a step.
    fn trace(&self, seed: Point, f: Family) -> Option<Vec<(Vec<Point>, bool)>> {
        let limits = Limits {
            d_sep: self.d_sep(f),
            bridge_max: self.params.bridge_max_m,
            bridge_spacing: self.params.bridge_spacing_m,
        };
        let mut rules = LineRules::new(self.ground, self.index(f), &self.bridges, limits, seed);
        let traced = trace_both_ways(
            self.field,
            point_m(seed),
            point_m(self.centre),
            f == Family::Major,
            self.params.step_m,
            self.params.max_len_m,
            &mut |way, a, b| rules.stop(way, a, b),
        );
        let kept = rules.finish();
        debug_assert!(
            traced.len() >= kept.points.len(),
            "the rules kept more than the tracer"
        );
        let kept = self.joined(kept);
        if kept.points.len() < 2 {
            return None;
        }
        Some(pieces(&kept, self.params.simplify_m))
    }

    /// `kept` with each end extended to the street it joins, if any: the point of the line
    /// itself it closed on, else the lookahead's street.
    fn joined(&self, mut kept: Kept) -> Kept {
        let n = kept.points.len();
        if n < 2 {
            return kept;
        }
        let reach = self.params.lookahead_m;
        let start = kept.points[0];
        let start_dir = unit(kept.points[1], start);
        let to_start = kept
            .join_start
            .or_else(|| join::ahead(&self.graph, start, start_dir, reach))
            .filter(|&p| self.joinable(start, p));
        let end = kept.points[n - 1];
        let end_dir = unit(kept.points[n - 2], end);
        let to_end = kept
            .join_end
            .or_else(|| join::ahead(&self.graph, end, end_dir, reach))
            .filter(|&p| self.joinable(end, p));
        if let Some(p) = to_start {
            kept.points.insert(0, p);
            for b in &mut kept.bridges {
                *b = (b.0 + 1, b.1 + 1);
            }
        }
        if let Some(p) = to_end {
            kept.points.push(p);
        }
        kept
    }

    /// Whether the join `a`-`b` crosses no water or wall. A disc around a degenerate point does
    /// not refuse it: a join is a straight segment, not a traced line (spec P29 §5.7).
    pub(super) fn joinable(&self, a: Point, b: Point) -> bool {
        let passed = self.ground.passed(a, b);
        a != b && !(passed.lake || passed.river) && self.ground.wall_clear(a, b)
    }
}

/// `kept` split at its bridges: each land stretch simplified at `simplify_m`, each bridge the
/// straight segment from its dry vertex to its landing. A vertex an end of the line joins (a
/// closing ring) is pinned: the stretch is simplified on either side of it, so the end meets
/// the line exactly there. Pieces of fewer than two points are left out.
fn pieces(kept: &Kept, simplify_m: f64) -> Vec<(Vec<Point>, bool)> {
    let pts = &kept.points;
    let n = pts.len();
    let pinned = |i: usize| i > 0 && i + 1 < n && (pts[i] == pts[0] || pts[i] == pts[n - 1]);
    let mut out = Vec::new();
    let mut from = 0;
    let land = |a: usize, b: usize, out: &mut Vec<(Vec<Point>, bool)>| {
        let mut piece: Vec<Point> = Vec::new();
        let mut start = a;
        for i in (a + 1..=b).filter(|&i| i == b || pinned(i)) {
            let part = douglas_peucker(&pts[start..=i], simplify_m);
            let skip = usize::from(!piece.is_empty());
            piece.extend(part.into_iter().skip(skip));
            start = i;
        }
        if piece.len() >= 2 {
            out.push((piece, false));
        }
    };
    for &(dry, landing) in &kept.bridges {
        if dry > from {
            land(from, dry, &mut out);
        }
        let (a, b) = (kept.points[dry], kept.points[landing]);
        if a != b {
            out.push((vec![a, b], true));
        }
        from = landing;
    }
    if from + 1 < kept.points.len() {
        land(from, kept.points.len() - 1, &mut out);
    }
    out
}
