# P30 · Levels in the generator — phase spec

Status: approved (#80) · built in #107 · as built (§12, this erratum, 1 Dec 2026) · repo of the build:
`theos-editor`
Source: `docs/specs/00-umbrella.md` §3 P30, decision 0003 §7, decision 0004 (decision 6), the
P08 spec (Stage contract, runner, determinism, golden hashes) and the P34 spec (interiors, the
room graph, the solver), whose interfaces this phase extends. Scope and acceptance criteria come
from the umbrella; this spec decides how.

## 1. Goal

After P30, `theos-maps` generates **indoor floors with storeys on top of each other**: interiors
whose rooms lie on two or more stacked levels, joined by stairs, ladders, lifts and drops, and
proven playable across levels.

To get there, P30 makes levels a property of the generator's core, not of one kind:

- the **world** stores layers under a level and a name, as the package format already does
  (`docs/map-package.md` §4.3, `theos_map_format::LayerKey`);
- the **`Stage` contract** lets a layer be declared once per map or once per level, and lets a
  stage run once or once per level;
- the **runner** runs per-level stages once for each level, with their own random streams, and
  hashes, packages and reports per level.

A map without levels behaves as today, to the byte (§5.12). The Atlas half of stacked levels is
P45 (CE-79.3).

## 2. Acceptance criteria (verbatim from the umbrella)

**CE-79 Indoor floors**
- CE-79.1 An indoor-floor recipe builds an interior with at least two stacked levels: the frame
  lists the levels, every layer and feature carries its level, and stairs, ladders, lifts and drops
  connect levels.
- CE-79.2 The playability analysis covers paths across levels: every room is reachable from the
  start, lock and key are solvable, and drops go one way only.
- CE-79.4 The golden hashes of CE-77.1 cover an indoor floor with levels.

CE-79.3 (the Atlas's level switcher) is P45's.

## 3. Scope

**In P30:**

- Levels in the core: the world, the `Stage` contract, the stage context, the plan, the runner,
  the memory estimate, the golden record, the package writer, features and renders (§5.2–§5.6).
- Levels in the interior kind: the stacked lattice, a level coordinate in `room_graph`, links
  between levels, level-aware mission rules and four new rules, per-level space and cover, and
  the analysis across levels (§5.7–§5.11).
- A built-in indoor-floor recipe and a test fixture (§5.13).
- Golden runs, the generator version and format 1.2 additions (§5.14, §5.16).

**Not in P30:**

| Item | Where |
|---|---|
| The Atlas's level switcher and pins on their level | P45 (CE-79.3), P22 |
| Per-level grids (a level with its own frame or cell size), slabs, undersides, stored volumes | Later capabilities named in `requires` (decision 0004, decision 4) |
| Levels in terrain and settlement maps (bridges over roads, cellars under houses) | Not now; the core allows it, no stage uses it (§9, ruling 1) |
| Locked stairs and lifts (a key that opens a link) | Not now; locks stay on doors (§9, ruling 5) |
| Places (`chime`, `gate-up`, `gate-down`) inside interiors | Research track (as P34 §3) |
| A level's child map (one storey as its own map) | Not now |

## 4. Decisions

### 4.1 Decided by Jann (29 Nov 2026)

| Topic | Jann's choice | Where it lands |
|---|---|---|
| Levels in the core | "Level keys + per-level runs": world keys are `(level, name)`; a `LayerSpec` has a scope (map or level); a stage runs once or once per level; the runner binds a per-level run to its level and its own stream | §5.2–§5.5 |
| The method across levels | "One graph, stacked lattice": P34's lattice gets a level coordinate; one mission graph spans every level; new link rules join vertically aligned cells; P34's solver runs unchanged on the whole graph | §5.7–§5.11 |

The other options Jann had: for the core, a stacked layer kind (`Layer::Stack`, one grid per
level, indexed by each stage) or a world per level with a join stage; for the method, a graph of
storeys (one P34 mission per level, joined by a coarse level graph).

### 4.2 What exists, and what P30 builds on

Read for this spec, on `main` at c5b9961, and checked again on `main` at cc8ca41 after P29's
merge (#79):

- `theos-map-format` already carries levels (format 1.0): `Frame::levels: Option<Vec<Level>>`
  (`id`, `elevation_m`, `name`), `LayerEntry::level`, `LayerKey { level, name }` ordered by level
  then name, layer files under `layers/<level id>/`, and the read checks `LevelMissing`,
  `LevelUnknown` and `LevelUnexpected`. P30 changes nothing in it but the version (§5.16).
- `theos-maps` has no level anywhere: `World` is a `BTreeMap<String, Layer>`; `LayerSpec` is
  `{ name, kind, optional }`; the runner runs each planned stage once; the package writes every
  entry with `level: None`; `rooms::Cell` is `{ row, col }` and P34 says it becomes
  `(level, row, col)` here (P34 §5.4, §6).
- P29's build (#79, merged) changes nothing of the world, the `Stage` contract or the runner. It adds the
  `world_value!` macro, the settlement package table and settlement features (§5.17).

## 5. Design

### 5.1 Parts, and the tool or crate each one uses

| Part | Tool or crate | Why |
|---|---|---|
| Level ids, elevations, layer keys | `theos_map_format::{Level, LayerKey}`, `check_name` | They exist and are the package's own types; the world uses the same key as the package |
| Recipe `[[levels]]` | `toml` + `serde`, P08's recipe loader | P08 §5.5 |
| Layer store | `BTreeMap<LayerKey, Layer>` | Ordered, so hashing and packaging iterate deterministically (G20) |
| Random streams per level | P08's `rng` (`StageRng::for_key`) with a level suffix | G20; adding a level shifts no other level's stream |
| Stacked lattice, links, the level-aware graph | own code in `rooms/` | P34's types; no crate fits (P34 §5.1) |
| Link patches on the raster | own code on P08's `Grid` | Integer rectangles |
| Connectivity across levels | P08's `kernels::labels` per level, then a union-find over (level, component) | Labels exist; the union-find is 30 lines over a `Vec` |
| Distances | P08's `kernels::paths` per level | As P34 §5.9 |
| Features, package, renders | P08's and P34's modules | Extended, not replaced |
| Errors, logging | `thiserror`, `tracing` | G16 |

### 5.2 The contract change, named exactly

This is the whole change to the core's public and crate-wide interfaces. Everything else in P30
lives inside the interior kind.

**`world`:**

1. `World` stores `BTreeMap<theos_map_format::LayerKey, Layer>` (today `BTreeMap<String, Layer>`).
   A key with `level: None` is a **map layer**; a key with a level id is a **level layer**.
2. `World::with_levels(frame: MapFrame, levels: Vec<Level>) -> World`; `World::new(frame)` stays
   and means no levels. `World::levels() -> &[Level]`, empty for a map without levels.
3. `World::at(level: Option<&str>) -> LevelView<'_>`: a read-only view with the readers that
   `World` has today (`get`, `f64`, `u8`, `mask`, `u32`, `value::<T>`), addressing
   `(level, name)`. `World`'s own readers stay and mean `at(None)`.
4. `World::insert_at(level: Option<&str>, name, layer)` and `World::remove_at(level, name)`;
   `insert`/`remove` stay and mean level `None`. `insert_at` with a level the world does not list
   fails with the new `WorldError::UnknownLevel { level }`; the shape check is unchanged.
5. `World::keys() -> impl Iterator<Item = &LayerKey>` in key order. `names()` stays and yields the
   map layers' names.
6. `MapFrame` does not change. It stays `Copy` and holds no levels, so P31's frame work
   (outline, hole, edges, `void`) and P30 touch different types.

**`stage`:**

7. `LayerSpec` gains `scope: Scope`, with `pub enum Scope { Map, Level }`; the constructors give
   `Scope::Map`, and `const fn per_level(self) -> Self` sets `Scope::Level`. A level-scoped spec
   names a layer that exists once per level.
8. `Stage` gains `fn levels(&self) -> LevelRuns`, with `pub enum LevelRuns { Once, EachLevel }`.
   `TypedStage` gains `const LEVELS: LevelRuns = LevelRuns::Once;`, given to `Stage` by the
   blanket impl as `RUNS` is. Every existing stage keeps the default.
9. **Resolution of a declared layer** in `StageContext`:

   | Spec scope | Map without levels | `EachLevel` run on level L | `Once` run on a map with levels |
   |---|---|---|---|
   | `Map` | `(None, name)` | `(None, name)` | `(None, name)` |
   | `Level` | `(None, name)` | `(L, name)` | no implicit level: the plain accessor fails with `StageError::NoLevel { stage, layer }` |

   On a map without levels, a level layer is the one implicit level, which the format writes
   without `level` (§4.3). So nothing changes for terrain, settlements and one-level interiors.
10. `StageContext` gains `level() -> Option<&str>` (the level of an `EachLevel` run; `None`
    otherwise) and `levels() -> &[Level]`.
11. Every reader, optional reader, take and write of `StageContext` gains an `_at` form whose
    first argument is `level: Option<&str>` (`mask_at`, `value_opt_at::<T>`, `take_f64_at`,
    `write_at`, …). It is allowed for level-scoped specs in both run modes; for a map-scoped spec
    it accepts only `None`. A level the world does not list fails with
    `StageError::UnknownLevel { stage, level }`. Declaration, kind and missing-layer errors are
    as today.
12. `StageContext::finish` checks required level-scoped writes on the run's level for an
    `EachLevel` run and on **every** level for a `Once` run on a map with levels.
13. Metrics: `metric_names` stays `Vec<&'static str>`. The runner records the metrics of an
    `EachLevel` run on level L under `stages.<label>.<L>.<metric>`; a `Once` run and every run
    on a map without levels record `stages.<label>.<metric>` as today. The plan expands the known
    summary paths per level, so `[constraints]` can name `stages.space.upper.rooms`.

**`recipe`:**

14. A recipe may hold a top-level `[[levels]]` array of `{ id, elevation_m, name? }`, bottom to
    top. The loader refuses it for a kind whose table does not allow levels (item 19), fewer than
    two entries, an id that fails `theos_map_format`'s name check, a repeated id, an elevation that
    is not finite or not on the 1/16 m lattice, and elevations that do not strictly rise.
15. `Plan` gains `levels: Vec<Level>`, empty for a map without levels.
16. The order check (P08 §5.5 check 4) keeps, per layer name, its kind **and** its scope; a read
    whose scope differs from the earlier write's fails like a kind mismatch. An `EachLevel` stage
    that declares a map-scoped write is refused (it would write the layer once per level).
17. The context key of an `EachLevel` run on level L is `<key>@<L>` (for example `space#0@upper`);
    `sub_rng` builds on it. On a map without levels the key is `<key>` as today.

**`runner`:**

18. The runner builds `World::with_levels(plan.frame, plan.levels)`. A planned `EachLevel` stage
    runs once per level, bottom to top: one context, one `catch_unwind`, one `checks` and one
    `metrics` per level, its progress events and findings named `<id>@<L>`. The memory estimate
    counts a level-scoped spec once per level. The golden record keeps one `GoldenStage` per
    planned stage; a level layer's hash is keyed `<L>/<name>` (the package's file path), a map
    layer's `name` as today. Seeding (`own_seeds`, `parent.*`) writes map layers only.

**`kind`, `package`, `features`, `render`:**

19. `KindTable` gains `levels: bool`: whether the kind accepts `[[levels]]`. Only `interior` says
    yes in P30.
20. On a map with levels the package writes `frame.levels` from the plan and every package layer
    once per level, with `level` set and the file under `layers/<L>/`; every package layer of a
    kind with levels is level-scoped. Every feature carries `properties.level`. A render the kind
    marks per-level (`base`, `blueprint` for interiors) is written once per level as
    `<render>-<L>` (`docs/map-package.md` §8); other renders once.

The P08 and P34 specs describe the contract before P30; this section supersedes them where they
differ. `docs/architecture.md` §11 needs no change: a stage still declares its reads and writes.

### 5.3 Why this keeps one-level maps byte-identical

- Map-scoped specs and level-scoped specs both resolve to `(None, name)` without levels (item 9).
- Context keys gain `@<L>` only with levels (item 17), so every stream is the one it was.
- Golden keys and summary paths gain a level only with levels (items 13, 18).
- `room_graph` writes a cell's level only when it is not 0 (§5.7), so its canonical JSON for a
  one-level interior is today's.

The build proves it (§5.15): the golden runs of every earlier version give the same hashes under
P30's version, apart from the version field itself.

### 5.4 Modules

```text
crates/theos-maps/src/
  world/levels.rs          LevelView, level checks (items 2–5)
  stage/scope.rs           Scope, LevelRuns (items 7, 8)
  stage/context/levels.rs  resolution and the _at accessors (items 9–12)
  recipe/levels.rs         [[levels]] parsing and checks (item 14)
  runner/levels.rs         the per-level loop (item 18)
  rooms/link.rs            Link, LinkKind, vertical neighbours (§5.7)
  stages/interior/rules/   stair.rs, lift.rs, drop_shaft.rs, level_cycle.rs (§5.8)
  stages/interior/links.rs link patches on the raster (§5.9)
  features/interior.rs     link features, per-level routes (§5.11)
recipes/                   stacked-works.toml, fixture-levels.toml (tests only)
```

Each new file has one job; the existing modules gain the calls into them.

### 5.5 The interior stages with levels

| Stage | Runs | Reads | Writes |
|---|---|---|---|
| `envelope` | `Once` | — | `envelope` (mask, level), `lattice` (value, map) |
| `mission` | `Once` | `lattice` | `room_graph` (map) |
| `space` | `EachLevel` | `room_graph`, `lattice`, `envelope` (level) | `rooms`, `walkable`, `walls`, `corridors`, `links` (level), `doors` (value, level) |
| `cover` | `EachLevel` | `walkable`, `rooms`, `doors`, `links` (level) | `cover` (level) |
| `playability` | `Once` | `room_graph`; per level `rooms`, `walkable`, `cover`, `doors`, `links` | `analysis` (map) |

- `envelope` stays `Once` because every level shares one lattice and one set of wall offsets
  (§5.7): walls stack, so a stair's block is the same block on both levels. It writes one
  envelope per level: a recipe may give a level its own outline (`[stage.level.<L>]
  outline = …`), so an upper storey can be smaller; the default is the lowest level's.
- `space` and `cover` become `EachLevel`; their per-level work is P34's, plus link patches.
- On an interior without levels every stage runs as in P34 (§5.3).

### 5.6 Levels in the recipe

```toml
kind = "interior"
size_km = [0.16, 0.16]

[[levels]]
id = "lower"
elevation_m = -6.0

[[levels]]
id = "ground"
elevation_m = 0.0

[[levels]]
id = "upper"
elevation_m = 6.0
```

Level ids are the recipe's, not canon. Elevations are the walking surface above the base level
(`docs/map-package.md` §4.3); the base level stays 0 m.

### 5.7 The stacked lattice and the room graph

- **`Lattice`** keeps one pitch, one size, one origin and one set of wall offsets for every level.
  `enabled` becomes one vector per level (`enabled[level][row · cols + col]`), each from its
  level's envelope.
- **`Cell`** becomes `{ level: u8, row: u16, col: u16 }`. `level` is the index into
  `frame.levels`, bottom 0. Its JSON omits `level` when it is 0, so one-level graphs keep their
  bytes (§5.3). Cells sort by (level, row, col).
- **Neighbours.** Two cells are *flat neighbours* when they share a level and are orthogonally
  adjacent (P34's `touches`). They are *vertical neighbours* when they share (row, col) and their
  levels differ by one.
- **`Passage`** gains `Link(LinkKind)` with `pub enum LinkKind { Stair, Ladder, Lift }`. A
  cross-level drop stays `Drop { from }`.
- **`RoomGraph::validate`** gains:
  - a room's cells lie on one level (a hall does not span storeys);
  - an `Open`, `Locked` or same-level `Drop` connection joins flat neighbours;
  - a `Link` joins vertical neighbours and never flat ones;
  - a cross-level `Drop` joins vertical neighbours and its `from` is the upper room: drops only
    fall;
  - two connections never join the same pair of rooms.
- **Keys** stay global: a key found upstairs opens a lock downstairs. Locks stay on doors (§9,
  ruling 5).
- **`mark_locked`** floods through links both ways and through drops downward, as through open
  doors.

### 5.8 Mission rules across levels

The `Rule` trait does not change. `MissionState` exposes flat and vertical neighbours, and every
rule's matches stay in a total order (now by (level, row, col), then room id).

- **The existing eight rules** gain an optional `level` parameter (a level id or a list) that
  restricts their matches to rooms and free cells on those levels; without it they match on every
  level. `main_cycle` takes `level` as the level of its start and goal (default: the lowest);
  the start's rim side is on that level.
- **The new rules** (one module each, one registry line each):

| Rule | What it does | Solvable by construction because |
|---|---|---|
| `stair` | From a room on level i whose cell has a free vertical neighbour on level i ± 1 (parameter `direction`: `up`, `down`, `any`), creates a room there (from the program, role `path`) joined by `Link(Stair)`; `kind = "ladder"` makes `Link(Ladder)`. Footprint rule: the stair's block must be free on both levels | A link is two-way and open: the new room is reachable from every room that reaches the old one |
| `lift` | Picks a free lattice column (row, col) free on `span` consecutive levels next to existing rooms; places one `lift`-type room per level and joins consecutive ones by `Link(Lift)`; each lift room gets an open door to an existing flat neighbour where one exists | As `stair`, for each pair |
| `drop_shaft` | Adds a `Drop { from }` from a room on level i + 1 to the room on its vertical neighbour on level i, between rooms already in the graph, when the lower room's shortest route to the upper one is at least `min_route` rooms. The drop is "later to earlier" by §5.10's order, as P34's `shortcut` | A drop toward ground already walked; the drop check (§5.10 item 4) confirms the goal stays reachable |
| `level_cycle` | Inserts a cycle across two levels: from an open connection u–v on level i, a `stair` up from u, an arc of `min_arc` new rooms on level i + 1, and a `stair` or (with `back = "drop"`) a drop down into v | Both ends join rooms that were already joined; adding routes never removes one. With `back = "drop"`, the arc is entered by the stair and left by the drop, toward ground already walked |

- **Every level holds rooms**: a recipe with levels asks for `stages.space.<L>.rooms` in a range
  for each level, so a level that the rules did not reach fails its constraint (§5.13).
- **The guard** of P34 (§5.6) runs the same solver over the whole graph after each application.

### 5.9 Space and links on the raster

`space` (per level) builds rooms, walls and doors as in P34 for the rooms of its level, and then
the **link patches** of every link that touches its level:

- a link between vertical neighbours occupies a patch of raster cells inside their common block,
  at the **same raster position on both levels**: `stair` 2 × `stair_m`, `ladder` 1 × 1,
  `lift` a square of `lift_m`, a drop's shaft a square of `shaft_m`. The position is the block's
  free spot nearest its centre that keeps the door stubs carved (P34 §5.7), drawn from
  `sub_rng("links")` among ties, links in their `(a, b)` order;
- the patch is carved walkable on both levels and joined to the room centre by a straight
  integer line, as door stubs are;
- the per-level layer **`links`** (u8 classes: 0 none, 1 stair, 2 ladder, 3 lift, 4 drop shaft,
  5 drop landing) marks the patches; on the lower level a drop's patch is a landing;
- the parameters `stair_m`, `lift_m` and `shaft_m` are whole raster cells, checked by
  `check_frame` against the pitch, so a patch always fits its block with the stubs.

`space`'s checks gain: every link that touches the level has its patch, inside its room.

`cover` treats link patches as door cells (no pillar on or next to them).

### 5.10 The playability analysis across levels

`playability` runs once over the whole graph and every level's rasters. P34's checks become:

1. **Every room carved** on its own level's `rooms` layer.
2. **Reachable on the raster, across levels:** per level, `walkable` minus `cover` is labelled
   (`labels`, 4-connected); the (level, component) pairs are joined by every link and drop whose
   patch lies in them (union-find); the result is one set, and every room's cells lie in one
   component.
3. **Lock and key solvable (graph):** P34's fixed point, unchanged, over the whole graph: links
   pass both ways, drops only from `from`. Every room and the goal are reached.
4. **Drops leave no dead end:** P34's check, unchanged, for same-level and cross-level drops alike.
5. **Doors agree with the graph:** as P34, per level.
6. **Links agree with the graph** (new): every link and cross-level drop has its patch at the
   same raster cells on both levels, in its two rooms; no patch exists without a connection.
7. **Drops go one way only** (new, CE-79.2): no flood of check 3 or 4 ever crosses a drop
   against its direction, and every cross-level drop falls (its `from` is the upper room). The
   first is asserted by the solver's tests on graphs where an upward pass would change the
   result; the second is `validate`'s rule, re-checked here.

New finding codes: `link_mismatch` (check 6) and `upward_drop` (check 7), beside P34's.

**The critical route** keeps P34's Dijkstra over (room, keys). The length of a link is the raster
path from each room's centre to the patch on its level plus the elevation difference between the
levels; a drop's vertical part counts 0 m. The route is written as one `route` feature per level
it crosses (§5.11).

**Metrics** (static names, `stages.playability.<metric>`): P34's, plus `levels_used` (levels
holding rooms), `links`, `stairs`, `ladders`, `lifts`, `level_drops`, and
`cross_level_cycles` (the graph's cycles minus the sum of each level's own cycles). Per level,
`space` reports `rooms` and `footprint_used_pct` under `stages.space.<L>.<metric>` (§5.2
item 13).

### 5.11 Features and package layers with levels

- **Package layers** of an interior with levels: P34's `walkable`, `rooms`, `corridors`, `cover`,
  `walls`, plus `links` (1.2), each once per level under `layers/<L>/`.
- **Every feature** carries `properties.level`. A room, a door and a connection between rooms of
  one level carry that level.
- **Link features** (`docs/map-package.md` §5, kind `link`): one per `Link` connection and per
  cross-level drop, type `stair`, `ladder`, `lift` or `drop`; Point geometry at the patch's
  centre, with the third coordinate the `from_level`'s elevation; properties `from_level`,
  `to_level` (for a two-way link the lower level first; for a drop the upper), `level` =
  `from_level`, and (1.2) `rooms` (the two room ids, `from_level`'s first) and `connection` (the
  connection feature's id). Ids are `link-<n>` per the interior's id scheme (P34 §5.10).
- **Connection features** for links: type `open` (stair, ladder, lift) or `oneway` (drop),
  `level` of the `from` room, and (1.2) `link` (the link feature's id) in place of `door`.
- **The critical route** is one `route` feature of type `critical` per stretch on one level, in
  walking order, each with its `level`, its third coordinates at that level's elevation, and (1.2)
  `part` (1, 2, …); `rooms` and `length_m` per stretch. A one-level interior writes one route
  without `part`, as P34.
- **Renders:** `base-<L>` and `blueprint-<L>` per level (links drawn with their symbol and the
  level they lead to); one `graph` with the levels side by side, bottom to top from left to
  right, links drawn between the columns.

### 5.12 Determinism (G20)

P08 §5.7 and P34 §5.14 apply.

- Levels run bottom to top; every level-dependent collection is ordered by level index.
- Streams per level come from the context key `<key>@<L>` (§5.2 item 17); the stage stream of a
  `Once` stage (mission) does not depend on the number of levels except through the draws its
  rules make.
- Elevations are on the 1/16 m lattice (item 14), so link lengths are exact in f64.

### 5.13 Recipes

| Recipe | Levels | Frame | Program | Rules | Use |
|---|---|---|---|---|---|
| `stacked-works` | `lower` (−6 m), `ground` (0 m), `upper` (6 m) | about 160² at 1 m | about 90 rooms: machine halls, galleries, stores, a stair core, 2–3 exits on `ground` | `main_cycle` on `ground` (`lock_key`), `stair` ×≥2, `ladder` ×≥1, `lift` ×1 over three levels, `level_cycle`, `drop_shaft`, `insert_cycle`, `extend_arc`, `merge_hall`, `locked_leaf`, `leaf` | The built-in indoor floor (CE-79.1, CE-79.4) |
| `fixture-levels` | `ground`, `upper` | 60² | about 12 rooms | `main_cycle`, `stair`, `drop_shaft`, `leaf` | Tests only, not in `describe` |

- **Constraints** of `stacked-works`: P34's (room count, `stages.mission.short = [0, 0]`,
  `critical_path_m`, `dead_end_pct`, `cycles`), plus `stages.space.<L>.rooms` per level,
  `stages.playability.levels_used = [3, 3]`, `stairs`, `ladders`, `lifts` and `level_drops` at
  least 1 each, and `cross_level_cycles` at least 1.
- **Tuning target:** every constraint passes on seeds 1–8 (as P34's ruling 10).
- **In-world texts:** none; room types and level ids are recipe ids, not canon.

### 5.14 Golden hashes and the generator version

- **Golden run added:** `stacked-works` seed 1; every stage's layers (level layers keyed
  `<L>/<name>`), `features` and the package bytes are hashed.
- **The version:** the next minor after `main`'s when P30's build merges: 1.3.0 after P29's
  1.2.0, or the next free one if another map phase merges first. The old golden files stay as
  they are (CE-77.2).
- **Platforms:** the build PR gets the labels `windows` and `macos` (CE-77.1), as P08's and
  P34's did.

### 5.15 How each AC is proven

| AC | Test |
|---|---|
| CE-79.1 | For seeds 1–8 of `stacked-works`: the package's `frame.levels` lists `lower`, `ground`, `upper` with their elevations; every layer entry has a listed `level` and its file under `layers/<level>/`; every feature has `properties.level`; there is a `link` feature of each type `stair`, `ladder`, `lift` and `drop`, each with `from_level` and `to_level` listed and one level apart; `base-lower`, `base-ground` and `base-upper` exist at the frame's size. `theos_map_format`'s reader accepts every package |
| CE-79.2 | Seeds 1–8 of `stacked-works` and `fixture-levels` pass `playability` with every room reached and every drop safe. A test stage `hand_graph_levels` (as P34's `hand_graph`) writes a two-level graph with a key upstairs that opens a door downstairs, a stair, a ladder, a lift and a drop: it passes. Three variants fail with their codes: the key behind its own lock across levels (`unreachable_room`, naming the room and `key-1`); a drop whose `from` is the lower room (`upward_drop`, refused by `validate` before `space`); a drop into a level part from which the goal cannot be reached (`unsafe_drop`). A solver test shows that the goal is unreachable when the only way back up is a drop, so drops are never passed upward |
| CE-79.4 | The golden test covers `stacked-works` seed 1 under P30's version: on Linux in the PR; on Windows and macOS through the labels |

Further tests (no AC of their own):

- the core: `World::insert_at` refusing an unknown level; `LevelView` reading the right key;
  each cell of §5.2 item 9's table; `NoLevel` and `UnknownLevel`; `finish` on a `Once` stage that
  wrote one level of two; the order check refusing a scope mismatch and a map write from an
  `EachLevel` stage; `[[levels]]` refused for terrain, for one level, for repeated ids and for
  falling elevations; the memory estimate per level; the context key `<key>@<L>`;
- **one-level maps unchanged:** every golden run recorded under an earlier version yields the same
  layer, feature and package hashes under P30's version (the build compares the files when it
  records P30's version, and a test runs `fixture-interior` and `fixture-small` and compares with
  the earlier version's hashes);
- each new rule on a small two-level lattice (matches in order, result, solvability), and the
  `level` parameter of an existing rule;
- `validate` refusing a hall on two levels and a link between flat neighbours;
- link patches at the same raster cells on both levels, and `link_mismatch` on a broken one.

### 5.16 Document changes in this PR

- **`docs/map-package.md`**, format 1.2 (P29 and P34 hold 1.1), each addition marked "(1.2)":
  - §3: `format_version` row: `"1.2"`;
  - §4.4: the interior layer `links` (u8 classes, per level);
  - §5: `link` gains `rooms` and `connection`, and `level` = `from_level`; `connection` gains
    `link`; `route` gains `part`, with one route per level on a map with levels;
  - the title and the introduction: 1.2 holds the stacked-level interior additions and defines
    no capability.
  A map phase whose spec merges after this one takes 1.3 for its own additions.
- **`docs/status.md`:** P30 → `spec-pr`.

## 6. Interfaces other phases use

| Interface | Used by |
|---|---|
| `World::with_levels`, `World::at`, `insert_at`, `keys` | P45 (reads per-level packages through the format, not the world), any later kind with levels |
| `Scope`, `LevelRuns`, `LayerSpec::per_level`, the `_at` accessors | Every later stage that works per level (research track: caverns P40, ring layouts) |
| `[[levels]]` and `Plan::levels` | P32's recipe families (a level list may become an input there) |
| `rooms::{Cell { level, .. }, LinkKind, Passage::Link}`, the vertical neighbour rules | Research track (P37 ruin pass, P40 caverns), P23's blockout (stacked floors) |
| Link features, per-level routes and `base-<L>` | P45 (CE-79.3), P22 (pins with `level`), P25, P16, P23 |

## 7. Coordination with P29 and P31, and when the build starts

- **P29** (#79, merged 29 Nov 2026) changes none of §5.2's types; its golden version is 1.2.0.
  P30's build branches from a `main` that holds it.
- **P31** (floor frame and places, spec in progress in a parallel session) adds a round outline, a
  hole, `frame.edges` and a `void` mask named in `requires`. That is frame and terrain work; P30
  leaves `MapFrame` alone (§5.2 item 6) for that reason. If P31's design changes `World`,
  `LayerSpec`, `Stage`, `StageContext`, `Plan` or the runner, P30's build adopts it: the build
  starts only once P31's build PR has merged, or once P31's spec is merged and names its changes to
  those types exactly. Until then the plan may be written, but no build task starts.
- **Versions:** the generator version (§5.14) and the format version (§5.16) are whichever minor
  is next when each merges; a phase that merges after P30 takes the following one.

## 8. Risks

| Risk | Mitigation |
|---|---|
| The core change breaks one-level maps subtly (a stream key, a hash key, a summary path) | §5.3's rules; the build compares every earlier golden run under the new version (§5.15) |
| Adding `scope` touches every stage's declarations | The constructors default to `Scope::Map` and `LEVELS` defaults to `Once`, so existing stages change no line |
| Upper levels stay empty or tiny | Per-level room constraints in every recipe with levels; `stair` and `level_cycle` counts in the recipe |
| Stair patches collide with door stubs in small blocks | `check_frame` sizes patches against the pitch; the patch position keeps stubs carved; Review Focus 3 |
| The (room, keys) search grows with levels | Rooms grow, keys do not (at most 16, P34 §5.4); P34's probe ran 150 rooms in under 20 ms |
| P31 changes the same core types | §7: the build waits for P31's types to be fixed |
| Memory with many levels | The estimate counts level layers per level; the budget refuses before the run (format §4.3) |

## 9. Rulings (Claude's calls)

1. Ruling: levels are a core feature, but only the interior kind accepts `[[levels]]` in P30 —
   the ACs ask for indoor floors only; the core costs the same either way — cost if wrong: one
   `levels: true` per kind later.
2. Ruling: every level shares one lattice and one set of wall offsets, with its own envelope —
   walls that stack are what real storeys do, and links need the same block on both levels —
   cost if wrong: per-level offsets later, with links restricted to blocks that still coincide.
3. Ruling: a hall never spans storeys (`validate`) — an atrium is two rooms joined by a link or a
   gallery — cost if wrong: a multi-level room type later.
4. Ruling: cross-level drops only fall (the upper room is `from`) — a party cannot drop upward;
   same-level drops keep P34's rule — cost if wrong: none for the ACs.
5. Ruling: locks stay on doors; links are never locked — keys are global, so a lock on the door
   into a stair room locks the stair — cost if wrong: a `Link` with a key later.
6. Ruling: a link's length is the raster path to its patch on each level plus the elevation
   difference; a drop's vertical part is 0 m — simple and exact on the 1/16 m lattice — cost if
   wrong: a recipe's `critical_path_m` retuned.
7. Ruling: the critical route is written as one feature per level stretch with `part` — the
   format requires one `level` per feature, and P45 shows one level at a time — cost if wrong: a
   reader that joins the parts.
8. Ruling: a cell's `level` is omitted from `room_graph`'s JSON when it is 0 — one-level interiors
   keep their bytes and goldens (§5.3) — cost if wrong: none; the JSON is internal.
9. Ruling: `EachLevel` metrics are namespaced by the runner (`stages.<id>.<L>.<metric>`), so
   `metric_names` keeps `&'static str` — a change to `String` names would touch every stage —
   cost if wrong: a later stage that needs computed names changes the contract then.
10. Ruling: `envelope` and `mission` run `Once`, `space` and `cover` `EachLevel` — the mission is
    one graph (Jann's choice), the raster work is per level — cost if wrong: none; the run mode is
    one constant per stage.

## 10. Review Focus — inputs most likely to break it

1. **Core:**
   - a `Once` stage reading a level layer through the plain accessor on a map with levels;
   - an `EachLevel` stage on a map without levels (runs once, no `@` in its key);
   - a recipe with `[[levels]]` on a terrain kind; with one level; with equal elevations;
   - a level id that is also a layer name; a level id with a slash;
   - an optional level-scoped write left out on one level only;
   - a golden file of an earlier version compared under the new version.
2. **Rules:**
   - `stair` when the vertical neighbour is disabled by a smaller upper envelope;
   - `lift` over three levels where the middle level's cell is taken;
   - `drop_shaft` into the start's level region behind a lock;
   - `level_cycle` with `back = "drop"` on the main cycle's locked connection;
   - `main_cycle` on a level other than the lowest.
3. **Space:**
   - a stair patch in a round room whose shape leaves no free spot;
   - a ladder and a drop shaft in the same block;
   - a link patch next to a door stub on the shortest shared segment.
4. **Analysis:**
   - a key upstairs that opens the only door downstairs to the stair;
   - a drop onto a level part whose only way back up is a drop;
   - two drops in a row across three levels;
   - a lift whose middle room is locked;
   - a level reached only by a drop (playable, but the drop check must hold);
   - 16 keys over three levels.
5. **Package and features:**
   - a feature without `level`; a link whose `level` is not its `from_level`;
   - a route of one level on a map with levels (one part, `part` = 1);
   - `base-<L>` names for every level, and no plain `base`.
6. **Determinism:**
   - adding a fourth level to a recipe: the lower three levels' `space` streams do not change
     (their keys do not), though the mission may;
   - ties among link patch positions.

## 11. Left to the builder

- Parameter values of `stacked-works` and `fixture-levels` (sizes, counts, patch sizes, constraint
  ranges) after tuning within §5.13, with the `blueprint-<L>` and `graph` sheets of seeds 1–8
  reviewed.
- The symbols and palette of links in the renders.
- Module boundaries inside §5.4, as long as each rule is one module and the core change keeps
  §5.2's interface.
- Task order, provided the core change (§5.2) lands first with the one-level byte check, then the
  room graph and solver, then rules, space, analysis, features and renders.

## 12. As built (1 Dec 2026)

The build (#107) kept the design. Where it had to differ from the text above, this section is
the authority. Each item names the build ledger's ruling or review finding.

**The contract (§5.2), additions:**

- `StageContext` binds its level with a builder, `bound_to(level)`, instead of an argument of
  `new`, which would have exceeded clippy's argument limit. A context bound to a level the map
  does not list fails with `UnknownLevel` at its first access.
- `StageContext::map_sub_rng(purpose)`: a stream keyed without `@<L>`, for draws that every level
  must share. Link patches (§5.9) and door positions use it; without levels it equals `sub_rng`.
- `StageReport::level()`: the runner records the run's level on the report, so the `checks` and
  `metrics` of an `EachLevel` stage read `world.at(report.level())`. The `Stage` trait's
  signatures do not change.
- `Stage::check_levels(params, levels)` (default `Ok`): the plan builder calls it after
  `check_frame`, so an unknown level, or a `level` parameter on a map without levels, is refused
  before any stage runs (mission rules' `level` filters, `envelope`'s `[stage.level.<L>]`).
- `KindTable::level_layers` (interior: `links`) and `KindTable::level_types` (`stair`, `ladder`,
  `lift`, `drop`) apply only on maps with levels, so one-level packages and summaries keep their
  bytes (§5.3). The link types are reserved: no room type of a program may use them.
- Level ids must also match `[a-z0-9_-]` (the format calls them slugs).
- With P31 (#95), the plan's walk model reaches every per-level run, and implied constraints are
  evaluated once per planned stage.

**One-level identity (§5.3, §5.15).** The package bytes hold the generator version, so across
versions the check compares every stage's layer hashes and the `features` hash, not the package
hash. For child runs it also skips the layers `parent.feature` and `parent.features`, which hold
the parent package's hash. `space` reports its per-level metrics and writes `links` only on maps
with levels.

**Rules (§5.8).**

- `level_cycle` starts from an open connection only. A cycle around a locked connection would let
  the party reach the far side without the key. `min_arc` lies in 2..=12, and the arc search
  prunes paths that cannot reach their end.
- `lift` opens doors only to non-locked flat neighbours and needs at least one. The room type it
  draws from the program is `lift-car`.

**Space (§5.9).** A link patch's ties come from `map_sub_rng("links/<a>-<b>")`, so both levels draw
the same patch. A stair's patch is `stair_m` × 2·`stair_m`. The fit check guarantees room for
one patch per block; two large patches in one block fail the run with `NoRoom`.

**Analysis (§5.10).**

- The metric `links` counts stairs, ladders and lifts; cross-level drops count in `level_drops`.
- On maps with levels, `start_to_exit_min_m` and `goal_to_exit_min_m` follow the room graph with
  the critical route's leg lengths, so exits on other levels count.
- The level metrics are declared on one-level maps too but reported only with levels.

**Features and renders (§5.11).**

- A link's connection feature takes the room on the lower level as `from`, so its `level` equals
  its link's `from_level`.
- A route part's `length_m` is its own line on its level; `critical_path_m` keeps the climbs.
- `blueprint-ruin` is drawn per level like `blueprint`.
- Picture names that would collide (`<render>-<level id>`) are refused when the recipe is planned.

**Versions (§5.14).** P31 (#95) took theos-maps 1.3.0 and format "1.3". P30 is theos-maps 1.4.0;
the format stays "1.3", since P30's additions are optional properties (documented as "(1.2)").

**Open.**

- The example's contact sheet does not draw per-level renders yet, so `stacked-works` was tuned
  against its constraints on seeds 1–8, not by viewing a sheet.
- macOS evidence for CE-77.1 on P30's goldens comes from the weekly `platforms` run. The PR's
  macOS job failed on two macOS faults already on `main`, which #103 fixed afterwards. P30's
  theos-maps tests passed in that job, and the Windows run passed.

