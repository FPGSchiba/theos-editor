//! The street graph (spec P29 §5.6): nodes and edges on the lattice, noded by snap rounding
//! (§5.7 "Noding"), and the `streets` raster.
//!
//! The graph keeps every line as laid and snap rounds all of them together on each
//! [`StreetGraph::add_line`], so nodes and edges depend on the set of lines, not on their order.
//!
//! Ids (ruling P3): every line gets a line id (its place in the order laid) that never changes.
//! Noding may split the line; each part is an [`Edge`] that keeps the line's id plus its `part`,
//! the part's order along the line. A node keeps its id while its point is a node, and ids are
//! never reused; a node can dissolve only where a later line takes over a stretch (a merge). The vectors are kept in a canonical order
//! (nodes by position, edges by their end points), not in id order; Task 28's feature build
//! renumbers both once.

mod build;
mod noding;
mod pixel;
mod raster;
#[cfg(test)]
mod tests;

use std::cmp::Ordering;
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::kernels::geometry::lattice::{Point, to_m};
use crate::world::world_value;

pub use raster::rasterise;

/// The class of a street. The discriminant is its code in the `streets` raster; a higher class
/// wins where streets overlap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum StreetClass {
    /// A lane.
    Lane = 1,
    /// A street.
    Street = 2,
    /// A main street, from an entry to the centre.
    MainStreet = 3,
}

impl StreetClass {
    /// The class's code in the `streets` raster.
    #[must_use]
    pub fn code(self) -> u8 {
        match self {
            Self::Lane => 1,
            Self::Street => 2,
            Self::MainStreet => 3,
        }
    }
}

/// A node: a lattice point where edges meet or a line ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Node {
    /// The node's id; kept while the point is a node, never reused.
    pub id: u32,
    /// Where it lies.
    pub at: Point,
}

/// An edge: a part of a line between two nodes, with no node inside.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Edge {
    /// The id of the line this edge is a part of ([`StreetGraph::add_line`]).
    pub id: u32,
    /// The part's order along its line, from 0.
    pub part: u32,
    /// The node at the start of `line`.
    pub a: u32,
    /// The node at the end of `line`.
    pub b: u32,
    /// The polyline from `a` to `b`, at least two points.
    pub line: Vec<Point>,
    /// The street's class.
    pub class: StreetClass,
    /// The street's width, m.
    pub width_m: f64,
    /// Whether it is a bridge.
    pub bridge: bool,
    /// The stage that laid it.
    pub stage: String,
    /// The parent road the street continues, for a main street.
    pub entry: Option<String>,
}

/// What a line gives each of its edges.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Attrs {
    class: StreetClass,
    width_m: f64,
    bridge: bool,
    stage: String,
    entry: Option<String>,
}

impl Attrs {
    /// The order in which coinciding streets win a stretch: the higher class, then the wider,
    /// a bridge, then by stage and entry, so the winner does not depend on the order laid.
    fn rank_cmp(&self, other: &Self) -> Ordering {
        self.class
            .cmp(&other.class)
            .then(self.width_m.total_cmp(&other.width_m))
            .then(self.bridge.cmp(&other.bridge))
            .then_with(|| self.stage.cmp(&other.stage))
            .then_with(|| self.entry.cmp(&other.entry))
    }
}

/// A line as laid: its id, its points (consecutive repeats removed) and its attributes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Laid {
    id: u32,
    points: Vec<Point>,
    attrs: Attrs,
}

/// The streets of a settlement, noded so that edges meet only at nodes (`street_graph`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct StreetGraph {
    /// The nodes, by position (y, then x).
    pub nodes: Vec<Node>,
    /// The edges, by the positions of `a`, then `b`, then the polyline.
    pub edges: Vec<Edge>,
    /// Every line laid, in the order laid; a line's id is its index. The end points of each
    /// stay nodes even where a higher class covers the line.
    lines: Vec<Laid>,
    /// The id the next new node gets.
    next_node: u32,
}
world_value!(StreetGraph, "street_graph");

impl StreetGraph {
    /// An empty graph.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds the polyline as edges, noded against the graph by snap rounding (Hobby 1999):
    /// every segment passing through a lattice hot pixel (a crossing or an end point) is routed
    /// through its centre; collinear overlaps merge, keeping the higher class.
    ///
    /// Returns the line's id, which every part of it carries as [`Edge::id`] now and after later
    /// lines split it. A line of fewer than two distinct points gets an id and lays nothing; a
    /// line covered by streets of a higher class keeps its end nodes but may have no edge.
    pub fn add_line(
        &mut self,
        line: &[Point],
        class: StreetClass,
        width_m: f64,
        bridge: bool,
        stage: &str,
        entry: Option<&str>,
    ) -> u32 {
        let id = crate::kernels::num::to_u32(self.lines.len());
        let mut points = line.to_vec();
        points.dedup();
        self.lines.push(Laid {
            id,
            points,
            attrs: Attrs {
                class,
                width_m,
                bridge,
                stage: stage.to_owned(),
                entry: entry.map(str::to_owned),
            },
        });
        let frags = noding::snap_round(&self.lines);
        let (nodes, edges) = build::build(frags, &self.lines, &self.nodes, &mut self.next_node);
        self.nodes = nodes;
        self.edges = edges;
        self.canonicalise();
        id
    }

    /// The id of the node at `p`, if there is one.
    #[must_use]
    pub fn node_at(&self, p: Point) -> Option<u32> {
        self.nodes
            .binary_search_by(|n| n.at.cmp(&p))
            .ok()
            .map(|i| self.nodes[i].id)
    }

    /// The point on an edge nearest to `p`, rounded to the lattice point whose hot pixel holds
    /// it (so a line ending there is noded onto that edge), with the edge's line id. Ties go to
    /// the smaller point, then to the earlier edge. `None` for a graph without edges.
    #[must_use]
    pub fn nearest(&self, p: Point) -> Option<(u32, Point)> {
        let mut best: Option<(i128, Point, u32)> = None;
        for edge in &self.edges {
            for pair in edge.line.windows(2) {
                let q = pixel::nearest_on_segment(p, pair[0], pair[1]);
                let d = pixel::dist2(p, q);
                if best.is_none_or(|(bd, bq, _)| (d, q) < (bd, bq)) {
                    best = Some((d, q, edge.id));
                }
            }
        }
        best.map(|(_, q, id)| (id, q))
    }

    /// The total length of the edges of `class`, m.
    #[must_use]
    pub fn length_m(&self, class: StreetClass) -> f64 {
        self.edges
            .iter()
            .filter(|e| e.class == class)
            .flat_map(|e| e.line.windows(2))
            .map(|pair| {
                libm::hypot(
                    to_m(pair[1].x) - to_m(pair[0].x),
                    to_m(pair[1].y) - to_m(pair[0].y),
                )
            })
            .sum()
    }

    /// Puts nodes in position order and edges in the order of their end points, then their
    /// polylines and ids, so equal graphs have equal vectors.
    fn canonicalise(&mut self) {
        self.nodes.sort_by_key(|n| n.at);
        let at: BTreeMap<u32, Point> = self.nodes.iter().map(|n| (n.id, n.at)).collect();
        self.edges.sort_by(|e, f| {
            (at.get(&e.a), at.get(&e.b), &e.line, e.id, e.part).cmp(&(
                at.get(&f.a),
                at.get(&f.b),
                &f.line,
                f.id,
                f.part,
            ))
        });
    }
}
