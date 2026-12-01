# P31 · Floor frame and places — implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** a terrain map in `theos-maps` knows it shows a region of a floor: side kinds (`rim`,
`wall`, `open`), an optional round outline and hole whose cells are `void`, water that leaves over
the rim and into the Bore, nothing placed, routed or walked in the void, per-type place counts that
a run must meet, and a hub settlement with a Chime within a set walk. The format gains `frame.edges`,
`frame.outline`, `frame.hole`, the `void` layer and the first capability, `void`.

**Architecture:**
- Task 1 runs the probe the spec asks of the first task (§4.3): the solvers drain into a fixed
  hole.
- Part A changes the shared types P30 adopts (§6.1): `implied_constraints` on `Stage` and
  `TypedStage`, the merged constraints and `walk_model` of `Plan`, `StageContext::walk_model`,
  and the shared walk kernel that `travel` and `pois` use. No output changes; the 1.2.0 golden
  test proves it.
- Part B builds the floor frame: format 1.3 types and the capability check in
  `theos-map-format`, `grid`'s sides and circles, and `placeable`.
- Part C makes every placing, routing and walking stage respect `void`, and adds the hub and the
  per-type counts.
- Part D does metrics, renders, the package writer and the child pre-run check.
- Part E adds `ring-floor`, the AC runs, the golden hashes of the next minor and the finish.

**Tech Stack:** Rust (edition 2024, toolchain of `rust-toolchain.toml`); `theos-map-format`
(`serde`, `serde_json`, `thiserror`); `theos-maps` with P08's kernels (`kernels::distance`,
`kernels::paths::shortest_paths`, `kernels::routing`), P08's renders on `tiny-skia`, `tracing`.
No new crate (spec §5.1).

**Spec:** `docs/specs/phases/P31-floor-frame-and-places.md` (approved in #83). Read it with this
plan. Where this plan is silent, the spec decides; where they differ, the spec wins, except where
"Spec gaps found while planning" records a ruling. Section numbers (§5.3 …) are the spec's.

**References for implementers:** P08's plan `docs/plans/P08-map-format-and-terrain-generator.md`
("Build rules") and P29's plan (`docs/plans/P29-settlements-and-child-maps.md`, Part A) show how
the crates are built; the code is the reference for every existing signature. P30's plan
(`docs/plans/P30-levels-in-the-generator.md` on its branch) adopts Part A's names exactly as
below.

## Before the build

- **No gate PR is needed.** Nothing on this branch touches a protected path (`docs/gate.md` §5):
  only `crates/`, `docs/plans/` and, at PR time, `docs/status.md`. `docs/map-package.md` already
  holds format 1.3 (#83); the code implements it.
- **P30 runs in parallel.** Part A is built and merged into nothing early; P30's session reads
  this plan's Part A names. Do not merge P30's branch into this one. If P30's build merges to
  `main` first, merge `main` into this branch only when this PR is next to merge (`CONTRIBUTING.md`)
  and take the next free generator minor (Task 19).
- `git fetch` once before Task 1 and confirm `origin/main` still says `VERSION = "1.2.0"`
  (`crates/theos-maps/src/api.rs`) and `FORMAT_VERSION = "1.1"`.

## Global Constraints

The umbrella's global constraints, verbatim (`CLAUDE.md` asks for G1–G16):

- **G1** Repositories: `theos-editor` (this repo) holds the editor and the map generator
  (`theos-map-format`, `theos-maps`). `tower-of-theos` holds the content project, its map recipes
  and the blockout generator. `Theos-Engine` is never a dependency, except behind the cargo
  feature `engine`, which no phase here builds; the engine may depend on the map crates.
- **G2** Platforms: Windows 11 x64 (primary), Linux x64, and macOS 13 or later on Apple silicon
  and Intel (universal builds). Every PR is checked on Linux; Windows and macOS on Apple silicon
  are tested weekly, on demand (a label on the PR) and before every release, and macOS on Intel
  on demand and before every release (`docs/gate.md` §1).
- **G3** Rust: stable toolchain pinned in `rust-toolchain.toml`, edition 2024, `unsafe_code`
  forbidden, `Cargo.lock` committed, all builds `--locked`.
- **G4** Crates: `theos-content`, `theos-vcs`, `theos-studio`, `theos-map-format`, `theos-maps`
  (libs); `theos`, `theos-mcp`, `theos-editor` (bins); `xtask`. Paths `crates/<name>`, `xtask/`. UI in `editor-ui/`
  (Svelte 5, TypeScript, pnpm).
- **G5** Content files follow `docs/specs/data-model.md`; the restricted YAML parser is ours;
  any edit leaves untouched bytes identical.
- **G6** Git only through the `git` command line; credentials only through the user's
  credential helper.
- **G7** MCP: stdio only, `rmcp`, tool names `^[a-z][a-z0-9_]*$`, agents only propose.
- **G8** `never-confirm`, `no-overshoot`, `inworld-vocab` are always blocking; nothing lowers them.
- **G9** Text of a truth with target `never` never appears in an LLM prompt.
- **G10** Binaries never enter git; references are `path@sha256:<hex>` relative to the binaries
  folder.
- **G11** Generators only through `docs/generators.md`, the built-in map generator included; no
  generator-specific field in the data model; the UI works for any generator that produces a kind.
- **G12** Network only to ComfyUI and the configured LLM endpoint, both opt-in; no telemetry.
- **G13** UI uses `design/theos-ui/` and follows `docs/ui/`; shortcuts use Ctrl on Windows and
  Linux and Cmd on macOS, from one keymap.
- **G14** Settings in three layers (part default → user → project); secrets in the OS
  credential store.
- **G15** Every AC below has at least one test tagged with its id (`docs/gate.md` §4).
- **G16** Errors in library crates are typed (`thiserror`); `anyhow` only in binaries. Logging
  with `tracing`.

G19 and G20 bind every task too, verbatim:

- **G19** Positions on maps are fractions of a map version's frame (x east, y south, origin
  north-west); metres are derived from the frame. Pins and cameras live in the map record's body,
  never on the placed record (`docs/specs/data-model.md` §9.6–9.7).
- **G20** Map generation is deterministic: the same generator version, recipe, seed and inputs
  give the same package bytes and layers on every platform of G2. Canon maps are baked into
  packages (`docs/map-package.md`) and shipped, never regenerated in the game (decision 0003).

Phase ACs, verbatim:

**CE-81 Floor frame and places**
- CE-81.1 A recipe can declare a round outline and a hole; the package carries a `void` mask and
  names it in `requires`; for seeds 1–8 of a synthetic recipe with a central hole, no feature, road
  or site lies in a `void` cell, and every river line that reaches the hole or the outline ends
  there.
- CE-81.2 `frame.edges` names each side's kind (`rim`, `wall`, `open`), and `void` holds exactly
  the cells outside the declared outline or inside the hole.
- CE-81.3 A terrain recipe asks for counts of `chime`, `gate-up` and `gate-down`; a run that places
  fewer fails the constraint `features.<type>`.
- CE-81.4 When a recipe asks for a hub, exactly one settlement carries `hub: true`, and a Chime lies
  within a walking time of it that the recipe sets.

Every stage keeps these, verbatim from the umbrella's P08 entry:
- CE-77.1 For fixed recipes and seeds, the hashes of every layer after every stage, of the
  `features` output and of the package bytes equal the golden hashes on Linux x64, Windows x64,
  and macOS on Apple silicon and Intel.
- CE-77.2 Golden hashes are kept per generator version: outputs that differ from the golden hashes
  of the current version fail a test, and the tool that records golden hashes refuses to overwrite
  those of an existing version.

Jann's decisions that bind the build (spec §4.1): void cells are drained at the base level (they
join `fixed`); `rim` and `open` sides drain, `wall` sides are closed; the hub Chime's walk is
measured off-road at placement with `travel`'s cost model and checked after roads by a constraint;
per-type counts `chimes`, `gates_down`, `gates_up` replace `gates`, each implying
`features.<type>`.

**Engineering directives** (`CLAUDE.md`, in brief; put them in every brief):
1. Maintainability first: small modules with one job; one shared builder per concern
   (`placeable` for every placing stage, one `Walk` for `pois` and `travel`, one capability table
   for the package writer); a new rule is one module plus one registration line.
2. Use what exists (spec §5.1): circles are plain arithmetic; the void margin is
   `kernels::distance` (Felzenszwalb & Huttenlocher); drainage is the existing `fixed` mask; walks
   are `kernels::paths::shortest_paths` with Tobler's function as in `travel`; roads route around
   void through `roads/cost.rs`; the format is `serde` as today; renders are `tiny-skia`. No new
   crate.
3. When review fixes keep leaking, name the class and change the approach.
4. The gate catches everyday shortcuts; it is not a fortress.

## Build rules (every task, every subagent)

Put this section into every implementer and reviewer brief. P08's "Build rules" apply unchanged.

- **Determinism (G20):** math only through `libm`; float `max`/`min` through `kernels::num`; no
  `HashMap`/`HashSet`; no threads; one RNG stream per purpose (`ctx.sub_rng(..)`); a new draw in
  an existing stage is forbidden (it would shift streams of maps without void). Circle tests are
  exact comparisons of squared distances (`>` outside the outline, `<` inside the hole).
- **Maps without void stay bit for bit:** every change in Parts B–D is the identity when no cell is
  void. From Task 5 on, `slow_maps_without_void_keep_the_previous_layers` (Task 5) is the proof
  and must pass after every task.
- **Casts:** `as` only inside `kernels::num`; use its helpers.
- **Lints:** no `#[allow]`; `#[expect]` only with a reason; every public item documented; every
  public fn returning `Result` has `# Errors`; no `unwrap`, `expect`, `panic!`, `todo!`, `dbg!`,
  `print!` outside tests.
- **Errors and logs:** `thiserror` in libraries; a stage fails with `ctx.fail("…")` naming what is
  missing; `tracing::debug!` per stage step.
- **Files:** one job per file, under about 400 lines; unit tests in `#[cfg(test)] mod tests` or a
  sibling `tests.rs`; behaviour tests in `crates/theos-maps/tests/maps/`; fixtures in
  `crates/theos-maps/tests/fixtures/`. New fixture recipes start with
  `# synthetic fixture (P31), not canon`.
