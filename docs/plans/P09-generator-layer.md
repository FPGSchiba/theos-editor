# P09 · Generator layer and generator tools — implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (CLAUDE.md) to implement this plan task by task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** one generator layer behind the `Generator` trait (`builtin` = `theos-maps` in-process,
`process` = the stdio protocol) that the editor, the MCP server and the CLI share: catalogue,
candidate runs over N seeds, cancel, keeping a run as a version record, notes, the `gen_*` and
`note_*` MCP tools, `theos gen`, and `cargo xtask generator-check`.

**Architecture:** four layers, bottom up.
- `theos-process` (new, no workspace deps): `theos_vcs::tree` moved and made public.
- `theos-gen-protocol` (new, depends on `theos-process` only): protocol types, rules, the stdio
  client, conformance, and the fixture bin `theos-fake-generator`.
- `theos-studio::generate`: trait, adapters, registry, request preparation, runs and budget,
  keep, notes. `theos-maps` gains `estimate_request` and `ManifestFrame.levels`.
- Binaries: `theos gen …`; `theos-mcp` tools; `xtask generator-check`.

**Tech stack:** Rust 2024 (toolchain from `rust-toolchain.toml`). Existing: `serde`,
`serde_json`, `thiserror`, `tracing`, `tempfile`, `sha2`, `geojson`, `win32job`, `nix`, `rmcp`,
`schemars`, `clap`, `tokio`. New workspace dependencies: `sysinfo` (memory only; probe the newest
release at least 14 days old with `default-features = false` and the `system` feature on the
pinned toolchain, Windows first) and `ctrlc` (same rule). `tokio` gains the `time` feature for
`theos-mcp` (`gen_runs` waits without blocking the runtime, ruling P1). Each new dependency must
pass `cargo xtask gate --only deny`.

**Spec:** `docs/specs/phases/P09-generator-layer.md` (approved in #125). Read it with this plan;
§5.x are the spec's sections. Builds on: P07 spec §5.5–§5.13 (`propose_built`, `proposing`),
P08 §5.6, §5.11, §5.12, P14 §5.6, P46 §5.3, P48's tool layout, P52 (slow tests: a name segment
starting with `slow_`).

**Order:** 1 → 2 → 3 → 4 → 5. 6 and 7 any time. 8 after 2 and 6. 9 after 7 and 8. 10 after 8.
11 after 10. 12 any time after 8. 13 after 11 and 12. 14 after 11. 15 after 13 and 14. 16 after
11. 17 last.

## Global Constraints

The umbrella's global constraints G1–G16, verbatim (`docs/specs/00-umbrella.md` §2):

- **G1** Repositories: `theos-editor` (this repo) holds the editor and the map generator
  (`theos-map-format`, `theos-maps`). `tower-of-theos` holds the content project, its map recipes
  and the blockout generator. `Theos-Engine` is never a dependency, except behind the cargo
  feature `engine`, which no phase here builds; the engine may depend on the map crates.
- **G2** Platforms: Windows 11 x64 (primary), Linux x64, and macOS 13 or later on Apple silicon
  and Intel (universal builds). Every PR is checked on Linux; Windows and macOS on Apple silicon
  are checked on every PR that touches code, weekly, on demand (a label on the PR) and before
  every release, and macOS on Intel on demand and before every release; only the Linux checks
  are required (`docs/gate.md` §1).
- **G3** Rust: stable toolchain pinned in `rust-toolchain.toml`, edition 2024, `unsafe_code`
  forbidden, `Cargo.lock` committed, all builds `--locked`.
- **G4** Crates: `theos-content`, `theos-vcs`, `theos-studio`, `theos-map-format`, `theos-maps`,
  `theos-process`, `theos-gen-protocol` (libs); `theos-build` (lib, build-dependency of the binaries only); `theos`, `theos-mcp`,
  `theos-editor` (bins); `xtask`. Paths `crates/<name>`, `xtask/`. UI in `editor-ui/`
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

Phase ACs, verbatim (umbrella §3 P09):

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

## Review Focus

Spec §8 lists the inputs most likely to break P09. The five no task below tests by construction,
each now pinned to its owning task:

1. A process generator that writes a line over 1 MiB, or exits 0 without `done` → a protocol
   violation naming the rule, never a hang or a panic (Task 4).
2. Cancel during `describe` or between `done` and the manifest read → the seed is `cancelled`, its
   folder is gone, and the tree is stopped (Tasks 4, 11).
3. Paths with spaces and non-ASCII characters in the project root, binaries folder, `--out` and
   `--recipe-file` → work on Windows (Tasks 13, 16).
4. A parent with `-v9` and `-v10` → the next version is `-v11` (numeric order) (Task 13).
5. `gen_runs` with `wait_s: 60` on a run that is cancelled or whose owner died → returns at once
   with the final states (`cancelled`, `abandoned`) (Task 14).

## Rulings of this plan

- P1: `gen_runs` is an `async` tool that polls `run.json` every 250 ms with `tokio::time::sleep`;
  the server's runtime is current-thread, so a blocking wait would stall every other tool.
- P2: the pick and note tools build ordinary P07 steps (`Create`, `Edit`) inside
  `propose_built`, as `script_propose` does, instead of new `Step` variants; the spec's "new step
  kinds built inside propose" (§5.10) is met by the builder, and `Step` stays one-to-one with P06
  commands.
- P3: a human keep picks its version number inside the command's plan under the repo lock
  (`IdSource::NextVersion`), like numbered ids (P07 §5.4); an agent pick names the id computed in
  the session worktree after the catch-up.
- P4: the Generators page's `detail` is filled by `settings::view` calling
  `generate::catalogue`; describe of a process generator then runs when the page is built (10 s
  timeout, spec §5.5).

---

### Task 1: `theos-process` — the tree moved out of `theos-vcs`

**ACs:** CE-29.3 (foundation; the proof is in Task 4).

**Files:**
- Create: `crates/theos-process/{Cargo.toml,README.md,src/lib.rs,src/unix.rs,src/windows.rs}`
- Move: `crates/theos-vcs/src/tree.rs`, `tree/unix.rs`, `tree/windows.rs` → the files above
  (`git mv`, then edit), with their tests.
- Modify: `crates/theos-vcs/{Cargo.toml,src/lib.rs,src/git.rs,src/wait.rs}`, root `Cargo.toml`
  (workspace dependency `theos-process = { path = "crates/theos-process" }`).

**Interfaces:**
- Produces: `pub struct theos_process::Tree`; `pub fn Tree::spawn(command: &mut
  std::process::Command) -> std::io::Result<(Tree, std::process::Child)>`; `pub fn
  Tree::stop(&self)` (idempotent). Doc comments speak of "the child", not of git.

- [ ] **Step 1:** Move the files with `git mv`; rename the doc wording; `pub(crate)` → `pub`;
  `theos-vcs` uses `theos_process::Tree`. The `cfg(windows)`/`cfg(unix)` dependencies
  (`win32job`, `nix`) move with it; `theos-vcs` keeps them only if it still uses them otherwise.
