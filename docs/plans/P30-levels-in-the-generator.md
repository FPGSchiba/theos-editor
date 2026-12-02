# P30 Levels in the Generator Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Stacked levels in `theos-maps`: layers addressed by level and name in the world, the `Stage` contract and the runner, and indoor floors whose rooms lie on two or more levels joined by stairs, ladders, lifts and drops, proven playable across levels.

**Architecture:** The core change (spec §5.2) keys the `World` by `theos_map_format::LayerKey`, gives `LayerSpec` a `Scope` and `Stage` a `LevelRuns`, and makes the runner run `EachLevel` stages once per level with the key `<key>@<L>`. A map without levels resolves every key, stream, golden key and summary path as today (spec §5.3). The interior kind then gets a level coordinate in `rooms::Cell`, `Passage::Link`, four link rules, per-level `space` and `cover`, and an analysis across levels.

**Tech Stack:** Rust 2024 (toolchain from `rust-toolchain.toml`); `theos-map-format` (`Level`, `LayerKey`, `check_name`); P08's and P34's `theos-maps` (Stage contract, `Grid`, `StageRng`, `kernels::{labels, paths}`, `rooms`, interior stages, features, renders on `tiny-skia`); `serde`, `toml`, `serde_json`; `thiserror`, `tracing`. No new crate.

**Spec:** `docs/specs/phases/P30-levels-in-the-generator.md` (read it with this plan; § numbers below refer to it).

## Global Constraints

Umbrella G1–G20, verbatim:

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
- **G17** Branches, commits, PR titles, versions and tags follow `CONTRIBUTING.md`; releases
  follow `docs/release.md`. One product version for all crates; tags only from the pipeline.
- **G18** UI references are the HTML files in `docs/ui/screens/` (built only from
  `design/theos-ui/`); the PNG files next to them are previews rendered from that HTML.
- **G19** Positions on maps are fractions of a map version's frame (x east, y south, origin
  north-west); metres are derived from the frame. Pins and cameras live in the map record's body,
  never on the placed record (`docs/specs/data-model.md` §9.6–9.7).
- **G20** Map generation is deterministic: the same generator version, recipe, seed and inputs
  give the same package bytes and layers on every platform of G2. Canon maps are baked into
  packages (`docs/map-package.md`) and shipped, never regenerated in the game (decision 0003).

Phase ACs, verbatim:

**CE-79 Indoor floors**
- CE-79.1 An indoor-floor recipe builds an interior with at least two stacked levels: the frame
  lists the levels, every layer and feature carries its level, and stairs, ladders, lifts and drops
  connect levels.
- CE-79.2 The playability analysis covers paths across levels: every room is reachable from the
  start, lock and key are solvable, and drops go one way only.
- CE-79.4 The golden hashes of CE-77.1 cover an indoor floor with levels.

