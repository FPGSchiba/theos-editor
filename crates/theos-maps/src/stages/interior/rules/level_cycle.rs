//! Rule `level_cycle` (spec §5.8): from an open flat connection u–v on level i, a stair up from u, an
//! arc of `min_arc` new `path` rooms on level i + 1 along free cells, and back down into v by a
//! stair (`back = "stair"`) or by a drop from the arc's last room (`back = "drop"`).
//!
//! The arc's first cell lies above a cell of u and its last above a cell of v. Both ends join
//! rooms that were already joined, so no route is lost; the drop falls toward ground already
//! walked. The arcs are enumerated in a documented order (per connection, near and far by
//! [`later_order`], per cell of u, per cell of v, each step in (row, col) order of the free
//! neighbours) and the engine's stage stream picks among the matches; `apply` draws nothing.
//! The `level` parameter names level i, the lower level.

use serde::Deserialize;

use crate::rng::StageRng;
use crate::rooms::solve::later_order;
use crate::rooms::{Cell, LinkKind, Passage, Role, Room, RoomId};
use crate::stage::ParamError;
use crate::stages::interior::level_filter::LevelFilter;
use crate::stages::interior::mission_core::{
    Direction, Match, MissionState, Rule, RuleParams, near_far, params_of, parse_params, sorted,
};

/// The rule `level_cycle`.
pub struct LevelCycle;

/// How the arc comes back down into v.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Back {
    /// A two-way stair.
    #[default]
    Stair,
    /// A one-way drop from the arc's last room.
    Drop,
}

/// The default of [`Params::min_arc`].
fn two() -> u32 {
    2
}

/// The most rooms an arc may hold: the arcs of a cell pair are enumerated, which grows with the
/// length.
const MAX_ARC: u32 = 12;

/// The parameters of `level_cycle`.
#[derive(Debug, Deserialize)]
struct Params {
    /// How many new rooms the arc holds, from 2 (one cell cannot lie above two rooms) to
    /// [`MAX_ARC`].
    #[serde(default = "two")]
    min_arc: u32,
    /// How the arc comes back down; a stair when left out.
    #[serde(default)]
    back: Back,
    /// The levels the connection lies on (the lower level); every level when left out.
    #[serde(default)]
    level: LevelFilter,
}

/// The free cell above `cell`, if any.
fn above(s: &MissionState, cell: Cell) -> Option<Cell> {
    s.vertical_free(cell, Direction::Up).into_iter().next()
}

/// Extends `path` by free, joinable neighbours until it holds `len` cells; a path that ends on
/// `last` goes to `out`.
fn walk(s: &MissionState, path: &mut Vec<Cell>, len: usize, last: Cell, out: &mut Vec<Vec<Cell>>) {
    let Some(&tip) = path.last() else {
        return;
    };
    if path.len() == len {
        if tip == last {
            out.push(path.clone());
        }
        return;
    }
    let left = len - path.len();
    for n in s.free_neighbours(tip) {
        // A step must leave `last` reachable: within the steps left, with the parity a grid walk
        // has (every step changes row + col by one).
        let to_go = usize::from(n.row.abs_diff(last.row) + n.col.abs_diff(last.col));
        let reachable = to_go < left && (left - 1 - to_go).is_multiple_of(2);
        if reachable && !path.contains(&n) && s.joinable(&[tip], &[n]) {
            path.push(n);
            walk(s, path, len, last, out);
            path.pop();
        }
    }
}

/// The arcs from room `u` to room `v`, each in order from u, one per distinct cell set.
fn arcs(s: &MissionState, u: RoomId, v: RoomId, min_arc: u32) -> Vec<Vec<Cell>> {
    let rooms = &s.graph.rooms;
    let (Some(ru), Some(rv)) = (rooms.get(usize::from(u)), rooms.get(usize::from(v))) else {
        return Vec::new();
    };
    let len = usize::try_from(min_arc).unwrap_or(usize::MAX);
    let mut out: Vec<Vec<Cell>> = Vec::new();
    for &cu in &ru.cells {
        let Some(first) = above(s, cu) else {
            continue;
        };
        for &cv in rv.cells.iter().filter(|c| c.level == cu.level) {
            let Some(last) = above(s, cv) else {
                continue;
            };
            let mut found = Vec::new();
            walk(s, &mut vec![first], len, last, &mut found);
            for path in found {
                if !out.iter().any(|o| sorted(o) == sorted(&path)) {
                    out.push(path);
                }
            }
        }
    }
    out
}

