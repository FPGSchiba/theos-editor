# P31 · Floor frame and places — phase spec

Status: proposed · 29 Nov 2026 · repo of the build: `theos-editor`
Source: `docs/specs/00-umbrella.md` §3 P31, decision 0004 (D11, "a hub Chime conflicts with P08's
placement rule"), the P08 spec and the map generation research (`research/map-generation/03`,
`05` probe 7, `09` §P31). Scope and acceptance criteria come from there; this spec decides how.

## 1. Goal

After P31, a terrain map in `theos-maps` knows that it shows a **region of a floor** of the Tower:

- **Where the land ends.** Each side of the frame has a kind: `rim` (the floor's edge over the
  drop), `wall` (the wall of the register), `open` (the floor continues in the next region). A
  recipe can give the floor a round outline and a hole, the Bore. Cells outside the outline or
  inside the hole are `void`: not part of the floor.
- **Water leaves the floor** over the rim and into the Bore. Rivers that reach the void end there;
  valleys grade toward it (probe 7b).
- **Nothing stands in the void:** no settlement, place, deposit, site, road, bridge or river
  vertex. Roads and walks never cross it. Metrics measure the floor, not the void. Renders draw it
  as void.
- **The floor's places.** A terrain recipe asks for a number of Chimes, gates up and gates down,
  and a run that places fewer fails. A recipe can ask for a hub: one settlement marked `hub`, with
  a Chime within a walking time the recipe sets.

The format gains the capability `void` (`docs/map-package.md` 1.3): a package with void cells
names it in `requires`, so a reader that does not know it refuses the package instead of building
land in the Bore.

## 2. Acceptance criteria (verbatim from the umbrella)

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

## 3. Scope

In:

- `grid` declares the floor frame: side kinds, an optional round outline, an optional hole; it
  writes the `void` mask and the drained cells (§5.2).
- Every terrain stage that places, routes or walks respects `void` (§5.3); hydrology ends river
  lines at the void (§5.4); metrics and renders leave it out (§5.7, §5.8).
- `pois` takes per-type counts and places the hub Chime; `settlements` marks the hub (§5.5).
- Constraints a stage implies from its parameters, merged with the recipe's (§5.6).
- Format 1.3: `frame.edges`, `frame.outline`, `frame.hole`, the `void` layer and capability, the
  settlement property `hub`; `theos-map-format` implements the capability (§5.9).
- The synthetic built-in recipe `ring-floor`; the built-in terrain recipes move to the new
  parameters; golden hashes of the next `theos-maps` minor (§5.10, §5.11).

Out (decision 0004 and umbrella §5):

| Item | Where |
|---|---|
| Ragged or non-round outlines, a rim height profile, cliffs, waterfall features | Research track (a rim probe) |
| Regions with a recommended power, danger zones (D11) | Research track "Regions and power"; its shape is under Needs Jann |
| Requirements and trial sites, guardian arenas (D10) | Research track |
| Promoting settlements at road junctions, markets at route centres, `route_potential` | P32's placement work or the research track |
| Void in settlement and interior maps; a child map that crosses the parent's void | Later (§5.12 refuses such a child) |
| Places of settlement, interior and cavern kinds | P35, P41, P40 (research track) |
| Floating ground, slabs, undersides | P39 and later capabilities |

## 4. Decisions

### 4.1 Decided by Jann (29 Nov 2026)

