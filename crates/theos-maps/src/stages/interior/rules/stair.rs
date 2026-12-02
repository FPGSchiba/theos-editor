//! Rule `stair` (spec §5.8): from a room whose cell has a free vertical neighbour, creates a
//! room there (a `path` room of the program) joined by a stair or ladder link.
//!
//! The link is open and walkable both ways, so the new room is reachable from every room that
//! reaches the host, and the rule never breaks solvability. The `level` parameter names the
//! level of the host room. Hosts behind a lock are skipped, as `leaf` skips them.

use serde::Deserialize;

use crate::rng::StageRng;
use crate::rooms::{Cell, LinkKind, Passage, Role, Room, RoomId};
use crate::stage::ParamError;
use crate::stages::interior::level_filter::LevelFilter;
use crate::stages::interior::mission_core::{
    Direction, Match, MissionState, Rule, RuleParams, params_of, parse_params,
};

/// The rule `stair`.
pub struct Stair;

/// What joins the two rooms.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    /// A stair.
    #[default]
    Stair,
    /// A ladder.
    Ladder,
}

/// The parameters of `stair`.
#[derive(Debug, Deserialize)]
struct Params {
    /// Which way from the host; `any` when left out.
    #[serde(default)]
    direction: Direction,
    /// Stair or ladder; a stair when left out.
    #[serde(default)]
    kind: Kind,
    /// The levels the host rooms lie on; every level when left out.
    #[serde(default)]
    level: LevelFilter,
}

