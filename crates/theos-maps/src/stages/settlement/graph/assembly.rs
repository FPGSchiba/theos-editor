//! Keeps the graph of the noder's fragments up to date with the rules of [`super::build`],
//! touching only what a change reaches.
//!
//! A change of fragments changes the winners of their stretches. The lines that gain or lose a
//! stretch are rechained, and so is every line through a point whose node status changed (its
//! degree, its joints or an end changed there). Every count is kept per point, so the result
//! equals building from scratch (the oracle [`super::build::build`]).

use std::collections::{BTreeMap, BTreeSet};

use super::build::{self, Rank};
use super::noding::{Change, Frag};
use super::{Edge, Laid, Node};
use crate::kernels::geometry::lattice::Point;
use crate::kernels::num;

/// What one [`Assembly::apply`] changed.
#[derive(Debug, Default)]
pub(super) struct Update {
    /// The lines whose edges were rebuilt.
    pub(super) rechained: BTreeSet<u32>,
    /// Their new edges.
    pub(super) edges: Vec<Edge>,
    /// The points that stopped being nodes.
    pub(super) gone: Vec<Point>,
    /// The new nodes, by position.
    pub(super) added: Vec<Node>,
}

/// The graph's bookkeeping between calls.
#[derive(Debug, Clone, Default)]
pub(super) struct Assembly {
    ranks: Vec<Rank>,
    ends: BTreeSet<Point>,
    /// Every fragment of each stretch.
    candidates: BTreeMap<(Point, Point), Vec<Frag>>,
    /// The fragment that keeps each stretch.
    winners: BTreeMap<(Point, Point), Frag>,
    /// The kept fragments of each line by their order along it.
    owned: BTreeMap<u32, BTreeMap<(u32, u32), Frag>>,
    /// Kept fragments per point.
    degree: BTreeMap<Point, u32>,
    /// Kept fragments per point and line.
    incident: BTreeMap<Point, BTreeMap<u32, u32>>,
    /// Joints per point, and each line's joints.
    joints: BTreeMap<Point, u32>,
    line_joints: BTreeMap<u32, Vec<Point>>,
    /// Node ids by point.
    nodes: BTreeMap<Point, u32>,
    /// Ids that points had before the bookkeeping was rebuilt, reused when they become nodes.
    hints: BTreeMap<Point, u32>,
    next_node: u32,
}

impl Assembly {
    /// Bookkeeping that gives the nodes of `prior` their ids again and new nodes ids from
    /// `next_node` on.
    pub(super) fn seeded(prior: &[Node], next_node: u32) -> Self {
        Self {
            hints: prior.iter().map(|n| (n.at, n.id)).collect(),
            next_node,
            ..Self::default()
        }
    }

    /// The id the next new node gets.
    pub(super) fn next_node(&self) -> u32 {
        self.next_node
    }

    /// Applies `change` for `lines` (the new ones included) and returns what changed in the
    /// graph.
    pub(super) fn apply(&mut self, lines: &[Laid], change: Change) -> Update {
        let mut points = BTreeSet::new();
        for line in lines.iter().skip(self.ranks.len()) {
            self.ranks.push(Rank::of(line));
            if let (Some(&a), Some(&b)) = (line.points.first(), line.points.last())
                && line.points.len() >= 2
            {
                self.ends.extend([a, b]);
                points.extend([a, b]);
            }
        }
        let mut keys = BTreeSet::new();
        for f in change.removed {
            let key = build::stretch(&f);
            if let Some(list) = self.candidates.get_mut(&key) {
                list.retain(|c| (c.line, c.order) != (f.line, f.order));
            }
            keys.insert(key);
        }
        for f in change.added {
            let key = build::stretch(&f);
            self.candidates.entry(key).or_default().push(f);
            keys.insert(key);
        }
        let mut changed_lines = BTreeSet::new();
        for key in keys {
            self.settle(key, &mut changed_lines, &mut points);
        }
        for &line in &changed_lines {
            self.rejoint(line, &mut points);
        }
        let mut rechain = changed_lines;
        let mut fresh = Vec::new();
        let mut gone = Vec::new();
        for p in points {
            let want = build::is_node(
                self.degree.get(&p).copied().unwrap_or(0),
                self.joints.get(&p).copied().unwrap_or(0),
                self.ends.contains(&p),
            );
            if want == self.nodes.contains_key(&p) {
                continue;
            }
            if want {
                fresh.push(p);
            } else {
                self.nodes.remove(&p);
                gone.push(p);
            }
            rechain.extend(self.incident.get(&p).into_iter().flat_map(|m| m.keys()));
        }
        let mut added = Vec::with_capacity(fresh.len());
        for p in fresh {
            let id = self.hints.remove(&p).unwrap_or_else(|| {
                self.next_node = self.next_node.wrapping_add(1);
                self.next_node.wrapping_sub(1)
            });
            self.nodes.insert(p, id);
            added.push(Node { id, at: p });
        }
        let edges = rechain
            .iter()
            .flat_map(|&line| self.edges_of(lines, line))
            .collect();
        Update {
            rechained: rechain,
            edges,
            gone,
            added,
        }
    }

