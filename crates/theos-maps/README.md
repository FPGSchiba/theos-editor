# theos-maps

Library. The deterministic terrain generator for maps, built on `theos-map-format`. A run takes a
recipe (a TOML list of stages with parameters), a seed and inputs, writes a map package, the
standard renders and the features file, and returns the run manifest (`RunManifest`); the
developer example `run` also saves that manifest as `manifest.json`. The same inputs give the
same bytes on every platform.

Every step of generation is a `Stage` (`stage`): it declares the world layers it reads and writes
for its parameters, runs in a `StageContext` that hands out only those layers, and is one line in
`stages::register`. Other parts:

- `api`: `run`, `describe`, `RunRequest`, `RunManifest`, `GENERATOR`, `VERSION`.
- `recipe` and `recipes/`: recipe parsing and the built-in recipes `hearth-valley`,
  `hearth-valley-omega` and `fixture-small` (world maps), `ring-floor` (a synthetic floor with a
  hole, not canon), the settlement recipes `village`,
  `market-town` and `grid-town`, and the interior recipes.
- `constraints`, `metrics`: what a recipe demands of a result and the parity metrics.
- `kernels`: the numeric kernels (FFT, flooding, distance transforms, noise and more), with
  `kernels::num` as the float and cast helpers.
- `grid`, `rng`, `world`, `features`, `render`, `progress`, `golden`.

## Recipe kinds, settlement maps and child runs

A recipe has a `kind`: a world map, an `interior` (a building plan) or a `settlement`. The kind
sets the rule for the frame (an interior's cell edge, a settlement's window and cell by the class
of its feature) and which stages a recipe may name.

A settlement recipe is a child map: it details one feature of a parent map. The built-in recipes
are `village` (organic streets, no wall), `market-town` (an organic core inside a wall with gates
and towers, organic suburbs, fields) and `grid-town` (main streets from the entries, planned
streets aligned with them around an organic market core, no wall). `village` takes a `village` or
`hamlet` feature, the towns a `town` or `city`.

A child run takes `from` (the parent package, in `RunRequest`) and the input `feature`, the
handle of the parent feature (such as `town-1`). The child frame lies inside the parent's, the
terrain, rivers, roads and entries come from the parent (`local_terrain`), and the manifest names
the parent by hash and feature. Without `from` a settlement recipe runs on the synthetic site of
`site_terrain`; that site is not canon.

A street style is one stage module under `src/stages/settlement/` that implements `TypedStage`
(see `organic` and `planned`), one line in `stages::register`, and a `[[stage]]` entry in a
recipe. All street geometry is on the integer lattice below.

### Lattice rules for contributors

- Positions are `i32` in units of 1/16 m from the child frame's north-west corner (x east, y
  south), `kernels::geometry::lattice`. A float becomes a lattice point once, through `snap`, the
  moment a vertex is created; after that every decision is integer (orientation and crossing
  tests in `i128`, areas in `i128`).
- Booleans, offsets and slicing go through the one wrapper over `i_overlay` in
  `kernels::geometry`, which fixes the solver, fill rule and offset mode. Its feature
  `allow_multithreading` stays off (`cargo tree -e features -i i_overlay` shows it).
- Crossings of streets are noded by snap rounding in `settlement::graph`; do not compare floats
  for coincidence.

## The floor frame and places

The `grid` stage declares the floor frame. `sides` names what each of the four sides is: `rim` and
`open` drain, `wall` is closed. An optional `outline` (a circle: the floor is void outside it) and
`hole` (void inside it) give a round floor. Each circle is `centre` (fractions of the frame) and
`radius_km`; the tests are exact comparisons of squared distances. `grid` writes the mask `void`,
adds every void cell and every draining side to `fixed` (they drain at the base level), and puts
the sides and circles into the `frame` value that ends up in `frame.edges`, `frame.outline` and
`frame.hole` of the package. A map without void is bit for bit what it was before.

- **Placing.** Every stage that places something takes its candidate cells from
  `features::pick::placeable(frame, void, edge_margin)`: P08's interior minus every void cell and
  every cell nearer than the margin to one. A new placing stage calls it; it does not build its own
  interior.
- **Counts.** `pois` takes the counts `chimes`, `gates_down` and `gates_up`; each above 0 implies
  the constraint `features.<type>` for exactly that count. A stage names such constraints in
  `Stage::implied_constraints` (default: none; `TypedStage` forwards it), and the plan adds them to
  the recipe's own.
- **The hub.** `settlements` with `hub = true` marks the first settlement it places `hub: true` and
  implies `stages.settlements.hub = [1, 1]`. `pois` with `hub_chime_max_min` puts the first Chime
  within that many walking minutes of the hub (measured off-road at placement, reported as the
  metric `hub_chime_walk_min`) and implies `stages.travel.hub_chime_min = [0, limit]`, which checks
  the walk again after the roads. `travel` writes the metric `hub_chime_min`.
- **One walk.** `pois` and `travel` share one cost model: `ctx.walk_model()` gives the `WalkModel`
  built from the planned `travel` stage's parameters (`None` without such a stage), and both walk
  with `kernels::paths::shortest_paths` and Tobler's function.
- **The capability table.** The package writer finds optional layers through the `capabilities`
  table of a kind (`kind::Capability`: name, layer, and a `used` test on the world). A new
  capability is one entry there; `requires` and the layer follow. `void` is the first.