- [ ] **Step 2:** Run `cargo nextest run -p theos-vcs -p theos-process` — every existing test
  passes (P46's cancel tests unchanged).
- [ ] **Step 3: Write the failing test** `stop_twice_is_harmless` in `src/lib.rs` tests: spawn a
  long-running child through `Tree::spawn` (Windows `ping -n 30 127.0.0.1`, Unix `sleep 30`),
  call `stop()` twice, then `child.wait()` returns within 5 s.
- [ ] **Step 4:** Make `stop` idempotent (a second call after the job is closed or the group is
  gone does nothing and logs nothing above `debug`). Run the test: PASS.
- [ ] **Step 5:** `cargo clippy -p theos-process -p theos-vcs --all-targets -- -D warnings`;
  commit `refactor(vcs): process trees in their own crate (P09)`.

### Task 2: `theos-gen-protocol` — types

**ACs:** CE-29.5, CE-29.7 (foundation).

**Files:**
- Create: `crates/theos-gen-protocol/{Cargo.toml,README.md,src/lib.rs,src/types.rs,src/input.rs,
  src/event.rs,src/manifest.rs}`
- Modify: `crates/theos-studio/src/build_info.rs` (or wherever `GENERATOR_PROTOCOL` lives):
  `pub use theos_gen_protocol::PROTOCOL as GENERATOR_PROTOCOL;`

**Interfaces:**
- Produces (all `Serialize + Deserialize + Clone + Debug + PartialEq`):
  - `pub const PROTOCOL: u32 = 1;`
  - `Description { protocol: u32, name: String, version: String, produces: Vec<String>,
    accepts_notes: bool, recipes: Vec<Recipe> }`
  - `Recipe { id: String, title: String, inputs: BTreeMap<String, InputDecl>, seeded: bool }`
  - `InputDecl` (internally tagged by `type`): `Number { default: Option<f64>, min: Option<f64>,
    max: Option<f64>, integer: bool }`, `Enum { values: Vec<String>, default: Option<String> }`,
    `Feature { parent_types: Vec<String> }`, `Cameras`, and `Other { type_name: String, raw:
    serde_json::Value }` for any other `type` (custom `Deserialize` on top of a `Value`).
  - `Request { protocol: u32, recipe: String, seed: u64, inputs: Map<String, Value>, from:
    Option<PathBuf>, notes: Vec<Note> }`, `Note { id: String, about: String, text: String }`
  - `Event` (tagged by `event`): `Progress { stage: String, done: u32, total: u32 }`,
    `Done { manifest: String }`, `Error { message: String }`
  - `Manifest { protocol: u32, generator: String, recipe: String, seed: u64, inputs: Map<String,
    Value>, outputs: BTreeMap<String, String>, results: Map<String, Value>, frame:
    Option<Frame>, #[serde(flatten)] rest: Map<String, Value> }`
  - `Frame { size_m: [f64; 2], origin_m: Option<[f64; 2]>, levels: Option<Vec<Level>> }`,
    `Level { id: String, elevation_m: f64 }`

- [ ] **Step 1: Write the failing tests** in `src/types.rs`: `the_describe_example_of_the_protocol_parses`
  (the §3 `describe` JSON of `docs/generators.md` verbatim → two recipes, the second with a
  `Feature` input); `the_manifest_example_parses_and_keeps_unknown_keys` (§3 manifest plus
  `"timing": {}` → `rest["timing"]`); `number_and_enum_declarations_parse` (the §3 `floor` and
  `season` JSON); `an_unknown_input_type_is_kept` (`{"type": "palette"}` → `Other { type_name:
  "palette", .. }`); `events_parse_by_their_tag` (the three event lines of §3).
- [ ] **Step 2:** `cargo nextest run -p theos-gen-protocol` — FAIL (types missing).
- [ ] **Step 3:** Implement the types above.
- [ ] **Step 4:** Tests PASS; `theos --version` still prints `generator protocol 1`
  (`cargo nextest run -p theos -E 'test(version)'`).
- [ ] **Step 5:** Commit `feat(generators): the generator protocol types (P09)`.

### Task 3: `theos-gen-protocol` — rules

**ACs:** CE-29.5 (rules the checker applies), CE-29.6 (inputs completed).

**Files:**
- Create: `crates/theos-gen-protocol/src/rules/{mod.rs,describe.rs,inputs.rs,manifest.rs,out_dir.rs}`

**Interfaces:**
- Produces:
  - `pub struct Violation { pub rule: &'static str, pub detail: String }`
  - `pub fn rules::describe(d: &Description) -> Vec<Violation>` (rule ids `describe.protocol`,
    `describe.name`, `describe.recipe-ids`, `describe.input`)
  - `pub fn rules::inputs(recipe: &Recipe, given: &Map<String, Value>) -> Result<Map<String,
    Value>, Violation>` — checks and fills defaults (rule ids `inputs.unknown`, `inputs.range`,
    `inputs.integer`, `inputs.enum`, `inputs.feature`, `inputs.missing`, `inputs.type`)
  - `pub fn rules::manifest(m: &Manifest, d: &Description, req: &Request, out: &Path) ->
    Vec<Violation>` (rule ids `manifest.generator`, `manifest.echo`, `manifest.output-path`,
    `manifest.output-missing`, `manifest.result-key`, `manifest.result-value`,
    `manifest.constraint`, `manifest.frame`, `manifest.levels`)
  - `pub fn rules::out_dir(m: &Manifest, manifest_name: &str, out: &Path) -> Vec<Violation>`
    (rule id `out-dir.leftover`)
  - `pub const RESULT_TEXT_MAX: usize = 200;`
  - Rule ids are the strings the conformance report and the fake generator's tests use.

- [ ] **Step 1: Write the failing tests** (one per rule id; a sample):
  - `a_number_above_max_is_refused`: `floor` `{min 1, max 10, integer}` with `11` → `Err(rule ==
    "inputs.range")`; with `2.5` → `"inputs.integer"`; absent → filled with `1`.
  - `an_enum_value_outside_values_is_refused` → `"inputs.enum"`.
  - `an_undeclared_input_is_refused` → `"inputs.unknown"`.
  - `an_output_outside_out_is_a_violation`: outputs `{"x": "../x.png"}` and an absolute path →
    `"manifest.output-path"` twice.
  - `a_result_key_with_a_capital_is_a_violation`: `{"Relief": 1}` → `"manifest.result-key"`.
  - `a_201_character_result_text_is_a_violation` → `"manifest.result-value"`.
  - `an_ok_key_without_its_value_key_is_a_violation`: `{"relief_ok": true}` →
    `"manifest.constraint"`; `{"relief": 3, "relief_ok": "yes"}` → `"manifest.constraint"`.
  - `levels_must_rise`: `[{ground,0},{gallery,0}]` → `"manifest.levels"`.
  - `a_file_the_manifest_does_not_name_is_a_leftover` (tempdir with `a.png`, `b.png`, manifest
    names `a.png`) → `"out-dir.leftover"` naming `b.png`.
  - `the_protocol_examples_pass_every_rule`: §3's describe, request and manifest (with the files
    created) → no violation.
