# P09 · Generator layer and generator tools — phase spec

Status: proposed (4 Dec 2026) · repo of the build: `theos-editor`
Source: `docs/specs/00-umbrella.md` §3 P09, `docs/generators.md`, decisions 0003 and 0004, and
the P07, P08, P14, P29, P30, P31, P34 and P49 specs. Scope and acceptance criteria come from
there; this spec decides how.

## 1. Goal

After P09 the editor knows generators only through the `Generator` trait of `docs/generators.md`
§1, with two adapters: **builtin**, which runs `theos-maps` in-process, and **process**, which
speaks the stdio protocol. On top of the trait sits one generator layer that the editor, the MCP
server and the CLI share:

- the **catalogue**: the generators registered in the settings, their `describe` and their
  recipes;
- **runs**: one request over N seeds gives N candidate runs in `.theos/cache/runs/`, with
  progress, cancel and per-seed results;
- **keeping** a candidate (a pick): its outputs are copied into the binaries folder, hashed, and a
  version record is written — by the human on the working tree, by an agent as a review entry;
- **notes**: the parent's open notes go into the run request when the generator accepts them,
  and humans and agents add and resolve notes;
- **tools**: `gen_catalogue`, `gen_runs` (read) and `gen_run`, `gen_pick`, `note_add`,
  `note_resolve` (propose) over MCP; `theos gen list | describe | run` in the CLI;
- **conformance**: `cargo xtask generator-check -- <command…>` for any process generator.

With P09 Claude can run four seeds of a map recipe over MCP, read the results per seed, and
propose keeping one, and Jann can do the same from a shell with `theos gen run`. The Maps screen
(P16), pins and cameras (P22) and pipelines (P27) build on this layer.

## 2. Acceptance criteria (verbatim from the umbrella)

**CE-29 Generator layer**
- CE-29.1 Generators registered in the settings (a part's default, the user's settings or
  `.theos/settings.toml`) are described and listed with their recipes.
- CE-29.2 A run over N seeds produces N candidate runs; keeping one writes a version record with
  outputs copied to the binaries folder and hashed.
- CE-29.3 Cancel stops a process generator's whole process tree on Windows, Linux and macOS, and a
  built-in generator's run at its next cancel point; partial outputs are discarded.
- CE-29.4 The built-in map generator runs in-process, each seed on a worker thread of its own,
  without Python, uv or network; a run that panics ends as a failed run and the editor keeps
  running.
- CE-29.5 `cargo xtask generator-check` passes for a conforming process generator and names the
  violation for one that breaks the protocol (both test fixtures).
- CE-29.6 Open notes of the parent are in the run request when the generator accepts notes.
- CE-29.7 Everything works with a fake generator used in tests, not only theos-maps.

**CE-30 Generator and note tools over MCP and the CLI**
- CE-30.1 `gen_catalogue` and `gen_runs` read; `gen_run`, `gen_pick`, `note_add`, `note_resolve`
  propose.
- CE-30.2 Claude runs four seeds of a recipe and reads the results per seed.
- CE-30.3 Picks and notes from agents land as review entries.
- CE-30.4 `theos gen list`, `theos gen describe <generator>` and
  `theos gen run <generator> <recipe> --seeds … --out <dir> [--recipe-file <path>]` use the same
  generator layer as the editor and MCP; `run` writes each seed's outputs and results and a contact
  sheet of all seeds to the folder, and never writes records or the binaries folder.

## 3. Scope

| In P09 | Elsewhere |
|---|---|
| The `Generator` trait, the `builtin` and `process` adapters, the registry over P14's merged `[generators.*]` tables | The `comfyui` adapter, workflows and readiness: P16 (it registers a third adapter on the same trait) |
| Candidate runs in `.theos/cache/runs/`, progress, cancel, discard | The Maps screen, run views, compare: P16 |
| Keeping a run (human and agent), version ids, binaries copied and hashed | Setting `picked` (canon): a plain field edit (P13, P16) |
| Notes in requests; adding and resolving notes (human API and agent tools) | The notes UI: P16 |
| The machine-aware memory budget, seeds in parallel (decision 0004) | Batch runs over many seeds and metrics: P33 |
| Input fillers for `number`, `enum` and `feature` | `cameras`: P22 registers its filler (§5.6) |
| `theos gen list | describe | run`, the contact sheet | Pipelines (`docs/generators.md` §8): P27 |
| `cargo xtask generator-check` and both fixtures | Running it in CI against `theos_blockout`: P23 |
| The Generators settings page's `detail` from `describe` (P14 §5.6) | |
| Two `theos-maps` additions: `estimate_request` (§5.7) and `levels` in the manifest frame (§5.4) | |
| The key-by-key merge of `[generators.*]` over three layers, also on P14's Generators page (J5) | |

The font licence texts that the binaries now embed (P08 §7) need a change of the release
workflow, a protected path. It goes in a gate PR of its own after P09; listed under Needs Jann.

## 4. Decisions

### 4.1 Decided by Jann (4 Dec 2026)

| # | Question | Decision |
|---|---|---|
| J1 | How `gen_run` behaves over MCP | Start, then poll: `gen_run` returns a run id at once; `gen_runs` reads the state and per-seed results and can wait up to 60 s |
| J2 | When an agent's pick copies its outputs into the binaries folder | At pick time; the version record is a review entry; a rejected entry leaves unreferenced files that a later clean-up removes |
| J3 | What stops a process generator's tree | The per-OS tree of `theos-vcs` (P46 §5.3), moved into a small crate both use |
| J4 | Where the conformance checker lives | A small protocol crate (types, process I/O, checker); the studio's process adapter and xtask both use it |
| J5 | How `[generators.<id>]` tables merge | Key by key over three layers, part default → user → project (G14), so a project can override only `recipes` (`docs/generators.md` §2) and a user can register generators of their own; the Generators page uses the same merge (amends P14 §5.6) |

