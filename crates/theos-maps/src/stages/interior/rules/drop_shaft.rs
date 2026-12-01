//! Rule `drop_shaft` (spec §5.8): joins two rooms already in the graph that are vertical
//! neighbours by a one-way drop from the upper room to the lower, when the lower room is earlier
//! than the upper in [`later_order`] (as `shortcut`) and the lower room's shortest route to the
//! upper is at least `min_route` hops. A drop toward ground already walked only returns the party
//! to it; the guard's drop check (§5.9) confirms the goal stays reachable. The `level` parameter
//! names the level of the upper room.

use serde::Deserialize;

use crate::rng::StageRng;
use crate::rooms::measure::hop_distance;
use crate::rooms::solve::later_order;
use crate::rooms::{Passage, Role, RoomId};
use crate::stage::ParamError;
use crate::stages::interior::level_filter::LevelFilter;
use crate::stages::interior::mission_core::{
    Match, MissionState, Rule, RuleParams, params_of, parse_params,
};

/// The rule `drop_shaft`.
pub struct DropShaft;

/// The default of [`Params::min_route`].
fn four() -> u32 {
    4
}

/// The parameters of `drop_shaft`.
#[derive(Debug, Deserialize)]
struct Params {
    /// The least hop distance from the lower room to the upper before the drop.
    #[serde(default = "four")]
    min_route: u32,
    /// The levels the upper rooms lie on; every level when left out.
    #[serde(default)]
    level: LevelFilter,
}

