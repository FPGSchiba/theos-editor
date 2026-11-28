//! The way of each main street to the centre over the street graph, so its crossings of the
//! wall are counted along the whole way, merges with other main streets included.
//!
//! A main street ([`Street`]) is the set of main-street edges with its entry (or its line id). Its
//! way starts at the node of those edges farthest from the centre (where it enters the window)
//! and runs over main-street edges, by the fewest edges (breadth first, edges in their canonical
//! order), to the main-street node nearest the centre.

use std::collections::{BTreeMap, VecDeque};

use crate::kernels::geometry::lattice::Point;
use crate::stages::settlement::graph::{StreetClass, StreetGraph};

use super::sides::Street;

/// The polylines of a way in order along it, each with its line id.
pub(super) type Way = Vec<(Vec<Point>, u32)>;

/// The squared distance of two lattice points.
fn dist2(a: Point, b: Point) -> i128 {
    let (dx, dy) = (
        i128::from(a.x) - i128::from(b.x),
        i128::from(a.y) - i128::from(b.y),
    );
    dx * dx + dy * dy
}

/// Each main street of `graph` with its way to the main-street node nearest `centre`; `None`
/// when that node is out of its reach.
pub(super) fn main_ways(graph: &StreetGraph, centre: Point) -> Vec<(Street, Option<Way>)> {
    let main: Vec<usize> = (0..graph.edges.len())
        .filter(|&k| graph.edges[k].class == StreetClass::MainStreet)
        .collect();
    let point: BTreeMap<u32, Point> = graph.nodes.iter().map(|n| (n.id, n.at)).collect();
    let mut next: BTreeMap<u32, Vec<(usize, u32)>> = BTreeMap::new();
    let mut streets: BTreeMap<Street, Vec<usize>> = BTreeMap::new();
    for &k in &main {
        let e = &graph.edges[k];
        next.entry(e.a).or_default().push((k, e.b));
        next.entry(e.b).or_default().push((k, e.a));
        streets.entry(Street::of(e)).or_default().push(k);
    }
    let away = |id: &u32| point.get(id).map_or(0, |&p| dist2(p, centre));
    let Some(target) = next.keys().copied().min_by_key(|id| (away(id), *id)) else {
        return Vec::new();
    };
    streets
        .into_iter()
        .map(|(street, edges)| {
            let start = edges
                .iter()
                .flat_map(|&k| [graph.edges[k].a, graph.edges[k].b])
                .max_by_key(|id| (away(id), std::cmp::Reverse(*id)));
            let way = start.and_then(|s| way(graph, &next, s, target));
            (street, way)
        })
        .collect()
}

/// The way from node `start` to node `target` by the fewest edges of `next`.
fn way(
    graph: &StreetGraph,
    next: &BTreeMap<u32, Vec<(usize, u32)>>,
    start: u32,
    target: u32,
) -> Option<Way> {
    let mut came: BTreeMap<u32, (usize, u32)> = BTreeMap::new();
    let mut queue = VecDeque::from([start]);
    while let Some(node) = queue.pop_front() {
        if node == target {
            break;
        }
        for &(k, other) in next.get(&node).into_iter().flatten() {
            if other != start && !came.contains_key(&other) {
                came.insert(other, (k, node));
                queue.push_back(other);
            }
        }
    }
    if start != target && !came.contains_key(&target) {
        return None;
    }
    let mut out = Vec::new();
    let mut at = target;
    while at != start {
        let &(k, from) = came.get(&at)?;
        let edge = &graph.edges[k];
        let mut line = edge.line.clone();
        if edge.a != from {
            line.reverse();
        }
        out.push((line, edge.id));
        at = from;
    }
    out.reverse();
    Some(out)
}