- [ ] **Step 2:** Run — FAIL.
- [ ] **Step 3:** Implement each rule module; `rules/mod.rs` holds the one list
  `MANIFEST_RULES: &[fn(&Manifest, &Description, &Request, &Path) -> Vec<Violation>]` so a new
  rule is a module plus one line. Output paths: reject absolute, any `..` component, and a path
  that does not stay under `out` after `Path::components` normalisation.
- [ ] **Step 4:** Tests PASS.
- [ ] **Step 5:** Commit `feat(generators): the generator protocol rules (P09)`.

### Task 4: the fake generator and the stdio client (process trees)

**ACs:** CE-29.3 (process side), CE-29.7.

**Files:**
- Create: `crates/theos-gen-protocol/src/bin/theos-fake-generator.rs` (`[[bin]] test = false`),
  `crates/theos-gen-protocol/src/process/{mod.rs,client.rs,lines.rs,cancel.rs}`,
  `crates/theos-gen-protocol/src/fake.rs` (`pub fn fake_generator_path() -> PathBuf`, behind
  feature `fake`), `crates/theos-gen-protocol/tests/process.rs`

**Interfaces:**
- Produces:
  - `pub struct Cancel(Arc<AtomicBool>)` with `new`, `cancel`, `is_cancelled`, `Clone`.
  - `pub struct Options { pub timeout: Option<Duration>, pub cwd: Option<PathBuf> }`
  - `pub enum Outcome<T> { Ok(T), Failed { message: String, exit: Option<i32> }, Violation(Violation),
    Cancelled, TimedOut }`
  - `pub fn process::describe(command: &[OsString], opts: &Options, cancel: &Cancel) ->
    Outcome<Description>`
  - `pub fn process::run(command: &[OsString], request: &Request, out: &Path, opts: &Options,
    cancel: &Cancel, on_event: &mut dyn FnMut(&Event), on_log: &mut dyn FnMut(&str)) ->
    Outcome<Manifest>` — writes the request to a `tempfile::NamedTempFile`, spawns
    `<command…> run --request <file> --out <out>` with `theos_process::Tree`, reads stdout on a
    thread (`BufRead::read_until` with a 1 MiB cap per line → `Violation { rule:
    "process.line" }` past it), stderr on another thread to `on_log` and `tracing::info!`, polls
    `cancel` and the timeout every 50 ms, and on `Done` parses `<out>/<manifest>` and applies
    `rules::manifest` and `rules::out_dir` (first violation wins). Exit 0 without `Done` →
    `Violation { rule: "process.no-done" }`; a second `Done` → `"process.done-twice"`; a
    non-JSON line → `"process.json"`; a `Done` whose manifest file is missing or unparsable →
    `"process.manifest"`.
  - `pub fn fake_generator_path() -> PathBuf` (feature `fake`): returns
    `env!("CARGO_BIN_EXE_theos-fake-generator")` inside this crate's tests; for other crates it
    runs `cargo build -p theos-gen-protocol --bin theos-fake-generator --locked` once
    (`std::sync::OnceLock`) and returns `target/<profile>/theos-fake-generator[.exe]` from
    `cargo metadata`'s `target_directory`.
  - Fake modes (first argument): `ok`, `slow`, `spawn-child`, `bad-json-line`,
    `missing-manifest`, `output-outside`, `bad-result-key`, `leftover-file`, `wrong-echo`,
    `bad-constraint`, `exit-nonzero`, `long-line`, `no-done` (spec §5.3 plus the last two for the
    Review Focus). `ok`'s describe: recipes `plain` (no inputs) and `knobs` (`floor` number
    1–10 integer default 1, `season` enum spring/autumn default spring), `accepts_notes: true`,
    produces `["map"]`, name `fake`, version `1.0.0`; its run writes `s<seed>-image.png` (a valid
    1×1 PNG via the `png` crate already in the workspace, or fixed bytes) and `s<seed>.json`,
    and results `{"seed_echo": <seed>, "notes_seen": "<ids joined by ,>", "pass": true}`.

- [ ] **Step 1: Write the failing tests** in `tests/process.rs` (each `// AC:` tagged):
  - `ok_describes_and_runs` (`// AC: CE-29.7`): describe → name `fake`; run seed 3 → `Ok`,
    results `seed_echo == 3`, every output file exists.
  - `notes_reach_the_generator`: run with notes `n1`, `n3` → `notes_seen == "n1,n3"`.
  - `cancel_stops_the_whole_tree` (`// AC: CE-29.3`): mode `spawn-child`; wait until
    `<out>/pids.txt` holds two pids; `cancel`; `Outcome::Cancelled` within 5 s; both pids are no
    longer running (check with `sysinfo::System::refresh_processes` for the two pids — add
    `sysinfo` as a dev-dependency here — on every OS).
  - `a_timeout_stops_the_tree`: mode `slow`, timeout 300 ms → `TimedOut`.
  - `a_line_over_a_mebibyte_is_a_violation`: `long-line` → `Violation(rule == "process.line")`,
    returns within 5 s.
  - `exit_zero_without_done_is_a_violation`: `no-done` → `"process.no-done"`.
  - `a_bad_json_line_is_a_violation`, `exit_nonzero_is_failed` (`Failed { exit: Some(3), .. }`).
  - `cancel_during_describe_is_cancelled`: `slow describe`, cancel after 100 ms → `Cancelled`.
- [ ] **Step 2:** Run `cargo nextest run -p theos-gen-protocol --features fake` — FAIL.
- [ ] **Step 3:** Implement the bin, the client and `fake_generator_path`.
- [ ] **Step 4:** Tests PASS on Windows locally; Linux and macOS in CI.
- [ ] **Step 5:** Commit `feat(generators): the stdio client and the fake generator (P09)`.

### Task 5: conformance and `cargo xtask generator-check`

**ACs:** CE-29.5.