- **Dead code between tasks:** a module a later task wires in carries
  `#[cfg_attr(not(test), expect(dead_code, reason = "wired in by Task N"))]`; the wiring task
  removes it.
- **AC tests:** `// AC: CE-81.x` on the line directly above `#[test]`. A test whose name has a
  segment starting with `slow_` runs only in the `slow` nextest profile (`.config/nextest.toml`);
  name a test so when it runs a map larger than 64² or more than two runs.
- **Git:** one git command per Bash call in the worktree; never `--no-verify`; never push
  (subagents never push). Conventional Commits, scope `generators`, a body that says why, and one
  footer block (leave `Refs:` out when the task proves no AC):

  ```text
  Refs: CE-81.2
  Phase: P31
  Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
  ```
- **Per-task checks** (from the worktree root; read the output): `cargo fmt --all --check`;
  `cargo clippy -p theos-maps -p theos-map-format --all-targets --locked -- -D warnings`;
  `cargo nextest run -p theos-map-format -p theos-maps --locked`; plus the slow tests the task
  names (`cargo nextest run -p theos-maps --profile slow --locked -E 'test(/<filter>/)'`). Never
  `cargo xtask gate` inside a task; Task 20 runs the targeted final checks.
- **The 1.2.0 golden test** (`cargo nextest run -p theos-maps --profile slow --locked -E
  'test(/slow_outputs_match/)'`) passes after Tasks 1–4. From Task 5 it fails, and only at
  `grid#0` (the `frame` value changes and `void` is new); Task 19 records the new version.

## Review Focus

The inputs of spec §8, each with the task and test that own it.

1. **Circles:** an outline centred far outside the frame that leaves a thin arc; a hole that
   touches a side; a hole larger than the outline; a cell centre exactly on a circle; one void
   cell. Expected: void exactly by the strict formula; no floor → `grid` fails. Task 5
   (`void_is_exactly_outside_the_outline_or_inside_the_hole`, `a_thin_arc_of_floor_is_kept`,
   `a_hole_touching_a_side_is_void_up_to_the_side`, `a_hole_covering_the_outline_fails_grid`);
   Task 6 (`one_void_cell_removes_its_margin`).
2. **No floor, or floor only inside the margin.** Expected: `grid` fails "no cell of the frame is
   floor"; a frame whose floor lies wholly within the margin has no placeable cell and places
   nothing (counts fall short, constraints fail). Task 5 (`a_frame_without_floor_fails_grid`),
   Task 6 (`floor_only_inside_the_margin_has_no_placeable_cell`).
3. **A one-cell land bridge between two void areas; a diagonal step between two void cells that
   touch at a corner.** Expected: roads and walks never pass the corner. Task 10
   (`roads_never_cross_void` covers the corner case), Task 11 (`travel_never_enters_void`).
4. **A river whose source cell lies next to the void; a lake whose spill point is a void cell.**
   Expected: a one-cell river makes no line; a lake spilling into the void has no river vertex in
   void and its outline stays on lake cells. Task 12 (`a_source_next_to_the_void_makes_no_line`,
   `a_lake_spilling_into_the_void_stays_on_floor`).
5. **Hub:** no settlement placed; the hub on a lake island; `hub_chime_max_min` with `chimes = 0`;
   `hub = true` without `travel`. Expected: `stages.settlements.hub` = 0 fails its constraint;
   the island hub's Chime is chosen by walking time (lake penalty) or none is placed and both
   implied constraints fail; `chimes = 0` with a limit is a validation error; `hub = true` alone
   plans without `travel`, `hub_chime_max_min` without `travel` is refused. Task 7
   (`a_hub_without_a_site_reports_zero`), Task 8 (`the_hub_chime_on_an_island_counts_the_lake`,
   `a_hub_chime_limit_needs_a_chime`, `a_hub_without_reach_fails_its_constraints`,
   `a_hub_chime_limit_without_travel_is_refused`, `a_hub_without_travel_plans`).
6. **Implied constraints:** a recipe range disjoint, wider or narrower than the implied one; two
   stages implying one path. Task 2 (`implied_and_recipe_ranges_intersect`,
   `disjoint_ranges_are_a_validation_error`, `two_stages_implying_one_path_intersect`).
7. **A package that lists `void` without its layer, with a wrong dtype or shape, or with values
   other than 0 and 1.** Task 4 (`a_reader_refuses_void_without_its_layer` and its siblings).
8. **A child of a settlement or ruin whose window reaches the parent's void.** Task 16
   (`a_child_window_over_void_is_refused`).

## Rulings made while planning

These go into the ledger's "Rulings (build)" and the PR. Gaps behind them are listed at the end.

