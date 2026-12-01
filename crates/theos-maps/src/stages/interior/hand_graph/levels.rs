//! CE-79.2: the interior stages on a hand-made room graph on two levels (P30 spec §5.10, §5.15).
//!
//! The test-only stage `hand_graph_levels` replaces `mission` as `hand_graph` does: it reads the
//! `lattice` of `envelope` (a 6 x 6 rect lattice without offsets, on the levels `ground` at 0 m
//! and `upper` at 6 m) and writes a fixed `room_graph`; `space`, `cover` and `playability` run
//! on it unchanged. The main graph has a key upstairs that opens the door to the goal
//! downstairs, a stair, a ladder, a lift and a drop (room numbers as in messages, `room-<i+1>`
//! is index i):
//!
//! ```text
//!   ground (0 m)                          upper (6 m)
//!   col:   1      2       3               col:   1        2      3
//! row 2         [goal 6]
//! row 3  C0 3 -- M0 4 -- D0 5             row 3  C1 9 (key-1)    D1 10
//!          |      |L1                              |               |
//! row 4  A0 1 -- S0 0 -- B0 2             row 4  A1 7            B1 8
//!
//!   A0-A1 stair, C0-C1 ladder, B0-B1 lift, D1 drops to D0
//! ```
//!
//! The `drop_only` graph has the start upstairs and reaches the ground only by a drop.

use serde::{Deserialize, Serialize};

use crate::RunError;
use crate::rooms::lattice::Lattice;
use crate::rooms::solve::{fixed_point, unsafe_drops};
use crate::rooms::{
    Cell, Connection, KeyId, LatticeRef, LinkKind, Passage, Role, Room, RoomGraph, Shape,
};
use crate::runner::Execution;
use crate::stage::{
    LayerSpec, MapKind, Registry, StageContext, StageError, StageReport, TypedStage,
};
use crate::stages::interior::playability_core::{Analysis, graph_refusal};
use crate::stages::interior::support::{ROOM_GRAPH, execute_recipe};
use crate::world::{Layer, ValueType};

/// Which hand-made graph `hand_graph_levels` writes.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Variant {
    /// The main graph, playable.
    #[default]
    Passes,
    /// Key 1 lies in the goal, behind its own lock.
    KeyBehindLock,
    /// The drop starts in the lower room.
    UpwardDrop,
    /// The drop lands in a room with no other way out.
    UnsafeDrop,
    /// The start upstairs; the ground reached only by a drop, and leading to the goal.
    DropOnly,
    /// As `DropOnly`, with the goal behind a lock whose key lies upstairs in neither the start
    /// room nor the drop room.
    DropOnlyLocked,
    /// The start upstairs, a stair down to the goal: the lower room id is on the upper level.
    StairDown,
}

/// The parameters of `hand_graph_levels`.
#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(default)]
struct HandParams {
    /// The graph to write.
    variant: Variant,
}

/// The test stage `hand_graph_levels`.
struct HandGraphLevels;

fn room(ty: &str, role: Role, (level, row, col): (u8, u16, u16)) -> Room {
    Room {
        ty: ty.to_owned(),
        role,
        cells: vec![Cell { level, row, col }],
        shape: Shape::Rect,
        keys: Vec::new(),
        locked: false,
    }
}

fn conn(a: u16, b: u16, kind: Passage) -> Connection {
    Connection {
        a,
        b,
        kind,
        main: true,
    }
}

const STAIR: Passage = Passage::Link(LinkKind::Stair);
const LADDER: Passage = Passage::Link(LinkKind::Ladder);
const LIFT: Passage = Passage::Link(LinkKind::Lift);
const KEY: KeyId = 1;

/// The main graph of the module docs, changed by `v`.
fn main_graph(v: Variant) -> (Vec<Room>, Vec<Connection>) {
    let mut rooms = vec![
        room("entrance", Role::Start, (0, 4, 2)),
        room("gallery", Role::Path, (0, 4, 1)),
        room("lift-car", Role::Path, (0, 4, 3)),
        room("gallery", Role::Path, (0, 3, 1)),
        room("gallery", Role::Path, (0, 3, 2)),
        room("store", Role::Path, (0, 3, 3)),
        room("hall", Role::Goal, (0, 2, 2)),
        room("gallery", Role::Path, (1, 4, 1)),
        room("lift-car", Role::Path, (1, 4, 3)),
        room("store", Role::Path, (1, 3, 1)),
        room("gallery", Role::Path, (1, 3, 3)),
    ];
    let holder = if v == Variant::KeyBehindLock { 6 } else { 9 };
    rooms[holder].keys.push(KEY);
    let drop_from = if v == Variant::UpwardDrop { 5 } else { 10 };
    let mut connections = vec![
        conn(0, 1, Passage::Open),
        conn(0, 2, Passage::Open),
        conn(1, 7, STAIR),
        conn(2, 8, LIFT),
        conn(3, 4, Passage::Open),
        conn(3, 9, LADDER),
        conn(4, 5, Passage::Open),
        conn(4, 6, Passage::Locked(KEY)),
        conn(5, 10, Passage::Drop { from: drop_from }),
        conn(7, 9, Passage::Open),
        conn(8, 10, Passage::Open),
    ];
    if v == Variant::UnsafeDrop {
        connections.retain(|c| (c.a, c.b) != (4, 5));
    }
    (rooms, connections)
}

