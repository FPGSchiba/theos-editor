//! The rules that turn fragments into a graph, shared by [`super::assembly`] and the
//! from-scratch oracle [`build`] the tests hold it to:
//!
//! - Coinciding fragments merge: the fragment whose line has the higher [`Rank`] keeps the
//!   stretch; between equal lines the earlier line, then the earlier along its line.
//! - A point is a node when it is the end of a line ([`is_node`]), or when it does not join
//!   exactly two consecutive fragments of one line (a crossing, a branch, a line meeting
//!   another).
//! - Each line's kept fragments, in order along the line, chain into edges that break at gaps
//!   and nodes ([`chains`]).
//!
//! Nodes depend only on the fragments, so the graph does not depend on the order lines were
//! laid in.

use std::cmp::{Ordering, Reverse};

use super::noding::Frag;
use super::{Attrs, Laid, StreetClass};
use crate::kernels::geometry::lattice::Point;

/// The order in which coinciding streets win a stretch: the higher class, then the wider, a
/// bridge, then by stage and entry, then the line with the smaller points, so the winner does
/// not depend on the order laid. Built once per line.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Rank {
    class: StreetClass,
    /// The width's bits: widths are finite and positive, where bit order is numeric order.
    width: u64,
    bridge: bool,
    stage: String,
    entry: Option<String>,
    points: Reverse<Vec<Point>>,
}

impl Rank {
    /// The rank of `line`.
    pub(super) fn of(line: &Laid) -> Self {
        let Attrs {
            class,
            width_m,
            bridge,
            stage,
            entry,
        } = &line.attrs;
        Self {
            class: *class,
            width: width_m.to_bits(),
            bridge: *bridge,
            stage: stage.clone(),
            entry: entry.clone(),
            points: Reverse(line.points.clone()),
        }
    }
}

/// Whether fragment `f` beats `k` for their stretch, given the ranks of all lines by id.
pub(super) fn beats(ranks: &[Rank], f: &Frag, k: &Frag) -> bool {
    let rank = |g: &Frag| ranks.get(crate::kernels::num::to_usize(g.line));
    rank(f)
        .cmp(&rank(k))
        .then((k.line, k.order).cmp(&(f.line, f.order)))
        == Ordering::Greater
}

/// The key of a fragment's stretch, the same in both directions.
pub(super) fn stretch(f: &Frag) -> (Point, Point) {
    (f.a.min(f.b), f.a.max(f.b))
}

/// Whether a point with `degree` kept fragments and `joints` joints of consecutive fragments of
/// one line is a node; `end` says whether a laid line ends there.
pub(super) fn is_node(degree: u32, joints: u32, end: bool) -> bool {
    end || (degree > 0 && (degree != 2 || joints != 1))
}

/// The joints of one line's kept fragments (in order along it): the points where consecutive
/// fragments meet.
pub(super) fn joints<'a>(frags: impl Iterator<Item = &'a Frag> + Clone) -> Vec<Point> {
    frags
        .clone()
        .zip(frags.skip(1))
        .filter(|(f, g)| f.b == g.a)
        .map(|(f, _)| f.b)
        .collect()
}

/// The polylines of one line's kept fragments (in order along it), broken at gaps and at the
/// points `is_node` accepts.
pub(super) fn chains<'a>(
    frags: impl Iterator<Item = &'a Frag>,
    is_node: impl Fn(Point) -> bool,
) -> Vec<Vec<Point>> {
    let mut chains: Vec<Vec<Point>> = Vec::new();
    let mut current: Vec<Point> = Vec::new();
    for f in frags {
        let joins = current.last() == Some(&f.a) && !is_node(f.a);
        if !joins {
            if current.len() >= 2 {
                chains.push(std::mem::take(&mut current));
            }
            current = vec![f.a];
        }
        current.push(f.b);
    }
    if current.len() >= 2 {
        chains.push(current);
    }
    chains
}

/// Node points and edges as (line id, part, polyline), from [`build`].
#[cfg(test)]
pub(super) type Scratch = (Vec<Point>, Vec<(u32, u32, Vec<Point>)>);

/// The graph of `lines` built from scratch: node points and edges as (line id, part, polyline),
/// both in canonical order. The oracle for [`super::assembly`].
#[cfg(test)]
pub(super) fn build(lines: &[Laid]) -> Scratch {
    use std::collections::{BTreeMap, BTreeSet};

    let ranks: Vec<Rank> = lines.iter().map(Rank::of).collect();
    let mut kept: BTreeMap<(Point, Point), Frag> = BTreeMap::new();
    for f in super::noding::snap_round(lines) {
        let key = stretch(&f);
        if kept.get(&key).is_none_or(|k| beats(&ranks, &f, k)) {
            kept.insert(key, f);
        }
    }
    let mut by_line: BTreeMap<u32, Vec<Frag>> = BTreeMap::new();
    for f in kept.into_values() {
        by_line.entry(f.line).or_default().push(f);
    }
    let mut degree: BTreeMap<Point, u32> = BTreeMap::new();
    let mut joint_count: BTreeMap<Point, u32> = BTreeMap::new();
    for frags in by_line.values_mut() {
        frags.sort_by_key(|f| f.order);
        for f in frags.iter() {
            *degree.entry(f.a).or_default() += 1;
            *degree.entry(f.b).or_default() += 1;
        }
        for p in joints(frags.iter()) {
            *joint_count.entry(p).or_default() += 1;
        }
    }
    let ends: BTreeSet<Point> = lines
        .iter()
        .filter(|l| l.points.len() >= 2)
        .flat_map(|l| [l.points[0], l.points[l.points.len() - 1]])
        .collect();
    let node = |p: Point| {
        is_node(
            degree.get(&p).copied().unwrap_or(0),
            joint_count.get(&p).copied().unwrap_or(0),
            ends.contains(&p),
        )
    };
    let nodes: BTreeSet<Point> = degree
        .keys()
        .chain(&ends)
        .copied()
        .filter(|p| node(*p))
        .collect();
    let mut edges: Vec<(u32, u32, Vec<Point>)> = by_line
        .iter()
        .flat_map(|(line, frags)| {
            (0_u32..)
                .zip(chains(frags.iter(), |p| nodes.contains(&p)))
                .map(|(part, polyline)| (*line, part, polyline))
        })
        .collect();
    edges.sort_by(|e, f| super::edge_key(&e.2, e.0, e.1).cmp(&super::edge_key(&f.2, f.0, f.1)));
    (nodes.into_iter().collect(), edges)
}
