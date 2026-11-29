//! The street graph (spec P29 §5.6): nodes and edges on the lattice, noded by snap rounding
//! (§5.7 "Noding"), and the `streets` raster.
//!
//! The graph is the snap rounding of the set of lines laid (`noding`), merged and chained by
//! the rules of `build`; `noding::Noder` and `assembly::Assembly` keep it up to date line
//! by line, touching only what a new line reaches. Nodes and edges depend on the set of lines,
//! not on their order.
//!
//! Ids (ruling P3): every line gets a line id (its place in the order laid) that never changes.
//! Noding may split the line; each part is an [`Edge`] that keeps the line's id plus its `part`,
//! the part's order along the line. A node keeps its id while its point is a node, and ids are
//! never reused; a node can dissolve only where a later line takes over a stretch (a merge). The
//! vectors are kept in a canonical order (nodes by position, edges by their end points), not in
//! id order; Task 28's feature build renumbers both once.

mod assembly;
mod build;
mod noding;
mod pixel;
mod raster;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::kernels::geometry::lattice::{Point, dist2, to_m};
use crate::kernels::num;
use crate::world::world_value;

pub use raster::rasterise;

/// Errors of the street graph.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum GraphError {
    /// A street width that is not finite and positive.
    #[error("a street width of {width_m} m is not finite and positive")]
    Width {
        /// The width given.
        width_m: f64,
    },
    /// A point to split the streets at that no laid street passes through.
    #[error("no street passes through ({}, {}) to split it there", at.x, at.y)]
    OffStreet {
        /// The point given.
        at: Point,
    },
}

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

/// A line to lay with [`StreetGraph::add_lines`].
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    /// The polyline on the lattice.
    pub points: Vec<Point>,
    /// The street's class.
    pub class: StreetClass,
    /// The street's width, m; finite and positive.
    pub width_m: f64,
    /// Whether it is a bridge.
    pub bridge: bool,
    /// The stage that lays it.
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

/// A line as laid: its id, its points (consecutive repeats removed) and its attributes. A pin
/// ([`StreetGraph::split_at`]) is one point that is a hot pixel and a node, and lays no edge.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Laid {
    id: u32,
    points: Vec<Point>,
    attrs: Attrs,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pin: bool,
}

impl Laid {
    /// The points that stay nodes: a line's two ends, or a pin's point.
    fn ends(&self) -> Option<[Point; 2]> {
        match (self.points.first(), self.points.last()) {
            (Some(&a), Some(&b)) if self.points.len() >= 2 || self.pin => Some([a, b]),
            _ => None,
        }
    }

    /// The pin's point, for a pin.
    fn pin_point(&self) -> Option<Point> {
        self.points.first().copied().filter(|_| self.pin)
    }
}

/// The noder's and the assembly's state between calls. It is derived from the laid lines, so
/// it is neither serialised nor compared; a cache that does not hold every line is rebuilt.
#[derive(Debug, Clone, Default)]
struct Cache {
    /// How many lines the cache holds.
    lines: usize,
    noder: noding::Noder,
    assembly: assembly::Assembly,
}

/// The streets of a settlement, noded so that edges meet only at nodes (`street_graph`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StreetGraph {
    /// The nodes, by position (y, then x).
    pub nodes: Vec<Node>,
    /// The edges, by the positions of `a`, then `b`, then the polyline, the line id and part.
    pub edges: Vec<Edge>,
    /// Every line laid, in the order laid; a line's id is its index. The end points of each
    /// stay nodes even where a higher class covers the line.
    lines: Vec<Laid>,
    /// The id the next new node gets.
    next_node: u32,
    #[serde(skip)]
    cache: Cache,
}
world_value!(StreetGraph, "street_graph");

impl PartialEq for StreetGraph {
    fn eq(&self, other: &Self) -> bool {
        (&self.nodes, &self.edges, &self.lines, self.next_node)
            == (&other.nodes, &other.edges, &other.lines, other.next_node)
    }
}

/// The key of an edge's canonical place: its end points, polyline, line id and part.
type EdgeKey<'a> = (Option<&'a Point>, Option<&'a Point>, &'a [Point], u32, u32);

/// The canonical order of edges: by the end points, the polyline, the line id and the part.
fn edge_key(line: &[Point], id: u32, part: u32) -> EdgeKey<'_> {
    (line.first(), line.last(), line, id, part)
}

