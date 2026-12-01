//! The playability core on stacked levels (P30 spec §5.10): the raster joined through link
//! cells, the link check, the upward drop and the length of a link on the critical route.

use super::*;
use crate::rng::StageRng;
use crate::rooms::lattice::{Lattice, Stagger};
use crate::rooms::{Cell, Connection, LatticeRef, LinkKind, Room, Shape};
use crate::stages::interior::links::{self, LinkSizes};
use crate::stages::interior::space_core::{OnLevel, SpaceParams, build_level};

/// The size of a raster cell in the fixtures; not 1, so metres and cells differ.
const CELL_M: f64 = 2.0;
/// The raster: a 3 x 3 lattice of 8-cell blocks without offsets.
const N: usize = 24;
/// The levels' ids and elevations: a 6 m storey.
const LEVELS: [(&str, f64); 2] = [("ground", 0.0), ("upper", 6.0)];

fn room(level: u8, (row, col): (u16, u16), role: Role) -> Room {
    Room {
        ty: "chamber".to_owned(),
        role,
        cells: vec![Cell { level, row, col }],
        shape: Shape::Rect,
        keys: Vec::new(),
        locked: false,
    }
}

fn conn(a: RoomId, b: RoomId, kind: Passage) -> Connection {
    Connection {
        a,
        b,
        kind,
        main: false,
    }
}

/// Rooms 0-3 on the ground at (0,0) start, (0,1), (0,2), (1,1); rooms 4-7 above them, room 6
/// the goal. Doors join each level's rooms around room 1 (5 above); a stair 0-4, a ladder 2-6,
/// a lift 3-7, and a drop from 5 down to 1.
fn stacked() -> RoomGraph {
    let cells = [(0, 0), (0, 1), (0, 2), (1, 1)];
    let mut rooms: Vec<Room> = [0, 1]
        .into_iter()
        .flat_map(|l| cells.map(|c| room(l, c, Role::Path)))
        .collect();
    rooms[0].role = Role::Start;
    rooms[6].role = Role::Goal;
    RoomGraph {
        rooms,
        connections: vec![
            conn(0, 1, Passage::Open),
            conn(0, 4, Passage::Link(LinkKind::Stair)),
            conn(1, 2, Passage::Open),
            conn(1, 3, Passage::Open),
            conn(1, 5, Passage::Drop { from: 5 }),
            conn(2, 6, Passage::Link(LinkKind::Ladder)),
            conn(3, 7, Passage::Link(LinkKind::Lift)),
            conn(4, 5, Passage::Open),
            conn(5, 6, Passage::Open),
            conn(5, 7, Passage::Open),
        ],
        lattice: LatticeRef { rows: 3, cols: 3 },
    }
}

/// A hall on the ground over (0,0)-(0,1) joined by `kind` to a hall above over (0,1)-(0,2); the
/// link lies in block (0,1), away from both halls' centres. The start is the lower hall, or the
/// upper one with `start_above` (a drop falls from the upper hall).
fn two_rooms(kind: Passage, start_above: bool) -> RoomGraph {
    let (low, high) = if start_above {
        (Role::Goal, Role::Start)
    } else {
        (Role::Start, Role::Goal)
    };
    let hall = |level: u8, first: u16, role: Role| {
        let mut r = room(level, (0, first), role);
        r.cells.push(Cell {
            level,
            row: 0,
            col: first + 1,
        });
        r
    };
    RoomGraph {
        rooms: vec![hall(0, 0, low), hall(1, 1, high)],
        connections: vec![conn(0, 1, kind)],
        lattice: LatticeRef { rows: 3, cols: 3 },
    }
}

/// The space of every level of `g`, as `space` builds them.
fn spaces(g: &RoomGraph) -> Vec<SpaceOut> {
    let mut rng = StageRng::for_key(0, "lattice");
    let mut lat = Lattice::new(N, N, 8, 0, Stagger::Rows, &mut rng).unwrap();
    for level in 0..2 {
        lat.enable_inside(level, &Grid::filled(N, N, true));
    }
    let shared = |purpose: &str| StageRng::for_key(1, purpose);
    let p = SpaceParams {
        wall: 1,
        door: 1,
        passage: 2,
        ragged_t: 0.0,
    };
    (0..2)
        .map(|level| {
            let on = OnLevel {
                level,
                sizes: LinkSizes {
                    stair: 1,
                    lift: 2,
                    shaft: 2,
                },
                links_rng: &shared,
            };
            build_level(
                g,
                &lat,
                &Grid::filled(N, N, true),
                &p,
                &on,
                &Grid::filled(N, N, 0.0),
                &mut StageRng::for_key(1, "doors"),
            )
            .unwrap()
        })
        .collect()
}

