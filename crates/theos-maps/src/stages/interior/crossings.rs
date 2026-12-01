//! The links of a finished world (P30 spec §5.11): every connection between two levels with the
//! cells that hold it on both levels, read back from the world's `rooms` and `links` rasters.
//!
//! The features and the renders have the world, not the floors the analysis reads; this is the
//! same read-back as [`playability_links::read_back`] on the world's layers ([`read_crossings`]).

use crate::grid::Grid;
use crate::rooms::RoomGraph;
use crate::stages::interior::links::{self, level_of};
use crate::stages::interior::playability_links::{Crossing, cells_on_both};
use crate::world::World;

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