    /// Recomputes the winner of `key` and moves the stretch between lines when it changed.
    fn settle(
        &mut self,
        key: (Point, Point),
        changed: &mut BTreeSet<u32>,
        points: &mut BTreeSet<Point>,
    ) {
        let list = self.candidates.get(&key).map_or(&[][..], Vec::as_slice);
        let mut best: Option<Frag> = None;
        for f in list {
            if best.is_none_or(|b| build::beats(&self.ranks, f, &b)) {
                best = Some(*f);
            }
        }
        if list.is_empty() {
            self.candidates.remove(&key);
        }
        let old = self.winners.get(&key).copied();
        if old == best {
            return;
        }
        if let Some(f) = old {
            self.winners.remove(&key);
            self.count(&f, false);
            changed.insert(f.line);
            points.extend([f.a, f.b]);
        }
        if let Some(f) = best {
            self.winners.insert(key, f);
            self.count(&f, true);
            changed.insert(f.line);
            points.extend([f.a, f.b]);
        }
    }

    /// Adds (`add`) or removes a kept fragment from the per-line and per-point counts.
    fn count(&mut self, f: &Frag, add: bool) {
        if add {
            self.owned.entry(f.line).or_default().insert(f.order, *f);
        } else if let Some(map) = self.owned.get_mut(&f.line)
            && map.get(&f.order) == Some(f)
        {
            // A rerouted segment's new fragment may already hold this order.
            map.remove(&f.order);
        }
        for p in [f.a, f.b] {
            bump(&mut self.degree, p, add);
            let lines = self.incident.entry(p).or_default();
            bump(lines, f.line, add);
            if lines.is_empty() {
                self.incident.remove(&p);
            }
        }
    }

    /// Recounts the joints of `line`, adding the points whose count changed to `points`.
    fn rejoint(&mut self, line: u32, points: &mut BTreeSet<Point>) {
        let new = self
            .owned
            .get(&line)
            .map(|m| build::joints(m.values()))
            .unwrap_or_default();
        let old = self.line_joints.remove(&line).unwrap_or_default();
        for &p in &old {
            bump(&mut self.joints, p, false);
        }
        for &p in &new {
            bump(&mut self.joints, p, true);
        }
        points.extend(old.iter().chain(&new));
        if !new.is_empty() {
            self.line_joints.insert(line, new);
        }
    }

    /// The edges of `line` from its kept fragments.
    fn edges_of(&self, lines: &[Laid], line: u32) -> Vec<Edge> {
        let (Some(frags), Some(laid)) = (self.owned.get(&line), lines.get(num::to_usize(line)))
        else {
            return Vec::new();
        };
        let id_of = |p: Option<&Point>| p.and_then(|p| self.nodes.get(p)).copied();
        (0_u32..)
            .zip(build::chains(frags.values(), |p| {
                self.nodes.contains_key(&p)
            }))
            .filter_map(|(part, polyline)| {
                // A chain starts at a line's end or after a gap or node, and ends at a node or
                // a gap; a gap point joins fragments of two lines, so it is a node too.
                let (a, b) = (id_of(polyline.first()), id_of(polyline.last()));
                debug_assert!(a.is_some() && b.is_some(), "a chain ends off a node");
                Some(Edge {
                    id: line,
                    part,
                    a: a?,
                    b: b?,
                    line: polyline,
                    class: laid.attrs.class,
                    width_m: laid.attrs.width_m,
                    bridge: laid.attrs.bridge,
                    stage: laid.attrs.stage.clone(),
                    entry: laid.attrs.entry.clone(),
                })
            })
            .collect()
    }
}

/// Raises or lowers the count of `key`, dropping it at zero.
fn bump<K: Ord>(map: &mut BTreeMap<K, u32>, key: K, up: bool) {
    if up {
        *map.entry(key).or_default() += 1;
    } else if let Some(n) = map.get_mut(&key) {
        *n = n.saturating_sub(1);
        if *n == 0 {
            map.remove(&key);
        }
    }
}