/// The analysis of `g` on `spaces` with the `covers` of each level.
fn run(g: &RoomGraph, spaces: &[SpaceOut], covers: &[Grid<bool>]) -> Analysis {
    let envelope = Grid::filled(N, N, true);
    let floors: Vec<Floor<'_>> = spaces
        .iter()
        .zip(covers)
        .zip(LEVELS)
        .map(|((space, cover), (id, elevation_m))| Floor {
            id,
            space,
            cover,
            envelope: &envelope,
            elevation_m,
        })
        .collect();
    analyse(g, &floors, CELL_M, (N, N), true).unwrap()
}

fn no_cover() -> Vec<Grid<bool>> {
    vec![Grid::filled(N, N, false); 2]
}

/// The cells of `class` on a level, row-major.
fn cells_of(s: &SpaceOut, class: u8) -> Vec<(usize, usize)> {
    (0..N)
        .flat_map(|r| (0..N).map(move |c| (r, c)))
        .filter(|&(r, c)| s.links.get(r, c) == class)
        .collect()
}

/// The Manhattan distance in cells from `from` to the nearest of `cells`.
fn nearest(from: (u32, u32), cells: &[(usize, usize)]) -> u32 {
    cells
        .iter()
        .map(|&(r, c)| {
            from.0.abs_diff(u32::try_from(r).unwrap()) + from.1.abs_diff(u32::try_from(c).unwrap())
        })
        .min()
        .unwrap()
}

// AC: CE-79.2
#[test]
fn stacked_interior_passes_and_reports_level_metrics() {
    let g = stacked();
    let s = spaces(&g);
    let a = run(&g, &s, &no_cover());
    assert_eq!(a.findings, Vec::<(Code, String)>::new());
    assert_eq!(a.route.first(), Some(&0));
    assert_eq!(a.route.last(), Some(&6));
    assert_eq!(
        a.levels,
        Some(LevelMetrics {
            levels_used: 2.0,
            links: 3.0,
            stairs: 1.0,
            ladders: 1.0,
            lifts: 1.0,
            level_drops: 1.0,
            // 10 connections - 8 rooms + 1: three loops, each through both levels.
            cross_level_cycles: 3.0,
        })
    );
    // Without levels the metrics are left out, and the value keeps its one-level bytes.
    let envelope = Grid::filled(N, N, true);
    let cover = Grid::filled(N, N, false);
    let floors: Vec<Floor<'_>> = s
        .iter()
        .map(|space| Floor {
            id: "",
            space,
            cover: &cover,
            envelope: &envelope,
            elevation_m: 0.0,
        })
        .collect();
    let plain = analyse(&g, &floors, CELL_M, (N, N), false).unwrap();
    assert_eq!(plain.levels, None);
    assert!(plain.canonical_json().unwrap().get("levels").is_none());
}

// AC: CE-79.2
#[test]
fn levels_join_only_through_link_cells() {
    let g = two_rooms(Passage::Link(LinkKind::Stair), false);
    let s = spaces(&g);
    assert_eq!(run(&g, &s, &no_cover()).findings, []);
    // Cover over the stair on the upper level cuts the goal off from the start.
    let mut covers = no_cover();
    for (r, c) in cells_of(&s[1], links::STAIR) {
        covers[1].set(r, c, true);
    }
    let a = run(&g, &s, &covers);
    assert_eq!(
        a.findings,
        [(
            Code::Disconnected,
            "disconnected: room-2 cut off from room-1".to_owned()
        )]
    );
}