J3 and J4 add two library crates; G4 names the crates, so this PR amends G4 (umbrella version 18)
and `docs/architecture.md` §3.

### 4.2 Sources read (4 Dec 2026)

- `docs/generators.md` §1–§6 (the trait, registration, the stdio protocol, what the editor does
  with a run, conformance, versions).
- `docs/specs/data-model.md` §3 (version ids), §8 (version records), §9.3 (notes), §10 (binary
  references).
- P08 §5.6 (memory estimate), §5.11 (contact sheet, fonts), §5.12 (library API), §6; P29 and P34
  (child maps through `from` and the `feature` input); P30 (levels, `base-<level>`); P31 (floor
  frame recipes with `number` inputs).
- P07 §5.2–§5.13 (sessions, `propose`, steps built inside `propose` like `script_propose`, the
  agent route, review entries, MCP tools); P48's tool layout; P14 §5.6 (Generators page rows,
  `detail`); P49 §5.9 (`GENERATOR_PROTOCOL`).
- Code: `theos_maps::{describe, run, RunRequest, RunOptions, RunManifest, Progress, CancelToken,
  RunError}`, `runner::memory::estimate`, `render::contact_sheet`;
  `theos_studio::settings::generators`; `theos_vcs::tree` (Windows job via `win32job`, Unix
  process group via `nix::killpg`); `theos_content::body::callout::note::{Note, NoteState}`;
  `theos_studio::propose`.

### 4.3 Approaches considered

**MCP run style (J1).**
- A, chosen: start, then poll. No MCP call outlives a client timeout, the editor sees agent runs
  as they go, and the same run files serve the editor, MCP and later P16.
- B: `gen_run` blocks until every seed is done and streams MCP progress. Simpler for the agent,
  but a 1024² run of four seeds takes minutes, and clients time out.

**Agent pick and binaries (J2).**
- A, chosen: copy at pick time. The version record on the session branch validates like any other
  record (no "missing binary" warning during review), and P07's approval stays as it is.
- B: copy at approval. Nothing is orphaned, but approval needs a generator hook and the review
  shows warnings.

**Process trees (J3).**
- A, chosen: move `theos_vcs::tree` into `theos-process`, used by `theos-vcs` and the generator
  layer. One implementation, already tested on three OSes, no new dependency.
- B: the `process-wrap` crate, migrating `theos-vcs` too. Less own code, a new dependency, and the
  migration of working code.
- C: both side by side. Two mechanisms for one job.

