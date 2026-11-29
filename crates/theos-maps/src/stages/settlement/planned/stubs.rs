//! Stub removal of `planned_streets` (spec P29 §5.7, from the probe): after noding, a dangling
//! stretch shorter than `stub_min_m` that this stage laid is removed.
//!
//! A stub is a chain of edges from a node of degree 1 through nodes of degree 2 up to the first
//! node of another degree; it is removed when every edge of it is this stage's and its length
//! is below `stub_min_m`. The graph keeps no way to take an edge out, and its nodes depend only
//! on the set of lines laid, so the stage lays its lines again on the graph it started from:
//! each line that lost an edge as the runs of its remaining edges, the others as they were.
//! Removing a stub can leave a new one, so this repeats, at most [`ROUNDS`] times.

use std::collections::{BTreeMap, BTreeSet};

use crate::kernels::geometry::lattice::Point;
use crate::stages::settlement::graph::{Edge, GraphError, Line, StreetGraph};

use super::line::metres;

/// The most rounds of stub removal.
const ROUNDS: usize = 4;

/// The length of an edge, m.
fn length(edge: &Edge) -> f64 {
    edge.line.windows(2).map(|w| metres(w[0], w[1])).sum()
}

/// The (line id, part) of every edge of the stubs of `graph` laid by `stage` shorter than
/// `min_m`.
pub(super) fn stubs(graph: &StreetGraph, stage: &str, min_m: f64) -> BTreeSet<(u32, u32)> {
    let mut at: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
    for (i, e) in graph.edges.iter().enumerate() {
        at.entry(e.a).or_default().push(i);
        at.entry(e.b).or_default().push(i);
    }
    let degree = |n: u32| at.get(&n).map_or(0, Vec::len);
    let mut out = BTreeSet::new();
    for (&start, edges) in &at {
        if edges.len() != 1 {
            continue;
        }
        let (mut node, mut edge) = (start, edges[0]);
        let mut chain = Vec::new();
        let mut len = 0.0;
        for _ in 0..graph.edges.len() {
            let e = &graph.edges[edge];
            chain.push(edge);
            len += length(e);
            node = if e.a == node { e.b } else { e.a };
            if degree(node) != 2 || len >= min_m {
                break;
            }
            let Some(&next) = at[&node].iter().find(|&&i| i != edge) else {
                break;
            };
            edge = next;
        }
        if len < min_m && chain.iter().all(|&i| graph.edges[i].stage == stage) {
            out.extend(
                chain
                    .iter()
                    .map(|&i| (graph.edges[i].id, graph.edges[i].part)),
            );
        }
    }
    out
}

/// The lines `lines` (laid on `base` with the ids `ids`) without the edges `gone` of `graph`:
/// a line that lost none stays as it was, the others become the runs of their remaining edges.
fn trimmed(
    graph: &StreetGraph,
    lines: &[Line],
    ids: &[u32],
    gone: &BTreeSet<(u32, u32)>,
) -> Vec<Line> {
    let mut out = Vec::new();
    for (line, &id) in lines.iter().zip(ids) {
        if !gone.iter().any(|&(g, _)| g == id) {
            out.push(line.clone());
            continue;
        }
        let mut parts: Vec<&Edge> = graph
            .edges
            .iter()
            .filter(|e| e.id == id && !gone.contains(&(e.id, e.part)))
            .collect();
        parts.sort_by_key(|e| e.part);
        let mut run: Vec<Point> = Vec::new();
        for e in parts {
            if run.last().is_some_and(|p| Some(p) != e.line.first()) {
                out.push(Line {
                    points: std::mem::take(&mut run),
                    ..line.clone()
                });
            }
            let skip = usize::from(!run.is_empty());
            run.extend(e.line.iter().skip(skip).copied());
        }
        if run.len() >= 2 {
            out.push(Line {
                points: run,
                ..line.clone()
            });
        }
    }
    out
}

/// The (line id, part) of every edge of `stage` in a component of `graph` that holds no edge of
/// another stage: a laid line that never joined what the stage started from. Nothing when the
/// graph holds no edge of another stage at all.
pub(super) fn islands(graph: &StreetGraph, stage: &str) -> BTreeSet<(u32, u32)> {
    fn find(parent: &mut BTreeMap<u32, u32>, mut i: u32) -> u32 {
        while parent[&i] != i {
            let up = parent[&parent[&i]];
            parent.insert(i, up);
            i = up;
        }
        i
    }
    let mut parent: BTreeMap<u32, u32> = graph.nodes.iter().map(|n| (n.id, n.id)).collect();
    for e in &graph.edges {
        let (a, b) = (find(&mut parent, e.a), find(&mut parent, e.b));
        if a != b {
            parent.insert(a, b);
        }
    }
    let anchored: BTreeSet<u32> = graph
        .edges
        .iter()
        .filter(|e| e.stage != stage)
        .map(|e| find(&mut parent, e.a))
        .collect();
    if anchored.is_empty() {
        return BTreeSet::new();
    }
    graph
        .edges
        .iter()
        .filter(|e| e.stage == stage && !anchored.contains(&find(&mut parent, e.a)))
        .map(|e| (e.id, e.part))
        .collect()
}

/// What [`remove`] took out, in edges.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) struct Removed {
    /// Edges of stubs shorter than the minimum.
    pub(super) stubs: usize,
    /// Edges of islands (see [`islands`]) that were not stub edges as well.
    pub(super) islands: usize,
}

/// `graph` (which is `base` with `lines` laid) without the stubs of `stage` shorter than
/// `min_m` and without its islands, with the lines that remain and how many edges went.
///
/// # Errors
/// The graph's errors when a line is laid again.
pub(super) fn remove(
    base: &StreetGraph,
    graph: StreetGraph,
    lines: Vec<Line>,
    ids: Vec<u32>,
    stage: &str,
    min_m: f64,
) -> Result<(StreetGraph, Vec<Line>, Removed), GraphError> {
    let (mut graph, mut lines, mut ids) = (graph, lines, ids);
    let mut removed = Removed::default();
    for _ in 0..ROUNDS {
        let stubs = stubs(&graph, stage, min_m);
        let islands = islands(&graph, stage);
        if stubs.is_empty() && islands.is_empty() {
            break;
        }
        removed.stubs += stubs.len();
        removed.islands += islands.difference(&stubs).count();
        let gone: BTreeSet<(u32, u32)> = stubs.union(&islands).copied().collect();
        lines = trimmed(&graph, &lines, &ids, &gone);
        graph = base.clone();
        ids = graph.add_lines(&lines)?;
    }
    Ok((graph, lines, removed))
}

/// `graph` (which is `base` with `lines` laid) without the islands of `stage`, with the lines
/// that remain and how many edges went.
///
/// # Errors
/// The graph's errors when a line is laid again.
pub(in crate::stages::settlement) fn remove_islands(
    base: &StreetGraph,
    graph: StreetGraph,
    lines: &[Line],
    ids: &[u32],
    stage: &str,
) -> Result<(StreetGraph, usize), GraphError> {
    let gone = islands(&graph, stage);
    if gone.is_empty() {
        return Ok((graph, 0));
    }
    let mut out = base.clone();
    out.add_lines(&trimmed(&graph, lines, ids, &gone))?;
    Ok((out, gone.len()))
}