// AC: CE-79.2
#[test]
fn link_mismatch_on_moved_patch() {
    let g = stacked();
    let mut s = spaces(&g);
    // The ladder (room 2 below, room 6 above) moves one cell on the upper level only, inside its
    // room.
    let [(row, col)] = cells_of(&s[1], links::LADDER)[..] else {
        panic!("one ladder cell");
    };
    let moved = [
        (row, col + 1),
        (row, col - 1),
        (row + 1, col),
        (row - 1, col),
    ]
    .into_iter()
    .find(|&(r2, c2)| s[1].rooms.get(r2, c2) == 7 && s[1].links.get(r2, c2) == links::NONE)
    .unwrap();
    s[1].links.set(row, col, links::NONE);
    s[1].links.set(moved.0, moved.1, links::LADDER);
    let analysis = run(&g, &s, &no_cover());
    let codes: Vec<Code> = analysis.findings.iter().map(|f| f.0).collect();
    assert_eq!(codes, [Code::LinkMismatch; 3], "{:?}", analysis.findings);
    assert_eq!(
        analysis.findings[0].1,
        "link_mismatch: the ladder between room-3 and room-7 has no cell at the same place in its rooms on both levels"
    );
    assert_eq!(
        analysis.findings[1].1,
        format!(
            "link_mismatch: 1 link cells on level `ground` belong to no link, the first at ({row}, {col})"
        )
    );
    assert_eq!(
        analysis.findings[2].1,
        format!(
            "link_mismatch: 1 link cells on level `upper` belong to no link, the first at ({}, {})",
            moved.0, moved.1
        )
    );
    // A cell of a link that no connection has is named too.
    let mut stray = spaces(&g);
    let free = (0..N)
        .flat_map(|r| (0..N).map(move |c| (r, c)))
        .find(|&(r, c)| stray[0].rooms.get(r, c) == 1 && stray[0].links.get(r, c) == links::NONE)
        .unwrap();
    stray[0].links.set(free.0, free.1, links::LIFT);
    let analysis = run(&g, &stray, &no_cover());
    assert_eq!(analysis.findings.len(), 1, "{:?}", analysis.findings);
    assert_eq!(analysis.findings[0].0, Code::LinkMismatch);
}

// AC: CE-79.2
#[test]
fn an_upward_drop_is_named_by_check_7() {
    let g = stacked();
    let s = spaces(&g);
    // The drop 1-5 turned to start on the ground (validate refuses it; the analysis names it).
    let mut up = g.clone();
    up.connections[4].kind = Passage::Drop { from: 1 };
    let a = run(&up, &s, &no_cover());
    assert_eq!(
        a.findings,
        [(
            Code::UpwardDrop,
            "upward_drop: door-5 drops from room-2 up into room-6".to_owned()
        )]
    );
    let refused = up.validate(&|_| true).unwrap_err();
    assert!(graph_refusal(&refused).starts_with("upward_drop: "));
}

// AC: CE-79.2
#[test]
fn critical_route_counts_elevation() {
    // A 6 m stair from the start up to the goal: the raster parts on each level plus 6 m.
    let g = two_rooms(Passage::Link(LinkKind::Stair), false);
    let s = spaces(&g);
    let a = run(&g, &s, &no_cover());
    assert_eq!(a.findings, []);
    assert_eq!(a.route, [0, 1]);
    let stair = cells_of(&s[0], links::STAIR);
    assert_eq!(stair, cells_of(&s[1], links::STAIR));
    // In rect rooms the raster path from the centre to a cell is a Manhattan one.
    let raster = nearest(s[0].centres[0], &stair) + nearest(s[1].centres[1], &stair);
    assert!(raster > 0);
    assert_eq!(a.critical_path_m, f64::from(raster) * CELL_M + 6.0);
    assert_eq!(a.route_points.first(), Some(&s[0].centres[0]));
    assert_eq!(a.route_points.last(), Some(&s[1].centres[1]));
    // A drop falls the same 6 m for nothing: the raster parts alone.
    let g = two_rooms(Passage::Drop { from: 1 }, true);
    let s = spaces(&g);
    let a = run(&g, &s, &no_cover());
    assert_eq!(a.findings, []);
    assert_eq!(a.route, [1, 0]);
    let shaft = cells_of(&s[0], links::LANDING);
    let raster = nearest(s[1].centres[1], &shaft) + nearest(s[0].centres[0], &shaft);
    assert!(raster > 0);
    assert_eq!(a.critical_path_m, f64::from(raster) * CELL_M);
}