**Conformance (J4).**
- A, chosen: `theos-gen-protocol` with the protocol types, the stdio client and the checker;
  xtask depends on it alone and stays light (P56's fifteen-minute gate).
- B: xtask depends on `theos-studio`, which links `theos-maps`, `theos-content` and the rest into
  the gate's xtask build.
- C: xtask shells out to a `theos gen check`; xtask then builds a second binary.

**Where the layer lives.** `docs/generators.md` §1 puts the trait in `theos-studio`; the studio
already holds settings, sessions and the command layer that keeping needs. A separate
`theos-gen` crate would only move the trait away from what it calls. No alternative was kept.

## 5. Design

### 5.1 Parts, and the tool or crate each one uses

| Part | Where | Tool or crate |
|---|---|---|
| Process trees | new crate `theos-process` (moved from `theos-vcs`) | `win32job` (Windows job, kill on close), `nix::killpg` (Unix process group), `std::process` |
| Protocol types, validation, stdio client, conformance checker | new crate `theos-gen-protocol` | `serde`, `serde_json` (one JSON object per line), `theos-process`, `thiserror`, `tracing` |
| Fake process generator (fixture) | `theos-gen-protocol` bin target `theos-fake-generator` | `serde_json`; custom code (it is the fixture) |
| `Generator` trait, adapters, registry, runs, keep, notes, budget | `theos-studio::generate` | `theos-maps`, `theos-gen-protocol`, `sysinfo` (available memory), `std::thread`, `std::sync::mpsc`, `sha2` (already a studio dependency), `tempfile` |
| Note text edits | `theos-studio::generate::notes` | P02's `Note` spans (`theos-content`); no own Markdown parsing |
| Version records | `theos-studio::generate::keep` | P05's record builder and P06's `Create` command (human route), P07's `propose` (agent route) |
| MCP tools | `theos-mcp::tools::{gen_catalogue, gen_runs, gen_run, gen_pick, note_add, note_resolve}` | `rmcp`, `schemars` (one module per tool, P48) |
| CLI | `theos::gen` | `clap` (a `gen` subcommand), `theos_maps::render::contact_sheet` |
| `generator-check` | `xtask::generator_check` | `theos-gen-protocol::conformance` |
| Liveness of a run's owner | `theos-studio::session::alive` (P07) | reused |

No parser is written by hand: requests, events, manifests and `describe` are `serde` types; notes
come from P02's grammar; settings from P14's resolver.

### 5.2 `theos-process`

`theos_vcs::tree` moves unchanged into `crates/theos-process` as `Tree::{spawn, stop}`, made
public, with its tests. `theos-vcs` depends on it; its git cancel (P46 §5.3) behaves as before
and its tests stay where they are. The crate depends on `win32job` (Windows) and `nix` (Unix)
only, so `theos-gen-protocol` and xtask can use it without the rest of the workspace.

Additions for generators, each with a test on each OS (CLAUDE.md, code paths that differ per OS):
- `Tree::spawn` takes the `Command` with piped stdout and stderr, as git's does;
- `Tree::stop` is idempotent and returns once the tree's leader has exited or the grace period
  (P46's order) has passed.

### 5.3 `theos-gen-protocol`

The protocol of `docs/generators.md` §3 as types, its rules as functions, and a client for the
stdio protocol. It knows no records, settings or editor.

- **Constants:** `PROTOCOL: u32 = 1`. `theos_studio::GENERATOR_PROTOCOL` (P49) re-exports it, so
  `--version` keeps printing `generator protocol 1`.
- **Types** (`serde`, unknown keys kept in a `rest` map where the protocol allows growth):
  `Description { protocol, name, version, produces, accepts_notes, recipes }`,
  `Recipe { id, title, inputs: BTreeMap<String, InputDecl>, seeded }`,
  `InputDecl` = `Number { default, min, max, integer } | Enum { values, default } |
  Feature { parent_types } | Cameras | Other { type_name, raw }` (an unknown input type is kept,
  and a run that needs it is refused with its type named),
  `Request { protocol, recipe, seed, inputs, from, notes }`, `Note { id, about, text }`,
  `Event = Progress { stage, done, total } | Done { manifest } | Error { message }`,
  `Manifest { protocol, generator, recipe, seed, inputs, outputs, results, frame, rest }`,
  `Frame { size_m, origin_m, levels }`.
- **Rules** (pure functions, each its own module, registered in one list so a new rule is one
  module and one line):
  - `describe`: `protocol` supported; `name` and `version` non-empty; recipe ids unique;
    every input declaration well formed (`min ≤ default ≤ max`, `integer` defaults integral,
    `enum` default among its values);
  - `inputs`: a request's inputs against the recipe's declarations (`number` range and
    integrality, `enum` values, `feature` a string; no undeclared keys; defaults filled);
  - `manifest`: `generator` is `name@version` of `describe`; `recipe`, `seed` and `inputs` echo
    the request; every output path is relative, inside `--out` after normalisation, and names an
    existing file; result keys match `^[a-z][a-z0-9_]*$`; result values are numbers, booleans or
    strings of at most 200 characters; constraint keys come as the §3 quadruple (`<name>`,
    optional `<name>_min`/`<name>_max`, `<name>_ok` boolean) whenever any `_ok` key is present;
    `frame.size_m` two positive numbers; `levels` ids unique and elevations rising;
  - `out_dir`: after the run nothing exists in `--out` that the manifest does not name except
    the manifest itself.
- **Client** (`process::run`): writes the request to a temporary file, spawns `<command…> run
  --request <file> --out <dir>` through `theos_process::Tree`, reads stdout line by line (each
  line one JSON `Event`; anything else is a violation), forwards stderr lines to `tracing` and to
  a log callback, and on `Done` reads and checks the manifest. `process::describe` runs
  `<command…> describe` and checks its one JSON object. Both take a `Cancel` (an
  `Arc<AtomicBool>` polled by the reader thread every 50 ms) and an optional timeout; either one
  stops the tree. Outcomes: `Ok(Manifest)`, `Failed { message, exit }` (an `error` event or a
  non-zero exit), `Violation { rule, detail }`, `Cancelled`, `TimedOut`.
- **Conformance** (`conformance::check(command, options) -> Report`): runs `describe`, then one
  `run` of the first recipe (or `--recipe`) with seed 1, default inputs and no `from`, into a
  temporary folder, with a timeout of 120 s (option). Every rule is applied; the report lists
  each violation with its rule id and detail, and passes only when there are none. A recipe
  whose inputs have no defaults and are not `number`/`enum` (a `feature` or `cameras` input) is
  skipped with a note, and the check needs at least one runnable recipe.

**The fake generator** (`theos-fake-generator`, `test = false`, never shipped): a small program
that speaks the protocol and takes a mode from its first argument after `describe`/`run` is
inserted by the test (`theos-fake-generator <mode> describe|run …`). Modes: `ok` (two recipes,
one with `number` and `enum` inputs, `accepts_notes: true`, writes `image` and `data` outputs and
echoes the request's notes into `results.notes_seen`), `slow` (progress every 100 ms for 60 s),
`spawn-child` (starts a grandchild copy of itself in `slow` mode, writes both process ids to a
file in `--out`, then sleeps), and one mode per violation the tests name: `bad-json-line`,
`missing-manifest`, `output-outside`, `bad-result-key`, `leftover-file`, `wrong-echo`,
`bad-constraint`, `exit-nonzero`. `theos-gen-protocol`'s own tests use it through
`CARGO_BIN_EXE_theos-fake-generator`; tests in other crates find it through a helper that builds
it once (`cargo build -p theos-gen-protocol --bin theos-fake-generator`) and returns its path.

### 5.4 The `Generator` trait (`theos-studio::generate`)

```rust
pub trait Generator: Send + Sync {
    fn describe(&self) -> Result<Description, GenError>;
    fn run(&self, job: &SeedJob, out: &Path, events: &mut dyn FnMut(RunEvent),
           cancel: &Cancel) -> Result<Manifest, GenError>;
    fn memory_estimate(&self, job: &SeedJob) -> Result<Option<u64>, GenError>;   // None: unknown
}
```

- `Description` and `Manifest` are `theos-gen-protocol`'s types: the built-in adapter maps
  `theos_maps::{Description, RunManifest}` onto them one to one (P08 §5.12), so every consumer
  sees one shape whatever the adapter.
- `SeedJob { recipe, seed, inputs, from: Option<PathBuf>, notes }` is one seed's request.
- `RunEvent` is `Progress { stage, done, total }` or `Log(String)`.
- `Cancel` is one flag per run, shared by its seeds.
- `GenError` (`thiserror`) separates refused (bad request, unknown recipe, input out of range,
  over the budget), failed (the generator's error or panic, with its message), cancelled and
  protocol violations, so the CLI, MCP and the editor map them the same way (P08 ruling: P09
  maps `RunError` by variant).

**Adapters**, each one module, registered by name in one table (`ADAPTERS`), so P16's `comfyui`
is one module plus one line:

- **`builtin`**: `generator = "theos-maps"` maps to the `theos_maps` functions. `recipes` folders
  are the project's `recipes` path (when it exists) plus a `--recipe-file`'s temporary folder
  last. `run` calls `theos_maps::run` with a `CancelToken` that mirrors the run's `Cancel`, and
  `RunOptions.memory_budget` from §5.7. A `RunError::Cancelled` is `cancelled`, a
  `StagePanicked` is `failed` with the panic's message, `OverBudget`/`Recipe` are `refused`.
  The list of linked generators (P14's `settings::generators::BUILTIN`) moves here and is
  derived from the table.
  - **Mapping.** `theos_maps::RunManifest` maps onto the protocol `Manifest` field by field; the
    adapter adds `protocol: 1`, and `timing` goes into `rest`. `theos_maps::ManifestFrame` gains
    `levels: Option<Vec<{id, elevation_m}>>`, filled from the plan for a map with levels (P30),
    as `docs/generators.md` §3 asks of any map generator; it is the second library addition of
    P09 and changes no package or golden hash.
  - **Errors** by variant: `Recipe`, `Child`, `OverBudget` and `OutputExists` are *refused* (the
    request cannot run as given); `Cancelled` is *cancelled*; every other variant (`StageFailed`,
    `StagePanicked`, `FindingFailed`, the three `NonFinite*`, `Render`, `Output`, `Format`, `Io`)
    is *failed* with its message. A variant added later is *failed* until it is mapped (the match
    has no wildcard arm, so the compiler names it).
- **`process`**: `command` from the settings, run with the project root as working directory, via
  `theos-gen-protocol::process`. Seeds of a process generator run one at a time (§5.7).

### 5.5 Registry and catalogue (CE-29.1)

- **Merge (J5).** `settings::generators::merged(layered, enabled_parts) -> Vec<(id, table,
  layers)>` merges each `[generators.<id>]` key by key: the enabled parts' defaults, then the
  user file, then `.theos/settings.toml`; a later layer's key replaces the earlier value whole
  (arrays are not concatenated). Ids keep the order of first appearance. `rows` (the Generators
  page) and the registry both read `merged`, so they never disagree; a row's `layer` becomes the
  highest layer that set any key. A project entry `[generators.maps] recipes = "x"` is then a
  valid built-in generator with other recipes, as `docs/generators.md` §2 describes. P14's tests
  that expect a whole-table replacement change with it; P14 §5.6 is amended in this PR.
- Relative paths (`recipes`, a `command` program with a path separator) are resolved against the
  project root whichever layer set them.
- `Registry::load(layered, enabled_parts, project_root)` builds one adapter per merged table. An
  entry that does not build (unknown adapter, missing key) stays in the catalogue with its error,
  as on the Generators page.
- `catalogue(registry) -> Vec<CatalogueEntry { id, adapter, produces, describe: Result<Description,
  String> }>` calls `describe` on each generator. `describe` of a process generator has a 10 s
  timeout. Nothing is cached in P09: `describe` of the built-in generator takes milliseconds,
  and a process generator is described only when a caller lists the catalogue.
- The Generators settings page fills each row's `detail` from the catalogue: `name@version · N
  recipes` or the error (P14 §5.6 left the field for this). The page keeps its status column.

### 5.6 Run requests: inputs, `from`, notes (CE-29.6)

A run request names `generator`, `recipe`, `seeds` (a list of distinct non-negative integers, at
least one, at most 64), `inputs` (a JSON object), and, for the editor and MCP, `parent` (the id of
the `map` or `concept` record the run is for) and optionally `from` (the id of a version of that
kind). Before any seed starts:

1. **Recipe and inputs:** the recipe must be in the generator's `describe`; the inputs are checked
   and completed by `theos-gen-protocol`'s `inputs` rule. Then each input type with a filler runs
   it. Fillers are a registry keyed by input type, one module each:
   - `number`, `enum`: nothing to fill (the rule checked them);
   - `feature`: needs `from`; reads the `features` output of the `from` version (GeoJSON through
     the `geojson` crate, already in the workspace), refuses an id that is not there or whose
     `properties.type` is not in `parent_types`;
   - `cameras`: no filler in P09; a run of a recipe with a `cameras` input is refused with
     "input type cameras needs the map cameras of P22". P22 adds its filler as one module.
2. **`from`:** the version record is read in the caller's workspace (the human's, or the
   session's worktree for an agent). The path sent is the binaries-folder path of its `package`
   output when it has one, else its only output; a version with several outputs and no `package`
   is refused, naming its roles. The hash of that file is checked first; a mismatch refuses the
   run.
3. **Notes:** when `describe` says `accepts_notes: true`, the parent's notes whose state is
   `open` (P02's `NoteState::Open`) go into `notes` as `{ id, about, text }`: `about` is the
   note's version link target, or the parent's id when the note names no version; `text` is
   P02's text without title and caption. Otherwise `notes` is empty. Notes come from the same
   workspace as `from`.

The CLI has no parent: its `from` is a file path (`--from <path>`, optional) and it sends no
notes (§5.11).

### 5.7 Runs, seeds in parallel and the memory budget (CE-29.2, CE-29.4)

**A run** is one request over its seeds. `start(registry, request, owner) -> RunHandle` creates
`.theos/cache/runs/<run id>/` in the project (the main checkout, also for agent runs, so the
editor sees them), writes `run.json`, and returns at once. `<run id>` is
`r-<yyyymmdd>-<hhmmss>-<4 hex>` (UTC, sortable, the hex from the OS random source through
`tempfile`'s name generator).

`run.json` (written whole, atomically: temporary file and rename, LF):

```json
{"id": "r-20261204-101500-3fa2", "generator": "maps", "recipe": "hearth-valley",
 "parent": "f04-terrain", "from": null, "inputs": {}, "notes": ["n3"],
 "owner": {"by": "human", "started": "2026-12-04T10:15:00Z"},
 "seeds": [{"seed": 1, "state": "done", "results": {"relief_m": 1234, "pass": true},
            "outputs": {"base": "s1/s1-base.png"}, "message": null},
           {"seed": 2, "state": "running", "progress": {"stage": "erosion", "done": 3, "total": 7}}]}
```

- `owner.by` is `human` or the session id (`s-0004`).
- Seed states: `queued`, `running`, `done`, `failed`, `cancelled`, `refused`. A seed's outputs
  live in `s<seed>/` with its `manifest.json`; output paths in `run.json` are relative to the run
  folder.
- Only the owning process writes `run.json`. The owner holds an OS file lock on
  `<run>/owner.lock` for the run's life, built like P07's session liveness
  (`theos_studio::session::{hold, is_alive}`, an exclusive lock that ends with the process). A
  reader that finds `running` or `queued` seeds while nobody holds the lock reports them as
  `abandoned`; the files stay until the run is discarded. The same lock serves human, CLI and
  agent owners.
- `discard(run id)` removes the folder; refused while the owner lock is held.

**Seeds** run on worker threads (`std::thread`, one per running seed); events reach the run's
writer thread through `std::sync::mpsc`; `run.json` is rewritten at most every 250 ms and on
every state change. Each worker runs its seed inside `catch_unwind`, so a panic outside
`theos-maps`'s own guard (in an adapter or the fake) ends that seed as `failed` with the panic's
message; the process, the other seeds and later runs go on (CE-29.4).

**The memory budget** (decision 0004; status "Needs Jann" entry for P09's spec):
- `budget = max(3 GiB, half of the memory available when the run starts)`, read with `sysinfo`
  (`System::refresh_memory_specifics(MemoryRefreshKind::nothing().with_ram())`,
  `available_memory()`).
- A seed's estimate comes from `Generator::memory_estimate`: the built-in adapter calls the new
  `theos_maps::estimate_request(request, recipe_dirs) -> Result<MemoryEstimate, RunError>`, which
  plans the recipe as `run` would and returns P08's `estimate(plan)`; a process generator returns
  `None`.
- **Built-in** seeds start while the bytes of the seeds already running plus the next seed's
  estimate fit in the budget, and never more at once than `std::thread::available_parallelism`.
  At least one seed always runs. Each run passes `memory_budget = budget` to `theos_maps`, so a
  single seed above the whole budget is refused as before (P08 §5.6).
- The budget is one per process (a `MemoryPool` in the studio shared by all runs of that
  process), so two runs in the editor share it.
- **Process** seeds run one at a time: their memory is unknown.

**Cancel** (CE-29.3): `RunHandle::cancel()` sets the run's flag. Queued seeds become `cancelled`
without starting; a built-in seed stops at `theos-maps`' next cancel point; a process seed's tree
is stopped through `theos-process`. A cancelled or failed seed's `s<seed>/` folder is removed
(partial outputs are discarded); `theos-maps` already removes the files it created, and the
process adapter removes the whole seed folder. Cancel is in-process: the editor cancels its own
runs, and an agent's runs end with its MCP process (ruling 6).

### 5.8 Keeping a run (CE-29.2, CE-30.3)

`keep(workspace, route, run id, seed, addresses) -> KeptVersion` for a `done` seed:

1. **Version id:** `<parent>-v<N>`, `N` one above the highest `-v<k>` among the parent's versions
   in the caller's workspace (the human's index, or the session's worktree). Data model §3.
2. **Binaries:** each output is copied into the binaries folder (P14's `binaries_root`) under
   `<concepts|maps>/<parent>/` (the parent's kind decides) as
   `<version id>-<role>-<first 8 hex of its SHA-256>.<extension of the output>`; the hash is
   computed while copying (`sha2`). A file that already exists with the same name is reused only
   when its bytes hash the same, else the keep is refused (data model §10: never overwrite a
   binary the editor did not write). The hash in the name makes a collision with a rejected
   agent pick's files impossible (J2).
3. **The record:** a `map-version` or `concept-version` (data model §8) built with P05's record
   builder: `<kind>` = the parent, `generator` = the manifest's `generator`, `recipe`, `seed`,
   `inputs`, `from` (the version id, when the run had one), `outputs` (role → `path@sha256:<hex>`),
   `results`, `addresses` (when given; every id must be a note of the parent), `rating: unrated`,
   and for maps `frame` from the manifest's `frame` (`size_m`; `parent` and `origin_m` for a child
   map, `parent` being the `from` version; `levels` as the list of level ids).
4. **Human route:** one P06 `Create` command under the repo lock on the working tree. **Agent
   route:** `gen_pick` (§5.10), a step built inside P07's `propose`.

Keeping never changes the seed's outputs. It appends to `s<seed>/kept.json`, a list with one
entry per keep, written atomically under the project root's repo lock (P06 §5.9; P07 §5.6 takes
the same lock), a file of its own so `run.json` keeps one writer:
- a human keep: `{"version": "<id>", "by": "human"}`;
- an agent pick: `{"version": "<id>", "by": "<session>", "entry": "<session>.<n>"}`, written after
  the commit. Readers show it with the entry's state from P07's `review::list` (`pending`,
  `approved`, `rejected`), so a rejected pick never reads as kept.

### 5.9 Notes

`theos-studio::generate::notes` builds new record text from P02's parsed notes and their spans;
it never parses Markdown itself.

- **Add** `(record, text, about: Option<version id>)`: the next id `n<k>` (one above the highest
  number of the record's notes, any state), the callout `> [!note] n<k> · [[<about>]] · open`
  (without the link when `about` is absent), the text's lines prefixed with `> `, appended at the
  end of the `## Notes` section, or a new `## Notes` section at the end of the body when there is
  none. One empty line separates it from what comes before.
- **Resolve** `(record, note id, resolution)`: replaces the note's `state_span` with `resolved by
  [[<version id>]]` or `dropped`. Resolving needs the note to be `open`; the version must be a
  version of the record.
- Human route: a P06 `Edit` with the record's current text as base. Agent route: `note_add` and
  `note_resolve` (§5.10).

Untouched bytes stay identical (G5); tests compare whole files.

### 5.10 MCP tools (CE-30.1, CE-30.2, CE-30.3)

One module per tool (P48's layout), results with `RecordRef` and marks where they name records.

| Tool | Class | Input | Result |
|---|---|---|---|
| `gen_catalogue` | read | — | per generator: id, adapter, produces, and its `describe` (recipes with inputs) or its error |
| `gen_runs` | read | `run` (optional), `wait_s` (0–60, default 0) | without `run`: the runs of this project, newest first (id, generator, recipe, parent, owner, seed states); with `run`: that run in full, every seed's state, progress, results, `pass`, message and output paths (absolute, so the client can open the images). With `wait_s` it returns as soon as the run has no `queued` or `running` seed, or after `wait_s` |
| `gen_run` | propose | `generator`, `recipe`, `seeds`, `inputs`, `parent`, `from` | the run id and the seeds as `queued` |
| `gen_pick` | propose | `run`, `seed`, `addresses`, `summary` | P07's `Proposed`: the review entry with the new version record |
| `note_add` | propose | `record`, `text`, `about`, `summary` | `Proposed` |
| `note_resolve` | propose | `record`, `note`, `resolved_by` or `dropped`, `summary` | `Proposed` |

- The propose tools go through P07's `proposing`: the session opens on the first call, a paused
  or closed session is refused, and locked records (P07 §5.7) are refused as for
  `codex_propose`.
- `gen_run` writes no record; it is a propose tool because it acts in the agent's name and spends
  the machine's time. It reads `parent`, `from` and notes in the session's worktree and starts
  the run in the MCP process with `owner.by` = the session id. One run per session at a time:
  a second `gen_run` while the session's run has `queued` or `running` seeds is refused with
  "busy: r-…" (ruling 7).
- `gen_pick`, `note_add` and `note_resolve` are new step kinds built inside `propose` after the
  session is brought current (like `script_propose`, P07 §5.5): `Step::Pick` copies the binaries
  (§5.8 step 2) and becomes a `create`; `Step::NoteAdd` and `Step::NoteResolve` become an `edit`
  of the parent with the text of §5.9. Each call is one review entry (CE-30.3).
- `gen_pick` of a run owned by another session or by the human is allowed: picking is a proposal
  the human reviews.

### 5.11 CLI: `theos gen` (CE-30.4)

```text
theos gen list [--project <dir>] [--json]
theos gen describe <generator> [--project <dir>] [--json]
theos gen run <generator> <recipe> --seeds <list> --out <dir>
              [--recipe-file <path>] [--input <key>=<value>]… [--from <path>] [--project <dir>]
```

- The project is resolved as by every `theos` command (P05); the registry is the same as the
  editor's. `list` prints the catalogue, `describe` one generator with its recipes and inputs.
- `--seeds` takes `1-4`, `1,5,9` or a mix (`1-3,8`).
- `--input key=value`: the value parsed as JSON when it parses (`3`, `true`, `"x"`), else as a
  string; checked by the `inputs` rule like any request.
- `--recipe-file` (builtin only): the file is copied into a temporary folder that is added last to
  the recipe folders, so it wins over a recipe with the same id. A process generator has no
  recipe files in the protocol, so the option is refused for it.
- `run` uses `start` with an owner `cli` and a run folder inside `--out` instead of
  `.theos/cache/runs/`: `--out` must not exist or be empty. It writes `<out>/s<seed>/` per seed
  (outputs and `manifest.json`), `<out>/run.json`, and `<out>/contact-sheet.png`:
  `theos_maps::render::contact_sheet` over each successful seed's first PNG output (by role:
  `base`, `truth`, else the first `.png` in the manifest's order), labelled `s<seed>`. A seed
  without a PNG output is left off the sheet; with none at all, no sheet is written and that is
  said.
- It never writes records or the binaries folder, and needs no binaries folder.
- Ctrl+C cancels the run (§5.7): a handler installed with the `ctrlc` crate sets the run's
  `Cancel`, so a process generator's tree is stopped and partial outputs are removed before the
  CLI exits with code 130. A process generator runs in its own process group on Unix, so the
  terminal's Ctrl+C does not reach it directly (ruling 8).
- Progress goes to stderr, one line per event; the per-seed results table to stdout (`--json`:
  `run.json`). Exit codes as P05: 0 every seed done, 1 a seed failed, 2 refused.

### 5.12 `cargo xtask generator-check` (CE-29.5)

`cargo xtask generator-check [--recipe <id>] [--timeout <s>] -- <command…>` calls
`theos_gen_protocol::conformance::check` and prints one line per violation (`rule: detail`) and a
verdict; exit 0 on pass, 1 on violations. It is no check of the gate (P00: "not a required
check unless a gate PR says so"); P23 runs it against `theos_blockout`. Tests: the fake generator in `ok` mode passes;
each violation mode fails and names its rule.

### 5.13 Fixtures and tests

- **Fake built-in generator** (`theos_studio::test_support::FakeGenerator`, CE-29.7): implements
  `Generator` in-process with scripted behaviour per seed (`ok` with outputs and results, `panic`,
  `slow` with cancel points, `fail`, an estimate in bytes), registered through the adapter table
  under `adapter = "builtin"`, `generator = "fake"` in test settings. Every studio test of runs,
  keep, notes and budget uses it; theos-maps appears only in the tests that prove the built-in
  map adapter (CE-29.4) and in one end-to-end MCP test of four seeds of a P08 recipe.
- **Fake process generator** (§5.3) for the process adapter, cancel and conformance.
- **Projects:** synthetic fixture projects in `crates/theos-studio/tests/fixtures/` with one
  `map` record that has open, resolved and dropped notes, and `.theos/settings.toml` registering
  the fakes; marked synthetic.
- **Process trees:** `spawn-child` mode, cancel, then both process ids are gone (Windows:
  `OpenProcess` fails or the exit code is set, via `sysinfo`'s process lookup; Unix: `kill(pid,
  0)` reports no such process, via `nix`), on each OS.
- **No Python, uv or network** (CE-29.4): a test runs `theos gen run maps <P08 recipe>` as a child
  process with `PATH` set to an empty folder, and checks it succeeds; a second test reads
  `cargo metadata` and checks that the normal dependency tree of `theos-maps` holds no HTTP or
  socket client crate (`reqwest`, `ureq`, `hyper`, `isahc`, `curl`).

### 5.14 How each AC is proven

| AC | Test(s) |
|---|---|
| CE-29.1 | registry over defaults, user and project layers lists each generator with its recipes (fake builtin + fake process); a broken entry stays listed with its error; the Generators page `detail` |
| CE-29.2 | a run over 3 seeds gives 3 `done` seeds with outputs in the cache; keep writes a version record whose `outputs` hash the copied files; name and hash collision rules |
| CE-29.3 | process: `spawn-child` cancelled, both pids gone, seed folder removed, on each OS; builtin: fake `slow` seed cancelled at its next cancel point, outputs removed; a theos-maps run cancelled |
| CE-29.4 | theos-maps seeds run on distinct worker threads (thread ids in events); the empty-`PATH` CLI run; a panicking fake seed ends `failed` while the other seeds finish and a later run succeeds; the budget admits seeds by estimate |
| CE-29.5 | `generator-check` passes for `ok`, fails naming the rule for each violation mode |
| CE-29.6 | the fake process generator (`accepts_notes: true`) sees exactly the open notes; a generator with `accepts_notes: false` gets none |
| CE-29.7 | the studio's run, keep and note tests use only the fakes |
| CE-30.1 | the six tools are registered with their classes; read tools need no session, propose tools open one |
| CE-30.2 | over the MCP server: `gen_run` four seeds of a P08 recipe, `gen_runs` with `wait_s` until done, per-seed results and outputs |
| CE-30.3 | `gen_pick`, `note_add`, `note_resolve` each create one review entry (`review::list`), and approving the pick lands the version record |
| CE-30.4 | `theos gen list`, `describe`, `run` with `--seeds 1-2`, `--recipe-file`, contact sheet written, no record and no binaries-folder file; the same registry as the studio's |

### 5.15 Document changes in this PR

- `docs/specs/00-umbrella.md` version 18: G4 adds `theos-process` and `theos-gen-protocol`
  (libs).
- `docs/architecture.md` §3: the two crates in the crate table; `theos-vcs` and `theos-studio`
  name their use.
- `docs/specs/phases/P14-start-and-settings.md` §5.6: the merge of `[generators.*]` becomes
  key by key over three layers (J5), noted as an amendment by P09.
- `docs/status.md`: P09 → `spec-pr`; P56 → `done`.

## 6. Interfaces other phases use

| Interface | Used by |
|---|---|
| `theos_studio::generate::{Generator, Registry, catalogue, start, RunHandle, RunRequest, keep, discard, notes}` | P16 (Maps and Concepts screens), P22 (version frames), P27 (pipelines run stages through `start`), P33 (batch runs) |
| The adapter table (`ADAPTERS`) | P16 adds `comfyui` |
| The input filler registry | P22 adds `cameras` |
| `.theos/cache/runs/<id>/run.json` | P16 (run views; the editor watches the folder) |
| `theos_gen_protocol::{Description, Manifest, rules, process, conformance}` | P23 (`generator-check` on `theos_blockout`), the engine |
| `theos_process::Tree` | `theos-vcs`; any later child process (P17's LLM tools if they spawn) |
| `theos_maps::estimate_request`, `ManifestFrame.levels` | the budget; P33; keep (version `frame.levels`) |
| `settings::generators::merged` | the Generators page (P14), P16 |

## 7. Risks

| Risk | Mitigation |
|---|---|
| `available_memory` differs by OS (Linux `MemAvailable`, macOS compressed memory) | The 3 GiB floor; at least one seed always runs; `theos-maps` refuses a seed above the budget before allocating |
| A process generator's grandchild escapes its tree (double fork with `setsid` on Unix) | Documented in `docs/generators.md` §3 already ("must not leave anything outside `--out`"); conformance does not try to detect it; the job on Windows catches every descendant |
| Two writers of one file (owner and keeper) | The owner alone writes `run.json`; keeps go to `s<seed>/kept.json`, written atomically under the repo lock |
| Version-number collisions between a human keep and an agent pick on the same parent | The approval of the agent's create fails as for slugs (P07 §5.9); binary names carry the hash, so no file is overwritten |
| Orphaned binaries from rejected agent picks | Accepted (J2); a later clean-up lists binaries no record references |
| The fake process generator's build in other crates' tests slows them | Built once per test run by the helper; most studio tests use the in-process fake |
| Moving `theos_vcs::tree` breaks git cancel | The move keeps the code and its tests; P46's cancel tests run unchanged |

## 8. Review Focus — inputs most likely to break it

- Seeds lists with duplicates, zero seeds, 65 seeds, `u64::MAX`.
- Inputs out of range, non-integral for `integer`, unknown keys, an unknown input type, a
  `feature` id absent from the `from` version or of the wrong type.
- A process generator that writes a partial JSON line, a line over 1 MiB, nothing at all, exits 0
  without `done`, writes `done` twice, names an output `../x` or an absolute path, or leaves an
  extra file.
- Cancel at every point: before a seed starts, during describe, between `done` and the manifest
  read, after the last seed.
- A panic inside the progress callback; a panic in the fake while another seed holds the budget.
- Notes: none, `## Notes` missing, notes outside `## Notes`, a note about a version of another
  record, CRLF bodies, a note whose text has lists or code blocks.
- Keep: a binaries folder that is missing or read-only, an existing file with other bytes, a
  parent with `-v9` and `-v10` (numeric, not lexical, order), a run whose owner died mid-run.
- Paths with spaces and non-ASCII characters in the project root, the binaries folder, `--out`
  and `--recipe-file` on Windows.
- An MCP client that calls `gen_runs` with `wait_s` 60 while the run is cancelled.

## 9. Rulings (Claude's calls)

1. Ruling: the layer lives in `theos-studio::generate`, not in a new crate — `docs/generators.md`
   §1 puts the trait there and keeping needs the studio's commands — cost if wrong: a later move
   of one module.
2. Ruling: protocol types are `theos-gen-protocol`'s, and the built-in adapter maps
   `theos_maps`' types onto them — one shape for every consumer, and `theos-maps` stays free of
   protocol code — cost if wrong: one mapping module.
3. Ruling: process generators run one seed at a time — their memory and CPU needs are unknown —
   cost if wrong: a `parallel` key in the generator's settings later.
4. Ruling: the budget is per process and read once per run — simple and enough for one editor
   and one MCP server on one machine — cost if wrong: two processes together can exceed half the
   free memory; the 3 GiB floor and P08's refusal before allocation bound it.
5. Ruling: no `describe` cache in P09 — the built-in describe is fast, and a process describe runs
   only when the catalogue is listed — cost if wrong: P16 adds a cache keyed by settings and
   recipe folder times.
6. Ruling: cancel is in-process; no cancel file across processes — the editor cancels its runs,
   an agent's runs end with its process — cost if wrong: P16 adds a `cancel` file the owner polls
   if the Maps screen must stop agent runs.
7. Ruling: one active run per agent session — keeps an agent from queueing the machine full —
   cost if wrong: a limit in the settings later.
8. Ruling: the CLI handles Ctrl+C with the `ctrlc` crate and cancels the run — a process
   generator sits in its own process group on Unix and would outlive the CLI otherwise — cost if
   wrong: one small dependency.
9. Ruling: binary names carry the first 8 hex digits of the hash — readable names plus no
   collision with rejected agent picks — cost if wrong: longer file names.
10. Ruling: result string values are capped at 200 characters — "short strings" of the protocol
    need a number to be checkable — cost if wrong: one constant.
11. Ruling: `gen_run` is refused for a recipe with a `cameras` input until P22 — the camera
    grammar is P22's — cost if wrong: none; P22 adds the filler.
12. Ruling: run ids are time-based (`r-<utc>-<hex>`), not numbered — no lock or counter across
    processes — cost if wrong: none.

## 10. Left to the builder

- The exact JSON field names of the MCP results beyond those named here, following P48's style.
- Thread and channel structure inside a run, as long as `run.json` follows §5.7.
- The text layout of `theos gen list` and `describe`.
- The `sysinfo` version and features (memory only, no default features if it builds so), probed
  on the pinned toolchain; the plan names it.
