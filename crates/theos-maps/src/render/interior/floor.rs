//! What a per-level interior render draws of the whole map (P30 spec §5.11): the rooms, the
//! critical route and the links of its own level. On a map without levels it draws everything,
//! as P34's renders did.

use crate::render::RenderInput;
use crate::rooms::{RoomGraph, RoomId};
use crate::stages::interior::crossings::read_world;
use crate::stages::interior::links::level_of;
use crate::stages::interior::playability_core::Analysis;
use crate::stages::interior::playability_links::Crossing;
use crate::stages::interior::route_split::split;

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
    pub(super) fn route_lines(
        self,
        input: &RenderInput<'_>,
        graph: &RoomGraph,
        analysis: &Analysis,
    ) -> Vec<Vec<(u32, u32)>> {
        let Some(level) = self.index else {
            return vec![analysis.route_points.clone()];
        };
        let crossings = read_world(input.world, graph);
        split(graph, &analysis.route, &analysis.route_points, &crossings)
            .into_iter()
            .filter(|s| s.level == level)
            .map(|s| s.points)
            .collect()
    }
}
