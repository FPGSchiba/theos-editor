//! The playability analysis across levels (P30 spec §5.10): every link and cross-level drop read
//! back from the rasters of its two levels, check 6 (`link_mismatch`), check 7 (`upward_drop`)
//! and the level metrics.
//!
//! A link's cells are read back, not placed again: they are the cells that carry the link's
//! class ([`links::classes`]) in the link's room on *both* levels (`links` and `rooms`). Two
//! connections never join the same pair of rooms, so no two links share such a cell. A patch
//! that moved on one level leaves cells claimed by no link, and check 6 names them.

use serde::{Deserialize, Serialize};

use crate::grid::Grid;
use crate::rooms::measure::cross_level_cycles;
use crate::rooms::{LinkKind, Passage, RoomGraph, RoomId};
use crate::stages::interior::links::{self, level_of};
use crate::stages::interior::playability_core::{Code, Floor, door_name, finding, room_name};

/// A link or a cross-level drop as the rasters show it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Crossing {
    /// The index of the connection in [`RoomGraph::connections`].
    pub connection: usize,
    /// The lower room with its level.
    pub lower: (u8, RoomId),
    /// The upper room with its level.
    pub upper: (u8, RoomId),
    /// The raster cells, `(row, col)` row-major, that hold the link on both levels.
    pub cells: Vec<(u32, u32)>,
}

impl Crossing {
    /// The room of this crossing on `level`, if it touches `level`.
    #[must_use]
    pub fn room_on(&self, level: u8) -> Option<RoomId> {
        [self.lower, self.upper]
            .into_iter()
            .find(|&(l, _)| l == level)
            .map(|(_, r)| r)
    }
}

/// Every connection between two levels (a `Link` or a drop), in connection order, with the
/// cells that hold it on both levels. A link whose level has no floor has no cells.
#[must_use]
pub fn read_back(g: &RoomGraph, floors: &[Floor<'_>]) -> Vec<Crossing> {
    let mut out = Vec::new();
    for (i, c) in g.connections.iter().enumerate() {
        let (Some(la), Some(lb)) = (level_of(g, c.a), level_of(g, c.b)) else {
            continue;
        };
        if la == lb {
            continue;
        }
        let (lower, upper) = if la < lb {
            ((la, c.a), (lb, c.b))
        } else {
            ((lb, c.b), (la, c.a))
        };
        let (low, high) = links::classes(c.kind);
        let cells = match (
            floors.get(usize::from(lower.0)),
            floors.get(usize::from(upper.0)),
        ) {
            (Some(fl), Some(fu)) => shared_cells(fl, (lower.1, low), fu, (upper.1, high)),
            _ => Vec::new(),
        };
        out.push(Crossing {
            connection: i,
            lower,
            upper,
            cells,
        });
    }
    out
}

/// The cells that carry `class` in `room` on `a` and its pair's class and room on `b`.
fn shared_cells(
    a: &Floor<'_>,
    (room_a, class_a): (RoomId, u8),
    b: &Floor<'_>,
    (room_b, class_b): (RoomId, u8),
) -> Vec<(u32, u32)> {
    cells_on_both(
        (&a.space.links, &a.space.rooms, room_a, class_a),
        (&b.space.links, &b.space.rooms, room_b, class_b),
    )
}

/// The `(row, col)` cells, row-major, that carry the class of `a` in the room of `a` on one level
/// and the class of `b` in the room of `b` on the other: each side is (`links`, `rooms`, room,
/// class). Shared with [`crate::stages::interior::crossings`], which reads the world, not floors.
#[must_use]
pub fn cells_on_both(
    a: (&Grid<u8>, &Grid<u32>, RoomId, u8),
    b: (&Grid<u8>, &Grid<u32>, RoomId, u8),
) -> Vec<(u32, u32)> {
    let holds = |(links, rooms, room, class): (&Grid<u8>, &Grid<u32>, RoomId, u8), i: usize| {
        links.as_slice().get(i) == Some(&class)
            && rooms.as_slice().get(i) == Some(&(u32::from(room) + 1))
    };
    let cols = a.0.cols().max(1);
    (0..a.0.len())
        .filter(|&i| holds(a, i) && holds(b, i))
        .map(|i| (to_u32(i / cols), to_u32(i % cols)))
        .collect()
}

/// The word for a connection between levels in messages.
fn kind_word(kind: Passage) -> &'static str {
    match kind {
        Passage::Link(LinkKind::Stair) => "stair",
        Passage::Link(LinkKind::Ladder) => "ladder",
        Passage::Link(LinkKind::Lift) => "lift",
        Passage::Drop { .. } | Passage::Open | Passage::Locked(_) => "drop",
    }
}

