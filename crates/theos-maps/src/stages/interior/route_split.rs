//! The critical route cut by level (P30 spec §5.11): the analysis's `route` and `route_points`
//! carry no level per point, so the stretches on one level are found by walking the route as
//! the analysis built it (`playability_core::route`).
//!
//! The points are the first room's centre, then per connection crossed its door's centre (a
//! link: the link cell nearest each room's centre, once when it is the same cell) and the next
//! room's centre. A stretch ends at the first link cell and the next begins at the second (or
//! the same cell), so consecutive stretches meet at the link.

use crate::rooms::{RoomGraph, RoomId};
use crate::stages::interior::playability_links::Crossing;

/// One stretch of the route on one level.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stretch {
    /// The index of the level.
    pub level: u8,
    /// The rooms of the stretch, in walking order.
    pub rooms: Vec<RoomId>,
    /// The raster `(row, col)` points of the stretch.
    pub points: Vec<(u32, u32)>,
}

/// The stretches of the route `rooms` with its `points` on the levels of `g`, in walking order.
/// Empty for an empty route.
#[must_use]
pub fn split(
    g: &RoomGraph,
    rooms: &[RoomId],
    points: &[(u32, u32)],
    crossings: &[Crossing],
) -> Vec<Stretch> {
    let level = |r: RoomId| crate::stages::interior::links::level_of(g, r).unwrap_or(0);
    let (Some(&first), Some(&start)) = (rooms.first(), points.first()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut now = Stretch {
        level: level(first),
        rooms: vec![first],
        points: vec![start],
    };
    let mut next = 1;
    for w in rooms.windows(2) {
        let pair = (w[0].min(w[1]), w[0].max(w[1]));
        let conn = g.connections.iter().position(|c| (c.a, c.b) == pair);
        let crossing = conn.and_then(|i| crossings.iter().find(|x| x.connection == i));
        if let Some(x) = crossing {
            let a = points.get(next).copied();
            next += 1;
            now.points.extend(a);
            // The second link cell is there when it differs from the first and lies on the link.
            let b = points
                .get(next)
                .copied()
                .filter(|p| Some(*p) != a && x.cells.contains(p));
            next += usize::from(b.is_some());
            let done = std::mem::replace(
                &mut now,
                Stretch {
                    level: level(w[1]),
                    rooms: Vec::new(),
                    points: b.or(a).into_iter().collect(),
                },
            );
            out.push(done);
        } else if conn.is_some() {
            now.points.extend(points.get(next).copied());
            next += 1;
        }
        now.points.extend(points.get(next).copied());
        next += 1;
        now.rooms.push(w[1]);
    }
    out.push(now);
    out
}