impl Rule for DropShaft {
    fn id(&self) -> &'static str {
        "drop_shaft"
    }

    fn params(&self, table: &toml::Table) -> Result<Box<dyn RuleParams>, ParamError> {
        Ok(Box::new(parse_params::<Params>(self.id(), table)?))
    }

    /// Every (upper, lower) pair of unjoined rooms, neither the goal, with a cell of the upper
    /// room (on an allowed level) directly above a cell of the lower, the lower earlier in
    /// [`later_order`] and at least `min_route` hops away. The match names the upper room first;
    /// its cells are both rooms' cells; weight 1, in (upper, lower) order.
    fn matches(&self, s: &MissionState, p: &dyn RuleParams) -> Vec<Match> {
        let Some(params) = params_of::<Params>(p) else {
            return Vec::new();
        };
        let graph = &s.graph;
        let order = later_order(graph);
        let mut out = Vec::new();
        for (i, upper) in graph.rooms.iter().enumerate() {
            let Ok(up) = RoomId::try_from(i) else {
                continue;
            };
            if upper.role == Role::Goal {
                continue;
            }
            for (j, lower) in graph.rooms.iter().enumerate() {
                let Ok(low) = RoomId::try_from(j) else {
                    continue;
                };
                let stacked = upper.cells.iter().any(|&u| {
                    params.level.allows(&s.levels, u.level)
                        && lower
                            .cells
                            .iter()
                            .any(|&l| l.above_below(u) && l.level < u.level)
                });
                if lower.role == Role::Goal
                    || !stacked
                    || s.connected(up.min(low), up.max(low))
                    || order.get(j) >= order.get(i)
                {
                    continue;
                }
                let far_enough = hop_distance(graph, low)
                    .get(i)
                    .copied()
                    .flatten()
                    .is_some_and(|d| d >= params.min_route);
                if far_enough {
                    out.push(Match {
                        cells: s.cells_of(&[up, low]),
                        rooms: vec![up, low],
                        weight: 1,
                    });
                }
            }
        }
        out
    }

    /// Joins the two rooms by a drop from the upper room, off the main cycle. Draws nothing.
    fn apply(&self, s: &mut MissionState, m: &Match, _: &dyn RuleParams, _: &mut StageRng) {
        if let [upper, lower] = m.rooms[..] {
            s.connect(upper, lower, Passage::Drop { from: upper }, false);
        }
    }

    fn makes_keys(&self, _: &dyn RuleParams, _: u32) -> u32 {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rooms::solve::{solvable, unsafe_drops};
    use crate::rooms::{LinkKind, Passage};
    use crate::stages::interior::rules::testkit::{
        cell_at, entry, program, room, run, stacked, state_on_levels,
    };

    /// Ground: start A (0,0) - B (0,1) - C (0,2) - goal F (1,2); a stair from C to D above it,
    /// D open to E above B. B and E are vertical neighbours three hops apart, unjoined.
    fn tower() -> MissionState {
        let mut s = state_on_levels(stacked(3, 3, 2), &program(&[]));
        let at = [
            ("porch", Role::Start, cell_at(0, 0, 0)),
            ("gallery", Role::Path, cell_at(0, 0, 1)),
            ("gallery", Role::Path, cell_at(0, 0, 2)),
            ("altar", Role::Goal, cell_at(0, 1, 2)),
            ("gallery", Role::Path, cell_at(1, 0, 2)),
            ("gallery", Role::Path, cell_at(1, 0, 1)),
        ];
        for (ty, role, c) in at {
            s.add_room(room(ty, role, c, false));
        }
        for (a, b, kind) in [
            (0, 1, Passage::Open),
            (1, 2, Passage::Open),
            (2, 3, Passage::Open),
            (2, 4, Passage::Link(LinkKind::Stair)),
            (4, 5, Passage::Open),
        ] {
            s.connect(a, b, kind, false);
        }
        s
    }

    fn found(s: &MissionState, params: &str) -> Vec<Vec<RoomId>> {
        let p = DropShaft.params(&toml::from_str(params).unwrap()).unwrap();
        DropShaft
            .matches(s, p.as_ref())
            .into_iter()
            .map(|m| m.rooms)
            .collect()
    }

    // AC: CE-79.2
    #[test]
    fn drop_shaft_falls_to_an_earlier_room() {
        let mut s = tower();
        assert_eq!(found(&s, "min_route = 3"), [vec![5, 1]]);
        let r = run(&mut s, &[entry("drop_shaft", 1, true, "min_route = 3")], 1);
        assert_eq!((r.applied, r.short), (1, 0));
        let c = s.graph.connections.iter().find(|c| (c.a, c.b) == (1, 5));
        assert_eq!(
            c.map(|c| (c.kind, c.main)),
            Some((Passage::Drop { from: 5 }, false))
        );
        assert_eq!(s.graph.validate(&|c| s.lattice.is_enabled(c)), Ok(()));
        assert_eq!(solvable(&s.graph), Ok(()));
        assert_eq!(unsafe_drops(&s.graph), Vec::<usize>::new());
        let order = crate::rooms::solve::later_order(&s.graph);
        assert!(order[1] < order[5], "the lower room is the earlier one");
    }

    #[test]
    fn drop_shaft_needs_min_route() {
        let s = tower();
        assert_eq!(found(&s, ""), Vec::<Vec<RoomId>>::new());
        assert_eq!(found(&s, "min_route = 4"), Vec::<Vec<RoomId>>::new());
    }

    // AC: CE-79.2
    #[test]
    fn drop_shaft_never_falls_to_a_later_room() {
        // Start A (0,0) -lock 1- B (0,1) - goal G (0,2); the key lies in V. A stair from A to U
        // above it, U open to V above B. B and V are vertical neighbours, but B lies behind the
        // lock, and the key lies in V, so the fixed point reaches B after V: a drop would fall to a later room.
        let mut s = state_on_levels(stacked(3, 3, 2), &program(&[]));
        let at = [
            ("porch", Role::Start, cell_at(0, 0, 0)),
            ("gallery", Role::Path, cell_at(0, 0, 1)),
            ("altar", Role::Goal, cell_at(0, 0, 2)),
            ("gallery", Role::Path, cell_at(1, 0, 0)),
            ("gallery", Role::Path, cell_at(1, 0, 1)),
        ];
        for (ty, role, c) in at {
            s.add_room(room(ty, role, c, false));
        }
        s.graph.rooms[4].keys.push(1);
        s.next_key = 2;
        for (a, b, kind) in [
            (0, 1, Passage::Locked(1)),
            (1, 2, Passage::Open),
            (0, 3, Passage::Link(LinkKind::Stair)),
            (3, 4, Passage::Open),
        ] {
            s.connect(a, b, kind, false);
        }
        assert_eq!(solvable(&s.graph), Ok(()));
        assert_eq!(found(&s, "min_route = 1"), Vec::<Vec<RoomId>>::new());
        let r = run(&mut s, &[entry("drop_shaft", 1, true, "min_route = 1")], 1);
        assert_eq!((r.applied, r.short), (0, 1), "no match, counted as short");

        // Control: with the door open, B is reached before V (one hop from the start) and the drop is offered.
        s.graph.connections[0].kind = Passage::Open;
        assert_eq!(found(&s, "min_route = 1"), [vec![4, 1]]);
    }

    #[test]
    fn drop_shaft_level_names_the_upper_level() {
        let s = tower();
        assert_eq!(found(&s, "min_route = 3\nlevel = \"upper\""), [vec![5, 1]]);
        assert_eq!(
            found(&s, "min_route = 3\nlevel = \"ground\""),
            Vec::<Vec<RoomId>>::new()
        );
    }
}