- **`ring-floor`.** The built-in synthetic recipe: an 8 km floor, a circular outline and a central
  hole, a ring of domes between them, so water drains both into the hole and over the outline. It
  exercises the frame and is golden-checked. Look at it with
  `cargo run -p theos-maps --release --example run -- ring-floor --seeds 1..8 --out <dir>`.

## The developer example

```text
cargo run -p theos-maps --release --example run -- <recipe>... --seeds 1..8 --out <dir>     [--recipes <dir>] [--from <package> --input <name>=<value>...] [--keep-going]
```

For each recipe and seed it writes the outputs and `manifest.json` to `<out>/<recipe>/s<seed>/`
and a contact sheet to `<out>/<recipe>/contact-sheet.png`. On stdout it prints a Markdown table of
the parity metrics per seed, their medians and how many seeds pass the recipe's constraints.
`--seeds` includes both ends, `--jobs` sets how many runs go at once, and `--recipes` adds a
folder of recipes that win over the built-in ones by id. `--from` runs every recipe as a child
map of that parent package, and each `--input` gives a recipe input, for example
`--from fixture-small/s1/s1.theosmap --input feature=town-1`. A failed run stops the others
unless `--keep-going` is given; it is then reported and left out of the tables.

## Golden hashes and `bless`

`tests/fixtures/golden/<VERSION>.toml` holds the hashes of every stage and output of the golden
runs (`golden::GOLDEN_RUNS`). The test `maps::golden` compares a fresh run with it.

```text
cargo run -p theos-maps --example bless
```

records the file for the current `VERSION` (in `src/api.rs`; 1.3.0, which adds the floor frame). It refuses when the file exists:
hashes of a released version are never overwritten, so a change of any output needs a new
`VERSION`. Before P08 merges, the 1.0.0 file may be deleted and recorded again (spec ruling 41).

## Determinism rules for contributors (G20)

Clippy enforces most of these (`-D warnings`).

- Math functions go through `libm`; the std float methods (`sin`, `exp`, `powf`, ...) are denied.
  Exact operations (`+ - * /`, `sqrt`, `abs`, `floor`, `round`, `ceil`, `trunc`, `rem_euclid`)
  are fine.
- Maxima and minima of floats go through `kernels::num::{max, min}`, never `f64::max`/`min`, and
  sort or queue keys go through `kernels::num::key`.
- `as` casts between integers and floats live only in `kernels::num`; call its helpers.
- No `HashMap` or `HashSet`; use `BTreeMap` and `Vec`.
- Sorts and priority queues use `total_cmp` and break ties by cell index, then by feature handle.
- No threads inside a run; seed and hash arithmetic uses `wrapping_*`.
- JSON that is hashed or compared goes through the canonical writer of `theos-map-format`. A
  value that holds computed numbers turns into JSON through
  `theos_map_format::json::to_checked_value`, not `serde_json::to_value` or `json!`: `serde_json`
  writes NaN and the infinities as `null` without an error, and the checked conversion refuses
  them. A single number goes through `Value::from` only where the code shows it is finite.
- Callers must not set flush-to-zero or change the floating-point environment of the thread.

## Tests

Units sit next to the code. Behaviour tests are the integration crate `tests/maps/`. Tests at map
scale (a full 384 by 384 run, parity, golden runs) are named `slow_...`: the default and `ci`
nextest profiles leave them out, and

```text
cargo nextest run -p theos-maps --locked --profile slow
```

runs only them. Every test that proves an AC carries `// AC: <id>` on the line above `#[test]`.

## How to add a stage

1. Add a module under `src/stages/terrain/` that implements `TypedStage`: `ID`, `SUMMARY`,
   `KINDS`, a `Params` type (`Deserialize` and `Serialize`; a field `validate` fills is
   `#[serde(skip)]`), `reads`, `writes`, `run` and, when it reports metrics, `metric_names`. Check
   the parameters' domains in `validate` with `stage::Check` (one wording per rule); every number
   of the parameters also keeps, by its type, the bounds `stage::MAX_MAGNITUDE` and
   `MIN_MAGNITUDE` (a float field) or `MAX_COUNT` (an integer field), and the frame's cell edge
   lies between `recipe::MIN_CELL_M` and `MAX_CELL_M`. Unknown keys are found centrally and
   read "unknown parameter" at their path: a plain struct carries no `deny_unknown_fields` (only
   an enum tagged by a field or a flattened field does), and `validate` checks the keys of a
   table keyed by names with `Check::known_keys`. Lengths in metres become cells through
   `MapFrame` (`cells_of_m`, `centre_m`, `index_centre_m`, ...), never by hand. A loop whose
   length a recipe count sets reaches a cancel point (`StageContext::check_cancel`, or the
   `cancel` callback of a kernel or of `features::pick`) at least once per pass over the grid.
2. Add one line to `stages::register` in `src/stages/mod.rs`:
   `registry.add(Box::new(terrain::my_stage::MyStage));`.
3. Name it in a recipe's `[[stage]]` list. The runner checks the declared reads and writes, and
   `describe` lists the stage by itself.

## How to add an evolution process

A per-step process of `landscape_evolution` is a stage with the same contract.

1. Add a module under `src/stages/evolution/` that implements `TypedStage`.
2. Add one line to `PROCESSES` in `src/stages/evolution/processes.rs`.
3. A recipe switches it on with a `[[stage.process]]` table of its `landscape_evolution` stage.

## Adding a kernel

A kernel is one module in `src/kernels/`, listed in `kernels/mod.rs`.