/// A room on `level` over the cells `cells` of row 0 or more, with `role`.
fn room_over(level: u8, cells: &[(u16, u16)], role: Role) -> Room {
    let mut r = room(level, cells[0], role);
    r.cells = cells
        .iter()
        .map(|&(row, col)| Cell { level, row, col })
        .collect();
    r
}

// AC: CE-79.2
#[test]
fn goal_upstairs_reaches_the_exit_downstairs() {
    // Ground: the start at (0,0), an exit hall over (0,1)-(0,2). Upper: the goal hall over
    // (0,1)-(0,2), a stair down into the exit in block (0,1).
    let g = RoomGraph {
        rooms: vec![
            room(0, (0, 0), Role::Start),
            room_over(0, &[(0, 1), (0, 2)], Role::Exit),
            room_over(1, &[(0, 1), (0, 2)], Role::Goal),
        ],
        connections: vec![
            conn(0, 1, Passage::Open),
            conn(1, 2, Passage::Link(LinkKind::Stair)),
        ],
        lattice: LatticeRef { rows: 3, cols: 3 },
    };
    let s = spaces(&g);
    let a = run(&g, &s, &no_cover());
    assert_eq!(a.findings, []);
    let stair = cells_of(&s[0], links::STAIR);
    let raster = nearest(s[1].centres[2], &stair) + nearest(s[0].centres[1], &stair);
    assert!(raster > 0);
    assert_eq!(a.goal_to_exit_min_m, Some(f64::from(raster) * CELL_M + 6.0));
    // The start's exit is on its own level, through the door: centre, door, centre.
    let door = s[0].doors.0[0].centre;
    let manhattan = |p: (u32, u32), q: (u32, u32)| p.0.abs_diff(q.0) + p.1.abs_diff(q.1);
    let walk = manhattan(s[0].centres[0], door) + manhattan(s[0].centres[1], door);
    assert_eq!(a.start_to_exit_min_m, Some(f64::from(walk) * CELL_M));
}

// AC: CE-79.2
#[test]
fn a_near_exit_down_a_stair_beats_a_far_one_on_the_same_level() {
    // Ground: an exit at (0,0) beside the start at (0,1). Upper: the goal above the exit, and a
    // chain of rooms to a far exit at (2,2).
    let g = RoomGraph {
        rooms: vec![
            room(0, (0, 1), Role::Start),
            room(0, (0, 0), Role::Exit),
            room(1, (0, 0), Role::Goal),
            room(1, (0, 1), Role::Path),
            room(1, (0, 2), Role::Path),
            room(1, (1, 2), Role::Path),
            room(1, (2, 2), Role::Exit),
        ],
        connections: vec![
            conn(0, 1, Passage::Open),
            conn(1, 2, Passage::Link(LinkKind::Stair)),
            conn(2, 3, Passage::Open),
            conn(3, 4, Passage::Open),
            conn(4, 5, Passage::Open),
            conn(5, 6, Passage::Open),
        ],
        lattice: LatticeRef { rows: 3, cols: 3 },
    };
    let s = spaces(&g);
    let a = run(&g, &s, &no_cover());
    assert_eq!(a.findings, []);
    let stair = cells_of(&s[0], links::STAIR);
    let raster = nearest(s[1].centres[2], &stair) + nearest(s[0].centres[1], &stair);
    let near = f64::from(raster) * CELL_M + 6.0;
    assert_eq!(a.goal_to_exit_min_m, Some(near));
    assert!(
        near < 4.0 * 8.0 * CELL_M,
        "the far exit is four blocks away"
    );
}

// AC: CE-79.2
#[test]
fn a_drop_into_a_room_without_cells_is_not_upward() {
    // The drop 1-5 falls from 5 into 1; room 1 has no cell, so its level is unknown.
    let mut g = stacked();
    g.rooms[1].cells.clear();
    let mut out = Vec::new();
    crate::stages::interior::playability_links::upward_drop(&g, &mut out);
    assert_eq!(out, []);
}
