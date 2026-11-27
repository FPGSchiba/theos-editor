//! Builds nodes and edges from the fragments of snap rounding: coinciding fragments merge
//! (the higher class keeps them), and each line's fragments are chained into edges that break
//! at nodes.
//!
//! A point is a node when it is the end of a line, or when it does not join exactly two
//! consecutive fragments of one line (a crossing, a branch, a line meeting another). Nodes
//! depend only on the fragments, never on earlier calls, so the graph does not depend on the
//! order lines were laid in.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use super::noding::Frag;
use super::{Edge, Laid, Node};
use crate::kernels::geometry::lattice::Point;

/// The nodes and edges (not yet in canonical order) of the fragments `frags` of `lines` (a
/// line's id is its index). A node at the point of one in `old` keeps its id; a new node gets
/// the next id from `next_node`, in lattice order.
pub(super) fn build(
    frags: Vec<Frag>,
    lines: &[Laid],
    old: &[Node],
    next_node: &mut u32,
) -> (Vec<Node>, Vec<Edge>) {
    let by_line = merge(frags, lines);
    let ends: BTreeSet<Point> = lines
        .iter()
        .filter(|l| l.points.len() >= 2)
        .flat_map(|l| [l.points[0], l.points[l.points.len() - 1]])
        .collect();
    let nodes = nodes(&by_line, &ends, old, next_node);
    let ids: BTreeMap<Point, u32> = nodes.iter().map(|n| (n.at, n.id)).collect();
    let mut edges = Vec::new();
    for (line, frags) in &by_line {
        let Some(attrs) = lines
            .get(crate::kernels::num::to_usize(*line))
            .map(|l| &l.attrs)
        else {
            continue;
        };
        for (part, polyline) in (0_u32..).zip(chains(frags, &ids)) {
            let (Some(a), Some(b)) = (
                polyline.first().and_then(|p| ids.get(p)),
                polyline.last().and_then(|p| ids.get(p)),
            ) else {
                continue;
            };
            edges.push(Edge {
                id: *line,
                part,
                a: *a,
                b: *b,
                line: polyline,
                class: attrs.class,
                width_m: attrs.width_m,
                bridge: attrs.bridge,
                stage: attrs.stage.clone(),
                entry: attrs.entry.clone(),
            });
        }
    }
    (nodes, edges)
}

/// Keeps one fragment per stretch: the one whose line ranks higher ([`super::Attrs`]: the
/// higher class first), then whose line has the smaller points, then of the earlier line, then
/// the earlier along its line. Returns the
/// kept fragments per line, in order along the line.
fn merge(frags: Vec<Frag>, lines: &[Laid]) -> BTreeMap<u32, Vec<Frag>> {
    let laid = |g: &Frag| lines.get(crate::kernels::num::to_usize(g.line));
    // `f` beats `k` when its line ranks higher, or ranks equal and has the smaller points (so the
    // winner does not depend on the order laid); between equal lines the earlier one wins.
    let beats = |f: &Frag, k: &Frag| {
        let by_line = match (laid(f), laid(k)) {
            (Some(a), Some(b)) => a
                .attrs
                .rank_cmp(&b.attrs)
                .then_with(|| b.points.cmp(&a.points)),
            _ => Ordering::Equal,
        };
        by_line.then((k.line, k.order).cmp(&(f.line, f.order))) == Ordering::Greater
    };
    let mut kept: BTreeMap<(Point, Point), Frag> = BTreeMap::new();
    for f in frags {
        let key = (f.a.min(f.b), f.a.max(f.b));
        if kept.get(&key).is_none_or(|k| beats(&f, k)) {
            kept.insert(key, f);
        }
    }
    let mut by_line: BTreeMap<u32, Vec<Frag>> = BTreeMap::new();
    for f in kept.into_values() {
        by_line.entry(f.line).or_default().push(f);
    }
    for frags in by_line.values_mut() {
        frags.sort_by_key(|f| f.order);
    }
    by_line
}

/// The nodes of the kept fragments, in lattice order, with ids as [`build`] gives them.
fn nodes(
    by_line: &BTreeMap<u32, Vec<Frag>>,
    ends: &BTreeSet<Point>,
    old: &[Node],
    next_node: &mut u32,
) -> Vec<Node> {
    let mut degree: BTreeMap<Point, u32> = BTreeMap::new();
    let mut joints: BTreeMap<Point, u32> = BTreeMap::new();
    for frags in by_line.values() {
        for f in frags {
            *degree.entry(f.a).or_default() += 1;
            *degree.entry(f.b).or_default() += 1;
        }
        for pair in frags.windows(2) {
            if pair[0].b == pair[1].a {
                *joints.entry(pair[0].b).or_default() += 1;
            }
        }
    }
    let mut points: BTreeSet<Point> = degree
        .iter()
        .filter(|&(p, d)| *d != 2 || joints.get(p) != Some(&1) || ends.contains(p))
        .map(|(p, _)| *p)
        .collect();
    points.extend(ends.iter().copied());
    let old: BTreeMap<Point, u32> = old.iter().map(|n| (n.at, n.id)).collect();
    points
        .into_iter()
        .map(|at| {
            let id = old.get(&at).copied().unwrap_or_else(|| {
                *next_node = next_node.wrapping_add(1);
                next_node.wrapping_sub(1)
            });
            Node { id, at }
        })
        .collect()
}

/// The polylines of one line's fragments (in order along it), broken at gaps and at nodes.
fn chains(frags: &[Frag], nodes: &BTreeMap<Point, u32>) -> Vec<Vec<Point>> {
    let mut chains: Vec<Vec<Point>> = Vec::new();
    let mut current: Vec<Point> = Vec::new();
    for f in frags {
        let joins = current.last() == Some(&f.a) && !nodes.contains_key(&f.a);
        if !joins && current.len() >= 2 {
            chains.push(std::mem::take(&mut current));
        }
        if !joins {
            current = vec![f.a];
        }
        current.push(f.b);
    }
    if current.len() >= 2 {
        chains.push(current);
    }
    chains
}