- **Shared types**
  - L1. Ruling: Task 1 is the probe of spec §4.3 (the solvers on a fixed mask with a hole) before
    any change — the spec names "the plan's first task" — cost if wrong: none.
  - L2. Ruling: each `PlannedStage` stores its `implied` constraints (as it stores
    `metric_names`); `recipe/plan/implied.rs` merges them with the recipe's after check 5; an
    implied path is checked like a recipe's (finite, ordered, known); a refusal names the stage
    and has the path as its parameter — one place builds the merged map — cost if wrong: none.
  - L3. Ruling: `kernels::walk` holds `WalkModel`, `Direction` and `tobler_ms` (no dependency on
    stages); the graph `Walk` (roads, bridges, void) moves from `travel/walk.rs` to
    `stages/terrain/walk.rs`, used by `travel` and `pois`. `TravelParams` becomes
    `pub type TravelParams = WalkModel;` because the walk model is all of `travel`'s parameters —
    recipes, `describe` and the parity test keep their spelling — cost if wrong: one wrapper
    struct.
  - L4. Ruling: `Plan.walk_model` is the first planned `travel` stage's parameters downcast to
    `WalkModel` (`None` without `travel`, and for the recipe tests' parameterless `travel` stub); a
    second `travel` stage with other parameters is refused ("one walk model per map") — §5.5
    "`pois` and `travel` cannot disagree" — cost if wrong: one check.
  - L5. Ruling: `StageContext` keeps `walk_model: Option<WalkModel>` (`WalkModel: Copy`), set by
    `pub(crate) fn with_walk_model(self, Option<WalkModel>) -> Self`; `new` keeps its signature
    (eight callers); `child` hands the model on — cost if wrong: none.
  - L6. Ruling: `road_speedup ≥ off_path_factor` is checked in `travel`'s `validate` for every
    recipe (§5.5 "validation requires it") — cost if wrong: a recipe with a slow road model is
    refused.
- **Frame and format**
  - L7. Ruling: `SideKind`, `Sides` and `Circle` are defined once in `theos-map-format`
    (`manifest.rs`); `grid`'s parameters and `FrameValue` reuse them; `FrameValue` keeps
    `drained: Edges` for `climate` and `geology` — cost if wrong: none.
  - L8. Ruling: the `void` capability rules live in `Package::validate` (`package/capabilities.rs`),
    which both `read` and `write` call, so reader and writer cannot disagree — cost if wrong:
    none.
  - L9. Ruling: `FORMAT_VERSION` becomes `"1.3"` whichever of P30 and P31 merges first (see gap 1)
    — cost if wrong: a 1.3 package written before P30's additions exist, which a reader handles
    as a package that uses none of them.
  - L10. Ruling: `placeable` never returns a void cell, also with `edge_margin = 0` (gap 5) —
    cost if wrong: none.
  - L11. Ruling: the terrain test world (`stages/terrain/support.rs::world`) and the render test
    world (`render/test_support.rs`) hold an all-false `void`, so unit tests of stages that now read
    `void` change in one place — cost if wrong: none.
  - L12. Ruling: `roads::Terrain` gains `void: Option<&Grid<bool>>`; settlement routing
    (`stages/settlement/route.rs`) passes `None` (settlement maps have no void, §3), so settlement
    and interior hashes stay — cost if wrong: none.
- **Places**
  - L13. Ruling: `gates_down = n` picks `n` cells of the arrival score at `min_chime_sep_km` from
    each other; `gate-up` picks at the same spacing, farther than 0.6 of the diagonal from the
    first `gate-down`; with `gates_down = 0` the `gate-up` score has no far rule; with
    `gates_down ≥ 1` and none placed, no `gate-up` is placed (P08's early return). With counts 1
    and 1 the picks equal P08's `gates = 2` (a pick of one never uses the spacing) — §5.5 leaves
    `gates_down = 0` open (gap 4) — cost if wrong: one condition.
  - L14. Ruling: with `hub_chime_max_min` set and a hub settlement, the hub Chime is the best `base`
    score among `placeable` cells whose reversed walk to the hub is at most the limit; before the
    later Chimes, `pick::clear_near` (made `pub(crate)`) clears `base` within `min_chime_sep_km` of
    the hub Chime; with no hub settlement the Chimes follow P08's rules; with a hub and no cell in
    reach, `chimes − 1` Chimes are placed — §5.5 — cost if wrong: none.
  - L15. Ruling: `pois` reports the metric `hub_chime_walk_min` (the placement-time walk), declared
    only when `hub_chime_max_min` is set, so `slow_the_hub_chime_lies_within_the_walk` can compare
    it with `travel`'s final time (gap 3) — cost if wrong: one metric.
  - L16. Ruling: `settlements` declares the metric `hub` only when `hub = true` — the metric is
    meaningless otherwise and would change every summary — cost if wrong: none.
  - L17. Ruling: `flow_dir` is 0 on void cells and on floor cells whose receiver is a void cell
    (§5.4 read literally; gap 6) — cost if wrong: one line and a doc note.
  - L18. Ruling: `travel`'s `floor_pct_within_15_min` counts floor cells over floor cells (§1
    "metrics measure the floor") — identical without void — cost if wrong: none.
- **Outputs**
  - L19. Ruling: `void_pct` is the share of void cells in percent, two decimals like `lake_pct`,
    and is in `metrics::PATHS` — cost if wrong: none.
  - L20. Ruling: one helper `render/void.rs::paint` paints void cells after a render's map content
    and before its legend and title; each terrain render's `NEEDS` gains `mask("void")` — cost if
    wrong: none.
  - L21. Ruling: `KindTable` gains `capabilities: &'static [Capability]`
    (`Capability { name, layer: PackageLayer, used: fn(&World) -> bool }`); the package writer
    appends each used capability's layer after the kind's layers and names it in `requires`;
    terrain lists `void`. `frame.edges`, `outline`, `hole` are written when the world holds a
    `FrameValue` — a later capability is one table entry — cost if wrong: none.
  - L22. Ruling: the child pre-run check refuses a window that overlaps (with positive area) any
    parent cell whose `void` value is 1; cells of the window past the parent's edge are not
    checked; it runs once in `api::run::run_inner` after planning, as
    `ChildError::WindowOverVoid { feature, row, col }` — §5.12 — cost if wrong: a window touching
    a void cell's corner runs.
  - L23. Ruling: the golden hash-group assertion compares every standalone run of the previous
    version's file with fresh runs: settlement and interior runs equal in every stage layer and
    `features`; terrain runs equal except `grid#0`'s `frame` and the new `void` (gap 2) — the
    stricter test proves "maps without void are unchanged" — cost if wrong: the build names the
    cause of a legitimate difference in the ledger and narrows the assertion by that layer.
  - L24. Ruling: the CE-81.1 river test reads "drains into the void" from the package: a line's
    last vertex cell is floor, has `flow_dir` 0, is no lake cell and has a void D8 neighbour; the
    neighbour's centre against `frame.hole` and `frame.outline` says which (follows from L17) —
    cost if wrong: none.
  - L25. Ruling: the CE-81.3 run test uses one synthetic fixture where all three types fall short
    in one run — cost if wrong: none.

## Tasks at a glance

| # | Task | ACs |
|---|---|---|
| 1 | Probe: the solvers drain into a fixed hole (§4.3) | – |
| **A** | **Shared types (P30 adopts them, §6.1)** | |
| 2 | Implied constraints and the merged plan constraints (§5.6) | CE-81.3 |
| 3 | The shared walk kernel; `Plan.walk_model`, `ctx.walk_model()` (§5.5) | – |
| **B** | **Floor frame** | |
| 4 | `theos-map-format`: frame edges, circles, capability `void` (§5.9) | CE-81.2 |
| 5 | `grid`: sides, outline, hole, `void`, `fixed`; recipe migration (§5.2) | CE-81.2 |
| 6 | `placeable` (§5.3) | – |
| **C** | **Stages respect the void; places** | |
| 7 | `settlements`: void and the hub (§5.3, §5.5) | CE-81.4 |
| 8 | `pois`: counts, gates, implied constraints, hub Chime (§5.5) | CE-81.3, CE-81.4 |
| 9 | `resources` and `sites` on placeable cells (§5.3) | – |
| 10 | `roads`: no step or bridge into void (§5.3) | – |
| 11 | `travel`: void unreachable, `hub_chime_min` (§5.3, §5.5) | – |
| 12 | `hydrology`: rivers end at the void (§5.4) | – |
| **D** | **Outputs and children** | |
| 13 | Metrics over floor cells, `void_pct` (§5.7) | – |
| 14 | Renders paint void; `truth` legend and side lines (§5.8) | – |
| 15 | Package: `void` layer, `requires`, `frame.edges` (§5.9) | CE-81.1, CE-81.2 |
| 16 | Child pre-run check (§5.12) | – |
| **E** | **Recipes, proofs, golden, finish** | |
| 17 | `ring-floor` and its tuning (§5.10) | – |
| 18 | The ring-floor AC runs | CE-81.1, CE-81.4 |
| 19 | Golden hashes of the next minor; hearth-valley gates (§5.10, §5.11) | CE-77.1, CE-77.2 |
| 20 | Finish and verification | – |

Order: 1 → A → B → C → D → E. Tasks 9–12 depend on Task 6 only and may run in any order;
Task 17 needs Tasks 5–16.

> **The interface blocks are planning-time snapshots.** The ledger's rulings and the code
> supersede them.

---

### Task 1: Probe — the solvers drain into a fixed hole (§4.3)

**Files:** Modify `crates/theos-maps/src/stages/evolution/tests.rs` (or `resolve_sinks/tests.rs`,
whichever already builds a world with `fixed`).

- [ ] **Step 1: Write the test** `a_fixed_hole_is_an_outlet_of_every_solver`: a 32² world, a dome
  height `h = 500 − d²/4` (d the cell distance to the centre), `fixed` = the cells within 3 cells
  of the centre plus the south row. Run `uplift`, `route_steepest`, `resolve_sinks`, `fluvial`,
  `hillslope` and `slope_limit` for two steps with the helpers the existing tests use. Assert:
  fixed cells keep height 0 (base level) after every process; following receivers from every
  non-fixed cell reaches a fixed cell; some chains end in the hole and some in the south row;
  `kernels::routing::outlets(height, fixed)` holds every hole cell.
- [ ] **Step 2: Run** `cargo nextest run -p theos-maps a_fixed_hole`. Expected: PASS (the spec
  expects no change). If it fails, stop: the spec's premise is wrong; report with the failing
  assertion (it is the one physical question of the phase).
- [ ] **Step 3: Commit** `test(generators): the solvers drain into a fixed hole`.

## Part A — shared types (§6.1)

### Task 2: Implied constraints and the merged plan constraints (§5.6)

**Files:** Modify `crates/theos-maps/src/stage/mod.rs`, `stage/typed.rs`, `recipe/plan.rs`,
`recipe/test_stages.rs`, `recipe/plan/tests.rs`. Create `recipe/plan/implied.rs`.

**Interfaces — Produces:**

```rust
// stage/mod.rs — trait Stage gains (default body, as the spec has it):
/// Constraints the stage's parameters imply: summary path → [min, max].
fn implied_constraints(&self, _params: &dyn StageParams) -> Vec<(String, [f64; 2])> { Vec::new() }
// stage/typed.rs — trait TypedStage gains:
fn implied_constraints(&self, _params: &Self::Params) -> Vec<(String, [f64; 2])> { Vec::new() }
// and the blanket impl forwards it with `own::<T>(params)`, empty for foreign params.
// recipe/plan.rs — PlannedStage gains:
pub implied: Vec<(String, [f64; 2])>,
// Plan.constraints doc: "the recipe's ranges intersected with every stage's implied ranges".
// recipe/plan/implied.rs
pub(super) fn merge(recipe: &LoadedRecipe, stages: &[PlannedStage])
    -> Result<BTreeMap<String, [f64; 2]>, RecipeError>;
```

`merge` starts from `recipe.recipe.constraints` (check 5 has validated them), then for each
stage in order and each implied pair: refuse a non-finite or unordered pair and an unknown path
(`is_known_path`) as check 5 words it, then intersect with what the map holds
(`[max(a0, b0), min(a1, b1)]` through `kernels::num::{max, min}`). An empty intersection is
`RecipeError::Invalid` with `stage = Some(id)`, `parameter = Some(path)` and the message
``stage `pois` implies `features.chime` = [3, 3], which does not meet [0, 2]``. The plan's
`constraints` field takes the result; the manifest's `recipe` stays as written. Implied
constraints are map-scoped (P30 runs an `EachLevel` stage's implication once).

Add test stage `I` (id `"i"`) to `test_stages.rs`: params `{ lo: f64, hi: f64 }` (defaults 1, 3),
implies `stages.m.hits = [lo, hi]`; register it.

- [ ] **Step 1: Write the failing tests** (`recipe/plan/tests.rs`):

  ```rust
  // AC: CE-81.3
  #[test]
  fn implied_and_recipe_ranges_intersect() {
      // stages m, i; recipe range wider, narrower and overlapping
      for (recipe, merged) in [([0.0, 9.0], [1.0, 3.0]), ([2.0, 2.0], [2.0, 2.0]), ([2.0, 5.0], [2.0, 3.0])] {
          let p = plan_with(&["m", "i"], &format!("\"stages.m.hits\" = [{}, {}]", recipe[0], recipe[1])).unwrap();
          assert_eq!(p.constraints["stages.m.hits"], merged);
      }
      let p = plan_with(&["m", "i"], "").unwrap();          // no recipe range: the implied one
      assert_eq!(p.constraints["stages.m.hits"], [1.0, 3.0]);
  }

  // AC: CE-81.3
  #[test]
  fn disjoint_ranges_are_a_validation_error() {
      let err = plan_with(&["m", "i"], "\"stages.m.hits\" = [4, 5]").unwrap_err();
      let (stage, _, parameter, message) = fields(&err);
      assert_eq!((stage, parameter), (Some("i"), Some("stages.m.hits")));
      assert!(message.contains("[1, 3]") && message.contains("[4, 5]"), "{message}");
  }
  ```

  Plus `two_stages_implying_one_path_intersect` (`i` twice with `lo = 2` on the second → [2, 3];
  `lo = 4` on the second → refused naming the second `i`), `an_implied_path_must_be_known`
  (`i` without `m` → refused, message as check 5's), `typed_stages_forward_implied_constraints`
  (`Stage::implied_constraints(&I, params)` equals the typed call; foreign params give `[]`).
  `plan_with(stages, constraints)` is a local helper over `test_stages::text`.
- [ ] **Step 2: Run** `cargo nextest run -p theos-maps recipe::plan`. Expected: FAIL.
- [ ] **Step 3: Implement.** `plan()` calls `implied::merge` after `check_constraints`.
- [ ] **Step 4: Run** the crate's tests and the 1.2.0 golden test. Expected: PASS.
- [ ] **Step 5: Commit** `feat(generators): constraints a stage implies` (`Refs: CE-81.3`).

### Task 3: The shared walk kernel, `Plan.walk_model`, `ctx.walk_model()` (§5.5, §6.1)

**Files:** Create `crates/theos-maps/src/kernels/walk.rs`, `stages/terrain/walk.rs` (moved from
`travel/walk.rs`, which is deleted). Modify `kernels/mod.rs`, `stages/terrain/mod.rs`,
`stages/terrain/travel/mod.rs`, `recipe/plan.rs`, `stage/context.rs`, `runner/mod.rs`,
`recipe/plan/tests.rs`, `runner/tests.rs`.

**Interfaces — Produces:**

```rust
// kernels/walk.rs
/// Off-road and road terms of a walk (Tobler 1993), the parameters of `travel` (ruling L3).
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct WalkModel {
    pub ford_penalty_s: f64,      // 120.0
    pub lake_penalty_s: f64,      // 900.0
    pub road_speedup: f64,        // 1.3
    pub off_path_factor: f64,     // 0.6
    pub road_min_speed_ms: f64,   // 1.2
}
/// Which way a walk is measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// From the sources to every cell (`travel`'s `reach_min`).
    FromSources,
    /// From every cell to the targets: the cost of a step b → a stands on the edge a → b.
    ToTargets,
}
pub fn tobler_ms(slope: f64) -> f64;                       // moved from travel, unchanged
impl WalkModel {
    /// The speed of a step off roads or on one, m/s.
    pub fn speed_ms(&self, tobler: f64, on_road: bool) -> f64;
}

// stages/terrain/walk.rs (the old `Walk`, now pub(crate), with `&WalkModel`)
pub(crate) struct Walk<'a> { /* height, wet, lake, void: Option<&'a Grid<bool>>, on_road, bridges, model, frame */ }
impl<'a> Walk<'a> {
    pub(crate) fn new(height: &'a Grid<f64>, water: [&Grid<bool>; 2], lake: &'a Grid<bool>,
                      void: Option<&'a Grid<bool>>, network: Option<&RoadNetwork>,
                      model: &'a WalkModel, frame: MapFrame) -> Self;
    /// Seconds from the nearest source (`FromSources`) or to the nearest target (`ToTargets`).
    pub(crate) fn tree(&self, cells: &[usize], direction: Direction, cancel: &dyn Fn() -> bool)
        -> Result<PathTree, KernelError>;
}
// travel/mod.rs
pub type TravelParams = WalkModel;   // L3
// recipe/plan.rs: Plan gains
pub walk_model: Option<WalkModel>,   // L4
// stage/context.rs
pub fn walk_model(&self) -> Option<&WalkModel>;
pub(crate) fn with_walk_model(self, model: Option<WalkModel>) -> Self;   // L5
```

`Walk::tree` with `ToTargets` passes `|a, b| self.seconds(b, a)` to `shortest_paths`; bridges are
symmetric, so `extra` is the same. `void` is `None` everywhere in this task (Task 11 passes it).
`travel` builds `Walk` from its params, so its output does not change. Travel's `validate` adds
`check.at_least("road_speedup", road_speedup, off_path_factor)` (L6). The runner's `run_stage`
takes `plan.walk_model` and calls `.with_walk_model(..)`; `child` copies the model.

- [ ] **Step 1: Write the failing tests:**
  - `the_walk_to_a_target_is_the_reversed_walk` (`stages/terrain/walk.rs`): a 1 × 9 ramp rising
    50 m per 100 m cell eastwards, no water. `tree(&[0], FromSources)` gives `t_up` at cell 8;
    `tree(&[8], ToTargets)` gives the same `t_up` at cell 0 (bitwise); `tree(&[8], FromSources)`
    at cell 0 (`t_down`) differs from `t_up` (Tobler's signed slope).
  - `travel_keeps_its_reach_after_the_move`: the existing `travel` tests stay unchanged and pass.
  - `road_speedup_below_off_path_factor_is_refused`: `road_speedup = 0.5, off_path_factor = 0.6`
    → `ParamError` naming `road_speedup`.
  - `the_plan_takes_the_walk_model_of_travel` (`recipe/plan/tests.rs`, with the real `Travel`
    registered in a local registry): `off_path_factor = 0.9` in the recipe → `plan.walk_model`
    has 0.9; no `travel` → `None`; `two_travel_stages_with_other_models_are_refused` names the
    second `travel` and `off_path_factor`.
  - `every_stage_context_sees_the_plans_walk_model` (`runner/tests.rs`): a probe stage records
    `ctx.walk_model().copied()` into a metric (`off_path_factor`); a recipe with `travel`
    (`off_path_factor = 0.7`) after the probe reports 0.7; a nested process context
    (`StageContext::child`) sees the same.
- [ ] **Step 2: Run.** Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the crate's tests and the 1.2.0 golden test (`travel#0`'s `reach_min` must
  keep its hash). Expected: PASS.
- [ ] **Step 5: Commit** `refactor(generators): one walk model for every stage`.

## Part B — floor frame

### Task 4: `theos-map-format` — frame edges, circles, capability `void` (§5.9)

**Files:** Modify `crates/theos-map-format/src/manifest.rs`, `read.rs`, `package.rs`, `error.rs`,
`lib.rs`, `tests/format/reader.rs`, `tests/format/writer.rs`. Create
`src/package/capabilities.rs` (move `package.rs` to `package/mod.rs` if needed for the
submodule). Every `Frame { .. }` literal in both crates gains `edges: None, outline: None,
hole: None`.

**Interfaces — Produces:**

```rust
// manifest.rs
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SideKind { Rim, Wall, Open }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sides { pub north: SideKind, pub east: SideKind, pub south: SideKind, pub west: SideKind }
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Circle { pub centre_m: [f64; 2], pub radius_m: f64 }
// Frame gains, each #[serde(default, skip_serializing_if = "Option::is_none")]:
pub edges: Option<Sides>, pub outline: Option<Circle>, pub hole: Option<Circle>,
// read.rs
pub const IMPLEMENTED_CAPABILITIES: &[&str] = &[VOID];
pub const VOID: &str = "void";            // the capability and its layer name
// error.rs — FormatError gains
CapabilityLayerMissing { capability: String, layer: String },
CapabilityLayerType { capability: String, layer: String, dtype: String },
CapabilityLayerValue { capability: String, layer: String, index: usize, value: u8 },
CapabilityFrameMissing { capability: String, field: String },
```

`capabilities::check(package)` runs inside `Package::validate` after the layer checks (L8): when
`requires` holds `void`, the map-scoped layer `void` exists, is `LayerData::U8` (its length is the
frame's, which `validate` already checks), holds only 0 and 1, and `frame.edges` is `Some`.
`FORMAT_VERSION` stays `"1.1"` until Task 19.

- [ ] **Step 1: Write the failing tests:**
  - `// AC: CE-81.2` `frame_edges_round_trip` (`tests/format/writer.rs`): a package with
    `edges = {north: Rim, east: Wall, south: Open, west: Rim}`, an outline and a hole writes
    `"edges": {"east": "wall", "north": "rim", "south": "open", "west": "rim"}` and
    `"outline": {"centre_m": [..], "radius_m": ..}` and reads back equal; a frame without them
    writes none of the three keys.
  - `a_reader_refuses_void_without_its_layer` (`tests/format/reader.rs`, with `build`/`edit`):
    `requires = ["void"]` and no `void` layer → `CapabilityLayerMissing`; a `void` layer of `u16`
    → `CapabilityLayerType`; a value 2 → `CapabilityLayerValue { index, value: 2 }`; no
    `frame.edges` → `CapabilityFrameMissing { field: "frame.edges" }`; a `void` layer of the
    wrong shape → the existing `LayerShape`.
  - `a_package_requiring_void_reads`: layer of 0/1, edges present → reads.
  - `a_writer_cannot_list_void_without_its_layer` (`writer.rs`): `write` returns
    `CapabilityLayerMissing`.
  - `the_frame_cases_cover_every_float_of_a_full_frame` (existing, `package.rs`): the full frame
    also sets `outline` and `hole`; `frame_cases` gains six cases
    (`frame.outline.centre_m[0]`, `[1]`, `frame.outline.radius_m`, the same for `hole`).
  - `a_required_capability_the_reader_lacks_is_refused` (existing) keeps `"slabs"`.
- [ ] **Step 2: Run** `cargo nextest run -p theos-map-format`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** both crates' tests and the 1.2.0 golden test. Expected: PASS.
- [ ] **Step 5: Commit** `feat(map-format): frame edges, circles and the capability void`
  (`Refs: CE-81.2`).

### Task 5: `grid` — sides, outline, hole, `void`, `fixed`; recipe migration (§5.2)

**Files:** Modify `crates/theos-maps/src/stages/terrain/grid.rs` (split into `grid/mod.rs`,
`grid/void.rs`, `grid/tests.rs` if it passes ~400 lines), `stages/terrain/climate/mod.rs` and
`geology.rs` (only if they construct `FrameValue`), every test that runs `GridStage` or writes
`id = "grid"` (`stages/evolution/{tests.rs, test_support.rs, fluvial/tests.rs,
fluvial/tests/{deposition,lakes}.rs, partition_flow/tests.rs, resolve_sinks/tests.rs}`,
`stages/terrain/{tectonics.rs, hydrology/tests.rs, support.rs}`, `stages/mod.rs`,
`tests/maps/recipes.rs` (`GRID`, `TECTONICS_FIRST`), `recipe/plan/tests.rs` if any), the recipes
`recipes/{fixture-small, hearth-valley, hearth-valley-omega}.toml` and
`tests/fixtures/recipes/{api-small, basin-192, basin-384, evolution-384, hearth-192, hearth-384,
water-small}.toml`. Create `crates/theos-maps/tests/maps/floor.rs` (register in `main.rs`).

**Interfaces — Produces:**

```rust
/// A circle of the recipe: centre as a fraction of the frame (G19), radius in km.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
pub struct CircleParam { pub centre: [f64; 2], pub radius_km: f64 }
/// The parameters of `grid`. `sides` is required with all four keys.
#[derive(Debug, Deserialize, Serialize)]
pub struct GridParams {
    pub sides: theos_map_format::Sides,
    #[serde(default)] pub outline: Option<CircleParam>,
    #[serde(default)] pub hole: Option<CircleParam>,
}
/// The world value `frame`.
pub struct FrameValue {
    pub drained: Edges,                     // rim or open sides (L7)
    pub sides: Sides,
    pub outline: Option<Circle>,            // metres: centre = fraction · size_m, radius = km · 1000
    pub hole: Option<Circle>,
}
// grid/void.rs
/// Exact void test on cell centres (spec ruling 1).
pub(crate) fn void_mask(frame: &MapFrame, outline: Option<Circle>, hole: Option<Circle>) -> Grid<bool>;
/// The constant test code and test recipes use for P08's `edges = ["south"]`.
#[cfg(test)] pub(crate) const SOUTH_OPEN: &str =
    "sides = { north = \"wall\", east = \"wall\", south = \"open\", west = \"wall\" }";
```

- Validation: `centre` components in [−100, 100] (`check.in_closed("outline.centre", ..)`),
  `radius_km` positive (`check.positive`). `edges` is unknown now (the central check refuses it).
- `writes`: `frame`, `fixed`, `void` (mask). `fixed` = cells of `rim`/`open` sides ∪ void.
- No floor cell → `ctx.fail("no cell of the frame is floor")`.
- `FrameValue::canonical_json`: `{"drained": {..}, "sides": {"east": "wall", …}, "outline":
  {"centre_m": [..], "radius_m": r}, "hole": {..}}` with absent circles left out.
- Migration: `edges = ["south"]` → `sides = { north = "wall", east = "wall", south = "open",
  west = "wall" }` in every recipe (keep `hearth-192`/`hearth-384` identical to `hearth-valley`
  beyond id, title and grid: `tests/maps/fixture_pairs.rs`); inline test strings use
  `SOUTH_OPEN` or the same text; `run_stage(&mut w, &GridStage, "edges = …")` calls map each
  edge list to the side kinds (`[]` → four `wall`, all four → four `open`).

- [ ] **Step 1: Write the failing tests** (`grid` tests):
  - `// AC: CE-81.2` `void_is_exactly_outside_the_outline_or_inside_the_hole`: frame 16 × 16 of
    100 m. Hole `centre = [0.28125, 0.28125]` (450 m), `radius_km = 0.5`; outline `centre =
    [0.5, 0.5]`, `radius_km = 0.7`. For every cell, the expected value in integers:
    `x = 100·c + 50`, `y = 100·r + 50`, `void = (x−800)² + (y−800)² > 700² || (x−450)² + (y−450)²
    < 500²`; assert equality; assert cell (8, 7) (centre (750, 850), exactly on the hole circle) is
    floor. A second case with `outline.centre = [-1.0, 0.5]`, `radius_km = 2.1` (an arc) checked
    the same way.
  - `// AC: CE-81.2` `side_kinds_set_drainage`: on 6 × 8, `{north = "rim", east = "wall",
    south = "open", west = "wall"}` → `fixed` = row 0 and row 5 exactly; all `wall` → no fixed
    cell; all `rim` → the border ring; the `FrameValue.drained` matches.
  - `fixed_holds_every_void_cell`: with a hole and four walls, `fixed == void`.
  - `a_thin_arc_of_floor_is_kept`, `a_hole_touching_a_side_is_void_up_to_the_side`,
    `a_frame_without_floor_fails_grid` (outline radius 0.01 km off-centre with no centre inside →
    `StageError::Failed` with "no cell of the frame is floor"), `a_hole_covering_the_outline_fails_grid`.
  - `sides_are_required_with_all_four_keys` (missing `west` → `ParamError` naming `sides`; `edges`
    → refused as unknown), `circle_bounds_are_checked` (centre 101 → refused; radius 0 →
    refused).
  - `the_frame_value_records_sides_and_circles_in_metres` (canonical JSON as above).
  - `slow_maps_without_void_keep_the_previous_layers` (`tests/maps/floor.rs`, L23): for every run of
    `golden::load(golden_path(PREVIOUS))` without `from` (`PREVIOUS = "1.2.0"`, a constant in the
    test), `golden::compute` it fresh; terrain runs: every stage's layer hashes equal, except
    `grid#0`'s `frame` (differs) and `void` (new); settlement and interior runs: every stage and
    `features` equal; terrain `features` equal. (The package hash differs once Task 19 raises the
    versions; this test does not compare it.)
- [ ] **Step 2: Run.** Expected: FAIL.
- [ ] **Step 3: Implement** and migrate.
- [ ] **Step 4: Run** the crate's tests and
  `cargo nextest run -p theos-maps --profile slow --locked -E 'test(/slow_maps_without_void/)'`.
  Expected: PASS. The 1.2.0 golden test now fails at `grid#0` (expected until Task 19).
- [ ] **Step 5: Commit** `feat(generators): the floor frame in grid` (`Refs: CE-81.2`).

### Task 6: `placeable` (§5.3)

**Files:** Modify `crates/theos-maps/src/features/pick.rs`, `features/mod.rs`,
`stages/terrain/support.rs` (L11).

**Interfaces — Produces:**

```rust
/// The cells a stage may place on: P08's interior (the edge margin in rounded cells) minus every
/// void cell and every cell nearer than `edge_margin · shorter side (m)` to a void cell centre
/// (`kernels::distance`). Without void, the interior bit for bit, and no distance transform.
///
/// # Errors
/// [`KernelError`] of the distance transform.
pub fn placeable(frame: &MapFrame, void: &Grid<bool>, edge_margin: f64) -> Result<Grid<bool>, KernelError>;
pub(crate) fn clear_near(score: &mut Grid<f64>, frame: &MapFrame, at: [f64; 2], sep_m: f64); // was private (L14)
```

`interior` stays as the private first step. A cell is kept when `!void[i] && dist[i] ≥ margin_m`
(L10). Callers switch in Tasks 7–9; until then mark `placeable` with the dead-code `expect`.

- [ ] **Step 1: Write the failing tests:**
  - `placeable_without_void_equals_the_p08_interior`: frames 10 × 10, 7 × 13, 64 × 64 and margins
    0, 0.025, 0.2, 0.49: `placeable(.., all false, m) == interior(.., m)`.
  - `placeable_keeps_the_margin_from_void`: 20 × 20 of 100 m, a void block rows 8–11 cols 8–11,
    margin 0.1 (200 m): kept cells are exactly the interior cells with distance ≥ 200 m to the
    block's nearest cell centre (computed in the test in integers).
  - `one_void_cell_removes_its_margin`, `a_void_cell_is_never_placeable_with_margin_zero`,
    `floor_only_inside_the_margin_has_no_placeable_cell`.
- [ ] **Step 2–4:** FAIL → implement → PASS (crate tests and `slow_maps_without_void`).
- [ ] **Step 5: Commit** `feat(generators): placeable cells keep off the void`.

## Part C — stages respect the void; places

### Task 7: `settlements` — void and the hub (§5.3, §5.5)

**Files:** Modify `crates/theos-maps/src/stages/terrain/settlements.rs` (move tests to
`settlements/tests.rs` if it passes ~900 lines).

Reads gain `LayerSpec::mask("void")`; `base_quality` uses `placeable` (its `KernelError` joins
`site`'s). `SettlementsParams` gains `pub hub: bool` (default false). In `site`, the first feature
pushed gets `props.insert("hub", Prop::Bool(true))` when `params.hub`. `metric_names` adds `"hub"`
when `hub` (L16); `run` reports `hub` = 1.0 when a settlement was placed, else 0.0.
`implied_constraints` returns `[("stages.settlements.hub", [1.0, 1.0])]` when `hub`.

- [ ] **Step 1: Write the failing tests:**
  - `// AC: CE-81.4` `exactly_one_settlement_is_the_hub`: the module's `setup()` world with
    `counts = { town = 2, village = 2 }`, `hub = true`: exactly one feature has
    `props["hub"] == Prop::Bool(true)`, it is the first settlement feature (a town), the metric
    `hub` is 1; with `hub = false` no feature has the key and `metric_names` has no `hub`;
    `implied_constraints` is `[("stages.settlements.hub", [1, 1])]` with `hub` and empty without.
  - `a_hub_without_a_site_reports_zero`: the no-water world of
    `a_map_without_water_has_no_sites` with `hub = true` → metric `hub` = 0, no feature.
  - `settlements_avoid_void`: `setup()` with a void block over the best site of the hub-less run →
    no settlement within the margin of the block.
- [ ] **Step 2–4:** FAIL → implement → PASS (crate tests and `slow_maps_without_void`).
- [ ] **Step 5: Commit** `feat(generators): the hub settlement` (`Refs: CE-81.4`).

### Task 8: `pois` — counts, gates, implied constraints, hub Chime (§5.5)

**Files:** Modify `crates/theos-maps/src/stages/terrain/pois.rs` (split: `pois/mod.rs` stage and
params, `pois/scores.rs`, `pois/gates.rs`, `pois/hub.rs`, `pois/tests.rs`),
`stages/terrain/support.rs` (`run_stage_with_walk(world, stage, toml, model)`),
`stages/terrain/mod.rs` (`hub_point(ctx) -> Result<Option<[f64; 2]>, StageError>`: the point of
the first `settlement` feature whose `hub` is `Prop::Bool(true)`), `stages/mod.rs` (the
`chimes = 2000000` bound test stays), the recipes (`gates = 2` → `gates_down = 1` + `gates_up = 1`;
`gates = 0` → removed; `chimes` stays explicit) in `recipes/{fixture-small, hearth-valley,
hearth-valley-omega}.toml` and `tests/fixtures/recipes/{api-small, hearth-192, hearth-384,
water-small}.toml`, `tests/maps/api.rs` (`check_constraint_results`). Create
`tests/fixtures/recipes/places-short.toml`.

**Interfaces — Produces:**

```rust
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct PoisParams {
    pub ruins: usize,                       // 2, as P08
    pub chimes: usize,                      // 0 (was 2)
    pub gates_down: usize,                  // 0
    pub gates_up: usize,                    // 0
    pub min_chime_sep_km: f64,              // 8.0
    pub chime_min_km_from_settlement: f64,  // 3.0
    pub hub_chime_max_min: Option<f64>,     // minutes; positive; needs chimes >= 1
    pub edge_margin: f64,                   // 0.025
}
const HUB_CHIME_WALK_MIN: &str = "hub_chime_walk_min";   // L15
```

- Reads gain `mask("void")`, and `mask("big_river")` when `hub_chime_max_min` is set.
- `scores` uses `placeable` for `inside`.
- Order of features: ruins, Chimes (the hub Chime first), `gate-down`s, `gate-up`s (L13).
- Hub (L14, `pois/hub.rs`): `model = ctx.walk_model().ok_or_else(|| ctx.fail("hub_chime_max_min
  needs a travel stage in the recipe"))?`; `Walk::new(height, [river, big_river], lake,
  Some(void), None, model, frame).tree(&[hub_cell], Direction::ToTargets, cancel)`; candidates =
  `base` where placeable and `dist / 60 ≤ limit`; `pick(&candidates, 1, cell_m, &[], 0.0, ..)`.
  Report `hub_chime_walk_min = dist / 60` of the pick. Later Chimes: `clear_near(base, hub, sep)`
  then P08's pick of `chimes − 1`.
- `implied_constraints`: `features.chime`, `features.gate-down`, `features.gate-up` =
  `[n, n]` for each count above 0; with `hub_chime_max_min = Some(t)` also
  `stages.travel.hub_chime_min = [0, t]`.
- `validate`: `hub_chime_max_min` positive and `chimes ≥ 1` with it
  (`check.refuse("hub_chime_max_min", "needs chimes >= 1")`).
- Metrics: `ruin`, `chime`, `gate_down`, `gate_up` as P08, plus `hub_chime_walk_min` when set.
- `places-short.toml`: `fixture-small` with `pois` `chimes = 3`, `gates_down = 2`,
  `gates_up = 2`, `min_chime_sep_km = 6.0`, no `[constraints]`.
- `check_constraint_results` (api test): the expected keys are `api-small`'s three recipe
  constraints plus `features.gate-down` and `features.gate-up` = [1, 1] that `pois` implies; the
  `assert_eq!(constraints.len(), 3, ..)` stays about the recipe's table.

- [ ] **Step 1: Write the failing tests** (`pois/tests.rs` unless named otherwise):
  - `one_gate_of_each_type_equals_p08s_two_gates`: on the module's `setup()` world, the features
    of `gates_down = 1, gates_up = 1, chimes = 2` equal the expected cells the existing gate test
    asserts for P08's `gates = 2` (keep that test's expectations, change only its parameters).
  - `further_gates_keep_the_chime_spacing`: `gates_down = 3, min_chime_sep_km = 1.0` → three
    `gate-down`s pairwise ≥ 1000 m apart, each ≥ 2000 m from every settlement.
  - `a_gate_up_without_gates_down_has_no_far_rule`, `no_gate_up_when_no_gate_down_was_placed`.
  - `pois_imply_a_constraint_per_asked_type`: counts (2, 1, 0) → exactly `features.chime [2, 2]`
    and `features.gate-down [1, 1]`; with `hub_chime_max_min = 45` also
    `stages.travel.hub_chime_min [0, 45]`.
  - `the_hub_chime_is_the_best_cell_within_the_walk`: `setup()` plus a hub hamlet at a cell of the
    flat strip, `chimes = 2`, `hub_chime_max_min = 10`, model `WalkModel::default()`: the first
    Chime's cell has walk ≤ 10 min (recomputed in the test with `Walk::tree(.., ToTargets)`) and
    the highest `base` among such placeable cells; the second Chime is ≥ `min_chime_sep_km` from
    the first; the hub Chime may lie nearer the hub than `chime_min_km_from_settlement`.
  - `the_hub_chime_on_an_island_counts_the_lake`: the hub on a one-cell island in a lake ring
    → the walk to every off-island cell carries `lake_penalty_s`; with a limit under that penalty
    no hub Chime.
  - `a_hub_chime_limit_needs_a_chime`: `hub_chime_max_min = 30, chimes = 0` → `ParamError` naming
    `hub_chime_max_min`.
  - `a_hub_chime_limit_without_travel_is_refused` and `a_hub_without_travel_plans`
    (`tests/maps/floor.rs`, `fixture-small` edited in the test as `recipes.rs`'s
    `api_small_without` does): `hub_chime_max_min` without `travel` → refused naming
    `stages.travel.hub_chime_min`; `settlements` `hub = true` without `travel` plans.
  - `// AC: CE-81.4` `a_hub_without_reach_fails_its_constraints`: `setup()` with a hub on a cell
    whose 5-cell neighbourhood is `river` (base 0 there), `chimes = 1`, `hub_chime_max_min = 1`:
    no Chime is placed and `hub_chime_walk_min` is absent; then
    `constraints::evaluate(&implied_as_map, &summary)` with a summary of `features.chime = 0` and
    no `stages.travel.hub_chime_min` gives `features_chime_ok = false`,
    `stages_travel_hub_chime_min_ok = false`, `pass = false`.
  - `pois_avoid_void`: a void block over the flat strip → no Chime or gate within the margin.
  - `// AC: CE-81.3` `a_shortfall_of_each_place_type_fails_its_constraint` (`tests/maps/floor.rs`,
    L25): run `places-short` seed 1 from the fixture folder; `results` has
    `features_chime_min = 3`, `features_gate_down_min = 2`, `features_gate_up_min = 2`, each
    `_ok = false`, and `pass = false`; the recipe has no `[constraints]` table.
- [ ] **Step 2–4:** FAIL → implement → PASS (crate tests and `slow_maps_without_void`).
- [ ] **Step 5: Commit** `feat(generators): place counts and the hub Chime`
  (`Refs: CE-81.3, CE-81.4`).

### Task 9: `resources` and `sites` on placeable cells (§5.3)

**Files:** Modify `stages/terrain/resources/{mod.rs, deposits.rs, tests.rs}`,
`stages/terrain/sites/{mod.rs, tests.rs}`.

Both read `mask("void")` and replace `interior` with `placeable` (`deposits::place` takes the
mask; `sites` passes it as `inside` to mills, deposit sites, watchtowers, inns, caves, camps).

- [ ] **Step 1: Write the failing tests:** `deposits_avoid_void`, `sites_avoid_void` (a void band
  over the best cells of a hub-less run → every new feature's cell is placeable).
- [ ] **Step 2–4:** FAIL → implement → PASS (crate tests and `slow_maps_without_void`).
- [ ] **Step 5: Commit** `feat(generators): resources and sites keep off the void`.

### Task 10: `roads` — no step or bridge into void (§5.3)

**Files:** Modify `stages/terrain/roads/{cost.rs, bridges.rs, build.rs, mod.rs, tests.rs}`,
`stages/settlement/route.rs` (`void: None`, L12).

`Terrain` gains `pub void: Option<&'a Grid<bool>>`; `Layers` reads `mask("void")`;
`StepCost::is_void(cell)`; `step` returns `None` when `from`, `to` or a cell of `between` is void;
`bridges` returns nothing from a void cell and `span` returns `None` when a crossed cell is void
("a bridge line ends without an edge"). `roads` and `sites` read `void`.

- [ ] **Step 1: Write the failing tests:**
  - `roads_never_cross_void`: a 12 × 12 flat world with void cells (3, 4) and (4, 3) (touching at
    a corner) and a void column 8 with one floor cell (5, 8) as a land bridge: `step` from (3, 3)
    to (4, 4) is `None` (the diagonal passes the corner of the void cells (3, 4) and (4, 3));
    every knight step through a void cell is `None`; a road between two settlements on
    either side of column 8 runs through (5, 8); no cell of any laid road is void.
  - `a_bridge_ends_at_void`: a lake band whose far bank is void → no bridge edge from the near
    bank across it.
- [ ] **Step 2–4:** FAIL → implement → PASS (crate tests and `slow_maps_without_void`).
- [ ] **Step 5: Commit** `feat(generators): roads route around the void`.

### Task 11: `travel` — void unreachable, `hub_chime_min` (§5.3, §5.5)

**Files:** Modify `stages/terrain/walk.rs` (void in `seconds`), `stages/terrain/travel/{mod.rs,
tests.rs}`, `metrics.rs` if it names travel metrics.

`Walk`'s step returns `None` (no edge) when `a`, `b` or a passed cell is void. `travel` reads
`mask("void")`; `metric_names` gains `HUB_CHIME_MIN = "hub_chime_min"`: `reach_min` at the hub's
cell (`hub_point`), reported when ≥ 0. `floor_pct_within_15_min` counts floor cells over floor
cells (L18).

- [ ] **Step 1: Write the failing tests:**
  - `travel_never_enters_void`: a Chime west of a void column with one floor cell: void cells have
    `reach_min = -1`; cells east of the column are reached only through the gap (their time
    exceeds the straight walk); the corner pair of Task 10 blocks the diagonal.
  - `hub_chime_min_is_the_reach_at_the_hub`: a hub settlement and a Chime → the metric equals
    `reach_min` at the hub's cell; without a hub the metric is absent.
  - `the_floor_share_counts_floor_cells`: half the frame void, every floor cell within 15 min →
    100.
- [ ] **Step 2–4:** FAIL → implement → PASS (crate tests and `slow_maps_without_void`).
- [ ] **Step 5: Commit** `feat(generators): walks stay on the floor`.

### Task 12: `hydrology` — rivers end at the void (§5.4)

**Files:** Modify `stages/terrain/hydrology/{rasters.rs, mod.rs, lines.rs (docs only), tests.rs}`.

`rasters(water, thresholds, void)`: `river` and `big_river` false on void cells; `flow_dir` 0 on
void cells and on cells whose receiver is void (L17). `hydrology` reads `mask("void")`. `lines`
needs no change: `cell_paths` stops before a non-river receiver, so the cell whose flow enters
the void is the last vertex.

- [ ] **Step 1: Write the failing tests** (with the module's `compute` helper, `fixed` = border
  ∪ a central hole, `void` = the hole):
  - `rivers_end_before_the_void`: no `river`/`big_river` cell is void; every line's last cell
    whose receiver is void has `flow_dir` 0; no other vertex cell's receiver is void; no vertex
    (mapped to its cell) is void.
  - `a_source_next_to_the_void_makes_no_line`: a one-cell river draining into the hole gives no
    line.
  - `a_lake_spilling_into_the_void_stays_on_floor`: a bowl whose spill cell's receiver is void:
    lake cells are floor, the outline's interior cells are lake cells.
  - The existing `rasters_mark_lakes_and_rivers_outside_them` passes an all-false void unchanged.
- [ ] **Step 2–4:** FAIL → implement → PASS (crate tests and `slow_maps_without_void`).
- [ ] **Step 5: Commit** `feat(generators): rivers end at the void`.

## Part D — outputs and children

### Task 13: Metrics over floor cells, `void_pct` (§5.7)

**Files:** Modify `crates/theos-maps/src/metrics.rs`.

`compute` reads `world.mask("void")` (absent → no void): relief over floor heights, `lake_pct`,
`rivers_pct`, `vegetation_cover_pct` over floor cells, the precipitation median over floor
values; `VOID_PCT = "void_pct"` (in `PATHS`) = void cells / all cells · 100, `round_to(.., 100.0)`
(L19), present when `void` exists.

- [ ] **Step 1: Write the failing tests:** `metrics_without_void_are_unchanged` (the module's
  existing worlds plus an all-false void give the same values bitwise and `void_pct = 0`);
  `metrics_leave_out_void` (a 4 × 4 world with 8 void cells holding extreme heights, lakes and
  vegetation: values equal those of the 8 floor cells alone; `void_pct = 50`).
- [ ] **Step 2–4:** FAIL → implement → PASS (crate tests and `slow_maps_without_void`).
- [ ] **Step 5: Commit** `feat(generators): metrics measure the floor`.

### Task 14: Renders paint void; `truth` legend and side lines (§5.8)

**Files:** Create `crates/theos-maps/src/render/void.rs`. Modify `render/palette.rs` (`VOID`),
`render/styles.rs` (`RIM`, `WALL` line styles), `render/{base, truth, geology, resources, omega,
inworld/mod}.rs`, `render/test_support.rs` (L11), `render/tests.rs`.

```rust
// render/void.rs
/// Paints every pixel of the map area whose cell is void in [`palette::VOID`].
pub(crate) fn paint(pixmap: &mut Pixmap, view: &View, frame: &MapFrame, void: &Grid<bool>);
pub(crate) fn any(void: &Grid<bool>) -> bool;
```

Each terrain render's `NEEDS` gains `LayerSpec::mask("void")` and calls `paint` after its map
content and before legend and title (L20). The contact sheet tiles these renders and needs no
change. `truth` adds a legend entry "void" (swatch `VOID`) only when `any(void)`, and draws each
side of kind `rim` (style `RIM`) or `wall` (style `WALL`) along the frame border from the
`FrameValue`. The colours and line styles are the builder's (§10); record them in the ledger.

- [ ] **Step 1: Write the failing tests:** `renders_paint_void` (each terrain render on the test
  world with a void block: every pixel whose centre lies in a void cell is `VOID`; without void the
  PNG bytes equal a run without the `void` call); `truth_lists_void_only_with_void`;
  `truth_draws_rim_and_wall_sides` (a pixel on the north border has `RIM`'s colour, on the east
  border `WALL`'s, on an `open` side neither); `base_stays_frame_exact`.
- [ ] **Step 2–4:** FAIL → implement → PASS (crate tests and `slow_maps_without_void`).
- [ ] **Step 5: Commit** `feat(generators): renders show the void and the frame sides`.

### Task 15: Package — `void` layer, `requires`, `frame.edges` (§5.9)

**Files:** Modify `crates/theos-maps/src/kind/{mod.rs, terrain.rs, settlement.rs, interior.rs}`,
`package/{mod.rs, table.rs, tests.rs}`, `tests/maps/floor.rs`.

```rust
// kind/mod.rs (L21)
pub(crate) struct Capability {
    pub name: &'static str,                 // theos_map_format::VOID
    pub layer: PackageLayer,                // VOID_LAYER
    pub used: fn(&World) -> bool,           // a cell of `void` is true
}
// KindTable gains: pub capabilities: &'static [Capability]   (terrain: [VOID]; others: [])
// package/table.rs
pub(crate) const VOID_LAYER: PackageLayer;  // "void", U8, Source::Mask,
                                            // legend [("0", "floor"), ("1", "void")],
                                            // "Mask of the cells that are not part of the floor"
```

`package::build`: after the kind's and optional layers, each used capability's layer and its
name in `requires`; `frame.edges = Some(sides)`, `outline`, `hole` from
`world.value::<FrameValue>("frame")` when present.

- [ ] **Step 1: Write the failing tests:**
  - `// AC: CE-81.1` `a_package_with_void_requires_it` (`package/tests.rs`): the module's terrain
    world plus a `void` with three true cells and a `FrameValue` → `manifest.requires ==
    ["void"]`, a layer entry `void` of `u8` with data 0/1 equal to the mask, `frame.edges` the
    value's sides; `theos_map_format::write` then `read` round-trips it.
  - `a_package_without_void_lists_no_capability`: all-false void → `requires` empty, no `void`
    entry, `frame.edges` present.
  - `// AC: CE-81.2` `frame_edges_hold_the_recipes_side_kinds` (`tests/maps/floor.rs`): run
    `api-small` seed 1; the read package's `frame.edges` is `{north: Wall, east: Wall, south:
    Open, west: Wall}`, no `outline`, no `hole`, `requires` empty, no `void` layer.
  - Settlement and interior packages carry no `edges` (existing settlement package test extended).
- [ ] **Step 2–4:** FAIL → implement → PASS (crate tests and `slow_maps_without_void`).
- [ ] **Step 5: Commit** `feat(generators): packages carry the floor frame`
  (`Refs: CE-81.1, CE-81.2`).

### Task 16: Child pre-run check (§5.12)

**Files:** Create `crates/theos-maps/src/child/void.rs`. Modify `child/{mod.rs, parent.rs
(ChildError), tests.rs}`, `api/run.rs`.

```rust
// child/parent.rs — ChildError gains
#[error("the window of `{feature}` reaches the parent's void at cell ({row}, {col})")]
WindowOverVoid { feature: String, row: usize, col: usize },
// child/void.rs (L22)
/// Refuses a child window (`origin_m`, `size_m` in the parent's frame) that overlaps a void cell
/// of the parent. A parent without a `void` layer passes.
pub(crate) fn check_window(parent: &ParentContext, origin_m: [f64; 2], size_m: [f64; 2]) -> Result<(), ChildError>;
```

Parent cells checked: rows `floor(oy / c) ..= ceil((oy + h) / c) − 1` clamped to the grid,
likewise columns (`c` the parent's `cell_m`), so only cells overlapping the window with positive
area. `run_inner` calls it after `plan` when `parent` and `plan.origin_m` are both present.

- [ ] **Step 1: Write the failing tests** (`child/tests.rs`, parents written with
  `child::test_support`'s synthetic packages plus a `void` layer and `requires = ["void"]`):
  `a_child_window_over_void_is_refused` (a town whose 1,600 m window covers one void cell →
  `WindowOverVoid` naming `town-1` and the cell); `a_window_beside_the_void_runs` (the void cell
  touches the window only along its edge → `Ok`); `a_parent_without_void_passes`.
- [ ] **Step 2–4:** FAIL → implement → PASS.
- [ ] **Step 5: Commit** `feat(generators): a child window may not reach the parent's void`.

## Part E — recipes, proofs, golden, finish

### Task 17: `ring-floor` and its tuning (§5.10)

**Files:** Create `crates/theos-maps/recipes/ring-floor.toml`. Modify `recipe/builtin.rs` (one
entry), `tests/maps/recipes.rs` (`BUILT_IN`, `TERRAIN`), `tests/maps/parity.rs` only if it lists
every built-in (it lists three; leave it).

Recipe (title "Ring floor (synthetic)", first line `# synthetic fixture (P31), not canon: a whole
small floor around the Bore`): `grid = [128, 128]`, `size_km = [8.0, 8.0]`; `grid` with four
`rim` sides, `outline = { centre = [0.5, 0.5], radius_km = 3.8 }`, `hole = { centre = [0.5, 0.5],
radius_km = 1.0 }`; the stage list of `fixture-small` (tectonics, geology, climate_model,
landscape_evolution, hydrology, ecology, elements, settlements, pois, resources, roads, sites,
travel) with: `settlements` `hub = true`; `pois` `chimes = 3`, `gates_down = 1`, `gates_up = 1`,
`hub_chime_max_min = 60`; no `[constraints]` needed beyond what is implied (add `features.ruin`
only if `ruins` is set).

Starting values (record every round in the ledger): `tectonics` `background_uplift = 3.3e-4`
plus six `dome` sources on a ring around the Bore (`at` = centre + 0.3 · (cos, sin) of 0°, 60°, …,
300°, `r = 0.12`, `rate = 1.5e-3`, `jitter = 0.02`), so the ridge lies between hole and outline
and land drains both ways; `hydrology` `river_q = 0.05`, `big_river_q = 0.5`; spacings of
`fixture-small` scaled to 8 km (`min_chime_sep_km = 1.5`, `chime_min_km_from_settlement = 0.6`).

- [ ] **Step 1: Write the test** `ring_floor_plans` (`tests/maps/recipes.rs`: plans; its merged
  constraints hold `features.chime [3, 3]`, `features.gate-down [1, 1]`, `features.gate-up
  [1, 1]`, `stages.settlements.hub [1, 1]`, `stages.travel.hub_chime_min [0, 60]`) and update
  `describe_lists_the_built_in_recipes` and `the_built_in_recipes_are_the_recipes_folder`.
- [ ] **Step 2: Run.** Expected: FAIL, then PASS after the recipe exists.
- [ ] **Step 3: Tune.** Write Task 18's two tests first (they are the bar). Each round:
  `cargo run -p theos-maps --release --example run -- ring-floor --seeds 1..8 --out <scratch>`
  (read the constraint table and the contact sheet), then
  `cargo nextest run -p theos-maps --profile slow --locked -E 'test(/slow_ring_floor/) |
  test(/slow_the_hub_chime/)'`. Knobs, in this order: `river_q` (more rivers), the dome ring's
  radius and rate (where the divide lies), `climate_model` precipitation, then the `pois` and
  `settlements` spacings (counts and the hub walk). Never change the frame, the circles, the counts
  or `hub_chime_max_min` (spec values).
- [ ] **Stop rule:** done when all eight seeds have a river line ending at the hole and one ending
  at the outline, and every run passes all its constraints. After 8 rounds without that, stop the
  task: record the per-seed table in the ledger and report to the controller, who proposes a spec
  change (a docs PR with the evidence, memory "propose spec changes"); never weaken a test or a
  spec value to pass. Record the release time of the eight runs (spec ruling 10: seconds, not
  minutes).
- [ ] **Step 4: Commit** `feat(generators): the synthetic ring-floor recipe`.

### Task 18: The ring-floor AC runs (§5.13)

**Files:** Modify `crates/theos-maps/tests/maps/floor.rs`, `tests/maps/support.rs` (a helper
`cell_of(point, cell_m, grid)` = `(floor(y / cell_m), floor(x / cell_m))` clamped).

- [ ] **Step 1: Write the tests** (each over seeds 1–8 of `ring-floor`, runs in threads as
  `parity.rs` does, packages read with `theos_map_format::read`):

  ```rust
  // AC: CE-81.1
  #[test]
  fn slow_ring_floor_keeps_the_void_empty() -> TestResult {
      for run in ring_floor_runs()? {                     // (seed, Package)
          let void = void_mask(&run.package)?;            // the `void` layer as Grid<bool>
          assert_eq!(run.package.manifest.requires, ["void"]);
          let (to_hole, to_outline) = rivers_reaching_the_void(&run.package)?;   // L24
          assert!(to_hole > 0 && to_outline > 0, "seed {}: {to_hole} / {to_outline}", run.seed);
          for f in &run.package.features.features {
              for cell in cells_of_geometry(f, &run.package)? {   // points, every LineString
                  assert!(!void[cell], "seed {} {:?} in void", run.seed, f.id);  // vertex, and
              }                                                   // every cell centre inside a Polygon
          }
          for (i, &r) in roads_layer(&run.package)?.iter().enumerate() {
              assert!(r == 0 || !void[i], "seed {}: road cell {i} in void", run.seed);
          }
      }
      Ok(())
  }
  ```

  - `// AC: CE-81.1` `slow_ring_floor_rivers_end_at_the_void`: for each `water`/`river` feature,
    no vertex cell is void; a line whose last vertex cell drains into the void (L24) ends there;
    no vertex but the last drains into the void (`flow_dir` 0 with a void neighbour).
  - `// AC: CE-81.4` `slow_the_hub_chime_lies_within_the_walk`: exactly one settlement feature has
    `"hub": true`; `summary.stages.travel.hub_chime_min ≤ 60`;
    `summary.stages.pois.hub_chime_walk_min ≥ summary.stages.travel.hub_chime_min` (the placement
    walk is an upper bound, §5.5); `results.pass` is true.
- [ ] **Step 2: Run** `cargo nextest run -p theos-maps --profile slow --locked -E
  'test(/slow_ring_floor/) | test(/slow_the_hub_chime/)'`. Expected: PASS (Task 17 tuned for it).
- [ ] **Step 3: Commit** `test(generators): the ring floor keeps its void empty`
  (`Refs: CE-81.1, CE-81.4`).

### Task 19: Golden hashes of the next minor; hearth-valley gates (§5.10, §5.11)

**Files:** Modify `crates/theos-maps/src/api.rs` (`VERSION`), `golden.rs` (`GOLDEN_RUNS` gains
`{ recipe: "ring-floor", seed: 1, inputs: &[], from: None }` after `hearth-valley`),
`tests/maps/golden.rs`, `tests/maps/recipes.rs` (`describe`'s version), `tests/maps/floor.rs`
(`PREVIOUS`), `crates/theos-map-format/src/manifest.rs` (`FORMAT_VERSION = "1.3"`, L9) and the
format tests that spell the written version. Create `tests/fixtures/golden/<VERSION>.toml` (by
`bless`).

- [ ] **Step 1: Pick the version.** `git fetch`; read `origin/main`'s `VERSION`. `1.2.0` →
  `1.3.0`, `PREVIOUS = "1.2.0"`; `1.3.0` (P30 merged first) → merge `main` into this branch only
  if this PR is next to merge, else take `1.4.0` now and re-check at merge time, with `PREVIOUS =
  "1.3.0"`. This is the last task that changes outputs; a later fix that changes outputs deletes
  the new file and records it again (before the PR merges only).
- [ ] **Step 2: Write the failing tests:**
  - `// AC: CE-77.1` `slow_outputs_match_the_golden_hashes_of_this_version` (existing): now the
    new file with the `ring-floor` run.
  - `// AC: CE-77.2` `a_changed_output_fails_the_golden_comparison` (existing): also alter the
    `void` hash of `ring-floor`'s `grid#0`; `compare` names `grid#0`.
  - `// AC: CE-77.1` `the_golden_runs_cover_a_floor_with_void`: `GOLDEN_RUNS` holds `ring-floor`
    seed 1, and its recorded `grid#0` has a `void` hash.
  - `// AC: CE-77.1` `every_package_hash_changes_with_the_version` (reads both files, no run):
    every run's `package` hash differs from `PREVIOUS`'s (generator and format versions are in
    the manifest).
  - `slow_maps_without_void_keep_the_previous_layers` (Task 5) points at `PREVIOUS` and passes:
    the standalone settlement (`village`) and interior (`choir-hall-ruin`) runs keep every layer
    and `features` hash; terrain runs differ only at `grid#0`.
  - `packages_are_written_as_format_1_3` (format crate); `a_1_1_package_still_reads`.
- [ ] **Step 3: Record** with `cargo run -p theos-maps --example bless`.
- [ ] **Step 4: Run** both crates' tests, the slow suite
  (`cargo nextest run -p theos-maps --profile slow --locked`). Expected: PASS, CE-28.5's
  `slow_built_in_recipes_stay_within_the_0_3_0_range` included and unchanged.
- [ ] **Step 5: Hearth-valley gates (§5.10):** `cargo run -p theos-maps --release --example run
  -- hearth-valley --seeds 1..8 --out <scratch>`; record per seed `features_gate_down_ok` and
  `features_gate_up_ok` in the ledger and the PR. If a seed misses a gate and the parity test's
  passing seeds fall below 0.3.0's two, stop and report (an AC conflict, `CLAUDE.md` "When to
  stop"); hearth-valley's placement may not be retuned in this phase (§5.10 "unchanged").
- [ ] **Step 6: Commit** `feat(generators): golden hashes <VERSION> with a floor frame`
  (`Refs: CE-77.1, CE-77.2`). In the PR, name each changed hash group with its cause (§5.11):
  every package (versions); terrain `grid#0` (frame value, `void`); children of terrain parents
  (parent hash); the new `ring-floor` run.
- [ ] **Step 7: Platforms** (after the PR is open): labels `windows` and `macos`; link the runs.

### Task 20: Finish and verification

**Files:** Modify `crates/theos-maps/README.md` (the floor frame, `sides`/`outline`/`hole`,
per-type counts and the hub, `ring-floor`, `placeable` for new placing stages, the capability
table for a new capability), `crates/theos-map-format/README.md` (`Sides`, `Circle`,
capabilities and `IMPLEMENTED_CAPABILITIES`), crate docs. `docs/status.md` only at PR time.

- [ ] **Step 1: READMEs** as listed.
- [ ] **Step 2: Contact sheet:** `cargo run -p theos-maps --release --example run -- ring-floor
  --seeds 1..8 --out <scratch>`; keep it for the PR (not committed, G10).
- [ ] **Step 3: Verify**, reading each output: `cargo fmt --all --check`;
  `cargo clippy -p theos-maps -p theos-map-format --all-targets --locked -- -D warnings`;
  `cargo nextest run -p theos-map-format -p theos-maps --locked`;
  `cargo nextest run -p theos-maps --profile slow --locked`;
  `cargo xtask ac-trace --phase P31` (CE-81.1–81.4 each with a passing test). `cargo xtask gate`
  on Windows runs once before the phase is claimed done (`CLAUDE.md`), by the controller.
- [ ] **Step 4: Commit** `docs(generators): floor frame and places guides`.

---

## After the build

The theos-phase skill continues: the final review loop (fresh whole-branch reviewers on the most
capable model with this plan, the spec, G1–G16, G19, G20, CE-81, CE-77 and every earlier finding;
cap 5), verification, then the PR `feat(generators): floor frame and places (P31)` with every
ruling of spec §9 and this plan (L1–L25), the hash groups, the hearth-valley gate table, the
ring-floor timing and contact sheet, and the `windows` and `macos` labels. `docs/status.md`: P31
row and, under Needs Jann, the child-map limit (§5.12) and gap 6's doc note. The PR touches no
protected path, so auto-merge is allowed once CI is green.

## Spec gaps found while planning

Recorded for the PR; the spec is not changed on this branch.

1. **Format version swap (§5.9).** "If P31's build merges before P30's, the two swap numbers in
   the build PRs": swapping would rewrite `docs/map-package.md` (protected) inside an
   implementation PR (hard rule 3). Ruling L9: the crate writes `"1.3"` in either order; the
   document stays as merged. If P31 merges first, no package ever says 1.2 before P30's additions
   exist, and P30 keeps writing 1.3.
2. **Which hashes change (§5.11).** The spec says terrain layer hashes change "from `grid` on".
   The golden file records per stage only the layers that stage wrote (`grid#0` holds `fixed` and
   `frame`, 1.2.0.toml), and without void every later layer is computed as before. Ruling L23: the
   test asserts that every terrain layer after `grid#0` and every `features` hash stays — the
   stricter form of §5.10's "drainage, placement and metrics are unchanged".
3. **The placement-time walk is not observable (§5.13 CE-81.4).**
   `slow_the_hub_chime_lies_within_the_walk` compares the placement walk with the final one, but
   no value carries the placement walk out of `pois`, and recomputing it from package layers
   (stored as `f32`) is not exact. Ruling L15: `pois` reports `hub_chime_walk_min`.
4. **`gate-up` without `gate-down` (§5.5).** The rule "far from the first `gate-down`" has no
   anchor when `gates_down = 0`, a case P08 could not express. Ruling L13.
5. **`placeable` with `edge_margin = 0` (§5.3).** "At least the margin from every void cell" keeps
   void cells themselves at margin 0 (distance 0 ≥ 0), and `edge_margin` may be 0
   (`in_closed_open(0, 0.5)`). Ruling L10.
6. **`flow_dir` at the void (§5.4).** The spec gives 0 to "cells that drain into the void";
   `docs/map-package.md` §4.4's `flow_dir` row names only cells that drain off the map and terminal
   lake bottoms. Ruling L17 follows the spec; the doc row needs "and cells that drain into the void
   (1.3)" in a later docs PR (listed under Needs Jann). It also removes the receiver the CE-81.1
   river test would read, hence L24.
7. **`Stage`'s default method (§5.6, §6.1).** Every stage gets `Stage` from `TypedStage`'s blanket
   impl, so the default on `Stage` is never used by a real stage; both traits get the method as
   specified, and the blanket impl forwards it (Task 2).
8. **The recipe tests' `travel` stub (§6.1 `Plan.walk_model`).** `recipe/test_stages.rs` registers
   a `travel` stage with empty parameters; "built from the planned `travel` stage's parameters"
   cannot downcast those. Ruling L4: `None` then.
9. **`hub_chime_max_min` without a hub settlement.** The spec validates `chimes ≥ 1` and the
   presence of `travel`, not that a `settlements` stage sets `hub = true`. Not added: such a run
   fails `stages.travel.hub_chime_min` (absent), which is the spec's failure path (L14).
10. **`a_hub_without_reach_fails_its_constraints` (§5.13).** On real terrain the hub's own cell
    usually has a positive Chime score and a walk of 0, so "no cell in reach" needs a constructed
    world; Task 8 tests it on `pois`'s unit world and evaluates the implied constraints directly.