impl Rule for LevelCycle {
    fn id(&self) -> &'static str {
        "level_cycle"
    }

    fn params(&self, table: &toml::Table) -> Result<Box<dyn RuleParams>, ParamError> {
        let p: Params = parse_params(self.id(), table)?;
        if p.min_arc < 2 {
            return Err(ParamError::at(self.id(), "min_arc", "must be at least 2"));
        }
        if p.min_arc > MAX_ARC {
            return Err(ParamError::at(
                self.id(),
                "min_arc",
                format!("must be at most {MAX_ARC}"),
            ));
        }
        Ok(Box::new(p))
    }

    /// Per open connection (never a lock, a drop or a link: the arc would bypass it) whose near room lies on allowed
    /// levels, its rooms as (near, far) and every arc above them; the match holds the arc's
    /// cells, weight 1.
    fn matches(&self, s: &MissionState, p: &dyn RuleParams) -> Vec<Match> {
        let Some(p) = params_of::<Params>(p) else {
            return Vec::new();
        };
        let order = later_order(&s.graph);
        let mut out = Vec::new();
        for c in &s.graph.connections {
            if c.kind != Passage::Open {
                continue;
            }
            let (u, v) = near_far(&order, c.a, c.b);
            let on_level = s
                .graph
                .rooms
                .get(usize::from(u))
                .is_some_and(|r| r.cells.iter().all(|c| p.level.allows(&s.levels, c.level)));
            if !on_level {
                continue;
            }
            out.extend(arcs(s, u, v, p.min_arc).into_iter().map(|path| Match {
                cells: sorted(&path),
                rooms: vec![u, v],
                weight: 1,
            }));
        }
        out
    }

    /// Places the arc as 1x1 `path` rooms of the program: a stair from u to the first, open
    /// doors along the arc, and a stair or a drop from the last into v. Not on the main cycle.
    fn apply(&self, s: &mut MissionState, m: &Match, p: &dyn RuleParams, _: &mut StageRng) {
        let (Some(params), &[near, far]) = (params_of::<Params>(p), m.rooms.as_slice()) else {
            return;
        };
        let Some(path) = arcs(s, near, far, params.min_arc)
            .into_iter()
            .find(|path| sorted(path) == m.cells)
        else {
            return;
        };
        let mut prev = near;
        for (i, &cell) in path.iter().enumerate() {
            let room = Room {
                cells: vec![cell],
                ..s.program.take_with_lock(Role::Path, false)
            };
            let id = s.add_room(room);
            let kind = if i == 0 {
                Passage::Link(LinkKind::Stair)
            } else {
                Passage::Open
            };
            s.connect(prev, id, kind, false);
            prev = id;
        }
        let back = match params.back {
            Back::Stair => Passage::Link(LinkKind::Stair),
            Back::Drop => Passage::Drop { from: prev },
        };
        s.connect(prev, far, back, false);
    }

    fn makes_keys(&self, _: &dyn RuleParams, _: u32) -> u32 {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rooms::measure::cycles;
    use crate::rooms::solve::solvable;
    use crate::stages::interior::rules::testkit::{
        cell_at, entry, program, room, run, stacked, state_on_levels,
    };

    /// A start and a goal side by side on the ground level of a 3x3 two-level lattice, joined
    /// by `kind` on the main cycle; a locked connection's key lies in the start.
    fn pair(kind: Passage) -> MissionState {
        let mut s = state_on_levels(stacked(3, 3, 2), &program(&[]));
        let a = s.add_room(room("porch", Role::Start, cell_at(0, 1, 1), false));
        let b = s.add_room(room("altar", Role::Goal, cell_at(0, 1, 2), false));
        if let Passage::Locked(k) = kind {
            s.graph.rooms[0].keys.push(k);
            s.next_key = k + 1;
        }
        s.connect(a, b, kind, true);
        s
    }

    fn params(text: &str) -> Box<dyn RuleParams> {
        LevelCycle.params(&toml::from_str(text).unwrap()).unwrap()
    }

    // AC: CE-79.1
    #[test]
    fn level_cycle_adds_a_cross_level_loop() {
        for (text, back) in [
            ("", Passage::Link(LinkKind::Stair)),
            ("back = \"drop\"", Passage::Drop { from: 3 }),
        ] {
            let mut s = pair(Passage::Open);
            assert_eq!(LevelCycle.matches(&s, params(text).as_ref()).len(), 1);
            let before = cycles(&s.graph);
            let r = run(&mut s, &[entry("level_cycle", 1, true, text)], 1);
            assert_eq!((r.applied, r.short), (1, 0));
            assert_eq!(cycles(&s.graph), before + 1, "one cross-level cycle");
            let arc: Vec<Cell> = s.graph.rooms[2..].iter().map(|r| r.cells[0]).collect();
            assert_eq!(arc, [cell_at(1, 1, 1), cell_at(1, 1, 2)]);
            let kinds: Vec<Passage> = s.graph.connections.iter().map(|c| c.kind).collect();
            assert!(kinds.contains(&Passage::Link(LinkKind::Stair)));
            assert!(kinds.contains(&back), "{kinds:?}");
            assert_eq!(s.graph.validate(&|c| s.lattice.is_enabled(c)), Ok(()));
            assert_eq!(solvable(&s.graph), Ok(()));
        }
    }

    // AC: CE-79.2
    #[test]
    fn level_cycle_skips_a_locked_main_connection() {
        // The arc would bypass the lock, so a lock is never a starting connection.
        let mut s = pair(Passage::Locked(1));
        assert_eq!(
            LevelCycle.matches(&s, params("back = \"drop\"").as_ref()),
            []
        );
        let text = "back = \"drop\"";
        let r = run(&mut s, &[entry("level_cycle", 1, true, text)], 1);
        assert_eq!((r.applied, r.short), (0, 1), "the shortfall is counted");
        assert_eq!(s.graph.rooms.len(), 2);

        // An open connection elsewhere is still a match, and only that one.
        let c = s.add_room(room("hall", Role::Path, cell_at(0, 1, 0), false));
        s.connect(0, c, Passage::Open, false);
        let found = LevelCycle.matches(&s, params(text).as_ref());
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].rooms, [0, c]);
        let r = run(&mut s, &[entry("level_cycle", 1, true, text)], 1);
        assert_eq!((r.applied, r.short), (1, 0));
        assert_eq!(solvable(&s.graph), Ok(()));
    }

    #[test]
    fn level_cycle_refuses_a_min_arc_out_of_range() {
        for (text, ok) in [("min_arc = 12", true), ("min_arc = 13", false)] {
            let r = LevelCycle.params(&toml::from_str(text).unwrap());
            assert_eq!(r.is_ok(), ok, "{text}");
            if let Err(e) = r {
                assert!(e.to_string().contains("min_arc"), "{e}");
            }
        }
    }

    #[test]
    fn level_cycle_needs_room_above_and_a_level() {
        let mut s = pair(Passage::Open);
        s.add_room(room("hall", Role::Path, cell_at(1, 1, 2), false));
        assert_eq!(LevelCycle.matches(&s, params("").as_ref()), []);
        let s = pair(Passage::Open);
        assert_eq!(
            LevelCycle.matches(&s, params("level = \"upper\"").as_ref()),
            []
        );
        assert!(
            LevelCycle
                .params(&toml::from_str("min_arc = 1").unwrap())
                .is_err()
        );
    }
}