**Files:**
- Create: `crates/theos-gen-protocol/src/conformance.rs`, `xtask/src/generator_check.rs`,
  `xtask/tests/generator_check.rs` (or a test module, following xtask's layout)
- Modify: `xtask/Cargo.toml` (`theos-gen-protocol` with feature `fake` under
  `[dev-dependencies]` only for the tests; plain dependency for the code), `xtask/src/main.rs`
  (variant `GeneratorCheck { #[arg(long)] recipe: Option<String>, #[arg(long, default_value_t =
  120)] timeout: u64, #[arg(last = true, required = true)] command: Vec<OsString> }`)

**Interfaces:**
- Produces: `pub struct Report { pub violations: Vec<Violation>, pub notes: Vec<String> }` with
  `pub fn passed(&self) -> bool`; `pub fn conformance::check(command: &[OsString], recipe:
  Option<&str>, timeout: Duration) -> Report`.

- [ ] **Step 1: Write the failing tests** (`// AC: CE-29.5`): `the_conforming_fake_passes`
  (`ok` → `passed()`); `each_broken_mode_names_its_rule` — a table: `bad-json-line` →
  `process.json`, `missing-manifest` → `process.manifest`, `output-outside` →
  `manifest.output-path`, `bad-result-key` → `manifest.result-key`, `leftover-file` →
  `out-dir.leftover`, `wrong-echo` → `manifest.echo`, `bad-constraint` → `manifest.constraint`,
  `exit-nonzero` → `process.exit` (the checker turns `Outcome::Failed` into that violation);
  each report fails and names exactly that rule. In xtask:
  `generator_check_exits_1_and_prints_the_rule` (runs the xtask function with the fake in
  `output-outside`, output contains `manifest.output-path:` and exit code 1).
- [ ] **Step 2:** Run — FAIL.
- [ ] **Step 3:** Implement `check` (describe → `rules::describe` → pick the recipe: `--recipe`
  or the first whose inputs all have defaults or are `number`/`enum`; skipped recipes go into
  `notes`; none runnable → violation `conformance.no-recipe`; run seed 1 into a
  `tempfile::TempDir`) and the xtask command (one line per violation `rule: detail`, then
  `pass`/`FAIL`).
- [ ] **Step 4:** Tests PASS; `cargo run -p xtask -- generator-check -- <fake path> ok` prints
  `pass`.
- [ ] **Step 5:** Commit `feat(xtask): generator-check (P09)`.

### Task 6: `theos-maps` — `estimate_request` and `levels` in the manifest

**ACs:** CE-29.4 (budget input), CE-29.2 (version `frame.levels`).

**Files:**
- Modify: `crates/theos-maps/src/api.rs` (`ManifestFrame.levels`), `crates/theos-maps/src/api/run.rs`
  (fill it), `crates/theos-maps/src/api/estimate.rs` (new), `crates/theos-maps/src/lib.rs`
  (export).

**Interfaces:**
- Produces: `pub struct ManifestLevel { pub id: String, pub elevation_m: f64 }`;
  `ManifestFrame.levels: Option<Vec<ManifestLevel>>` (`skip_serializing_if = "Option::is_none"`,
  `default`); `pub fn estimate_request(request: &RunRequest, recipe_dirs: &[PathBuf]) ->
  Result<MemoryEstimate, RunError>` — plans exactly as `run_inner` does up to `needs::check` (no
  output claimed, no file written) and returns `runner::estimate(&plan)`.

- [ ] **Step 1: Write the failing tests:** `a_levelled_run_reports_its_levels` (a P30 recipe
  with two levels → `manifest.frame.levels` ids in bottom-to-top order, elevations rising);
  `a_terrain_run_has_no_levels`; `the_estimate_matches_the_runner` (for a built-in P08 recipe,
  `estimate_request(..).bytes == runner::estimate(&plan).bytes` and is > 0);
  `an_unknown_recipe_is_refused_by_the_estimate` (`RunError::Recipe`). The golden-hash tests
  still pass (the package bytes do not change).
- [ ] **Step 2:** Run `cargo nextest run -p theos-maps -E 'test(levels) | test(estimate)'` — FAIL.
- [ ] **Step 3:** Implement; share the planning prefix of `run_inner` as one private function
  both call (no duplicated planning code).
- [ ] **Step 4:** `cargo nextest run -p theos-maps` PASS, and `cargo nextest run -p theos-maps
  --profile slow` for the golden tests.
- [ ] **Step 5:** Commit `feat(generators): levels in the manifest and a request estimate (P09)`.

### Task 7: settings — `[generators.*]` merged key by key over three layers (J5)

**ACs:** CE-29.1.

**Files:**
- Modify: `crates/theos-studio/src/settings/generators.rs`,
  `crates/theos-studio/src/settings/generators/tests.rs`, `crates/theos-studio/src/settings/view.rs`
  (`rows` call unchanged in shape)

**Interfaces:**
- Produces: `pub struct MergedGenerator { pub id: String, pub table: toml_edit::Table, pub layer:
  Layer }`; `pub fn merged(layered: &Layered, enabled_parts: &[String]) -> Vec<MergedGenerator>`
  (order of first appearance; `layer` = the highest layer that set a key; a non-table entry keeps
  an empty table and is reported by `rows` as `Invalid("not a table")`). `rows` builds on
  `merged`.

- [ ] **Step 1: Write the failing tests** (`// AC: CE-29.1`):
  - `a_project_can_override_only_recipes`: Maps part enabled, project `[generators.maps] recipes
    = "maps/recipes"` → one row `maps`, adapter `builtin`, status `BuiltIn`, `layer ==
    Project`, and `merged` has `recipes = "maps/recipes"` and `generator = "theos-maps"`.
  - `the_user_file_registers_a_generator`: user `[generators.blockout]` with adapter `process`
    → listed with `layer == User`.
  - `project_beats_user_beats_default_key_by_key`: default `produces = ["map"]`, user
    `produces = ["concept"]`, project sets only `recipes` → `produces == ["concept"]`.
  - `arrays_are_replaced_not_joined`: user `command = ["a"]`, project `command = ["b", "c"]` →
    `["b", "c"]`.
  - Update the P14 tests that expected a whole-table replacement to the new merge (keep their
    names; change only the expectation that J5 changes, and say so in the commit body).
- [ ] **Step 2:** Run `cargo nextest run -p theos-studio -E 'test(generators)'` — FAIL.
- [ ] **Step 3:** Implement `merged` with `toml_edit` (iterate default text, user table, project
  table; for each id insert key by key). `rows` maps each `MergedGenerator` through the existing
  `row`.
- [ ] **Step 4:** PASS, plus `cargo nextest run -p theos-editor -E 'test(settings)'`.
- [ ] **Step 5:** Commit `feat(studio): generator settings merge key by key (P09)`.

### Task 8: the `Generator` trait, adapters and the fake built-in

**ACs:** CE-29.4, CE-29.7.

**Files:**
- Create: `crates/theos-studio/src/generate/{mod.rs,error.rs,trait_.rs,job.rs,adapters/mod.rs,
  adapters/builtin.rs,adapters/builtin_map.rs,adapters/process.rs}`,
  `crates/theos-studio/src/test_support/fake_generator.rs`
- Modify: `crates/theos-studio/Cargo.toml` (`theos-maps`, `theos-gen-protocol`, `sysinfo`;
  dev: `theos-gen-protocol` with `fake`), `crates/theos-studio/src/lib.rs`,
  `crates/theos-studio/src/settings/generators.rs` (`BUILTIN` derives from the adapter table)

**Interfaces:**
- Produces:
  - `pub trait Generator: Send + Sync { fn describe(&self) -> Result<Description, GenError>; fn
    run(&self, job: &SeedJob, out: &Path, events: &mut dyn FnMut(RunEvent), cancel: &Cancel) ->
    Result<Manifest, GenError>; fn memory_estimate(&self, job: &SeedJob) -> Result<Option<u64>,
    GenError>; }` (`Description`, `Manifest`, `Cancel` from `theos-gen-protocol`)
  - `pub struct SeedJob { pub recipe: String, pub seed: u64, pub inputs: Map<String, Value>, pub
    from: Option<PathBuf>, pub notes: Vec<Note>, pub memory_budget: Option<u64> }`
    (`memory_budget` is set by the run, Task 11; `None` in direct adapter tests)
  - `pub enum RunEvent { Progress { stage: String, done: u32, total: u32 }, Log(String) }`
  - `#[derive(thiserror::Error)] pub enum GenError { Refused(String), Failed(String), Cancelled,
    Violation(Violation), Io { path: PathBuf, source: io::Error } }` with `pub fn class(&self) ->
    ErrorClass` (`Refused | Failed | Cancelled`; `Violation` and `Io` are `Failed`).
  - `pub struct AdapterContext<'a> { pub project_root: &'a Path, pub table: &'a toml_edit::Table,
    pub extra_recipe_dirs: &'a [PathBuf] }`
  - `pub type AdapterFn = fn(&AdapterContext<'_>) -> Result<Box<dyn Generator>, String>;`
    `pub const ADAPTERS: &[(&str, AdapterFn)] = &[("builtin", builtin::build), ("process",
    process::build)];`
  - `builtin::build` looks `generator` up in `pub const BUILTINS: &[(&str, BuiltinFn)] =
    &[("theos-maps", builtin_map::build)]` (+ `("fake", ..)` only via
    `test_support::register_fake`, see below); `settings::generators::BUILTIN` becomes the names of
    `BUILTINS`.
  - `builtin_map`: maps `theos_maps::Description` → protocol `Description` (protocol 1; recipe
    inputs re-parsed into `InputDecl`), `RunManifest` → `Manifest` (protocol 1, `generator`
    already `name@version`, `timing` into `rest`, `frame.levels` from Task 6), `RunError` by
    variant per spec §5.4 with an exhaustive `match` (no `_` arm), `CancelToken` mirrored from
    `Cancel` by a watcher that calls `token.cancel()` when `cancel.is_cancelled()` (checked in the
    progress callback and every 50 ms by the run's thread), `RunOptions.memory_budget` =
    `job.memory_budget`.
  - `process`: `command` from the table (array of strings), cwd = project root, delegates to
    `theos_gen_protocol::process::{describe, run}`; `describe` timeout 10 s; `memory_estimate`
    → `Ok(None)`.
  - `test_support::FakeGenerator { pub script: BTreeMap<u64, FakeSeed>, pub estimate: u64, pub
    accepts_notes: bool }`, `pub enum FakeSeed { Ok, Panic, Fail(String), Slow { steps: u32 } }`,
    and `pub fn register_fake(f: FakeGenerator)` — a thread-local registry the builtin adapter
    consults for `generator = "fake"` (cfg(test) / feature `test-support` as the crate already
    gates `test_support`). Its `run` writes `s<seed>-image.png` and records the worker thread id
    in results as `thread` (a string).

- [ ] **Step 1: Write the failing tests:**
  - `the_fake_runs_through_the_trait` (`// AC: CE-29.7`).
  - `the_map_adapter_describes_the_builtin_recipes`: `describe().recipes` non-empty, every recipe
    `seeded`, `name == "theos-maps"`.
  - `run_errors_map_by_variant`: a unit test over a table of `RunError` values →
    `GenError::class` (`Recipe`, `Child`, `OverBudget`, `OutputExists` → `Refused`; `Cancelled` →
    `Cancelled`; `StagePanicked` → `Failed` with the message).
  - `the_process_adapter_runs_the_fake_process` (`ok` mode).
  - `slow_map_adapter_run_is_cancelled_at_a_cancel_point` (`// AC: CE-29.3`; a name segment
    `slow_` per P52): a P08 recipe, cancel after the first progress event → `GenError::Cancelled`,
    the out folder holds no file.
- [ ] **Step 2:** Run — FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** PASS (`cargo nextest run -p theos-studio -E 'test(generate)'`, and the slow one
  with `--profile slow`).
- [ ] **Step 5:** Commit `feat(studio): the generator trait and its adapters (P09)`.

### Task 9: registry, catalogue and the Generators page `detail`

**ACs:** CE-29.1.

**Files:**
- Create: `crates/theos-studio/src/generate/registry.rs`
- Modify: `crates/theos-studio/src/settings/view.rs`, `crates/theos-studio/src/generate/mod.rs`

**Interfaces:**
- Produces: `pub struct Registry`; `pub fn Registry::load(layered: &Layered, enabled_parts:
  &[String], project_root: &Path) -> Registry`; `pub fn Registry::get(&self, id: &str) ->
  Result<&dyn Generator, GenError>` (`Refused("unknown generator <id>")` or the entry's build
  error); `pub struct CatalogueEntry { pub id: String, pub adapter: String, pub produces:
  Vec<String>, pub describe: Result<Description, String> }`; `pub fn catalogue(registry:
  &Registry) -> Vec<CatalogueEntry>`; `pub fn Registry::for_workspace(workspace: &Workspace) ->
  Result<Registry, StudioError>` (loads settings with `settings::load(user_settings folder,
  Some(root))` and the project's enabled parts).
- Relative `recipes` and a `command[0]` with a path separator resolve against the project root.

- [ ] **Step 1: Write the failing tests** (`// AC: CE-29.1`): `the_catalogue_lists_every_layer`
  (fixture project: default Maps generator, user file with the fake process generator, project
  file with the fake built-in → three entries, each `describe` `Ok` with its recipes);
  `a_broken_entry_stays_listed_with_its_error` (`adapter = "nope"` → `describe ==
  Err("unknown adapter nope")`); `the_generators_page_shows_describe_in_detail` (the view row of
  the fake built-in has `detail == Some("fake@1.0.0 · 2 recipes")`, a broken one its error).
- [ ] **Step 2:** Run — FAIL. **Step 3:** Implement. **Step 4:** PASS.
- [ ] **Step 5:** Commit `feat(studio): the generator registry and catalogue (P09)`.

### Task 10: run requests — inputs, `from`, notes

**ACs:** CE-29.6.

**Files:**
- Create: `crates/theos-studio/src/generate/request/{mod.rs,fillers.rs,feature.rs,from.rs,notes.rs}`,
  fixture project `crates/theos-studio/tests/fixtures/generate/` (a synthetic `map` record
  `f01-test-terrain` with notes `n1` open about `[[f01-test-terrain-v1]]`, `n2` resolved, `n3`
  dropped, `n4` open without a version; one `map-version` `f01-test-terrain-v1` whose
  `features` and `package` outputs exist in a fixture binaries folder with correct hashes;
  `.theos/settings.toml` registering the fakes; a `README` saying it is synthetic)

**Interfaces:**
- Produces: `pub struct RunRequest { pub generator: String, pub recipe: String, pub seeds:
  Vec<u64>, pub inputs: Map<String, Value>, pub parent: Option<String>, pub from: Option<String>
  }`; `pub struct PreparedRequest { pub generator: String, pub recipe: Recipe, pub seeds:
  Vec<u64>, pub inputs: Map<String, Value>, pub from_path: Option<PathBuf>, pub from_version:
  Option<String>, pub notes: Vec<Note>, pub parent: Option<String> }`; `pub fn prepare(registry:
  &Registry, workspace: &Workspace, binaries: Option<&Path>, request: &RunRequest) ->
  Result<PreparedRequest, GenError>`; `pub type Filler = fn(&FillContext<'_>, &str, &InputDecl,
  &mut Value) -> Result<(), GenError>`; `pub const FILLERS: &[(&str, Filler)]` with `feature` and
  `cameras` (the latter refuses with the exact text "input type cameras needs the map cameras of
  P22").
- Seeds: 1–64 distinct values, else `Refused` naming the problem.

- [ ] **Step 1: Write the failing tests:**
  - `only_open_notes_are_sent` (`// AC: CE-29.6`): fake accepting notes, parent `f01-test-terrain`
    → `notes` ids `["n1", "n4"]`; `n1.about == "f01-test-terrain-v1"`, `n4.about ==
    "f01-test-terrain"`; texts without title and caption.
  - `no_notes_when_the_generator_accepts_none` (`// AC: CE-29.6`).
  - `from_sends_the_package_path_after_checking_its_hash`; `a_wrong_hash_refuses_the_run`.
  - `a_feature_id_must_exist_in_the_from_version` and `a_feature_of_another_type_is_refused`.
  - `a_cameras_input_is_refused_until_p22` (exact text).
  - `seeds_are_checked`: `[]`, `[1, 1]`, 65 seeds → `Refused`.
- [ ] **Step 2:** FAIL. **Step 3:** Implement with P02's `Note` (`theos_content::body`) and
  `geojson::FeatureCollection`. **Step 4:** PASS.
- [ ] **Step 5:** Commit `feat(studio): generator run requests with notes (P09)`.

### Task 11: runs — folder, `run.json`, budget, workers, cancel, discard

**ACs:** CE-29.2 (candidate runs), CE-29.3, CE-29.4.

**Files:**
- Create: `crates/theos-studio/src/generate/run/{mod.rs,id.rs,file.rs,owner.rs,pool.rs,worker.rs,
  writer.rs,read.rs}`

**Interfaces:**
- Produces:
  - `pub enum Owner { Human, Cli, Session(String) }` (serialised `by`: `human`, `cli`,
    `s-0004`).
  - `pub enum SeedState { Queued, Running, Done, Failed, Cancelled, Refused, Abandoned }`
    (`Abandoned` only from readers).
  - `pub struct RunFile` = the `run.json` of spec §5.7 (`id`, `generator`, `recipe`, `parent`,
    `from`, `inputs`, `notes`, `owner { by, started }`, `seeds: Vec<SeedFile { seed, state,
    progress, results, outputs, message, kept: Vec<Kept> }>`); `Kept { version, by, entry:
    Option<String>, review: Option<String> }` (filled by readers from `s<seed>/kept.json` and
    `review::list`).
  - `pub fn start(registry: &Registry, prepared: PreparedRequest, owner: Owner, folder:
    RunFolder) -> Result<RunHandle, GenError>` where `pub enum RunFolder { Cache { project_root:
    PathBuf }, At(PathBuf) }` (`At` for the CLI, Task 16).
  - `pub struct RunHandle` with `id(&self) -> &str`, `cancel(&self)`, `wait(self) ->
    RunFile`, `snapshot(&self) -> RunFile`.
  - `pub fn read_run(project_root: &Path, id: &str) -> Result<RunFile, GenError>` and `pub fn
    list_runs(project_root: &Path) -> Result<Vec<RunFile>, GenError>` (newest first; `queued` /
    `running` seeds become `Abandoned` when `owner.lock` is free).
  - `pub fn discard(project_root: &Path, id: &str) -> Result<(), GenError>` (`Refused` while the
    owner lock is held).
  - `pub struct MemoryPool` (one per process, `std::sync::OnceLock`): `budget()` =
    `max(3 GiB, available/2)` read with `sysinfo` at `start`; `acquire(bytes)` blocks the queue
    until the running seeds' bytes plus `bytes` fit or nothing runs; never more running seeds than
    `available_parallelism()`. Process generators: one seed at a time per run.
  - Run id: `r-<yyyymmdd>-<hhmmss>-<4 hex>` (UTC; hex from `tempfile::Builder`'s random name, or
    `std::collections::hash_map::RandomState` hashing the time — no new crate).
  - Owner lock: `<run>/owner.lock`, the same `File::try_lock` pattern as `session::alive`
    (factor the open-and-lock helper into one function both use).

- [ ] **Step 1: Write the failing tests** (all with the fake built-in unless named):
  - `three_seeds_give_three_candidate_runs` (`// AC: CE-29.2`): seeds `[1,2,3]` → `wait()` has
    three `Done` seeds with outputs under `s<seed>/`, and `read_run` from disk agrees.
  - `seeds_run_on_worker_threads_of_their_own` (`// AC: CE-29.4`): the fake's `thread` results
    differ between seeds and from the test thread.
  - `a_panicking_seed_fails_and_the_rest_go_on` (`// AC: CE-29.4`): script `{1: Ok, 2: Panic, 3:
    Ok}` → states Done, Failed (message contains the panic text), Done; a second `start` in the
    same test succeeds.
  - `the_budget_admits_seeds_by_estimate`: `MemoryPool` with budget 10, estimate 4, four slow
    seeds → at most two `Running` at once (sampled from snapshots), all four end `Done`.
  - `one_seed_runs_even_above_the_budget`: estimate 11 > budget 10 → runs (the generator itself
    refuses if it must).
  - `cancel_discards_partial_outputs` (`// AC: CE-29.3`): slow seeds; cancel → running seed
    `Cancelled` and its `s<seed>/` removed; queued seeds `Cancelled` without a folder.
  - `cancel_stops_a_process_seed_tree` (`// AC: CE-29.3`): fake process `spawn-child` through the
    registry → `Cancelled`, both pids gone (as Task 4).
  - `a_dead_owner_reads_as_abandoned`: write a `run.json` with a running seed and no lock holder
    → `read_run` gives `Abandoned`.
  - `discard_is_refused_while_the_owner_lives` and `discard_removes_a_finished_run`.
- [ ] **Step 2:** FAIL. **Step 3:** Implement (writer thread owns `run.json`, rewrites it
  atomically — temp file in the run folder + `std::fs::rename` — at most every 250 ms and on
  every state change; each worker wraps the seed in `std::panic::catch_unwind`). **Step 4:**
  PASS.
- [ ] **Step 5:** Commit `feat(studio): generator runs over many seeds (P09)`.

### Task 12: notes — add and resolve

**ACs:** CE-30.3 (the edits the agent tools propose).

**Files:**
- Create: `crates/theos-studio/src/generate/notes.rs`

**Interfaces:**
- Produces: `pub fn add_note_text(record_text: &str, text: &str, about: Option<&str>) ->
  Result<(String, String), GenError>` → (new text, note id); `pub enum Resolution { ResolvedBy(String),
  Dropped }`; `pub fn resolve_note_text(record_text: &str, note: &str, resolution: &Resolution) ->
  Result<String, GenError>`; human wrappers `pub fn add_note(workspace: &mut Workspace, record:
  &str, text: &str, about: Option<&str>) -> Result<String, StudioError>` and `pub fn
  resolve_note(workspace: &mut Workspace, record: &str, note: &str, resolution: &Resolution) ->
  Result<(), StudioError>`, each one P06 `Write` with the record's current base.

- [ ] **Step 1: Write the failing tests** comparing whole texts (fixtures inline):
  `a_note_goes_to_the_end_of_the_notes_section` (next id `n5` after `n1`–`n4`, one empty line
  before, `> [!note] n5 · [[v]] · open`, text lines prefixed `> `, and the section after `##
  Notes` untouched); `a_body_without_notes_gets_the_section_at_its_end`;
  `resolving_replaces_only_the_state` (`open` → `resolved by [[f01-test-terrain-v1]]`, every
  other byte identical); `dropping_a_note`; `only_open_notes_can_be_resolved` (`Refused`);
  `crlf_records_keep_their_line_ends_untouched_elsewhere` (CRLF input: untouched bytes identical,
  the new lines use the record's line ending).
- [ ] **Step 2:** FAIL. **Step 3:** Implement on P02's parsed notes and spans (`Note.state_span`,
  the body's section spans); no own Markdown scanning beyond P02's API. **Step 4:** PASS.
- [ ] **Step 5:** Commit `feat(studio): adding and resolving notes (P09)`.

### Task 13: keeping a run (human)

**ACs:** CE-29.2.

**Files:**
- Create: `crates/theos-studio/src/generate/keep/{mod.rs,binaries.rs,record.rs,kept_file.rs}`
- Modify: `crates/theos-studio/src/create/new_record.rs` (`IdSource::NextVersion`),
  `crates/theos-studio/src/create/next_id.rs`

**Interfaces:**
- Produces:
  - `IdSource::NextVersion` → `<parent>-v<N>`, parent = the request's `map` or `concept` field,
    `N` = 1 + the highest integer `k` among index records of the kind whose id is
    `<parent>-v<k>` (numeric compare), chosen in the plan under the lock.
  - `pub fn next_version_number(ids: impl Iterator<Item = &str>, parent: &str) -> u32` (shared
    with the agent pick, Task 15).
  - `pub fn copy_outputs(binaries: &Path, kind_folder: &str, parent: &str, version: &str,
    run_dir: &Path, outputs: &BTreeMap<String, String>) -> Result<BTreeMap<String, String>,
    GenError>` → role → `path@sha256:<hex>`; file names `<version>-<role>-<first 8 hex>.<ext>`
    under `<kind_folder>/<parent>/`; existing same name with same hash reused, other bytes →
    `Refused`.
  - `pub fn version_request(parent_kind: &str, parent: &str, manifest: &Manifest, from_version:
    Option<&str>, outputs: BTreeMap<String, String>, addresses: &[String]) -> RecordRequest`
    (kind `map-version` / `concept-version`; fields per spec §5.8 step 3; `frame` only for
    maps).
  - `pub fn keep(workspace: &mut Workspace, run: &RunFile, seed: u64, addresses: &[String]) ->
    Result<KeptVersion, StudioError>`, `pub struct KeptVersion { pub id: String, pub path:
    String }`; writes `s<seed>/kept.json` under the repo lock.
  - `pub fn append_kept(run_dir: &Path, seed: u64, kept: &Kept) -> Result<(), GenError>`.

- [ ] **Step 1: Write the failing tests** (`// AC: CE-29.2`):
  - `keeping_writes_a_version_record_with_hashed_outputs`: run the fake (seed 2) on the fixture
    project, keep → record `f01-test-terrain-v2` under `maps/f01-test-terrain/`, `outputs` refs
    whose hashes equal the SHA-256 of the copied files, `generator == "fake@1.0.0"`, `seed: 2`,
    `rating: unrated`, `frame.size_m` from the manifest; the workspace check reports no error on
    it; `kept.json` lists it.
  - `the_next_version_is_numeric`: ids `-v9`, `-v10` → 11.
  - `an_existing_binary_with_other_bytes_refuses_the_keep`.
  - `addresses_must_be_notes_of_the_parent`.
  - `paths_with_spaces_and_non_ascii_work`: project root and binaries folder named `Proj ü 1`.
- [ ] **Step 2:** FAIL. **Step 3:** Implement (copy first, then `NewRecord { ids: NextVersion }`
  through `workspace.run`). A refused create leaves the copied files: their names carry the
  hash, so they collide with nothing (the same reasoning as J2). **Step 4:** PASS.
- [ ] **Step 5:** Commit `feat(studio): keeping a generator run (P09)`.

### Task 14: MCP read tools `gen_catalogue` and `gen_runs`

**ACs:** CE-30.1, CE-30.2 (reading per seed).

**Files:**
- Create: `crates/theos-mcp/src/tools/{gen_catalogue.rs,gen_runs.rs}`,
  `crates/theos-studio/src/views/generate.rs` (views: `CatalogueView`, `RunView`, `SeedView`),
  `crates/theos-mcp/tests/mcp/generate.rs`
- Modify: `crates/theos-mcp/src/tools/mod.rs` (two modules, two `+`), `crates/theos-mcp/Cargo.toml`
  (tokio `time`), root `Cargo.toml` (tokio features).

**Interfaces:**
- Consumes: `catalogue`, `list_runs`, `read_run` (Tasks 9, 11).
- Produces: `GenRunsRequest { run: Option<String>, wait_s: Option<u32> }` (0–60, else an error
  result `invalid: wait_s`); `RunView` output paths absolute.

- [ ] **Step 1: Write the failing tests** (`// AC: CE-30.1`): `tools_list_has_the_generator_tools`
  (the six names and their descriptions end with `read_only_note!()` for the two read tools);
  `gen_catalogue_lists_the_fake`; `gen_runs_waits_until_the_run_ends` (start a fake slow run in
  the fixture project through the studio, call `gen_runs {run, wait_s: 10}` → every seed `done`);
  `gen_runs_returns_at_once_for_a_cancelled_run` and `..._for_an_abandoned_run` (Review Focus 5:
  returns in < 1 s).
- [ ] **Step 2:** FAIL. **Step 3:** Implement (`gen_runs` as `async fn` with
  `tokio::time::sleep(250 ms)` between reads, ruling P1). **Step 4:** PASS.
- [ ] **Step 5:** Commit `feat(mcp): gen_catalogue and gen_runs (P09)`.

### Task 15: MCP propose tools `gen_run`, `gen_pick`, `note_add`, `note_resolve`

**ACs:** CE-30.1, CE-30.2, CE-30.3.

**Files:**
- Create: `crates/theos-mcp/src/tools/{gen_run.rs,gen_pick.rs,note_add.rs,note_resolve.rs}`,
  `crates/theos-studio/src/propose/generate.rs` (the builders)
- Modify: `crates/theos-mcp/src/tools/mod.rs`, `crates/theos-mcp/src/state.rs` (the session's
  active `RunHandle`), `crates/theos-studio/src/propose/mod.rs`

**Interfaces:**
- Consumes: `prepare`, `start` (Tasks 10, 11), `copy_outputs`, `version_request`,
  `next_version_number`, `append_kept` (Task 13), `add_note_text`, `resolve_note_text` (Task 12),
  P07's `propose_built` and `proposing`.
- Produces: `pub fn pick_propose(session: &mut Session, git: &Git, request: &PickRequest) ->
  Result<Proposed, ProposeError>` (`PickRequest { run, seed, addresses, summary }`), `pub fn
  note_add_propose(.., &NoteAddRequest { record, text, about, summary })`, `pub fn
  note_resolve_propose(.., &NoteResolveRequest { record, note, resolved_by: Option<String>,
  dropped: bool, summary })` (exactly one of `resolved_by`/`dropped`, else `invalid`). Each builds
  P07 `Step::Create` (with the explicit version id) or `Step::Edit` inside `propose_built`
  (ruling P2). `gen_run` input `GenRunRequest { generator, recipe, seeds, inputs, parent, from }`
  → `{ run, seeds: [{seed, state: "queued"}] }`; a second `gen_run` while the session's run has
  queued or running seeds → error text starting `busy: r-…`.

- [ ] **Step 1: Write the failing tests** in `crates/theos-mcp/tests/mcp/generate.rs`:
  - `the_four_tools_are_propose_tools` (`// AC: CE-30.1`): calling one opens a session.
  - `claude_runs_four_seeds_and_reads_them` (`// AC: CE-30.2`): over the MCP stdio server on
    the fixture project, `gen_run` four seeds of the fake, `gen_runs {wait_s: 30}` → four `done`
    seeds, each with `results.seed_echo` equal to its seed and absolute output paths that exist.
  - `slow_claude_runs_four_seeds_of_a_map_recipe` (`// AC: CE-30.2`): the same with
    `generator = "maps"` and a 384² P08 recipe; each seed has `pass` and `relief_m`.
  - `a_pick_is_a_review_entry` (`// AC: CE-30.3`): `gen_pick` → `review_list` shows one pending
    entry whose records contain the new version; approving it with `theos_studio::review::approve`
    lands the record on the human's branch; `kept.json` holds the entry id.
  - `note_add_and_note_resolve_are_review_entries` (`// AC: CE-30.3`): two entries; the session
    worktree's record text matches Task 12's expected texts.
  - `a_second_run_while_busy_is_refused`.
  - `a_rejected_pick_reads_as_rejected`: reject the entry → `gen_runs` shows the seed's kept entry
    with `review: "rejected"`.
- [ ] **Step 2:** FAIL. **Step 3:** Implement. **Step 4:** PASS (slow test with `--profile slow`).
- [ ] **Step 5:** Commit `feat(mcp): generator and note propose tools (P09)`.

### Task 16: CLI `theos gen list | describe | run`

**ACs:** CE-30.4, CE-29.4 (no Python, uv or network).

**Files:**
- Create: `crates/theos/src/gen.rs` (`gen/` folder if it grows: `list.rs`, `describe.rs`,
  `run.rs`, `seeds.rs`, `sheet.rs`), `crates/theos/tests/cli/gen.rs`
- Modify: `crates/theos/src/main.rs` (`Gen { #[command(subcommand)] action: GenAction,
  #[arg(long)] project: Option<PathBuf> }`), `crates/theos/Cargo.toml` (`ctrlc`, `theos-maps` for
  the contact sheet)

**Interfaces:**
- Produces: `fn parse_seeds(text: &str) -> Result<Vec<u64>, String>` (`1-4`, `1,5,9`, `1-3,8`;
  rejects `4-1`, empty parts, duplicates); `--input key=value` (JSON when it parses, else a
  string); `--recipe-file` copied into a `tempfile::TempDir` passed as the builtin adapter's
  `extra_recipe_dirs` (refused for `process` with "the protocol has no recipe files");
  `--from <path>`; output layout `<out>/s<seed>/`, `<out>/run.json`, `<out>/contact-sheet.png`
  (`theos_maps::render::contact_sheet` over `(format!("s{seed}"), first PNG)` per done seed: role
  `base`, else `truth`, else the first `.png` output in manifest order; 4 columns). `--out` must
  not exist or be empty (`Exit::Refused`). Ctrl+C → `ctrlc::set_handler` sets the run's
  `Cancel`, exit code 130. Exit 0 all done, 1 a seed failed, 2 refused.

- [ ] **Step 1: Write the failing tests** (`// AC: CE-30.4` unless noted):
  `parse_seeds_reads_ranges_and_lists` (unit); `gen_list_prints_the_catalogue`;
  `gen_describe_prints_recipes_and_inputs`; `gen_run_writes_seeds_results_and_a_sheet` (fake,
  `--seeds 1-2` → `s1/`, `s2/`, `run.json`, `contact-sheet.png`; no file under the fixture's
  binaries folder and `git status --porcelain` of the project unchanged);
  `slow_gen_run_with_a_recipe_file` (map adapter, a copy of a P08 recipe under a new id → the
  run's `recipe` is the new id);
  `gen_run_refuses_a_non_empty_out`; `paths_with_spaces_work_on_windows` (`--out` and
  `--recipe-file` under `a b ü/`); `slow_gen_run_needs_no_python_uv_or_network`
  (`// AC: CE-29.4`: `theos gen run maps <P08 recipe> --seeds 1` with `PATH` set to an empty
  temp folder → exit 0); `the_map_generator_has_no_network_crate` (`// AC: CE-29.4`:
  `cargo metadata --format-version 1` resolve graph from `theos-maps`'s normal dependencies
  contains none of `reqwest`, `ureq`, `hyper`, `isahc`, `curl`).
- [ ] **Step 2:** FAIL. **Step 3:** Implement. **Step 4:** PASS.
- [ ] **Step 5:** Commit `feat(cli): theos gen (P09)`.

### Task 17: finish — docs, AC trace, gate

**ACs:** all (verification).

**Files:**
- Modify: `crates/theos-studio/README.md` (the `generate` module), `crates/theos-vcs/README.md`
  (trees now in `theos-process`), the two new crates' `README.md`, `docs/status.md` (P09 →
  `pr-open` at PR time, Needs Jann entries: the OFL licence gate PR, the `theos_maps` skill
  pointer).

- [ ] **Step 1:** `cargo xtask ac-trace --phase P09` — every AC of CE-29 and CE-30 shows at least
  one passing test.
- [ ] **Step 2:** `cargo xtask gate --only fmt,clippy,docs,deny,lints,commit-msg` on Windows; read
  the output; fix.
- [ ] **Step 3:** `cargo doc --workspace --no-deps` with `RUSTDOCFLAGS=-D warnings` (P55 lesson).
- [ ] **Step 4:** Commit `docs(studio): generator layer readmes (P09)`; the full gate runs in CI.