Project rules every task keeps (CLAUDE.md):
- Engineering directives: (1) maintainability first, one job per module, a new rule or check is one module plus one registry line; (2) existing tools and crates before custom code (here: the format's `Level`, `LayerKey` and `check_name`, P08's kernels, P34's `rooms`); (3) when review fixes keep leaking, change the approach; (4) the gate catches everyday shortcuts and never flags ordinary code.
- No `unwrap`/`expect` outside tests. Public items documented. Tests carry `// AC: <id>` where they prove an AC. A test whose name has a segment starting with `slow_` runs only in the slow profile (`docs/gate.md`); name a test so only if it takes over 10 s in a local release build.
- No protected path changes on this branch (`docs/**` except `docs/plans/` and `docs/status.md`).
- Subagents never push. Commits are Conventional Commits with `Refs:` and `Phase: P30` footers and the Claude trailer; the summary starts lower case.

## Before Task 1: the build gate (spec §7)

- [x] Gate passed 29 Nov 2026: P29 merged (#79) and P31's spec merged (#83, §6.1 names every change to the shared types: `Stage`/`TypedStage::implied_constraints`, `StageContext::walk_model()`, `Plan` merged constraints and `walk_model`, runner hands the walk model on; `World`, `MapFrame`, `LayerSpec` unchanged). P31's code is not on `main` yet; whichever build merges second merges `main` and keeps the other's additions (the walk model is map-scoped and the same for every level; implied constraints come once per stage, not per level). P31 takes format 1.3 and P30 1.2; if P31's build merges first, the two swap numbers in their build PRs.
- [ ] (was) P29 is on `main` (#79, merged). Check that P31's build PR is merged, or that P31's spec (PR #83) is merged and names its changes to `World`, `LayerSpec`, `Stage`, `StageContext`, `Plan` and the runner. Until then no build task starts; stop and report.
- [ ] P31's spec as proposed adds `Stage::implied_constraints` (a default method on `Stage` and `TypedStage`) and `StageContext::walk_model()`, both additive, plus `void`/`fixed` and `frame` value changes in `grid`. If they are on `main`, Task 2 and Task 4 keep them (the blanket impl forwards both; a child context hands on the walk model) and Task 1's byte check uses `main`'s golden version as it then is.
- [ ] Branch state: `phase/P30-levels-in-the-generator` is reset only by merging current `origin/main` (merge, never rebase) right before Task 1. Merge nothing of another phase early; afterwards merge `main` only when the PR is next in line.

## Name mapping (spec → code)

- Spec §5.2 item 11's `write_at` is the `_at` form of `StageContext::write(name, layer)`; the typed reads are `f64`, `u8`, `mask`, `u32`, `value::<T>` with `_opt` forms and the takes `take_f64`, `take_u8`, `take_mask`, `take_u32`, `take_value`, `take_value_or_default`, `take_f64_opt`. Each gains an `_at` form whose first argument is `level: Option<&str>`.
- `StageContext::written()` returns `&BTreeSet<String>` today; it becomes `&BTreeSet<LayerKey>`. `finish` and the ancestors' written sets use `LayerKey` too.
- The per-kind render table is `crate::render::interior::RENDERS` (`Render { name, role, draw, needs }`); "marked per-level" (§5.2 item 20) is a new field `per_level: bool` on `Render`.
- Summary paths are checked by `constraints::is_known_path(path, kind, stages)`; item 13's per-level paths need the plan's levels there: its signature gains `levels: &[Level]`.
- Spec §5.9 draws link patch positions from `sub_rng("links")`, but an `EachLevel` run's `sub_rng` carries `@<L>`, so the two levels would draw differently; Task 10 adds `StageContext::map_sub_rng` (the key without the level) for draws both levels must share.
- Spec §5.11 lists `links` among the interior's package layers; it is packaged only on maps with levels (`KindTable::level_layers`), so §5.3's byte identity holds.
- "Earlier golden runs reproduce" (§5.3, §5.15): the package bytes hold the generator version, so across versions only the per-stage layer hashes and the `features` hash are compared; the package hash is compared only within one version.

## Review Focus

The five uncovered input classes most likely to bite, each pinned by a test in its owning task:

1. A `Once` stage reads a level layer through the plain accessor on a map with levels: it must fail with `StageError::NoLevel`, never silently read level `None` (Task 3: `plain_read_of_level_layer_in_once_run_is_no_level`).
2. A level id that equals a layer name or holds a slash would collide with `<L>/<name>` golden keys and `layers/<L>/` paths: the loader refuses it through the format's name check (Task 4: `levels_refuse_bad_ids`).
3. `stair` meets a vertical neighbour that a smaller upper envelope disabled: no match there, no panic (Task 8: `stair_skips_disabled_vertical_neighbour`).
4. A level reached only by a drop: playable, and the drop check must still hold for every drop into it (Task 11: `level_reached_only_by_drop`).
5. Adding a fourth level to a recipe leaves the lower three levels' `space` streams unchanged (Task 5: `adding_a_level_keeps_other_levels_streams`).

---

## Part A — levels in the core

### Task 1: World keyed by level and name, and the one-level byte check

**Model:** most capable (the byte-identity of every earlier golden run hangs on it).

**Files:**
- Create: `crates/theos-maps/src/world/levels.rs` (`LevelView`, level checks)
- Modify: `crates/theos-maps/src/world/mod.rs`, every caller of `World::names()`/`World::get()` whose meaning changes (none should: they mean level `None`)
- Test: `crates/theos-maps/src/world/mod.rs` (`#[cfg(test)]`), `crates/theos-maps/tests/maps/golden.rs`

**Interfaces:**
- Produces:
  - `World { frame: MapFrame, levels: Vec<Level>, layers: BTreeMap<LayerKey, Layer> }`;
  - `pub fn with_levels(frame: MapFrame, levels: Vec<Level>) -> World`; `World::new(frame)` = no levels;
  - `pub fn levels(&self) -> &[Level]`;
  - `pub fn at(&self, level: Option<&str>) -> LevelView<'_>` with `get`, `f64`, `u8`, `mask`, `u32`, `value::<T>` (same signatures as `World`'s);
  - `pub fn insert_at(&mut self, level: Option<&str>, name: &str, layer: Layer) -> Result<(), WorldError>`; `pub fn remove_at(&mut self, level: Option<&str>, name: &str) -> Option<Layer>`;
  - `pub fn keys(&self) -> impl Iterator<Item = &LayerKey>`; `names()` yields map layers only;
  - `WorldError::UnknownLevel { level: String }`.
- `MapFrame` does not change.

- [ ] **Step 1: Write failing tests** in `world/mod.rs`:
  - `insert_at_refuses_an_unknown_level`: `with_levels` over `ground`, `upper`; `insert_at(Some("cellar"), …)` → `UnknownLevel`; `insert_at(Some("upper"), …)` with the wrong shape → `Shape`;
  - `level_view_reads_its_own_key`: the same name on `None`, `ground`, `upper` holds three different grids; `at(Some("upper")).mask(name)` returns the upper one; `world.mask(name)` the `None` one;
  - `keys_order_by_level_then_name`: `keys()` yields `(None, a)`, `(None, b)`, `(ground, a)`, `(upper, a)`; `names()` yields `a`, `b`.
- [ ] **Step 2:** Run `cargo nextest run -p theos-maps world::`. Expected: FAIL (no `with_levels`).
- [ ] **Step 3:** Implement in `world/mod.rs` and `world/levels.rs`. The name-only methods delegate with `None`.
- [ ] **Step 4:** Run `cargo nextest run -p theos-maps world::`. Expected: PASS.
- [ ] **Step 5: The one-level byte check.** `VERSION` stays as on `main` until Task 14, so the existing golden tests are the check: run `cargo nextest run -p theos-maps --test maps golden` and `cargo nextest run -p theos-maps --profile slow --test maps golden`. Expected: PASS, every hash equal. Every later task of Part A and Part B ends with the same two commands.
- [ ] **Step 6:** Commit `refactor(generators): the world keyed by level and name (P30)` with `Refs: CE-79.1`.

### Task 2: `Scope`, `LevelRuns` and the stage declarations

**Model:** cheapest that fits (mechanical, defaults keep every stage unchanged).

**Files:**
- Create: `crates/theos-maps/src/stage/scope.rs`
- Modify: `crates/theos-maps/src/stage/{mod.rs,layer_spec.rs,typed.rs}`

**Interfaces:**
- Produces:
  - `pub enum Scope { Map, Level }` (`Debug, Clone, Copy, PartialEq, Eq`);
  - `pub enum LevelRuns { Once, EachLevel }` (same derives);
  - `LayerSpec { name, kind, optional, scope: Scope }`; every constructor gives `Scope::Map`; `pub const fn per_level(self) -> Self`;
  - `Stage::levels(&self) -> LevelRuns`; `TypedStage::LEVELS: LevelRuns = LevelRuns::Once`, forwarded by the blanket impl as `RUNS` is.

- [ ] **Step 1: Write failing tests:**
  - `per_level_sets_scope_and_keeps_the_rest` in `layer_spec.rs`: `LayerSpec::mask("walkable").per_level()` has `scope == Scope::Level`, `optional == false`; `LayerSpec::f64("h").optional().per_level()` keeps `optional`; a `const` built with `per_level()` compiles;
  - `typed_stage_levels_default_is_once` in `typed.rs`: a test stage without `LEVELS` gives `Stage::levels() == LevelRuns::Once`; one with `const LEVELS = LevelRuns::EachLevel` gives `EachLevel`.
- [ ] **Step 2:** Run `cargo nextest run -p theos-maps stage::`. Expected: FAIL.
- [ ] **Step 3:** Implement. Existing `LayerSpec { .. }` literals in tests gain `scope: Scope::Map`.
- [ ] **Step 4:** Run `cargo nextest run -p theos-maps`. Expected: PASS; golden tests unchanged (Task 1 Step 5).
- [ ] **Step 5:** Commit `feat(generators): layer scopes and per-level runs in the stage contract (P30)` with `Refs: CE-79.1`.

### Task 3: Level resolution and `_at` accessors in `StageContext`

**Model:** mid-tier.

**Files:**
- Create: `crates/theos-maps/src/stage/context/levels.rs`
- Modify: `crates/theos-maps/src/stage/context.rs`, `crates/theos-maps/src/stage/context/layers.rs`, `crates/theos-maps/src/stage/error.rs`
- Test: `crates/theos-maps/src/stage/context/tests.rs`

**Interfaces:**
- Consumes: Task 1's `World`, Task 2's `Scope`.
- Produces:
  - `StageContext::new(..)` gains `level: Option<&str>` (the run's level; `None` for `Once` runs and maps without levels); `pub fn level(&self) -> Option<&str>`; `pub fn levels(&self) -> &[Level]`;
  - `fn resolve(&self, spec: &LayerSpec) -> Result<LayerKey, StageError>` implementing spec §5.2 item 9's table;
  - an `_at(level: Option<&str>, name: &str, …)` form of every reader, optional reader, take and `write` (name mapping above);
  - `StageError::NoLevel { stage: String, layer: String }`, `StageError::UnknownLevel { stage: String, level: String }`;
  - `written()` → `&BTreeSet<LayerKey>`; `finish` checks required level-scoped writes on `level()` for a level-bound context and on every level for an unbound one on a map with levels.

- [ ] **Step 1: Write failing tests** in `context/tests.rs`, one per cell of §5.2 item 9's table plus:
  - `map_spec_resolves_to_none_everywhere`;
  - `level_spec_without_levels_resolves_to_none`;
  - `level_spec_in_each_level_run_resolves_to_its_level`;
  - `plain_read_of_level_layer_in_once_run_is_no_level` (Review Focus 1): `Once` context on a world with `ground`, `upper`; `ctx.mask("walkable")` on a level-scoped spec → `NoLevel { layer: "walkable", .. }`;
  - `at_forms_reach_any_level_and_refuse_unknown`: `mask_at(Some("upper"), ..)` reads upper; `mask_at(Some("cellar"), ..)` → `UnknownLevel`; `mask_at(Some("upper"), ..)` on a map-scoped spec → `Undeclared`;
  - `finish_on_once_run_needs_every_level`: a `Once` stage that wrote `walkable` on `ground` only → `NotWritten`; an `EachLevel` context on `ground` that wrote it there → `Ok`; an optional level write left out on one level → `Ok`;
  - `child_context_inherits_level`: `child(..)` keeps `level()`.
- [ ] **Step 2:** Run `cargo nextest run -p theos-maps stage::context`. Expected: FAIL.
- [ ] **Step 3:** Implement. Declaration and kind checks stay in `check_declared`; resolution comes after them.
- [ ] **Step 4:** Run `cargo nextest run -p theos-maps`. Expected: PASS; golden tests unchanged.
- [ ] **Step 5:** Commit `feat(generators): level-bound stage contexts (P30)` with `Refs: CE-79.1`.

### Task 4: `[[levels]]` in recipes, the plan and its checks

**Model:** mid-tier.

**Files:**
- Create: `crates/theos-maps/src/recipe/levels.rs`
- Modify: `crates/theos-maps/src/recipe/{schema.rs,plan.rs}`, `crates/theos-maps/src/kind/{mod.rs,terrain.rs,settlement.rs,interior.rs}`, `crates/theos-maps/src/constraints.rs`, `crates/theos-maps/src/runner/memory.rs`
- Test: `crates/theos-maps/src/recipe/plan/tests.rs`, `crates/theos-maps/src/runner/tests.rs`

**Interfaces:**
- Produces:
  - `Recipe::levels: Vec<theos_map_format::Level>` (`#[serde(default)]`, TOML `[[levels]]` with `id`, `elevation_m`, `name`);
  - `pub(crate) fn check_levels(levels: &[Level], kind: &KindTable) -> Result<(), PlanError>` in `recipe/levels.rs` with the refusals of §5.2 item 14 (the elevation lattice check reuses the 1/16 m check P34's loader uses for cell sizes);
  - `KindTable::levels: bool`: `interior` true, `terrain` and `settlement` false;
  - `Plan::levels: Vec<Level>`;
  - the order check keeps `(LayerKind, Scope)` per name; a scope mismatch fails like a kind mismatch; an `EachLevel` stage with a map-scoped write is refused, naming the stage and the layer;
  - `is_known_path(path, kind, stages, levels: &[Level])`: for an `EachLevel` stage, `stages.<id>.<L>.<metric>` for each listed `L` (and `stages.<id>.<metric>` only without levels);
  - `estimate` counts a level-scoped spec × `max(1, levels.len())`.

- [ ] **Step 1: Write failing tests** in `plan/tests.rs`:
  - `levels_parse_into_the_plan`: an interior recipe with `lower` (−6), `ground` (0), `upper` (6) gives `plan.levels` in that order;
  - `levels_refused_for_terrain_and_settlement`;
  - `levels_refuse_bad_ids` (Review Focus 2): ids `Upper`, `a/b`, a repeated `ground`, and one level only are each refused, the message naming the id or the count;
  - `levels_refuse_bad_elevations`: equal elevations, falling ones, `elevation_m = 0.03` (off the 1/16 m lattice) are refused;
  - `order_check_refuses_scope_mismatch`: a test stage writing `walkable` per level and a later one reading it map-scoped → error naming both;
  - `each_level_stage_may_not_write_a_map_layer`;
  - `per_level_summary_paths_are_known`: with levels, `stages.<each_level_stage>.upper.<metric>` is known and `stages.<each_level_stage>.<metric>` is not; without levels the reverse.
  - In `runner/tests.rs`: `memory_estimate_counts_level_layers_per_level`: the same plan with three levels estimates three times its level-scoped bytes.
- [ ] **Step 2:** Run `cargo nextest run -p theos-maps recipe:: runner::`. Expected: FAIL.
- [ ] **Step 3:** Implement. The test stages live in `recipe/test_stages.rs`.
- [ ] **Step 4:** Run `cargo nextest run -p theos-maps`. Expected: PASS; golden tests unchanged.
- [ ] **Step 5:** Commit `feat(generators): levels in recipes and plans (P30)` with `Refs: CE-79.1`.

### Task 5: The runner's per-level loop and golden keys

**Model:** most capable (determinism and golden keys).

**Files:**
- Create: `crates/theos-maps/src/runner/levels.rs`
- Modify: `crates/theos-maps/src/runner/mod.rs`, `crates/theos-maps/src/runner/seed.rs`
- Test: `crates/theos-maps/src/runner/tests.rs`

**Interfaces:**
- Consumes: Tasks 1–4.
- Produces:
  - `execute` builds `World::with_levels(plan.frame, plan.levels.clone())`;
  - an `EachLevel` stage runs bottom to top, one `run_stage` (with `catch_unwind`), one `checks` and one `metrics` per level; context key `<key>@<L>`; progress `stage` and `StageFinding::stage` named `<id>@<L>`; metrics recorded under label `<label>.<L>`; on a map without levels one run with key `<key>`, label `<label>` as today;
  - `hash_writes` keys a level layer `<L>/<name>` and a map layer `name`; one `GoldenStage` per planned stage holding every level's layers; a `Once` stage's level-scoped writes are hashed on every level;
  - seeding writes map layers only.

- [ ] **Step 1: Write failing tests** in `runner/tests.rs` with test stages on a two-level plan:
  - `each_level_stage_runs_once_per_level_bottom_to_top`: a recording stage sees `level()` = `ground` then `upper`, keys `probe#0@ground`, `probe#0@upper`;
  - `each_level_stage_without_levels_runs_once_with_plain_key`;
  - `golden_keys_carry_the_level`: the `GoldenStage` of a per-level writer has `ground/walkable` and `upper/walkable`; a map write stays `room_graph`;
  - `per_level_metrics_land_under_the_level`: summary holds `stages.probe.upper.rooms`;
  - `a_failing_level_names_it`: an error finding on `upper` fails the run with stage `probe@upper`;
  - `adding_a_level_keeps_other_levels_streams` (Review Focus 5): a stage that writes its first `rng()` draw per level gives the same value for `ground` and `upper` in a two-level and a three-level plan.
- [ ] **Step 2:** Run `cargo nextest run -p theos-maps runner::`. Expected: FAIL.
- [ ] **Step 3:** Implement in `runner/levels.rs`; `execute` calls it per planned stage.
- [ ] **Step 4:** Run `cargo nextest run -p theos-maps` and both golden commands (Task 1 Step 5). Expected: PASS, every earlier hash equal.
- [ ] **Step 5:** Commit `feat(generators): the runner runs stages per level (P30)` with `Refs: CE-79.1, CE-79.4`.

### Task 6: Package, features and renders per level

**Model:** mid-tier.

**Files:**
- Modify: `crates/theos-maps/src/package/mod.rs`, `crates/theos-maps/src/features/output.rs`, `crates/theos-maps/src/render/mod.rs` (`Render::per_level`), `crates/theos-maps/src/render/interior/mod.rs` (`base`, `blueprint` per level), `crates/theos-maps/src/api/run.rs` (output names)
- Test: `crates/theos-maps/src/package/tests.rs`, `crates/theos-maps/src/render/tests.rs`

**Interfaces:**
- Produces:
  - on a plan with levels, `package::build` writes `frame.levels` from `plan.levels` and every kind-table layer once per level (`LayerKey { level: Some(L), .. }`, `LayerEntry::level = Some(L)`, file `layers/<L>/<name>.<dtype>` by the format's writer), reading it through `world.at(Some(L))`;
  - `features::output` sets `properties.level` on every feature on a map with levels; a feature without a level there is an error (`FeaturesError::LevelMissing { id }`);
  - `Render::per_level: bool`; a per-level render is drawn once per level with `World::at(Some(L))` and named `<name>-<L>`; others once. Without levels, names as today.

- [ ] **Step 1: Write failing tests:**
  - `package_with_levels_writes_each_layer_per_level` (`// AC: CE-79.1`) in `package/tests.rs`: a two-level world with the interior layers on both levels gives a manifest whose `frame.levels` lists both, entries carrying `level`, files under `layers/<L>/`; `theos_map_format` reads it back;
  - `package_without_levels_is_unchanged`: the existing package tests pass unchanged (no new assertion; listed so the reviewer checks it);
  - `per_level_render_names` in `render/tests.rs`: with `ground`, `upper` the outputs hold `base-ground`, `base-upper`, `blueprint-ground`, `blueprint-upper`, `graph`, and no `base`.
- [ ] **Step 2:** Run `cargo nextest run -p theos-maps package:: render::`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `cargo nextest run -p theos-maps` and both golden commands. Expected: PASS.
- [ ] **Step 5:** Commit `feat(generators): packages, features and renders per level (P30)` with `Refs: CE-79.1`.

## Part B — interiors on stacked levels

### Task 7: The stacked lattice, `Cell::level`, links and `validate`

**Model:** mid-tier.

**Files:**
- Create: `crates/theos-maps/src/rooms/link.rs`
- Modify: `crates/theos-maps/src/rooms/{graph.rs,lattice.rs,solve.rs,mod.rs}`
- Test: next to the code

**Interfaces:**
- Produces:
  - `Cell { level: u8, row: u16, col: u16 }`, ordered by (level, row, col); serde omits `level` when 0 (`skip_serializing_if`, `default`);
  - `Cell::touches` (flat neighbours, same level) and `Cell::above_below(self, other) -> bool` (same row, col; levels differ by 1);
  - `pub enum LinkKind { Stair, Ladder, Lift }` (lower case in JSON); `Passage::Link(LinkKind)`;
  - `Lattice::enabled: Vec<Vec<bool>>` indexed `[level][row · cols + col]`; `Lattice::is_enabled(Cell)` reads the cell's level; `enable_inside(level: u8, envelope: &Grid<bool>)`;
  - `GraphError` gains `RoomOnTwoLevels { room }`, `LinkNotVertical { a, b }`, `FlatNotAdjacent { a, b }`, `DropUpward { a, b }`, `DuplicateConnection { a, b }`;
  - `solve`'s `passable` and `mark_locked`: links pass both ways; drops only from `from`.

- [ ] **Step 1: Write failing tests:**
  - `one_level_graph_json_is_unchanged` in `graph.rs`: a graph with every cell on level 0 serialises without any `"level"` key, byte-equal to a fixture string taken from `main`'s `canonical_json` of the same graph;
  - `validate_level_rules`: one case per new `GraphError` (a hall on levels 0 and 1; a `Link` between flat neighbours; an `Open` between vertical neighbours; a cross-level `Drop` whose `from` is the lower room; two connections on one pair);
  - `links_pass_both_ways_drops_fall` in `solve.rs` (`// AC: CE-79.2`): start on level 0, goal on level 1 reached only by a stair → solvable; the same graph with the stair replaced by a drop from the goal down to the start → the goal is unreachable (`Unsolvable`), so a drop is never passed upward;
  - `mark_locked_through_links`: a room above a stair behind a locked door is `locked`.
- [ ] **Step 2:** Run `cargo nextest run -p theos-maps rooms::`. Expected: FAIL.
- [ ] **Step 3:** Implement; P34's callers build `Cell { level: 0, .. }`.
- [ ] **Step 4:** Run `cargo nextest run -p theos-maps` and both golden commands. Expected: PASS (one-level interiors unchanged).
- [ ] **Step 5:** Commit `feat(generators): rooms on stacked levels (P30)` with `Refs: CE-79.2`.

### Task 8: Level-aware rules, `stair` and `lift`

**Model:** mid-tier.

**Files:**
- Create: `crates/theos-maps/src/stages/interior/rules/{stair.rs,lift.rs}`
- Modify: `crates/theos-maps/src/stages/interior/rules/mod.rs` (two lines), `crates/theos-maps/src/stages/interior/mission_core.rs` (vertical neighbours, the `level` parameter), each existing rule's params (optional `level`), `rules/testkit.rs` (a two-level lattice)

**Interfaces:**
- Produces:
  - `MissionState::vertical_free(&self, c: Cell, direction: Direction) -> Vec<Cell>` with `enum Direction { Up, Down, Any }`; match order is (level, row, col), then room id;
  - a shared `LevelFilter` param (`level = "upper"` or `level = ["ground", "upper"]`), resolved to level indices against the plan's levels; `main_cycle`'s `level` = its start and goal level (default the lowest);
  - `stair`: params `direction`, `kind` (`"stair"` | `"ladder"`, default stair), `count`, `level`; result per §5.8's table;
  - `lift`: params `span` (≥ 2), `count`, `level` (the lowest level of the span); `lift`-type room per level, `Link(Lift)` between consecutive ones, an open door to an existing flat neighbour where one exists.

- [ ] **Step 1: Write failing tests** on the testkit's two- and three-level lattices:
  - `stair_links_vertical_neighbours` (`// AC: CE-79.1`): one application from a ground room makes an upper room joined by `Link(Stair)`; `kind = "ladder"` makes `Link(Ladder)`; the graph validates and solves;
  - `stair_skips_disabled_vertical_neighbour` (Review Focus 3): with the upper envelope disabling the cell above the only room, `matches` is empty and the mission counts the shortfall;
  - `lift_spans_three_levels` (`// AC: CE-79.1`): `span = 3` gives three lift rooms joined by two `Link(Lift)`; with the middle cell taken there is no match in that column;
  - `level_filter_restricts_matches`: `leaf` with `level = "upper"` only attaches to upper rooms;
  - `main_cycle_on_upper_level`: `level = "upper"` puts start and goal there.
- [ ] **Step 2:** Run `cargo nextest run -p theos-maps stages::interior::rules`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `cargo nextest run -p theos-maps` and both golden commands. Expected: PASS.
- [ ] **Step 5:** Commit `feat(generators): stair and lift rules (P30)` with `Refs: CE-79.1`.

### Task 9: Rules `drop_shaft` and `level_cycle`

**Model:** mid-tier.

**Files:**
- Create: `crates/theos-maps/src/stages/interior/rules/{drop_shaft.rs,level_cycle.rs}`
- Modify: `crates/theos-maps/src/stages/interior/rules/mod.rs` (two lines)

**Interfaces:**
- Consumes: Task 8's `vertical_free`, `LevelFilter`; P34's `later_order`.
- Produces: `drop_shaft` (params `min_route`, `count`, `level`) and `level_cycle` (params `min_arc`, `back` = `"stair"` | `"drop"`, `count`, `level`), per §5.8's table.

- [ ] **Step 1: Write failing tests:**
  - `drop_shaft_falls_to_an_earlier_room` (`// AC: CE-79.2`): the drop's `from` is the upper room, the lower room is earlier in `later_order`, the graph solves and `unsafe_drops` is empty;
  - `drop_shaft_needs_min_route`: no match when the rooms' route is shorter than `min_route`;
  - `level_cycle_adds_a_cross_level_loop`: after one application the graph's cycle count minus the levels' own cycles is 1;
  - `level_cycle_back_drop_on_locked_main`: applied where u–v is the main cycle's locked connection, the graph still solves (the guard does not undo it).
- [ ] **Step 2:** Run `cargo nextest run -p theos-maps stages::interior::rules`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `cargo nextest run -p theos-maps`. Expected: PASS.
- [ ] **Step 5:** Commit `feat(generators): drop shaft and level cycle rules (P30)` with `Refs: CE-79.2`.

### Task 10: Stages per level, link patches, and cover

**Model:** mid-tier.

**Files:**
- Create: `crates/theos-maps/src/stages/interior/links.rs` (patch placement and carving)
- Modify: `crates/theos-maps/src/stages/interior/{envelope.rs,space.rs,space_core.rs,cover.rs,cover_core.rs,mission.rs}`, `crates/theos-maps/src/stage/context.rs` (`map_sub_rng`), `crates/theos-maps/src/kind/{mod.rs,interior.rs}` (`level_layers`), `crates/theos-maps/src/package/{mod.rs,table.rs}` (`INTERIOR_LEVEL_LAYERS` = `links` with its legend)

**Interfaces:**
- Produces:
  - `envelope`: `Once`; writes `envelope` (`.per_level()`) and `lattice` (map); params gain `level: BTreeMap<String, OutlineParams>` (`[stage.level.<L>]`), defaulting to the lowest level's outline;
  - `space`, `cover`: `const LEVELS = LevelRuns::EachLevel`; their raster writes and `doors` are `.per_level()`; `space` writes `links` (u8, per level) and reports metrics `rooms` and `footprint_used_pct`;
  - `space` params `stair_m`, `lift_m`, `shaft_m` (whole raster cells, `check_frame` against the pitch so patch + stubs fit the block);
  - `links::place(block: BlockRect, stubs: &[Cell], size: (u32, u32), rng: &mut StageRng) -> Option<PatchRect>`, a pure function; both levels' runs of `space` must compute the same patch, so its ties come from `ctx.map_sub_rng(&format!("links/{a}-{b}"))`, a new `StageContext::map_sub_rng(&self, purpose: &str) -> StageRng` keyed `<key without @L>/<purpose>` (the spec's `sub_rng("links")` would differ per level; see "Name mapping");
  - `space` declares `links` as an optional level-scoped write and writes it only on a map with levels; `KindTable` gains `level_layers: &'static [PackageLayer]` (interior: `links`), packaged only when `plan.levels` is not empty, so one-level interiors keep their stage and package hashes.
  - `links` legend: 0 none, 1 stair, 2 ladder, 3 lift, 4 drop shaft, 5 drop landing.
- [ ] **Step 1: Write failing tests:**
  - `link_patches_match_across_levels` (`// AC: CE-79.1`): on a two-level fixture graph with a stair, a ladder, a lift and a drop, the patch cells are equal on both levels, inside both rooms, walkable, and joined to each room's centre;
  - `stair_patch_in_round_room_keeps_door_stub`: a round 1×1 block with a door on its shortest shared segment and a stair: both carved;
  - `ladder_and_shaft_in_one_block`;
  - `cover_avoids_link_patches`: no `cover` cell on or next to a patch;
  - `one_level_interior_writes_no_links_layer`: `fixture-interior`'s package has no `links` entry and `space`'s golden stage no `links` key;
  - `space_metrics_per_level`: summary holds `stages.space.ground.rooms` and `stages.space.upper.rooms`.
- [ ] **Step 2:** Run `cargo nextest run -p theos-maps stages::interior`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `cargo nextest run -p theos-maps` and both golden commands. Expected: PASS (one-level interiors unchanged).
- [ ] **Step 5:** Commit `feat(generators): interior stages per level with link patches (P30)` with `Refs: CE-79.1`.

### Task 11: The playability analysis across levels

**Model:** most capable (the AC's correctness proof).

**Files:**
- Modify: `crates/theos-maps/src/stages/interior/{playability.rs,playability_core.rs}`, `crates/theos-maps/src/rooms/solve.rs` (link lengths), `crates/theos-maps/src/stages/interior/hand_graph.rs` (a level variant)
- Test: `crates/theos-maps/src/stages/interior/playability_core.rs` tests, `crates/theos-maps/src/stages/interior/hand_graph.rs` tests

**Interfaces:**
- Produces:
  - check 2 across levels: per-level `labels`, union-find over (level, component) joined by every link and drop patch; check 6 `link_mismatch`; check 7 `upward_drop`;
  - critical route: link edge length = raster path to the patch on each level + |Δ elevation|; a drop's vertical part 0 m;
  - metrics `levels_used`, `links`, `stairs`, `ladders`, `lifts`, `level_drops`, `cross_level_cycles` (static names);
  - test stage `hand_graph_levels` (in `hand_graph.rs`, test registry only): two levels, a key upstairs that opens a door downstairs, one stair, one ladder, one lift, one drop.

- [ ] **Step 1: Write failing tests:**
  - `hand_graph_levels_passes` (`// AC: CE-79.2`): `space`, `cover`, `playability` run on it; every room reached, every drop safe, `levels_used = 2`, `stairs = ladders = lifts = level_drops = 1`;
  - `hand_graph_levels_key_behind_own_lock` (`// AC: CE-79.2`): fails with code `unreachable_room`, naming the room and `key-1`;
  - `hand_graph_levels_upward_drop` (`// AC: CE-79.2`): refused by `validate` before `space`, code `upward_drop`;
  - `hand_graph_levels_unsafe_drop` (`// AC: CE-79.2`): a drop into a part of the lower level from which the goal cannot be reached fails with `unsafe_drop`;
  - `level_reached_only_by_drop` (Review Focus 4): the upper level holds the start, the lower one is reached only by a drop and leads to the goal: passes; adding a lock on the lower part whose key is upstairs but not in the start or drop room fails with `unsafe_drop`;
  - `link_mismatch_on_moved_patch`: a patch shifted by one cell on one level fails with `link_mismatch`;
  - `critical_route_counts_elevation`: on a 6 m stair the route length is the raster parts plus 6.
- [ ] **Step 2:** Run `cargo nextest run -p theos-maps stages::interior`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `cargo nextest run -p theos-maps` and both golden commands. Expected: PASS.
- [ ] **Step 5:** Commit `feat(generators): playability across levels (P30)` with `Refs: CE-79.2`.

### Task 12: Link features, routes per level, and the renders

**Model:** mid-tier.

**Files:**
- Modify: `crates/theos-maps/src/features/interior.rs`, `crates/theos-maps/src/kind/interior.rs` (`TYPES` gains `("link", "stair")`, `("link", "ladder")`, `("link", "lift")`, `("link", "drop")`), `crates/theos-maps/src/render/interior/{blueprint.rs,graph.rs,doors.rs}`

**Interfaces:**
- Produces, per §5.11: link features (`link-<n>`, Point at the patch centre with z = `from_level`'s elevation; `from_level`, `to_level`, `level` = `from_level`, `rooms`, `connection`); connection features for links (`open`/`oneway`, `link` instead of `door`); the critical route as one `route` per level stretch with `part`, each with its `level` and z at its elevation (one route without `part` when the interior has no levels); `blueprint-<L>` draws link symbols with the target level's id; `graph` draws levels as columns bottom to top, left to right.

- [ ] **Step 1: Write failing tests** in `features/interior.rs` tests on `hand_graph_levels`' run:
  - `link_features_follow_the_format` (`// AC: CE-79.1`): one link per type; each has listed `from_level`/`to_level` one level apart, `level == from_level`, `rooms` with `from_level`'s room first, and a `connection` that names it back;
  - `route_parts_per_level`: parts numbered 1.. in walking order, each with its level, consecutive parts meeting at a link;
  - `one_level_route_has_no_part`: `fixture-interior`'s route has no `part`;
  - `graph_render_puts_levels_in_columns` in `render/interior/tests.rs`: the graph render of a two-level run is wider than the one-level one and decodes as PNG; two runs give the same bytes.
- [ ] **Step 2:** Run `cargo nextest run -p theos-maps features:: render::interior`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `cargo nextest run -p theos-maps` and both golden commands. Expected: PASS.
- [ ] **Step 5:** Commit `feat(generators): link features and per-level routes (P30)` with `Refs: CE-79.1`.

### Task 13: `fixture-levels` and `stacked-works`, tuned on seeds 1–8

**Model:** mid-tier, with the tuning reviewed by the controller.

**Files:**
- Create: `crates/theos-maps/tests/fixtures/recipes/fixture-levels.toml`, `crates/theos-maps/recipes/stacked-works.toml`
- Modify: `crates/theos-maps/src/recipe/builtin.rs` (`stacked-works`)
- Create: `crates/theos-maps/tests/maps/levels.rs` (and its line in `tests/maps/main.rs`)

**Interfaces:**
- Recipes per §5.6 and §5.13 (levels, program, rules, constraints including `stages.space.<L>.rooms` per level, `levels_used = [3, 3]`, at least one each of `stairs`, `ladders`, `lifts`, `level_drops`, and `cross_level_cycles ≥ 1`). Room types and level ids are recipe ids, not canon.
- Tuning: `cargo run -p theos-maps --example run --release -- stacked-works 1..8`; review the `blueprint-<L>` and `graph` sheets; adjust values within §5.13 until all constraints pass on seeds 1–8. Record values and one line on the look in the ledger. Do not change the method.

- [ ] **Step 1: Write failing tests** in `tests/maps/levels.rs`:
  - `slow_stacked_works_levels_follow_the_format` (`// AC: CE-79.1`): seeds 1–8; `frame.levels` = `lower` (−6), `ground` (0), `upper` (6); every layer entry has a listed `level` and its file under `layers/<level>/`; every feature has `properties.level`; at least one `link` of each type `stair`, `ladder`, `lift`, `drop`, each with listed levels one apart; `base-lower`, `base-ground`, `base-upper` at the frame's size; `theos_map_format` reads every package;
  - `slow_stacked_works_is_playable_on_seeds_1_to_8` (`// AC: CE-79.2`): every run passes, `playability` reports every room reached and every drop safe, and every constraint passes;
  - `fixture_levels_is_playable_on_seeds_1_to_8` (`// AC: CE-79.2`);
  - `fixture_levels_repeats`: two runs give the same package bytes.
  Drop the `slow_` prefix from any of these that runs under 10 s in a local release build.
- [ ] **Step 2:** Run `cargo nextest run -p theos-maps --test maps levels`. Expected: FAIL (no recipes).
- [ ] **Step 3:** Write and tune the recipes.
- [ ] **Step 4:** Run `cargo nextest run -p theos-maps --test maps levels` and `cargo nextest run -p theos-maps --profile slow --test maps levels`. Expected: PASS.
- [ ] **Step 5:** Commit `feat(generators): the stacked-works indoor floor (P30)` with `Refs: CE-79.1, CE-79.2`.

### Task 14: Golden runs, the generator version, and the cross-version check

**Model:** cheapest that fits.

**Files:**
- Modify: `crates/theos-maps/src/golden.rs` (`GOLDEN_RUNS` gains `stacked-works` seed 1), `crates/theos-maps/src/api.rs` (`VERSION`)
- Create: `crates/theos-maps/tests/fixtures/golden/<VERSION>.toml` (by `cargo run -p theos-maps --example bless`)
- Test: `crates/theos-maps/tests/maps/golden.rs`

**Interfaces:**
- `VERSION`: the next minor after `main`'s (1.3.0 if `main` still says 1.2.0; check `main` right before recording). Merge `main` only when the PR is next in line, then re-bless if another map phase took the minor first.

- [ ] **Step 1: Write failing tests** in `tests/maps/golden.rs`:
  - `the_golden_runs_cover_an_indoor_floor_with_levels` (`// AC: CE-79.4`): `GOLDEN_RUNS` holds `stacked-works` seed 1, and its golden entry has at least one layer key of the form `<level>/<name>`;
  - `earlier_runs_keep_their_layer_and_feature_hashes`: for every run in the previous version's golden file that is also in this version's, every stage's layer hashes and the `features` hash are equal (the package hash holds the version and is not compared).
- [ ] **Step 2:** Add the run, bump `VERSION`, run `cargo run -p theos-maps --example bless`. Expected: it writes `<VERSION>.toml`; a second call refuses to overwrite.
- [ ] **Step 3:** Run `cargo nextest run -p theos-maps --test maps golden` and `cargo nextest run -p theos-maps --profile slow --test maps golden`. Expected: PASS.
- [ ] **Step 4:** Commit `feat(generators): golden hashes for an indoor floor with levels (P30)` with `Refs: CE-79.4`.
- [ ] **Step 5:** On the build PR, add the labels `windows` and `macos` (CE-77.1's platforms) and link the runs.

---

## After the build

- Final review loop (CLAUDE.md), then `cargo xtask gate` on Windows, then `cargo xtask ac-trace --phase P30`: CE-79.1, CE-79.2 and CE-79.4 each show a passing test.
- `docs/status.md`: P30 → `pr-open` with the build PR number. The PR lists every ledger ruling and the spec errata the build found (an erratum to the spec is its own docs PR).