/// Check 6: every link and cross-level drop has cells at the same place on both levels, in its
/// two rooms, and every link cell of a level belongs to a link that touches that level.
pub fn link_mismatch(
    g: &RoomGraph,
    floors: &[Floor<'_>],
    crossings: &[Crossing],
    out: &mut Vec<(Code, String)>,
) {
    for x in crossings.iter().filter(|x| x.cells.is_empty()) {
        let kind = g
            .connections
            .get(x.connection)
            .map_or("link", |c| kind_word(c.kind));
        out.push(finding(
            Code::LinkMismatch,
            &format!(
                "the {kind} between {} and {} has no cell at the same place in its rooms on both levels",
                room_name(usize::from(x.lower.1)),
                room_name(usize::from(x.upper.1))
            ),
        ));
    }
    for (level, floor) in floors.iter().enumerate() {
        let level_u8 = u8::try_from(level).unwrap_or(u8::MAX);
        let cols = floor.space.links.cols().max(1);
        let claimed = |cell: (u32, u32)| {
            crossings
                .iter()
                .any(|x| x.room_on(level_u8).is_some() && x.cells.contains(&cell))
        };
        let stray: Vec<(u32, u32)> = floor
            .space
            .links
            .as_slice()
            .iter()
            .enumerate()
            .filter(|&(_, &class)| class != links::NONE)
            .map(|(i, _)| (to_u32(i / cols), to_u32(i % cols)))
            .filter(|&cell| !claimed(cell))
            .collect();
        if let Some(&(r, c)) = stray.first() {
            out.push(finding(
                Code::LinkMismatch,
                &format!(
                    "{} link cells on level `{}` belong to no link, the first at ({r}, {c})",
                    stray.len(),
                    floor.id
                ),
            ));
        }
    }
}

/// Check 7: every drop between two levels falls, its `from` room being the upper one (the rule
/// of `RoomGraph::validate`, checked again on the graph the analysis reads).
pub fn upward_drop(g: &RoomGraph, out: &mut Vec<(Code, String)>) {
    for (i, c) in g.connections.iter().enumerate() {
        let Passage::Drop { from } = c.kind else {
            continue;
        };
        let to = if from == c.a { c.b } else { c.a };
        if let (Some(lf), Some(lt)) = (level_of(g, from), level_of(g, to))
            && lf < lt
        {
            out.push(finding(
                Code::UpwardDrop,
                &format!(
                    "{} drops from {} up into {}",
                    door_name(i),
                    room_name(usize::from(from)),
                    room_name(usize::from(to))
                ),
            ));
        }
    }
}

/// The metrics of a graph on levels (P30 spec §5.10), reported only on a map with levels.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LevelMetrics {
    /// The number of levels that hold a room.
    pub levels_used: f64,
    /// The number of `Link` connections (stairs, ladders and lifts).
    pub links: f64,
    /// The number of stairs.
    pub stairs: f64,
    /// The number of ladders.
    pub ladders: f64,
    /// The number of lifts.
    pub lifts: f64,
    /// The number of drops between two levels.
    pub level_drops: f64,
    /// The graph's cycles minus the sum of each level's own cycles.
    pub cross_level_cycles: f64,
}

/// The level metrics of `g`.
#[must_use]
pub fn level_metrics(g: &RoomGraph) -> LevelMetrics {
    let used: std::collections::BTreeSet<u8> = g
        .rooms
        .iter()
        .filter_map(|r| r.cells.first().map(|c| c.level))
        .collect();
    let count = |pred: &dyn Fn(Passage) -> bool| {
        to_f64(g.connections.iter().filter(|c| pred(c.kind)).count())
    };
    let crosses = |i: usize| {
        g.connections
            .get(i)
            .is_some_and(|c| level_of(g, c.a) != level_of(g, c.b))
    };
    LevelMetrics {
        levels_used: to_f64(used.len()),
        links: count(&|k| matches!(k, Passage::Link(_))),
        stairs: count(&|k| k == Passage::Link(LinkKind::Stair)),
        ladders: count(&|k| k == Passage::Link(LinkKind::Ladder)),
        lifts: count(&|k| k == Passage::Link(LinkKind::Lift)),
        level_drops: to_f64(
            (0..g.connections.len())
                .filter(|&i| matches!(g.connections[i].kind, Passage::Drop { .. }) && crosses(i))
                .count(),
        ),
        cross_level_cycles: to_f64(cross_level_cycles(g)),
    }
}

/// A count as a metric.
fn to_f64(n: usize) -> f64 {
    f64::from(u32::try_from(n).unwrap_or(u32::MAX))
}

/// A raster index as a coordinate.
fn to_u32(v: usize) -> u32 {
    u32::try_from(v).unwrap_or(u32::MAX)
}
