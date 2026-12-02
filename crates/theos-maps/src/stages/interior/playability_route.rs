//! The critical route as points, and as stretches on one level (P30 spec §5.11), built in one
//! place so the two never disagree: the analysis's `route_points` and the per-level stretches
//! the features and renders read.

use serde::{Deserialize, Serialize};

use crate::rooms::RoomId;

/// How the route crosses one connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// The connection has no way across in the rasters; nothing is added.
    Missing,
    /// Through the centre of a door on one level.
    Door((u32, u32)),
    /// By a link: the link cell nearest the first room's centre, and the one nearest the
    /// second's (the same cell when one is nearest to both).
    Link(Option<(u32, u32)>, Option<(u32, u32)>),
}

/// One stretch of the route on one level.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stretch {
    /// The index of the level.
    pub level: u8,
    /// The rooms of the stretch, in walking order.
    pub rooms: Vec<RoomId>,
    /// The raster `(row, col)` points of the stretch. Consecutive stretches meet at a link: a
    /// stretch ends at the link cell on its level, the next starts at the one on its own (the
    /// same cell when the two coincide).
    pub points: Vec<(u32, u32)>,
}

/// The points of a route and its stretches.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Assembled {
    /// The start's centre, then per connection its door's centre or its link cells, and the next
    /// room's centre.
    pub points: Vec<(u32, u32)>,
    /// The stretches on one level, in walking order.
    pub stretches: Vec<Stretch>,
}

/// Builds the points and stretches of the route through `rooms`. `level` and `centre` give a
/// room's level and centre; `step` how the route crosses the connection between two rooms.
///
/// # Errors
/// The first error `step` gives.
pub fn assemble<E>(
    rooms: &[RoomId],
    level: &dyn Fn(RoomId) -> u8,
    centre: &dyn Fn(RoomId) -> (u32, u32),
    step: &mut dyn FnMut(RoomId, RoomId) -> Result<Step, E>,
) -> Result<Assembled, E> {
    let Some(&first) = rooms.first() else {
        return Ok(Assembled::default());
    };
    let mut points = vec![centre(first)];
    let mut done = Vec::new();
    let mut now = Stretch {
        level: level(first),
        rooms: vec![first],
        points: points.clone(),
    };
    for w in rooms.windows(2) {
        match step(w[0], w[1])? {
            Step::Missing => {}
            Step::Door(at) => {
                points.push(at);
                now.points.push(at);
            }
            Step::Link(a, b) => {
                points.extend(a);
                points.extend(b.filter(|&c| a != Some(c)));
                now.points.extend(a);
                let next = Stretch {
                    level: level(w[1]),
                    rooms: Vec::new(),
                    points: b.or(a).into_iter().collect(),
                };
                done.push(std::mem::replace(&mut now, next));
            }
        }
        let at = centre(w[1]);
        points.push(at);
        now.points.push(at);
        now.rooms.push(w[1]);
    }
    done.push(now);
    Ok(Assembled {
        points,
        stretches: done,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    type Never = std::convert::Infallible;

    // Two rooms on two levels joined by a link whose two cells coincide, and a next room whose
    // centre lies on the patch: the stretches keep the point of the link once each and the
    // later points stay with their own stretch.
    #[test]
    fn a_shared_link_cell_and_a_centre_on_the_patch_split_cleanly() {
        let patch = (4, 4);
        let level = |r: RoomId| u8::from(r >= 1);
        let centre = |r: RoomId| match r {
            0 => (1, 1),
            _ => patch,
        };
        let mut step = |a: RoomId, _: RoomId| -> Result<Step, Never> {
            Ok(if a == 0 {
                Step::Link(Some(patch), Some(patch))
            } else {
                Step::Door((4, 5))
            })
        };
        let out = assemble(&[0, 1, 2], &level, &centre, &mut step).unwrap();
        assert_eq!(out.points, [(1, 1), patch, patch, (4, 5), patch]);
        let [low, high] = &out.stretches[..] else {
            panic!("two stretches: {:?}", out.stretches);
        };
        assert_eq!((low.level, &low.rooms[..]), (0, &[0][..]));
        assert_eq!(low.points, [(1, 1), patch]);
        assert_eq!((high.level, &high.rooms[..]), (1, &[1, 2][..]));
        assert_eq!(high.points, [patch, patch, (4, 5), patch]);
    }

    #[test]
    fn a_route_without_rooms_has_nothing() {
        let mut step = |_: RoomId, _: RoomId| -> Result<Step, Never> { Ok(Step::Missing) };
        let out = assemble(&[], &|_| 0, &|_| (0, 0), &mut step).unwrap();
        assert_eq!(out, Assembled::default());
    }
}