/// The graph whose ground is reached only by a drop from the upper level.
fn drop_only_graph(locked: bool) -> (Vec<Room>, Vec<Connection>) {
    let mut rooms = vec![
        room("store", Role::Path, (0, 4, 3)),
        room("gallery", Role::Path, (0, 3, 3)),
        room("hall", Role::Goal, (0, 2, 3)),
        room("entrance", Role::Start, (1, 4, 2)),
        room("gallery", Role::Path, (1, 4, 1)),
        room("gallery", Role::Path, (1, 4, 3)),
    ];
    let to_goal = if locked {
        rooms[4].keys.push(KEY);
        Passage::Locked(KEY)
    } else {
        Passage::Open
    };
    let connections = vec![
        conn(0, 1, Passage::Open),
        conn(0, 5, Passage::Drop { from: 5 }),
        conn(1, 2, to_goal),
        conn(3, 4, Passage::Open),
        conn(3, 5, Passage::Open),
    ];
    (rooms, connections)
}

/// The graph whose stair goes down from room 0 upstairs to room 1, so that the lower room id
/// lies on the upper level.
fn stair_down_graph() -> (Vec<Room>, Vec<Connection>) {
    let rooms = vec![
        room("entrance", Role::Start, (1, 4, 1)),
        room("gallery", Role::Path, (0, 4, 1)),
        room("hall", Role::Goal, (0, 3, 1)),
    ];
    let connections = vec![conn(0, 1, STAIR), conn(1, 2, Passage::Open)];
    (rooms, connections)
}

impl TypedStage for HandGraphLevels {
    type Params = HandParams;
    const ID: &'static str = "hand_graph_levels";
    const SUMMARY: &'static str = "A hand-made room graph on two levels (tests only).";
    const KINDS: &'static [MapKind] = &[MapKind::Interior];

    fn reads(&self, _: &HandParams) -> Vec<LayerSpec> {
        vec![LayerSpec::value("lattice", Lattice::NAME)]
    }

    fn writes(&self, _: &HandParams) -> Vec<LayerSpec> {
        vec![ROOM_GRAPH]
    }

    fn run(&self, ctx: &mut StageContext<'_>, p: &HandParams) -> Result<StageReport, StageError> {
        let lattice = ctx.value::<Lattice>("lattice")?;
        let (rooms, connections) = match p.variant {
            Variant::DropOnly => drop_only_graph(false),
            Variant::DropOnlyLocked => drop_only_graph(true),
            Variant::StairDown => stair_down_graph(),
            v => main_graph(v),
        };
        let mut g = RoomGraph {
            rooms,
            connections,
            lattice: LatticeRef {
                rows: lattice.rows,
                cols: lattice.cols,
            },
        };
        g.mark_locked();
        g.validate(&|c| lattice.is_enabled(c))
            .map_err(|e| ctx.fail(graph_refusal(&e)))?;
        ctx.write("room_graph", Layer::Value(Box::new(g)))?;
        Ok(StageReport::default())
    }
}

/// A 48 x 48 interior at 1 m on two levels 6 m apart: a 6 x 6 rect lattice of 8 m without
/// offsets, `hand_graph_levels` in place of `mission`.
pub(crate) fn recipe(variant: &str) -> String {
    format!(
        "id = \"hand-levels\"\ntitle = \"Hand-made graph on two levels\"\nkind = \"interior\"\n\
         grid = [48, 48]\nsize_km = [0.048, 0.048]\n\
         [[levels]]\nid = \"ground\"\nelevation_m = 0.0\n\
         [[levels]]\nid = \"upper\"\nelevation_m = 6.0\n\
         [[stage]]\nid = \"envelope\"\nshape = \"rect\"\npitch_m = 8.0\n\
         [[stage]]\nid = \"hand_graph_levels\"\nvariant = \"{variant}\"\n\
         [[stage]]\nid = \"space\"\n\
         [[stage]]\nid = \"cover\"\n\
         [[stage]]\nid = \"playability\"\n"
    )
}

/// The built-in stages plus `hand_graph_levels`.
pub(crate) fn registry() -> Registry {
    let mut registry = Registry::builtin();
    registry.add(Box::new(HandGraphLevels));
    registry
}

/// Plans and runs the recipe with the built-in stages plus `hand_graph_levels`.
pub(crate) fn run(variant: &str) -> Result<Execution, RunError> {
    execute_recipe(&recipe(variant), &registry(), 1)
}

/// The metric `name` of `playability` in a finished run.
fn metric(done: &Execution, name: &str) -> Option<f64> {
    done.stage_metrics
        .iter()
        .find(|(id, _)| id == "playability")
        .and_then(|(_, m)| m.0.get(name).copied())
}

