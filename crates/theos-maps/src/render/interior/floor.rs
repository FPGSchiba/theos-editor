//! What a per-level interior render draws of the whole map (P30 spec §5.11): the rooms, the
//! critical route and the links of its own level. On a map without levels it draws everything,
//! as P34's renders did.

use crate::render::RenderInput;
use crate::rooms::{RoomGraph, RoomId};
use crate::stages::interior::crossings::read_world;
use crate::stages::interior::links::level_of;
use crate::stages::interior::playability_core::Analysis;
use crate::stages::interior::playability_links::Crossing;

/// The level a render draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Floor {
    /// The index of the level; `None` draws the whole map.
    index: Option<u8>,
}

impl Floor {
    /// The floor `input` draws: its level's index, or the whole map without a level.
    pub(super) fn of(input: &RenderInput<'_>) -> Self {
        let index = input
            .level
            .and_then(|id| input.world.levels().iter().position(|l| l.id == id))
            .and_then(|i| u8::try_from(i).ok());
        Self { index }
    }

    /// Whether `room` lies on this floor.
    pub(super) fn holds(self, graph: &RoomGraph, room: RoomId) -> bool {
        self.index.is_none_or(|l| level_of(graph, room) == Some(l))
    }

    /// The links between levels that touch this floor; none for the whole map.
    pub(super) fn links(self, input: &RenderInput<'_>, graph: &RoomGraph) -> Vec<Crossing> {
        let Some(level) = self.index else {
            return Vec::new();
        };
        read_world(input.world, graph)
            .into_iter()
            .filter(|x| x.room_on(level).is_some())
            .collect()
    }

    /// The level index of this floor, `None` for the whole map.
    pub(super) fn level(self) -> Option<u8> {
        self.index
    }

    /// The critical route's polylines as raster `(row, col)` points: the one line of the
    /// analysis for the whole map, the stretches on this level otherwise.
    pub(super) fn route_lines(self, analysis: &Analysis) -> Vec<Vec<(u32, u32)>> {
        let Some(level) = self.index else {
            return vec![analysis.route_points.clone()];
        };
        analysis
            .route_stretches
            .iter()
            .filter(|s| s.level == level)
            .map(|s| s.points.clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CancelToken;
    use crate::features::FeatureSet;
    use crate::stages::interior::hand_graph::levels::run;

    /// The run of the two-level hand graph (`ground` = level 0, `upper` = level 1; rooms 0 to 6
    /// lie on `ground`, 7 to 10 on `upper`; the route runs ground, upper, ground).
    fn with_floor<T>(level: &str, check: impl FnOnce(Floor, &RenderInput<'_>) -> T) -> T {
        let done = run("passes").unwrap();
        let none = FeatureSet::default();
        let cancel = CancelToken::new();
        let input = RenderInput {
            world: &done.world,
            features: &none,
            options: None,
            cancel: &cancel,
            title: String::new(),
            level: Some(level),
        };
        check(Floor::of(&input), &input)
    }

    #[test]
    fn a_floor_holds_only_its_own_rooms() {
        for (level, own) in [("upper", 7..11), ("ground", 0..7)] {
            with_floor(level, |floor, input| {
                let g = input.map_value::<RoomGraph>("room_graph").unwrap();
                for room in 0..11 {
                    assert_eq!(floor.holds(g, room), own.contains(&room), "{level} {room}");
                }
            });
        }
    }

    #[test]
    fn a_floor_draws_only_its_own_stretches_of_the_route() {
        let (upper, ground) = (
            with_floor("upper", |f, i| {
                let a = i.map_value::<Analysis>("analysis").unwrap();
                (f.route_lines(a), a.route_stretches.clone())
            }),
            with_floor("ground", |f, i| {
                let a = i.map_value::<Analysis>("analysis").unwrap();
                (f.route_lines(a), a.route_stretches.clone())
            }),
        );
        let levels: Vec<u8> = upper.1.iter().map(|s| s.level).collect();
        assert_eq!(levels, [0, 1, 0]);
        assert_eq!(upper.0, [upper.1[1].points.clone()]);
        assert_eq!(
            ground.0,
            [ground.1[0].points.clone(), ground.1[2].points.clone()]
        );
    }

    #[test]
    fn a_floor_draws_only_the_links_that_touch_it() {
        for level in ["upper", "ground"] {
            with_floor(level, |floor, input| {
                let g = input.map_value::<RoomGraph>("room_graph").unwrap();
                let index = floor.level().unwrap();
                let links = floor.links(input, g);
                // Every link of the hand graph joins the two levels; none is left out or doubled.
                assert_eq!(links.len(), 4, "{level}");
                for x in &links {
                    assert!(
                        x.room_on(index).is_some_and(|r| floor.holds(g, r)),
                        "{level}"
                    );
                }
            });
        }
    }
}
