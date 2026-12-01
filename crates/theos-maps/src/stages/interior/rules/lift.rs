//! Rule `lift` (spec §5.8): a lattice column free on `span` consecutive levels next to existing
//! rooms gets one `lift-car` room per level, joined level to level by lift links; each lift room
//! also gets an open door to a flat neighbour where one exists.
//!
//! The column must have a flat neighbour on some level, or the lift would hang off nothing and
//! the guard would undo it. Every link is open and two-way, so each lift room is reachable from
//! the rooms that reach the neighbour. The `level` parameter names the lowest level of the span.

use serde::Deserialize;

use crate::rng::StageRng;
use crate::rooms::{Cell, LinkKind, Passage, Role, Room, RoomId};
use crate::stage::ParamError;
use crate::stages::interior::level_filter::LevelFilter;
use crate::stages::interior::mission_core::{
    Match, MissionState, Rule, RuleParams, params_of, parse_params,
};

/// The rule `lift`.
pub struct Lift;

/// The room type of a lift room; the program may name it, else the room is a generic `path`.
const LIFT: &str = "lift-car";

/// The default of [`Params::span`].
fn two() -> u8 {
    2
}

/// The parameters of `lift`.
#[derive(Debug, Deserialize)]
struct Params {
    /// How many levels the lift joins, at least 2; 2 when left out.
    #[serde(default = "two")]
    span: u8,
    /// The lowest level of the span; every level when left out.
    #[serde(default)]
    level: LevelFilter,
}

/// The room a lift room at `cell` can have its door to: the lowest-numbered non-locked room on
/// a flat neighbour cell that shares a door-wide wall with it.
fn door_neighbour(s: &MissionState, cell: Cell) -> Option<RoomId> {
    let flat = [
        cell.row.checked_sub(1).map(|row| Cell { row, ..cell }),
        cell.col.checked_sub(1).map(|col| Cell { col, ..cell }),
        cell.col.checked_add(1).map(|col| Cell { col, ..cell }),
        cell.row.checked_add(1).map(|row| Cell { row, ..cell }),
    ];
    flat.into_iter()
        .flatten()
        .filter(|&n| s.joinable(&[cell], &[n]))
        .filter_map(|n| s.owner(n))
        .filter(|&id| {
            s.graph
                .rooms
                .get(usize::from(id))
                .is_some_and(|r| !r.locked)
        })
        .min()
}

/// The cells of the column of `bottom` over `span` levels, if every one is free.
fn column(s: &MissionState, bottom: Cell, span: u8) -> Option<Vec<Cell>> {
    let top = bottom.level.checked_add(span - 1)?;
    let cells: Vec<Cell> = (bottom.level..=top)
        .map(|level| Cell { level, ..bottom })
        .collect();
    cells.iter().all(|&c| s.is_free(c)).then_some(cells)
}

