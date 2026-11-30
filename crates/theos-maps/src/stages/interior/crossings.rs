//! The links of a finished world (P30 spec §5.11): every connection between two levels with the
//! cells that hold it on both levels, read back from the world's `rooms` and `links` rasters.
//!
//! The features and the renders have the world, not the floors the analysis reads; this is the
//! same read-back as [`playability_links::read_back`] on the world's layers.

use crate::rooms::RoomGraph;
use crate::stages::interior::links::{self, level_of};
use crate::stages::interior::playability_links::{Crossing, cells_on_both};
use crate::world::World;

/// Every connection between two levels of `g`, in connection order, with its cells on both
/// levels of `world`; empty on a world without levels. A level without the `rooms` or `links`
/// raster leaves the link without cells.
#[must_use]
pub fn read_world(world: &World, g: &RoomGraph) -> Vec<Crossing> {
    let levels = world.levels();
    let mut out = Vec::new();
    for (i, c) in g.connections.iter().enumerate() {
        let (Some(la), Some(lb)) = (level_of(g, c.a), level_of(g, c.b)) else {
            continue;
        };
        if la == lb || levels.is_empty() {
            continue;
        }
        let (lower, upper) = if la < lb {
            ((la, c.a), (lb, c.b))
        } else {
            ((lb, c.b), (la, c.a))
        };
        let (low, high) = links::classes(c.kind);
        let side = |(level, room): (u8, u16), class: u8| {
            let view = world.at(levels.get(usize::from(level)).map(|l| l.id.as_str()));
            Some((view.u8("links")?, view.u32("rooms")?, room, class))
        };
        let cells = match (side(lower, low), side(upper, high)) {
            (Some(a), Some(b)) => cells_on_both(a, b),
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
