//! The links of a finished world (P30 spec §5.11): every connection between two levels with the
//! cells that hold it on both levels, read back from the world's `rooms` and `links` rasters.
//!
//! The features and the renders have the world, not the floors the analysis reads; this is the
//! same read-back as [`super::playability_links::read_back`] on the world's layers
//! ([`read_crossings`]).
//!
//! A link's cells are the cells that carry the link's class ([`links::classes`]) in the link's
//! room on both levels (`links` and `rooms`).

use crate::grid::Grid;
use crate::rooms::{RoomGraph, RoomId};
use crate::stages::interior::links::{self, level_of};
use crate::world::World;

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

/// The `(row, col)` cells, row-major, that carry the class of `a` in the room of `a` on one level
/// and the class of `b` in the room of `b` on the other: each side is (`links`, `rooms`, room,
/// class).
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

/// A raster index as a coordinate.
pub(super) fn to_u32(v: usize) -> u32 {
    u32::try_from(v).unwrap_or(u32::MAX)
}

/// The `links` and `rooms` rasters of one level.
pub type LevelRasters<'a> = (&'a Grid<u8>, &'a Grid<u32>);

/// Every connection between two levels of `g`, in connection order, with its cells on both
/// levels; `side` finds the rasters of a level, and a level without them leaves the link without
/// cells. The one read-back behind both the analysis (floors) and the world.
#[must_use]
pub fn read_crossings<'a>(
    g: &RoomGraph,
    side: impl Fn(u8) -> Option<LevelRasters<'a>>,
) -> Vec<Crossing> {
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
        let cells = match (side(lower.0), side(upper.0)) {
            (Some((la, ra)), Some((lb, rb))) => {
                cells_on_both((la, ra, lower.1, low), (lb, rb, upper.1, high))
            }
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

/// Every connection between two levels of `g`, in connection order, with its cells on both
/// levels of `world`; empty on a world without levels. A level without the `rooms` or `links`
/// raster leaves the link without cells.
#[must_use]
pub fn read_world(world: &World, g: &RoomGraph) -> Vec<Crossing> {
    let levels = world.levels();
    if levels.is_empty() {
        return Vec::new();
    }
    read_crossings(g, |level| {
        let view = world.at(levels.get(usize::from(level)).map(|l| l.id.as_str()));
        Some((view.u8("links")?, view.u32("rooms")?))
    })
}