impl Rule for Lift {
    fn id(&self) -> &'static str {
        "lift"
    }

    fn params(&self, table: &toml::Table) -> Result<Box<dyn RuleParams>, ParamError> {
        let p: Params = parse_params(self.id(), table)?;
        if p.span < 2 {
            return Err(ParamError::at(self.id(), "span", "must be at least 2"));
        }
        Ok(Box::new(p))
    }

    /// Every column free on `span` levels from an allowed lowest level with a door neighbour on
    /// some level, weight 1, in (level, row, col) order of its lowest cell.
    fn matches(&self, s: &MissionState, p: &dyn RuleParams) -> Vec<Match> {
        let Some(p) = params_of::<Params>(p) else {
            return Vec::new();
        };
        s.lattice
            .cells()
            .filter(|c| p.level.allows(&s.levels, c.level))
            .filter_map(|bottom| column(s, bottom, p.span))
            .filter(|cells| cells.iter().any(|&c| door_neighbour(s, c).is_some()))
            .map(|cells| Match {
                cells,
                rooms: Vec::new(),
                weight: 1,
            })
            .collect()
    }

    /// Places one lift room per level of the column, links consecutive ones, and opens a door
    /// from each to its flat neighbour. Draws nothing.
    fn apply(&self, s: &mut MissionState, m: &Match, _: &dyn RuleParams, _: &mut StageRng) {
        let mut below: Option<RoomId> = None;
        for &cell in &m.cells {
            let neighbour = door_neighbour(s, cell);
            let room = Room {
                cells: vec![cell],
                ..s.program.take_typed(Role::Path, LIFT)
            };
            let id = s.add_room(room);
            if let Some(below) = below {
                s.connect(below, id, Passage::Link(LinkKind::Lift), false);
            }
            if let Some(n) = neighbour {
                s.connect(n, id, Passage::Open, false);
            }
            below = Some(id);
        }
    }

    fn makes_keys(&self, _: &dyn RuleParams, _: u32) -> u32 {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rooms::solve::solvable;
    use crate::stages::interior::program::{CountSpec, ProgramRoom};
    use crate::stages::interior::rules::testkit::{
        cell_at, entry, program, program_room, room, run, stacked, state_on_levels,
    };

    fn lift_program() -> Vec<ProgramRoom> {
        let mut lift = program_room("lift-car", Role::Path, (1, 1), false);
        lift.count = CountSpec::Fixed(3);
        program(&[lift])
    }

    /// A start and a goal side by side on the ground level of a 3x3 lattice of `levels` levels.
    fn ground_pair(levels: usize) -> MissionState {
        let mut s = state_on_levels(stacked(3, 3, levels), &lift_program());
        let a = s.add_room(room("porch", Role::Start, cell_at(0, 1, 1), false));
        let b = s.add_room(room("altar", Role::Goal, cell_at(0, 1, 2), false));
        s.connect(a, b, Passage::Open, true);
        s
    }

    fn parsed(text: &str) -> Box<dyn RuleParams> {
        Lift.params(&toml::from_str(text).unwrap()).unwrap()
    }

    // AC: CE-79.1
    #[test]
    fn lift_spans_three_levels() {
        let mut s = ground_pair(3);
        let r = run(&mut s, &[entry("lift", 1, true, "span = 3")], 5);
        assert_eq!((r.applied, r.short), (1, 0));
        let lifts = &s.graph.rooms[2..];
        assert_eq!(lifts.len(), 3);
        assert!(
            lifts
                .iter()
                .all(|r| r.ty == "lift-car" && r.role == Role::Path)
        );
        let levels: Vec<u8> = lifts.iter().map(|r| r.cells[0].level).collect();
        assert_eq!(levels, [0, 1, 2]);
        assert_eq!(lifts[0].cells[0].row, lifts[2].cells[0].row);
        assert_eq!(lifts[0].cells[0].col, lifts[2].cells[0].col);
        let links: Vec<_> = s
            .graph
            .connections
            .iter()
            .filter(|c| c.kind == Passage::Link(LinkKind::Lift))
            .map(|c| (c.a, c.b))
            .collect();
        assert_eq!(links, [(2, 3), (3, 4)]);
        let door = s.graph.connections.iter().find(|c| c.b == 2).unwrap();
        assert_eq!(door.kind, Passage::Open);
        assert_eq!(s.graph.validate(&|c| s.lattice.is_enabled(c)), Ok(()));
        assert_eq!(solvable(&s.graph), Ok(()));
    }

    // AC: CE-79.1
    #[test]
    fn lift_needs_the_whole_column_free() {
        let mut s = ground_pair(3);
        let all = Lift.matches(&s, parsed("span = 3").as_ref());
        assert!(all.iter().any(|m| m.cells[0] == cell_at(0, 0, 1)));
        s.add_room(room("loft", Role::Leaf, cell_at(1, 0, 1), false));
        let found = Lift.matches(&s, parsed("span = 3").as_ref());
        assert!(
            found.iter().all(|m| m.cells[0] != cell_at(0, 0, 1)),
            "the middle cell is taken"
        );
        assert!(
            all.iter()
                .filter(|m| m.cells[0] != cell_at(0, 0, 1))
                .all(|m| found.contains(m)),
            "every other column stays"
        );
        let mut sorted = found.clone();
        sorted.sort_by(|x, y| x.cells.cmp(&y.cells));
        assert_eq!(found, sorted);
        // A span of three does not fit two levels.
        let two_levels = ground_pair(2);
        assert_eq!(Lift.matches(&two_levels, parsed("span = 3").as_ref()), []);
    }

    #[test]
    fn lift_level_is_the_lowest_of_the_span() {
        let mut s = ground_pair(3);
        let found = Lift.matches(&s, parsed("level = \"upper\"").as_ref());
        assert_eq!(found, [], "no neighbour room on the levels it would span");
        s.add_room(room("loft", Role::Leaf, cell_at(1, 1, 1), false));
        let found = Lift.matches(&s, parsed("level = \"upper\"").as_ref());
        assert_ne!(found.len(), 0);
        assert!(
            found
                .iter()
                .all(|m| m.cells[0].level == 1 && m.cells.len() == 2)
        );
    }

    #[test]
    fn lift_falls_back_to_generic_rooms_and_refuses_a_short_span() {
        let mut s = state_on_levels(stacked(3, 3, 2), &program(&[]));
        let a = s.add_room(room("porch", Role::Start, cell_at(0, 1, 1), false));
        let b = s.add_room(room("altar", Role::Goal, cell_at(0, 1, 2), false));
        s.connect(a, b, Passage::Open, true);
        run(&mut s, &[entry("lift", 1, true, "")], 1);
        assert_eq!(s.graph.rooms[2].ty, "path");
        let err = Lift
            .params(&toml::from_str("span = 1").unwrap())
            .unwrap_err();
        assert_eq!(err.parameter.as_deref(), Some("span"));
    }
}