impl Rule for Stair {
    fn id(&self) -> &'static str {
        "stair"
    }

    fn params(&self, table: &toml::Table) -> Result<Box<dyn RuleParams>, ParamError> {
        Ok(Box::new(parse_params::<Params>(self.id(), table)?))
    }

    /// Every (free vertical neighbour cell, host room) pair of a non-locked host on an allowed
    /// level, weight 1, in (level, row, col), room order.
    fn matches(&self, s: &MissionState, p: &dyn RuleParams) -> Vec<Match> {
        let Some(p) = params_of::<Params>(p) else {
            return Vec::new();
        };
        let mut pairs: Vec<(Cell, RoomId)> = Vec::new();
        for (i, room) in s.graph.rooms.iter().enumerate() {
            let Ok(id) = RoomId::try_from(i) else {
                continue;
            };
            if room.locked {
                continue;
            }
            pairs.extend(
                room.cells
                    .iter()
                    .filter(|c| p.level.allows(&s.levels, c.level))
                    .flat_map(|&c| s.vertical_free(c, p.direction))
                    .map(|c| (c, id)),
            );
        }
        pairs.sort_unstable();
        pairs.dedup();
        pairs
            .into_iter()
            .map(|(c, id)| Match {
                cells: vec![c],
                rooms: vec![id],
                weight: 1,
            })
            .collect()
    }

    /// Places the next `path` room of the program on the match cell, joined to the host by the
    /// link. Draws nothing.
    fn apply(&self, s: &mut MissionState, m: &Match, p: &dyn RuleParams, _: &mut StageRng) {
        let (Some(&cell), Some(&host), Some(p)) =
            (m.cells.first(), m.rooms.first(), params_of::<Params>(p))
        else {
            return;
        };
        let room = Room {
            cells: vec![cell],
            ..s.program.take(Role::Path)
        };
        let id = s.add_room(room);
        let kind = match p.kind {
            Kind::Stair => LinkKind::Stair,
            Kind::Ladder => LinkKind::Ladder,
        };
        s.connect(host, id, Passage::Link(kind), false);
    }

    fn makes_keys(&self, _: &dyn RuleParams, _: u32) -> u32 {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rooms::solve::solvable;
    use crate::stages::interior::mission_core::run_mission;
    use crate::stages::interior::rules::testkit::{
        cell_at, entry, program, room, run, stacked, state_on_levels,
    };

    /// A start and a goal side by side on the ground level of a 3x3 lattice of `levels` levels,
    /// joined open.
    fn ground_pair(levels: usize) -> MissionState {
        let mut s = state_on_levels(stacked(3, 3, levels), &program(&[]));
        let a = s.add_room(room("porch", Role::Start, cell_at(0, 1, 1), false));
        let b = s.add_room(room("altar", Role::Goal, cell_at(0, 1, 2), false));
        s.connect(a, b, Passage::Open, true);
        s
    }

    fn parsed(text: &str) -> Box<dyn RuleParams> {
        Stair.params(&toml::from_str(text).unwrap()).unwrap()
    }

    // AC: CE-79.1
    #[test]
    fn stair_links_vertical_neighbours() {
        for (params, kind) in [
            ("", LinkKind::Stair),
            ("kind = \"ladder\"", LinkKind::Ladder),
        ] {
            let mut s = ground_pair(2);
            let found = Stair.matches(&s, parsed(params).as_ref());
            let cells: Vec<Cell> = found.iter().map(|m| m.cells[0]).collect();
            assert_eq!(
                cells,
                [cell_at(1, 1, 1), cell_at(1, 1, 2)],
                "the cells above the two rooms, in order"
            );
            let r = run(&mut s, &[entry("stair", 1, true, params)], 3);
            assert_eq!((r.applied, r.short), (1, 0));
            let upper = s.graph.rooms.last().unwrap();
            assert_eq!(upper.cells.len(), 1);
            assert_eq!((upper.cells[0].level, upper.role), (1, Role::Path));
            let link = s.graph.connections.iter().find(|c| c.b == 2).unwrap();
            assert_eq!((link.kind, link.main), (Passage::Link(kind), false));
            assert_eq!(s.graph.validate(&|c| s.lattice.is_enabled(c)), Ok(()));
            assert_eq!(solvable(&s.graph), Ok(()));
        }
    }

    // AC: CE-79.1
    #[test]
    fn stair_goes_the_way_the_direction_says() {
        let mut s = state_on_levels(stacked(3, 3, 3), &program(&[]));
        s.add_room(room("hall", Role::Path, cell_at(1, 1, 1), false));
        let at = |text: &str| -> Vec<u8> {
            Stair
                .matches(&s, parsed(text).as_ref())
                .iter()
                .map(|m| m.cells[0].level)
                .collect()
        };
        assert_eq!(at(""), [0, 2]);
        assert_eq!(at("direction = \"up\""), [2]);
        assert_eq!(at("direction = \"down\""), [0]);
        assert_eq!(at("level = \"ground\""), Vec::<u8>::new());
        assert_eq!(at("level = \"upper\"\ndirection = \"up\""), [2]);
    }

    // Review Focus 3.
    #[test]
    fn stair_skips_disabled_vertical_neighbour() {
        let mut lattice = stacked(1, 1, 2);
        lattice.enabled[1][0] = false;
        let mut s = state_on_levels(lattice, &program(&[]));
        s.add_room(room("porch", Role::Start, cell_at(0, 0, 0), false));
        assert_eq!(Stair.matches(&s, parsed("").as_ref()), []);
        let r = run(&mut s, &[entry("stair", 1, true, "")], 1);
        assert_eq!((r.applied, r.short), (0, 1));
        assert_eq!(s.graph.rooms.len(), 1);
    }

    #[test]
    fn stair_leaves_locked_hosts_and_taken_cells() {
        let mut s = ground_pair(2);
        s.graph.rooms[0].locked = true;
        s.add_room(room("loft", Role::Leaf, cell_at(1, 1, 2), false));
        assert_eq!(Stair.matches(&s, parsed("").as_ref()).len(), 0);
    }

    // The occupancy check alone keeps the taken cell out; the host has a free cell.
    // AC: CE-79.1
    #[test]
    fn stair_skips_a_taken_cell_above_a_host_with_other_free_cells() {
        let mut s = ground_pair(2);
        s.add_room(room("loft", Role::Leaf, cell_at(1, 1, 2), false));
        let cells: Vec<Cell> = Stair
            .matches(&s, parsed("").as_ref())
            .iter()
            .map(|m| m.cells[0])
            .collect();
        assert!(
            cells.contains(&cell_at(1, 1, 1)),
            "the free cell is offered"
        );
        assert!(!cells.contains(&cell_at(1, 1, 2)), "the taken cell is not");
    }

    #[test]
    fn stair_needs_a_level_that_exists() {
        let mut s = ground_pair(2);
        let one = [entry("stair", 1, true, "level = \"attic\"")];
        let mut rng = crate::rng::StageRng::for_key(0, "mission");
        let err = run_mission(&mut s, &one, &super::super::rules(), &mut rng).unwrap_err();
        assert_eq!(
            err.to_string(),
            "stage `mission`, parameter `rule[0].level`: unknown level `attic`"
        );
    }
}