| Question | Jann's choice |
|---|---|
| What void cells are for water and erosion | Drained at the base level: they join `fixed`, so rivers fall off the rim or into the Bore and valleys grade toward it (probe 7b's approach) |
| Does an `open` side drain | Yes: water leaves toward the next region, as P08's drained edge already means ("a map edge is a cut") |
| How the hub Chime's walking time is measured | Off-road at placement with the `travel` cost model (an upper bound, since roads only speed walks up); `travel` reports the final time after roads and a constraint checks it |
| How a recipe asks for place counts | Per-type counts (`chimes`, `gates_down`, `gates_up`) replace `gates`; each count implies the constraint `features.<type>`; built-ins are rewritten and the golden hashes re-recorded under P31's version |

### 4.2 Sources read (29 Nov 2026)

- Decision 0004: D2 (place names), D4 (`requires`), D10, D11, "A hub Chime conflicts with P08's
  placement rule. … P31's spec does it."
- Research `03-floor-frame.md` (a floor is a ring of land around the Bore; the rim is a drained
  edge; the outer wall closed), `05-probes.md` probe 7 (7a one drained edge; 7b a central hole as
  fixed cells: "the whole floor drains inward … Broke: every stage after `grid` treats fixed cells
  as ordinary flat, dry land … A real Bore needs a 'void' mask that every placement and render
  stage respects"), `09-proposed-phases.md` §P31 and table B1.
- P08 spec §5.3–§5.10, §5.14; the code of `grid`, `pois`, `settlements`, `travel`,
  `features::pick`, `kernels::distance`, `package`, `constraints` and `theos-map-format::read` on
  `main` (c5b9961).
- P29 spec §5.2 (shared child-map plumbing); its build PR #79 merged on 29 Nov 2026
  (`theos-maps` 1.2.0, format 1.1). P31's build starts from a `main` that holds it.
- P30 spec (#80, merged 29 Nov 2026), §7: P30 leaves `MapFrame` alone for P31, takes format 1.2,
  and adopts P31's changes to the shared types once this spec names them exactly (§6.1).

### 4.3 Probes

None needed: every part reuses a kernel or stage that exists (§5.1). The one physical question,
whether a drained hole works with the erosion and hydrology, was answered by probe 7b on 0.3.0;
P08's Rust solvers treat `fixed` as an arbitrary mask (`kernels::routing::outlets`, `uplift`,
`resolve_sinks`), which the plan's first task confirms with a unit test on a mask with a hole.

### 4.4 Approaches considered

| Approach | Verdict |
|---|---|
| **`grid` builds the floor frame and `void` joins `fixed`** (chosen) | One place builds the domain (directive 1); erosion and hydrology need no change; placement reads one shared mask |
| A separate `floor_frame` stage after `grid` | Two stages would both decide the drained cells; a recipe could run one without the other |
| Generate a rectangle, then cut the void out afterwards (0.3.0 probe's `bore_check`) | Rivers would not end at the hole and valleys would not grade toward it; probe 7b showed land, roads and places in the pit |
| Void as closed cells | Rivers would end in lakes along the rim, against the Tower proposal (Jann chose drained) |
| A separate margin parameter for the void | One margin keeps places off every place where the land ends, edge or void; a second knob adds nothing P31 needs |

## 5. Design

### 5.1 Parts, and the tool or crate each one uses

| Part | Tool, crate or existing code |
|---|---|
| Circles to cells | Plain arithmetic on cell centres (squared distances, exact comparison); no crate needed |
| Distance from void for margins | `kernels::distance` (exact Euclidean distance transform, Felzenszwalb & Huttenlocher 2012), exists |
| Drainage into the void | The existing `fixed` mask in `uplift`, `route_steepest`, `resolve_sinks`, `fluvial`, `hillslope`, `slope_limit`, `hydrology` (`kernels::routing::outlets`) |
| Off-road walking time for the hub Chime | `travel`'s walk graph (`stages/terrain/travel/walk.rs`, Tobler 1993), moved to a shared kernel with a direction argument so `pois` and `travel` use one `WalkModel` |
| Road routing around the void | `roads`' cost function (`roads/cost.rs`): void cells cost infinity, as a grade above `max_grade` does |
| Implied constraints | `constraints.rs` and the plan builder (`recipe::plan`); one new trait method with a default |
| Format | `theos-map-format` (`manifest.rs`, `read.rs`); `serde` as today |
| Renders | The existing `tiny-skia` render modules; one void colour in `render/palette.rs` |

No new crate.

### 5.2 The floor frame in `grid`

New parameters of `grid` (P08 §5.9); `edges` is removed:

```toml
[[stage]]
id    = "grid"
sides = { north = "rim", east = "rim", south = "rim", west = "rim" }   # each rim, wall or open
outline = { centre = [0.5, 0.5], radius_km = 5.6 }   # optional; centre as a fraction (G19)
hole    = { centre = [0.5, 0.5], radius_km = 1.2 }   # optional; the Bore
```

- **`sides`** is required, with all four keys. `rim` and `open` sides drain (their cells are
  `fixed`), `wall` sides are closed (Jann, §4.1). P08's `edges = ["south"]` becomes
  `south = "open"` and the other three `wall`, which drains exactly as before.
- **`outline`** and **`hole`** are circles. `centre` is `[x, y]` as a fraction of the frame and may
  lie outside [0, 1] (a region of a large floor sees only an arc of its rim or Bore), bounded to
  [−100, 100] by validation. `radius_km` is positive and bounded like every float (P08 ruling 69).
- **`void`** is a mask: a cell is void when its centre lies strictly outside the outline (squared
  distance to the outline's centre > radius²) or strictly inside the hole (squared distance <
  radius²). A centre exactly on a circle is floor. With neither circle, no cell is void.
- **`fixed`** is the cells of the draining sides plus every void cell (Jann, §4.1).
- **`frame`** (the world value) carries the side kinds, the circles in metres (centre in the frame,
  radius) and the drained edges as now.
- **Errors.** A run whose frame has no floor cell fails `grid` with a `StageError` naming the
  stage ("no cell of the frame is floor"). A hole that covers the outline is the same error.

### 5.3 Every stage respects the void

One shared builder, used by every stage that places (directive 1):

- `features::pick::interior(frame, edge_margin)` becomes `placeable(frame, void, edge_margin)`:
  the cells at least the margin from every side of the frame (P08's rule, unchanged) **and** at
  least the same margin in metres (the margin share × the shorter side) from every void cell,
  measured with `kernels::distance` between cell centres. The edge margin stays in rounded cells
  as P08 has it; the void margin only removes cells on top. When no cell is void, `placeable`
  skips the distance transform (which refuses an empty mask) and returns P08's interior bit for
  bit.
- `settlements`, `pois`, `resources` and `sites` read `void` and pick only from `placeable` cells.
- `roads`: a step into or through a void cell (every cell a diagonal or knight step passes, as the
  water check of P08 §5.9) costs infinity; a bridge line ends without an edge when it meets a void
  cell. Trails to ruins and spurs to sites use the same router.
- `travel`: void cells are unreachable (−1 in `reach_min`, P08 ruling 36), and no step enters or
  passes through them.
- `ecology`, `elements`, `detuning`, `climate_model`, `geology` and `tectonics` run over the whole
  frame, as now: their values in void cells carry no meaning (§5.9) and no stage reads them there.

`void` is a mask layer that `grid` writes for every terrain recipe (all false without circles), so
these stages read it as a required layer and validation needs no special case.

### 5.4 Rivers end at the void

`hydrology` treats a void cell as an outlet (it is `fixed`). Two changes keep the void dry:

- the `river` and `big_river` rasters (and the `water` class) are false, or 0, on every void cell.
  Today `rasters.rs` sets `river` on every cell above `river_q`, fixed cells included, and
  `pois`, `roads`, `travel` and `settlements` read those rasters;
- river lines (`lines.rs`, which follows receivers while the next cell is a river cell) therefore
  stop before a void receiver: the cell whose flow enters the void is the line's last vertex, and
  no vertex lies in a void cell.

Lines that leave over a drained side keep today's behaviour (their last vertex is the side's cell,
which is floor), so river lines of maps without void are unchanged. Lake outlines cover only lake
cells, and a void cell is never a lake cell (it is an outlet), so lakes never reach into the
void.

`flow_dir` gives 0 to cells that drain into the void, as to cells that drain off the map
(`docs/map-package.md` §4.4).

### 5.5 Places: counts, gates and the hub

**`pois` parameters.** `chimes`, `gates_down` and `gates_up` are counts (default 0, at most
10⁶ like every count). `gates` is removed. `chimes` defaulted to 2 in P08; it now defaults to 0
like the other counts, so a recipe states every place it wants (every built-in and test recipe
states its counts). Placement keeps P08's rules: `gate-down` where 0.3.0
placed the arrival, `gate-up` far from it (more than 0.6 of the diagonal from the first
`gate-down`); further gates of a type keep the same rules and the Chime spacing from each other.
The built-ins move from `gates = 2` to `gates_down = 1`, `gates_up = 1`, and from `gates = 0` to
nothing.

**Implied constraints (CE-81.3).** `pois` implies `features.chime = [chimes, chimes]`,
`features.gate-down = [gates_down, gates_down]` and `features.gate-up = [gates_up, gates_up]` for
every count above 0 (§5.6). A run that places fewer fails that constraint; `pass` is false and the
run reports it as every failed constraint (P08 §5.6). `features.<type>` counts features of the
type in the final feature set, as in P08.

**The hub (CE-81.4).**

- `settlements` takes `hub = true` (default false). The first settlement it places (the best site
  of the highest class that has a count, P08's greedy order) carries `hub: true`; no other
  settlement carries the property. It reports the metric `hub` (1 or 0), and `hub = true` implies
  `stages.settlements.hub = [1, 1]`, so a run that places no settlement fails.
- `pois` takes `hub_chime_max_min` (minutes, optional). When it is set and a settlement carries
  `hub`, the **first** Chime is the hub Chime: the cell with the highest Chime score (P08's `base`
  score) among the `placeable` cells whose off-road walking time **from the cell to the hub** is at
  most `hub_chime_max_min`. Tobler's function uses the signed slope, so a walk uphill and the same
  walk downhill differ; `reach_min` measures from the Chimes to every cell, so placement measures
  in the same direction: one Dijkstra from the hub over reversed steps (the cost of a step b → a
  stands on the edge a → b). The walk refuses void cells as `travel` does.
- **One walk model.** The off-road cost (Tobler's function, `off_path_factor`, `ford_penalty_s`,
  `lake_penalty_s`) and the road terms (`road_speedup`, `road_min_speed_ms`) move from
  `TravelParams` into a shared walk kernel with a `WalkModel` value and a direction argument
  (forward from sources, or reversed to a target). The recipe still sets them on `travel`; the plan
  builder takes the planned `travel` stage's parameters as the recipe's walk model, and the
  `StageContext` hands it to every stage (`ctx.walk_model()`, `None` when the recipe has no
  `travel`). So `pois` and `travel` cannot disagree, and a recipe that sets
  `off_path_factor = 0.9` changes both. The hub Chime ignores
  `chime_min_km_from_settlement` (decision 0004: the rule kept Chimes away from settlements, the
  hub's Chime belongs in it). Later Chimes keep P08's rules and their spacing from the hub Chime.
  With `hub_chime_max_min` set, `chimes` must be at least 1 (validation).
- `travel` reports the stage metric `hub_chime_min` (in its `metric_names`): `reach_min` at the
  hub's cell, the walking time from the nearest Chime after roads. `hub_chime_max_min` implies
  `stages.travel.hub_chime_min = [0, hub_chime_max_min]`; that path is known exactly when `travel`
  is planned (`constraints::is_known_path`), so a recipe without `travel` fails validation on it,
  with no new special case.
- **Why the placement time is an upper bound.** Both times run in the same direction (Chime →
  hub) with the same walk model. `travel`'s graph after roads has every edge of the off-road graph
  at a cost that is equal or lower: on a road the speed is max(Tobler, `road_min_speed_ms`) ×
  `road_speedup`, which is at least `off_path_factor` × Tobler while `road_speedup` ≥
  `off_path_factor` (validation requires it); bridges only add edges. So the final time is at most
  the placement time. A test checks it on the synthetic recipe's seeds, and a unit test checks the
  direction on a slope.
- A hub with no cell in reach places no hub Chime: the Chime count falls short and both implied
  constraints fail.

### 5.6 Implied constraints

The `Stage` contract (P08 §5.3) gains one method with a default, on `Stage` and on `TypedStage`
(whose adapter forwards it with the downcast parameters, as it does for `metric_names`):

```rust
/// Constraints the stage's parameters imply: summary path → [min, max].
fn implied_constraints(&self, params: &dyn StageParams) -> Vec<(String, [f64; 2])> { Vec::new() }
```

The plan builder merges them with the recipe's `[constraints]` before any stage runs:

- a path in both: the range is the intersection; an empty intersection is a validation error
  naming the stage, the path and both ranges;
- several stages implying the same path: the same intersection;
- every implied path is validated like a recipe's (it must be a known summary path).

The merged constraints are what the runner evaluates and what the manifest's `results` show. The
recipe in the manifest stays as written.

### 5.7 Metrics

The metrics module (P08 §5.14) measures over floor cells only: relief, lake share, river share,
vegetation cover and median precipitation leave out void cells. Without void the values are P08's
bit for bit, so CE-28.5's parity is untouched. A new summary value `void_pct` (share of void cells
in the frame) is reported for every terrain run.

### 5.8 Renders

Every terrain render (`base`, `truth`, `geology`, `omega`, `resources`, `inworld`, the contact
sheet) paints void cells in one void colour from the palette, over everything else, so no hill
shade, vegetation or water shows in the void. `truth` lists "void" in its legend when the map has
void cells and draws each side of kind `rim` or `wall` as a line in its own style. `base` stays
frame-exact (format §8).

### 5.9 Format 1.3 and `theos-map-format`

`docs/map-package.md` becomes format 1.3 (P30's spec holds 1.2). The format version, like the
generator version, is the next free minor when P31's build merges; if P31's build merges before
P30's, the two swap numbers in the build PRs, and the text of both additions stays the same.

- **§3 `frame`** gains, for terrain maps:
  - `edges`: `{"north": …, "east": …, "south": …, "west": …}`, each `rim`, `wall` or `open`;
  - `outline` and `hole` (optional): `{"centre_m": [x, y], "radius_m": r}` in the frame's metres.
- **§4.4** gains the terrain layer `void` (u8 mask): 1 for cells that are not part of the floor.
- **§5** gains the settlement property `hub` (boolean, only `true` is written).
- **§6** defines the first capability, **`void`**: a package with at least one void cell carries
  the `void` layer and `frame.edges`, and lists `void` in `requires`. A reader that implements it
  builds no ground, water or object in void cells; the values of other layers there carry no
  meaning. A package without void cells writes `frame.edges` but neither the layer nor the
  capability, so it stays readable by 1.0 and 1.1 readers.

`theos-map-format`:

- `IMPLEMENTED_CAPABILITIES = ["void"]`;
- `Frame` gains `edges`, `outline`, `hole` (optional, serialised only when present);
- reading a package that requires `void` checks that the `void` layer exists, is a `u8` layer of the
  frame's shape with values 0 and 1 only, and that `frame.edges` is present; each failure is a
  typed `FormatError`;
- the writer takes the same rules, so it cannot write a package that lists `void` without its
  layer.

`theos-maps` writes the `void` layer and the capability exactly when a cell is void, and
`frame.edges` (plus the circles the recipe declared) for every terrain run.

### 5.10 Built-in recipes

- **`ring-floor`** (synthetic, marked so in its title and a comment): a whole small floor, 128² cells
  over 8 km, outline and hole concentric at the frame's centre (radius 3.8 km and 1.0 km), all four
  sides `rim`, a dome uplift ringing the Bore so the land drains both inward and outward,
  settlements with `hub = true`, `pois` with `chimes = 3`, `gates_down = 1`, `gates_up = 1`,
  `hub_chime_max_min = 60`, `roads`, `sites` and `travel`. The plan tunes the numbers so seeds 1–8
  each have at least one river line that ends at the hole and one that ends at the outline; the
  tuning is recorded in the plan, not here.
- **`hearth-valley`, `hearth-valley-omega`, `fixture-small`** and the test recipes in
  `crates/theos-maps/tests/fixtures/recipes/` (`api-small`, `basin-192`, `basin-384`,
  `evolution-384`, `hearth-192`, `hearth-384`, `water-small`): `edges = [...]` becomes `sides`
  (each listed side `open`, the rest `wall`; `grid` loses its default of `south`), and `gates` and
  `chimes` become explicit per-type counts. Their drainage, placement and metrics are unchanged,
  so CE-28.5's parity test stays green unchanged. `hearth-valley` (`gates = 2`) gains the implied
  `features.gate-down` and `features.gate-up` constraints, so its `results` gain their keys, and a
  seed that placed fewer gates would now fail; the plan records whether any of its seeds 1–8
  does.

### 5.11 Golden hashes (CE-77)

`theos-maps` takes the next free minor when P31's build merges (1.3.0 after P29's 1.2.0, unless
P30's build merges first), with its own golden file.

- **Package hashes change for every run:** the manifest carries the new generator version and
  format version.
- **Terrain runs:** their layer hashes change from `grid` on (the world gains `void`; the `frame`
  value gains the side kinds), their `features` hashes change where the counts or rules changed,
  and the recipes in their manifests changed.
- **Children of a terrain parent** change with their parent's hash.
- **Standalone settlement and interior runs** keep the previous version's layer and `features`
  hashes; the golden test asserts that.
- A golden run `ring-floor` seed 1 is added.

The PR names each changed hash group and its cause.

### 5.12 Child maps and the void

P29's shared child plumbing (P29 §5.2) gains one check before the run: a child whose window (its
frame placed at `origin_m` in the parent) contains a cell that is void in the parent is refused
with a typed error naming the parent feature. The void margin (§5.3) is much smaller than a child
window (P29's city window is 2.4 km; `ring-floor`'s margin is 200 m), so a town or ruin near the
rim or the Bore can have its child refused. That is the accepted consequence until void inside
settlement and interior maps is designed (§3); it is listed under Needs Jann.

### 5.13 How each AC is proven

| AC | Tests |
|---|---|
| CE-81.1 | `slow_ring_floor_keeps_the_void_empty` (seeds 1–8 of `ring-floor`: every Point feature, every vertex of a LineString, every road cell and every site lies on a floor cell, a point mapping to the cell `(floor(y / cell_m), floor(x / cell_m))` clamped to the grid; for a Polygon, every cell whose centre lies inside it is a floor cell, since lake outlines run along cell boundaries; asserts first that each seed has a river reaching the hole and one reaching the outline); `slow_ring_floor_rivers_end_at_the_void` (seeds 1–8: no river vertex in a void cell; a line whose last cell drains into the void ends there, and no vertex but the last drains into the void); `a_package_with_void_requires_it` (manifest `requires` = `["void"]`, layer `void` present) |
| CE-81.2 | `grid` unit tests: `void_is_exactly_outside_the_outline_or_inside_the_hole` (every cell against the circle formula, including centres exactly on a circle and circles centred outside the frame); `side_kinds_set_drainage`; `frame_edges_round_trip` in `theos-map-format`; a package test that `frame.edges` holds the recipe's kinds |
| CE-81.3 | `a_shortfall_of_each_place_type_fails_its_constraint` (a frame too small for the asked Chime spacing, and for two gates, each run reports `features_<type>_ok = false` and `pass = false`, without any `[constraints]` in the recipe); `implied_and_recipe_ranges_intersect`; `disjoint_ranges_are_a_validation_error` |
| CE-81.4 | `exactly_one_settlement_is_the_hub`; `slow_the_hub_chime_lies_within_the_walk` (seeds 1–8 of `ring-floor`: `stages.travel.hub_chime_min` ≤ the recipe's limit and the placement-time walk ≥ the final walk); `a_hub_without_reach_fails_its_constraints` |

Supporting tests (no AC): `placeable_without_void_equals_the_p08_interior`, `roads_never_cross_void`,
`travel_never_enters_void`, `metrics_without_void_are_unchanged`, `renders_paint_void`,
`a_reader_refuses_void_without_its_layer`, `a_child_window_over_void_is_refused`, the golden test.

### 5.14 Document changes in this PR

- `docs/map-package.md`: format 1.3 as §5.9 (frame, layer, property, capability).
- `docs/status.md`: P31 → `spec-pr`, and the child-map limit under Needs Jann.

The P08 spec is not amended: this spec states the changed `grid` and `pois` parameters, and the
P08 spec's §5.9 stays the record of what P08 built.

## 6. Interfaces other phases use

| Interface | Used by |
|---|---|
| `void` mask and `frame` value with side kinds and circles | P32 (recipe families over a floor), P33 (metrics, neighbour-floor check), P39/P40 later |
| `placeable(frame, void, edge_margin)` | Every later placing stage |
| `Stage::implied_constraints` | P32 (requirements), P33 |
| `hub: true` on a settlement; `stages.travel.hub_chime_min` | P23 (blockouts), P25 (Atlas), P32 |
| Format capability `void`; `IMPLEMENTED_CAPABILITIES` | The engine reader; P39 and later capabilities follow the same pattern |
| The shared walk kernel and `ctx.walk_model()` | P32's placement, P33's metrics |

### 6.1 Changes to the types P30 shares

P30's spec (§7) asks P31 to name its changes to `World`, `LayerSpec`, `Stage`, `StageContext`,
`Plan` and the runner exactly. These are all of them:

| Type | Change |
|---|---|
| `World` | None. `void` is an ordinary map-scoped `Mask` layer; the `frame` world value of `grid` (`FrameValue`) gains the side kinds and the circles |
| `MapFrame` | None |
| `LayerSpec` | None |
| `Stage` | `fn implied_constraints(&self, params: &dyn StageParams) -> Vec<(String, [f64; 2])>`, default empty |
| `TypedStage` | `fn implied_constraints(&self, params: &Self::Params) -> Vec<(String, [f64; 2])>`, default empty; the adapter forwards it as it forwards `metric_names` |
| `StageContext` | `fn walk_model(&self) -> Option<&WalkModel>`: the recipe's walk model, the same for every stage and level |
| `Plan` | Its constraints are the merged ones (recipe ∩ implied, §5.6); it gains `walk_model: Option<WalkModel>`, built from the planned `travel` stage's parameters |
| The runner | Hands `plan.walk_model` to every `StageContext`; evaluates the merged constraints; the package writer sets `requires` and the frame's `edges`, `outline` and `hole` |
| Child plumbing (P29 §5.2) | One check before a child run: its window must not reach a void cell of the parent (§5.12) |

Implied constraints and the walk model are map-scoped: an `EachLevel` stage of P30 implies its
constraints once, from its parameters, not per level.

## 7. Risks

| Risk | Mitigation |
|---|---|
| Large void areas at base level dominate the erosion budget or the solver's iteration counts | `ring-floor`'s seeds 1–8 run in the slow tests; time and iteration counts reported in the PR |
| Valleys grading to 0 m around the Bore cut a deep moat on every floor | Accepted for P31 (probe 7b: rim heights −30 to 263 m); a rim height profile is research-track work |
| Many golden hashes change at once and hide an unintended change | The golden test asserts the standalone settlement and interior hashes unchanged; the PR lists each changed group with its cause |
| P30 runs in parallel and also changes the runner and the golden version | §6.1 names every shared type P31 changes; versions are the next free minor at merge time; `docs/status.md` conflicts keep the newest row |
| The hub Chime falls on a lake island or behind a ridge | Placement uses walking time, not distance; the implied constraint on `stages.travel.hub_chime_min` fails the run otherwise |

## 8. Review Focus — inputs most likely to break it

1. Circles: an outline centred far outside the frame that leaves a thin arc of floor; a hole that
   touches a side; a hole larger than the outline; centres exactly on a cell centre's circle; one
   void cell.
2. Frames with no floor cell, or with floor only inside the margin.
3. A one-cell land bridge between two void areas; a diagonal road or river step between two void
   cells that touch at a corner.
4. A river whose source cell lies next to the void; a lake whose spill point is a void cell.
5. Hub: no settlement placed; the hub on a lake island; `hub_chime_max_min` with `chimes = 0`;
   `hub = true` with `travel` missing from the recipe.
6. Implied constraints: a recipe range that is disjoint, wider or narrower than the implied one; two
   stages implying the same path.
7. A package that lists `void` without its layer, with a `void` layer of the wrong dtype or shape,
   or with values other than 0 and 1.
8. A child map of a settlement or ruin whose window reaches the parent's void.

## 9. Rulings (Claude's calls)

1. Ruling: `void` cells are decided on cell centres with strict inequalities; a centre on a circle
   is floor — exact and testable — cost if wrong: one-cell differences along the circles.
2. Ruling: the void margin reuses `edge_margin` in metres instead of a new parameter — the land ends
   at the void as it ends at a cut — cost if wrong: one more parameter.
3. Ruling: `grid`'s `edges` is removed rather than kept beside `sides` — one way to declare the
   frame (directive 1); every built-in changes anyway — cost if wrong: none (no recipe outside this
   repo uses it yet).
4. Ruling: `frame.edges` is written for every terrain run, the `void` layer and capability only
   when a cell is void — §6 of the format asks a package to list a capability it uses; a package
   without void stays readable by 1.0 and 1.1 readers — cost if wrong: readers that want the layer
   on every map treat "absent" as all floor.
5. Ruling: stages that compute fields (`ecology`, `elements`, `detuning`, …) are not masked; the
   capability says their values in void cells mean nothing, and metrics and renders skip them —
   masking every field stage adds code for values no one reads — cost if wrong: one pass per layer
   in the package writer.
6. Ruling: the hub is the first settlement P08's greedy order places — the best site of the highest
   class — cost if wrong: a selection parameter in P32.
7. Ruling: the hub Chime is the first Chime and counts toward `chimes` — a floor's Chime count is
   one number — cost if wrong: a separate count.
8. Ruling: a child window that reaches the parent's void is refused — void in settlement and
   interior maps is not in scope — cost if wrong: towns on the rim (the Hem) wait for a later phase.
9. Ruling: the hub's implied constraint lives on `stages.settlements.hub`, the Chime's on
   `stages.travel.hub_chime_min` — each on the stage that measures it, in the path form validation
   already knows — cost if wrong: renamed paths.
10. Ruling: `ring-floor` is 128² over 8 km so eight seeds stay a slow test of seconds, not minutes —
    cost if wrong: a larger fixture.
11. Ruling: `frame.edges` is defined with the capability `void` but written on every terrain map,
    and only a package with void cells lists the capability. The umbrella says "`void` and the
    frame's edges come as a format capability named in `requires`"; this spec reads that as one
    capability that defines both, listed by the packages that use it (format §6), because side
    kinds alone change nothing a reader builds — cost if wrong: every terrain package lists `void`
    and 1.1 readers refuse them all.
12. Ruling: the walk model moves out of `TravelParams` into a shared kernel that the plan hands to
    every stage — one source for `pois` and `travel` (directive 1) — cost if wrong: a cross-stage
    equality check instead.

## 10. Left to the builder

- The exact numbers of `ring-floor` (uplift, climate, counts) that give rivers to both the hole and
  the outline on seeds 1–8.
- The void colour and the line styles of `rim` and `wall` in `truth`.
- Where the shared walk kernel lives (`kernels/` or `stages/terrain/travel/`), as long as `pois` and
  `travel` use one `WalkModel`.