/// Merges the sorted `fresh` into the sorted `items` by `less`, in place. Each finds its place
/// by binary search; `items` grows by `fresh.len()` `filler`s, and from the back each block of
/// old items is rotated right past the fillers still left and a filler is replaced. Only the
/// items after the first place move, by memmove, and nothing is allocated beyond the growth.
fn merge_sorted<T>(
    items: &mut Vec<T>,
    fresh: Vec<T>,
    less: impl Fn(&T, &T) -> bool,
    filler: impl Fn() -> T,
) {
    let places: Vec<usize> = fresh
        .iter()
        .map(|f| items.partition_point(|e| less(e, f)))
        .collect();
    let mut old_end = items.len();
    items.resize_with(old_end + fresh.len(), filler);
    let mut end = items.len();
    for (f, place) in fresh.into_iter().zip(places).rev() {
        // [place, old_end) are old items, [old_end, end) fillers: swap them, fill the last.
        let fillers = end - old_end;
        items[place..end].rotate_right(fillers);
        let at = place + fillers - 1;
        items[at] = f;
        old_end = place;
        end = at;
    }
}

/// The point of `lines` nearest to `p` as [`StreetGraph::nearest`] gives it.
fn nearest_of<'a>(lines: impl Iterator<Item = &'a Laid>, p: Point) -> Option<(u32, Point)> {
    let mut best: Option<(i128, Point, u32)> = None;
    for line in lines {
        for pair in line.points.windows(2) {
            let q = pixel::nearest_on_segment(p, pair[0], pair[1]);
            let d = dist2(p, q);
            if best.is_none_or(|(bd, bq, _)| (d, q) < (bd, bq)) {
                best = Some((d, q, line.id));
            }
        }
    }
    best.map(|(_, q, id)| (id, q))
}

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
    ///
    /// # Errors
    /// [`GraphError::Width`] for a width that is not finite and positive; nothing is laid.
    pub fn add_line(
        &mut self,
        line: &[Point],
        class: StreetClass,
        width_m: f64,
        bridge: bool,
        stage: &str,
        entry: Option<&str>,
    ) -> Result<u32, GraphError> {
        let line = Line {
            points: line.to_vec(),
            class,
            width_m,
            bridge,
            stage: stage.to_owned(),
            entry: entry.map(str::to_owned),
        };
        let ids = self.add_lines(std::slice::from_ref(&line))?;
        Ok(ids.first().copied().unwrap_or_default())
    }

    /// Adds several lines, with the result of adding them one by one with [`Self::add_line`]
    /// but noding once. Returns their ids in order.
    ///
    /// # Errors
    /// [`GraphError::Width`] for a width that is not finite and positive; nothing is laid.
    pub fn add_lines(&mut self, lines: &[Line]) -> Result<Vec<u32>, GraphError> {
        if let Some(bad) = lines
            .iter()
            .find(|l| !(l.width_m.is_finite() && l.width_m > 0.0))
        {
            return Err(GraphError::Width {
                width_m: bad.width_m,
            });
        }
        self.refresh_cache();
        let mut ids = Vec::with_capacity(lines.len());
        for line in lines {
            let id = num::to_u32(self.lines.len());
            let mut points = line.points.clone();
            points.dedup();
            self.lines.push(Laid {
                id,
                points,
                attrs: Attrs {
                    class: line.class,
                    width_m: line.width_m,
                    bridge: line.bridge,
                    stage: line.stage.clone(),
                    entry: line.entry.clone(),
                },
                pin: false,
            });
            ids.push(id);
        }
        self.renode();
        Ok(ids)
    }

    /// Splits the streets at `at`: `at` becomes a node that stays one, and every street passing
    /// through its hot pixel is routed through it, as if a line ended there. Returns the node's
    /// id. The split is laid as a pin with its own line id, so the graph still depends only on
    /// the set of laid lines and pins, and the edges keep their line ids.
    ///
    /// # Errors
    /// [`GraphError::OffStreet`] when no laid street passes through the hot pixel of `at`;
    /// nothing is laid.
    pub fn split_at(&mut self, at: Point) -> Result<u32, GraphError> {
        let passes = self.lines.iter().any(|line| {
            line.points
                .windows(2)
                .any(|pair| pixel::entry(pair[0], pair[1], at).is_some())
        });
        if !passes {
            return Err(GraphError::OffStreet { at });
        }
        self.refresh_cache();
        self.lines.push(Laid {
            id: num::to_u32(self.lines.len()),
            points: vec![at],
            attrs: Attrs {
                class: StreetClass::Lane,
                width_m: 1.0,
                bridge: false,
                stage: String::new(),
                entry: None,
            },
            pin: true,
        });
        self.renode();
        self.node_at(at).ok_or(GraphError::OffStreet { at })
    }

    /// Rebuilds the cache of a graph read back from its JSON; the nodes keep their ids.
    fn refresh_cache(&mut self) {
        if self.cache.lines != self.lines.len() {
            self.cache = Cache {
                lines: 0,
                noder: noding::Noder::default(),
                assembly: assembly::Assembly::seeded(&self.nodes, self.next_node),
            };
            self.nodes.clear();
            self.edges.clear();
        }
    }

    /// Brings the cache, the nodes and the edges up to the laid lines.
    fn renode(&mut self) {
        let change = self.cache.noder.take(&self.lines);
        let update = self.cache.assembly.apply(&self.lines, change);
        self.cache.lines = self.lines.len();
        self.next_node = self.cache.assembly.next_node();
        if !update.gone.is_empty() {
            let gone: BTreeSet<Point> = update.gone.into_iter().collect();
            self.nodes.retain(|n| !gone.contains(&n.at));
        }
        merge_sorted(
            &mut self.nodes,
            update.added,
            |n, m| n.at < m.at,
            || Node {
                id: 0,
                at: Point::new(0, 0),
            },
        );
        if !update.rechained.is_empty() {
            let mut stale = vec![false; self.lines.len()];
            for &line in &update.rechained {
                if let Some(flag) = stale.get_mut(num::to_usize(line)) {
                    *flag = true;
                }
            }
            self.edges
                .retain(|e| !stale.get(num::to_usize(e.id)).copied().unwrap_or(false));
        }
        self.insert_edges(update.edges);
    }

    /// Inserts `fresh` into the canonically ordered edges ([`edge_key`]).
    fn insert_edges(&mut self, mut fresh: Vec<Edge>) {
        fn key(e: &Edge) -> EdgeKey<'_> {
            edge_key(&e.line, e.id, e.part)
        }
        fresh.sort_by(|e, f| key(e).cmp(&key(f)));
        let filler = || Edge {
            id: 0,
            part: 0,
            a: 0,
            b: 0,
            line: Vec::new(),
            class: StreetClass::Lane,
            width_m: 0.0,
            bridge: false,
            stage: String::new(),
            entry: None,
        };
        merge_sorted(&mut self.edges, fresh, |e, f| key(e) < key(f), filler);
    }

    /// The id of the node at `p`, if there is one.
    #[must_use]
    pub fn node_at(&self, p: Point) -> Option<u32> {
        self.nodes
            .binary_search_by(|n| n.at.cmp(&p))
            .ok()
            .map(|i| self.nodes[i].id)
    }

    /// The point of the laid lines nearest to `p`, rounded to the lattice point whose hot pixel
    /// holds it, with that line's id. The laid segment passes through that pixel, so a line
    /// ending there is noded onto the street (where a higher class took the stretch over, onto
    /// the street that holds it). Ties go to the smaller point, then to the earlier line.
    /// `None` when no line has two points.
    #[must_use]
    pub fn nearest(&self, p: Point) -> Option<(u32, Point)> {
        nearest_of(self.lines.iter(), p)
    }

    /// [`Self::nearest`] on the laid line `id` alone: the lattice point whose hot pixel holds
    /// the line's point nearest to `p`, so [`Self::split_at`] accepts it. `None` for an id that
    /// is no line of two points.
    #[must_use]
    pub fn nearest_on_line(&self, id: u32, p: Point) -> Option<Point> {
        let line = self.lines.get(num::to_usize(id))?;
        nearest_of(std::iter::once(line), p).map(|(_, q)| q)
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

    /// The graph built from scratch from the laid lines (the oracle of the tests).
    #[cfg(test)]
    fn scratch_build(&self) -> build::Scratch {
        build::build(&self.lines)
    }
}