/// The message of the failed finding of `stage` in `result`.
fn failed_finding(result: Result<Execution, RunError>, stage: &str) -> String {
    match result {
        Err(RunError::FindingFailed { stage: s, message }) if s == stage => message,
        other => panic!(
            "expected a failed finding of {stage}, got {:?}",
            other.map(|_| ())
        ),
    }
}

/// Every room of the run's graph is reached and every drop is safe; the analysis has no
/// finding.
fn assert_playable(done: &Execution) -> &Analysis {
    let g = done.world.value::<RoomGraph>("room_graph").unwrap();
    assert!(fixed_point(g, true).rooms.iter().all(|&r| r), "every room");
    assert_eq!(unsafe_drops(g), Vec::<usize>::new(), "every drop safe");
    let a = done.world.value::<Analysis>("analysis").unwrap();
    assert_eq!(a.findings, []);
    a
}

// AC: CE-79.2
#[test]
fn hand_graph_levels_passes() {
    let done = run("passes").unwrap();
    let a = assert_playable(&done);
    // Up the stair for the key, down the ladder, through the lock into the goal.
    assert_eq!(a.route, [0, 1, 7, 9, 3, 4, 6]);
    assert!(
        a.critical_path_m > 12.0,
        "two storeys climbed: {}",
        a.critical_path_m
    );
    for (name, want) in [
        ("levels_used", 2.0),
        ("links", 3.0),
        ("stairs", 1.0),
        ("ladders", 1.0),
        ("lifts", 1.0),
        ("level_drops", 1.0),
        // The one loop S0-A0-A1-C1-C0-M0-D0-D1-B1-B0 needs both levels.
        ("cross_level_cycles", 1.0),
        ("rooms", 11.0),
    ] {
        assert_eq!(metric(&done, name), Some(want), "{name}");
    }
    let g = done.world.value::<RoomGraph>("room_graph").unwrap();
    assert!(g.rooms[6].locked, "the goal lies behind lock 1");
    assert!(g.rooms[9].keys.contains(&KEY), "the key lies upstairs");
}

// AC: CE-79.2
#[test]
fn hand_graph_levels_key_behind_own_lock() {
    let message = failed_finding(run("key_behind_lock"), "playability");
    assert!(message.starts_with("unreachable_room"), "{message}");
    assert!(message.contains("room-7"), "the goal: {message}");
    assert!(message.contains("key-1"), "{message}");
}

// AC: CE-79.2
#[test]
fn hand_graph_levels_upward_drop() {
    match run("upward_drop") {
        Err(RunError::StageFailed { stage, source }) => {
            assert_eq!(stage, "hand_graph_levels", "refused before space");
            let message = source.to_string();
            assert!(message.contains("upward_drop: "), "{message}");
        }
        other => panic!("expected a refused graph, got {:?}", other.map(|_| ())),
    }
}

// AC: CE-79.2
#[test]
fn hand_graph_levels_unsafe_drop() {
    let message = failed_finding(run("unsafe_drop"), "playability");
    assert!(message.starts_with("unsafe_drop"), "{message}");
    assert!(message.contains("room-11 into room-6"), "{message}");
}

// AC: CE-79.2
#[test]
fn level_reached_only_by_drop() {
    let done = run("drop_only").unwrap();
    let a = assert_playable(&done);
    assert_eq!(a.route, [3, 5, 0, 1, 2]);
    assert_eq!(metric(&done, "levels_used"), Some(2.0));
    assert_eq!(metric(&done, "level_drops"), Some(1.0));
    assert_eq!(metric(&done, "links"), Some(0.0));
    // A lock below whose key lies upstairs, in neither the start nor the drop room: a party
    // that falls without it is stranded.
    let message = failed_finding(run("drop_only_locked"), "playability");
    assert!(message.starts_with("unsafe_drop"), "{message}");
}

/// A finished run of the hand-made recipe through the public run path (`run_inner`): the folder
/// of its outputs and the manifest. The recipe is written to a folder of its own for the catalog.
pub(crate) fn run_outputs(
    variant: &str,
) -> Result<(tempfile::TempDir, crate::RunManifest), Box<dyn std::error::Error>> {
    let recipes = tempfile::tempdir()?;
    std::fs::write(recipes.path().join("hand-levels.toml"), recipe(variant))?;
    let out = tempfile::tempdir()?;
    let request = crate::RunRequest {
        recipe: "hand-levels".to_owned(),
        seed: 1,
        inputs: serde_json::Map::new(),
        from: None,
        notes: Vec::new(),
        options: crate::RunOptions::default(),
    };
    let (manifest, _) = crate::api::run_inner(
        &registry(),
        &request,
        &[recipes.path().to_path_buf()],
        out.path(),
        &mut |_: &crate::Progress| {},
        &crate::CancelToken::new(),
    )?;
    Ok((out, manifest))
}
