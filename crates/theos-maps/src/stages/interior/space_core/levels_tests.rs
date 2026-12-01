//! The space core on stacked levels (P30 spec §5.9): rooms per level and link patches.

use super::*;
use crate::kernels::labels::{Connectivity, labels};
use crate::rooms::lattice::{BlockRect, Stagger};
use crate::rooms::{Cell, LatticeRef, LinkKind, Role};

const N: usize = 24;

/// A 3 x 3 lattice of pitch 8 over 24 x 24 cells with `levels` levels, all enabled.
fn lattice(levels: u8, jitter: u32, seed: u64) -> Lattice {
    let mut rng = StageRng::for_key(seed, "lattice");
    let mut lat = Lattice::new(N, N, 8, jitter, Stagger::Rows, &mut rng).unwrap();
    for level in 0..levels {
        lat.enable_inside(level, &Grid::filled(N, N, true));
    }
    lat
}

fn room(level: u8, row: u16, col: u16, shape: Shape) -> Room {
    Room {
        ty: "hall".to_owned(),
        role: Role::Path,
        cells: vec![Cell { level, row, col }],
        shape,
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

fn graph(rooms: Vec<Room>, connections: Vec<Connection>) -> RoomGraph {
    RoomGraph {
        rooms,
        connections,
        lattice: LatticeRef { rows: 3, cols: 3 },
    }
}

fn params() -> SpaceParams {
    SpaceParams {
        wall: 1,
        door: 1,
        passage: 2,
        ragged_t: 0.0,
    }
}

const SIZES: LinkSizes = LinkSizes {
    stair: 1,
    lift: 2,
    shaft: 2,
};

/// The space of `level`, with the streams every level shares drawn from `seed`.
fn level(g: &RoomGraph, lat: &Lattice, level: u8, seed: u64) -> SpaceOut {
    let shared = move |purpose: &str| StageRng::for_key(seed, purpose);
    let on = OnLevel {
        level,
        sizes: SIZES,
        links_rng: &shared,
    };
    let ragged = Grid::filled(N, N, 0.0);
    let mut doors = StageRng::for_key(seed, "doors");
    build_level(
        g,
        lat,
        &Grid::filled(N, N, true),
        &params(),
        &on,
        &ragged,
        &mut doors,
    )
    .unwrap()
}

/// Whether the patch cells are room `room`'s, walkable, of `class`, and joined to its centre
/// through the room's cells.
fn carved(out: &SpaceOut, room: RoomId, rect: PatchRect, class: u8) -> bool {
    let id = u32::from(room) + 1;
    let own = out.rooms.map(|v| v == id);
    let (pieces, _) = labels(&own, Connectivity::Four);
    let (cr, cc) = out.centres[usize::from(room)];
    let home = pieces.get(cr as usize, cc as usize);
    rect.cells().all(|(r, c)| {
        let (r, c) = (r as usize, c as usize);
        out.rooms.get(r, c) == id
            && out.walkable.get(r, c)
            && out.links.get(r, c) == class
            && pieces.get(r, c) == home
    })
}

// AC: CE-79.1
#[test]
fn link_patches_match_across_levels() {
    // Rooms 0-3 on the ground at (0,0), (0,1), (0,2), (1,1); rooms 4-7 above them.
    let cells = [(0, 0), (0, 1), (0, 2), (1, 1)];
    let rooms: Vec<Room> = [0, 1]
        .into_iter()
        .flat_map(|l| cells.map(|(r, c)| room(l, r, c, Shape::Rect)))
        .collect();
    let g = graph(
        rooms,
        vec![
            conn(0, 1, Passage::Open),
            conn(1, 2, Passage::Open),
            conn(1, 3, Passage::Open),
            conn(4, 5, Passage::Open),
            conn(5, 6, Passage::Open),
            conn(5, 7, Passage::Open),
            conn(0, 4, Passage::Link(LinkKind::Stair)),
            conn(2, 6, Passage::Link(LinkKind::Ladder)),
            conn(3, 7, Passage::Link(LinkKind::Lift)),
            conn(1, 5, Passage::Drop { from: 5 }),
        ],
    );
    for seed in 1..=8 {
        let lat = lattice(2, 0, seed);
        let (ground, upper) = (level(&g, &lat, 0, seed), level(&g, &lat, 1, seed));
        assert_eq!(ground.patches.len(), 4, "seed {seed}");
        assert_eq!(
            ground.patches, upper.patches,
            "seed {seed}: same cells on both levels"
        );
        assert_eq!(ground.doors.0.len(), 3, "the ground floor's doors only");
        assert_eq!(upper.doors.0.len(), 3, "the upper floor's doors only");
        for p in &ground.patches {
            let (low, high) = (p.lower, p.upper);
            assert!(carved(&ground, low.0, p.rect, low.1), "seed {seed}: {p:?}");
            assert!(carved(&upper, high.0, p.rect, high.1), "seed {seed}: {p:?}");
        }
        let classes: Vec<(u8, u8)> = ground
            .patches
            .iter()
            .map(|p| (p.lower.1, p.upper.1))
            .collect();
        assert_eq!(
            classes,
            [
                (links::STAIR, links::STAIR),
                (links::LADDER, links::LADDER),
                (links::LIFT, links::LIFT),
                (links::LANDING, links::SHAFT),
            ]
        );
        // The rooms of the other level have no cell here.
        assert!(ground.rooms.as_slice().iter().all(|&v| v <= 4));
        assert!(upper.rooms.as_slice().iter().all(|&v| v == 0 || v > 4));
    }
}

// AC: CE-79.1
#[test]
fn stair_patch_in_round_room_keeps_door_stub() {
    // Pitch 9 with jitter 2: a block keeps 7 rows of room cells and 3 to 11 columns, so a 3 x 6
    // stair lies on the ring of door stubs next to the walls whichever way it turns; nearest the
    // centre, it covers a stub on some seeds unless the stubs are avoided.
    let n = 27;
    let wide_stair = LinkSizes { stair: 3, ..SIZES };
    let g = graph(
        vec![
            room(0, 1, 1, Shape::Round),
            room(0, 0, 1, Shape::Rect),
            room(0, 1, 0, Shape::Rect),
            room(0, 1, 2, Shape::Rect),
            room(0, 2, 1, Shape::Rect),
            room(1, 1, 1, Shape::Rect),
        ],
        vec![
            conn(0, 1, Passage::Open),
            conn(0, 2, Passage::Open),
            conn(0, 3, Passage::Open),
            conn(0, 4, Passage::Open),
            conn(0, 5, Passage::Link(LinkKind::Stair)),
        ],
    );
    let (mut reached, mut built) = (0, 0);
    for seed in 1..=64 {
        let mut rng = StageRng::for_key(seed, "lattice");
        let mut lat = Lattice::new(n, n, 9, 2, Stagger::Rows, &mut rng).unwrap();
        lat.enable_inside(0, &Grid::filled(n, n, true));
        lat.enable_inside(1, &Grid::filled(n, n, true));
        let shared = move |purpose: &str| StageRng::for_key(seed, purpose);
        let on = OnLevel {
            level: 0,
            sizes: wide_stair,
            links_rng: &shared,
        };
        let mut doors = StageRng::for_key(seed, "doors");
        let Ok((placed, patches)) = doors_and_patches(&g, &lat, &params(), &on, &mut doors) else {
            continue;
        };
        let stubs: Vec<(u32, u32)> = placed
            .iter()
            .flat_map(|d| d.stubs_of(0))
            .map(|(cell, _)| cell)
            .collect();
        let patch = patches[0].rect;
        let stuck: Vec<&(u32, u32)> = stubs.iter().filter(|&&s| patch.contains(s)).collect();
        assert!(
            stuck.is_empty(),
            "seed {seed}: stubs {stuck:?} in the stair {patch:?}"
        );
        // Where would the stair lie without the stubs?
        let b = lat.block(Cell {
            level: 0,
            row: 1,
            col: 1,
        });
        let area = BlockRect {
            r0: b.r0 + 1,
            r1: b.r1 - 1,
            c0: b.c0 + 1,
            c1: b.c1 - 1,
        };
        let free = links::place(
            area,
            &[],
            wide_stair.size(Passage::Link(LinkKind::Stair)),
            &mut shared("links/0-5"),
        )
        .unwrap();
        if stubs.iter().any(|&s| free.contains(s)) {
            reached += 1;
        }
        let ground = build_level(
            &g,
            &lat,
            &Grid::filled(n, n, true),
            &params(),
            &on,
            &Grid::filled(n, n, 0.0),
            &mut StageRng::for_key(seed, "doors"),
        )
        .unwrap();
        built += 1;
        for d in &ground.doors.0 {
            assert_eq!(
                rooms_beside_door(&ground, d),
                [0, u32::from(d.rooms.1)].into(),
                "seed {seed}: door {} is carved",
                d.connection
            );
        }
        assert!(carved(&ground, 0, patch, links::STAIR), "seed {seed}");
    }
    assert!(built > 0, "no seed built");
    assert!(
        reached > 0,
        "no seed put the nearest-centre stair on a stub"
    );
}

#[test]
fn build_space_refuses_a_graph_with_links() {
    let lat = lattice(2, 0, 1);
    let g = graph(
        vec![room(0, 1, 1, Shape::Rect), room(1, 1, 1, Shape::Rect)],
        vec![conn(0, 1, Passage::Link(LinkKind::Ladder))],
    );
    let got = build_space(
        &g,
        &lat,
        &Grid::filled(N, N, true),
        &params(),
        &Grid::filled(N, N, 0.0),
        &mut StageRng::for_key(1, "doors"),
    );
    assert_eq!(got, Err(SpaceError::LinksNeedLevels { connection: 0 }));
}

/// The rooms (by index) 4-adjacent to the cells of a door.
fn rooms_beside_door(out: &SpaceOut, door: &Door) -> BTreeSet<u32> {
    beside(&out.rooms, &door.cells)
}

// AC: CE-79.1
#[test]
fn ladder_and_shaft_in_one_block() {
    // One room per level at (1, 1): a ladder from the ground up, a drop from the top down.
    let g = graph(
        vec![
            room(0, 1, 1, Shape::Rect),
            room(1, 1, 1, Shape::Round),
            room(2, 1, 1, Shape::Rect),
        ],
        vec![
            conn(0, 1, Passage::Link(LinkKind::Ladder)),
            conn(1, 2, Passage::Drop { from: 2 }),
        ],
    );
    for seed in 1..=8 {
        let lat = lattice(3, 0, seed);
        let outs: Vec<SpaceOut> = (0..3).map(|l| level(&g, &lat, l, seed)).collect();
        let (ladder, shaft) = (outs[1].patches[0], outs[1].patches[1]);
        assert_eq!(outs[0].patches, [ladder]);
        assert_eq!(outs[2].patches, [shaft]);
        assert!(
            ladder.rect.cells().all(|c| !shaft.rect.contains(c)),
            "seed {seed}"
        );
        assert!(carved(&outs[0], 0, ladder.rect, links::LADDER));
        assert!(
            carved(&outs[1], 1, ladder.rect, links::LADDER),
            "seed {seed}"
        );
        assert!(
            carved(&outs[1], 1, shaft.rect, links::LANDING),
            "seed {seed}"
        );
        assert!(carved(&outs[2], 2, shaft.rect, links::SHAFT));
    }
}

#[test]
fn one_level_builds_as_before() {
    let lat = lattice(1, 2, 3);
    let g = graph(
        vec![room(0, 0, 0, Shape::Rect), room(0, 0, 1, Shape::Round)],
        vec![conn(0, 1, Passage::Open)],
    );
    let ragged = Grid::filled(N, N, 0.0);
    let env = Grid::filled(N, N, true);
    let old = build_space(
        &g,
        &lat,
        &env,
        &params(),
        &ragged,
        &mut StageRng::for_key(3, "doors"),
    )
    .unwrap();
    assert_eq!(old, level(&g, &lat, 0, 3));
    assert!(old.links.as_slice().iter().all(|&v| v == links::NONE));
}
