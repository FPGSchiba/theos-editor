# P52 · Fast slow tests — implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development
> (`CLAUDE.md` makes it the execution method) to implement this plan task by task. Steps use
> checkbox (`- [ ]`) syntax for tracking.

**Goal:** a pull request that changes a map crate gets the verdict of the slow tests in about
11–13 minutes instead of 32–43, with the same tests and verdicts: the four looping tests are
split, CI builds the members with slow tests once, runs them from a nextest archive in parallel
jobs, and a required job `slow-tests` gives the verdict, reusing an earlier full pass with the
same input hash.

**Architecture:** every decision lives in xtask, under `xtask/src/checks/slow/`:
- `hash.rs` turns the inputs of the slow tests into one SHA-256 (§5.5 of the spec);
- `jobs/` holds the four CI subcommands of `cargo xtask slow-tests`: `plan` (needed? hash?
  lookup?), `build` (archive, test list, matrix), `shard` (one matrix entry from the archive) and
  `verdict` (gathers everything into one verdict and the pass marker).

The workflow stays thin: `slow-plan → slow-build → slow-shard (matrix) → slow-tests`, each job one
xtask call plus the cache and artifact actions. The heavy tests are a nextest test group, so
which test gets its own job is nextest configuration, not code.

**Tech stack:** Rust 2024 xtask (`clap`, `serde_json`, `sha2`, `quick-xml`, `toml`), the `git`
CLI (`ls-tree`), cargo-nextest 0.9.150 (`archive`, `list --message-format json`, `run
--archive-file`, `--partition slice:`, `[test-groups]`, `group()`), GitHub Actions
(`actions/upload-artifact`, `actions/download-artifact`, `actions/cache/restore`,
`actions/cache/save`, all pinned by SHA), `yaml-rust2` in the workflow-shape tests.

**Spec:** `docs/specs/phases/P52-fast-slow-tests.md` (approved in #94). Read it with this plan:
§5 is the design, §9 the rulings, §10 what is left to the builder (decided below).

**Starting point:** `main` at `2af0281`. P53 (#96) and P55 (spec PR coming) also change
`docs/gate.md`, `ci.yml` and xtask gate code; whichever merges second merges `origin/main` and
keeps both sides.

## Global Constraints

Umbrella §2, verbatim:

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

Phase ACs, verbatim from umbrella §3 P52:

**CE-08S Fast slow tests**
- CE-08S.1 The slow tests of `theos-maps` that loop over cases (golden runs, parity, resolution)
  are replaced by tests of one recipe (parity), one resolution pair (resolution) or one part of
  the golden runs (golden) each; every case the replaced tests ran runs in exactly one of their
  replacements, and every check the replaced tests made is still made.
- CE-08S.2 On a pull request that needs the slow tests, CI builds the members with slow tests
  once and runs their slow tests in parallel jobs from that build: each test of the heavy group
  of `gate/nextest.toml` in a job of its own, the others partitioned over the remaining jobs; the
  job `gate` no longer runs `slow-tests`.
- CE-08S.3 One job `slow-tests` reports the verdict of the slow tests on every pull request and
  push: not needed (with the reason), passed from cache (with the run that passed), or the result
  of each slow test that ran; it is red when a slow test fails, a slow-test job fails or is
  cancelled, or a test that the build listed did not report.
- CE-08S.4 The input hash of the slow tests covers every input that the rule of `docs/gate.md`
  for needed slow tests watches, plus the toolchain, the nextest pin, the CI files that build and
  run them and a version of the hash itself. On a pull request whose hash equals the hash of an
  earlier run in which every slow test passed, readable in that pull request's cache scope,
  `slow-tests` passes from cache and builds nothing; only such a run stores its hash.
- CE-08S.5 A push to `main`, a manual run, the `platforms` workflow and `cargo xtask gate` outside
  CI never pass the slow tests from cache.
- CE-08S.6 `docs/gate.md` describes the slow-test jobs, the input hash and the cache, and the
  required status checks of `main` are `gate`, `test`, `coverage`, `pr`, `approval`, `ui` and
  `slow-tests`.

Project rules every task follows (`CLAUDE.md`):
- Engineering directives 1–4: small modules with one job; tools and crates before custom code
  (each task names its tool); change the approach when fixes leak; the gate is not a fortress.
- No `unwrap`/`expect` outside tests; no `#[allow]`; no reasonless `#[expect]`/`#[ignore]`.
- **No module, file or test helper in `xtask` whose name starts with `slow_`**: nextest would take
  its tests for slow tests (`xtask/src/checks/slow/mod.rs` explains why the module is `slow`).
- Workflows pass values to `run:` lines only through `env:`, never `${{ }}` inside `run:`.
- Every action is pinned by a full commit SHA with the version in a comment, like the existing
  ones (`actions/cache` v6.1.0 is `55cc8345863c7cc4c66a329aec7e433d2d1c52a9`). Look up the SHAs of
  the newest `actions/upload-artifact` and `actions/download-artifact` releases with
  `gh api repos/actions/<name>/releases/latest` and `gh api repos/actions/<name>/git/ref/tags/<tag>`.
- Do not run the full `cargo xtask gate` locally; run the task's checks
  (`cargo nextest run -p xtask …`, `cargo clippy -p xtask --all-targets --locked -- -D warnings`,
  `cargo fmt --all --check`). CI runs the gate.
- Commits: Conventional Commits, scopes `xtask`, `gate`, `generators`; footers
  `Refs: CE-08S.<n>` and `Phase: P52`, then the `Co-Authored-By` trailer. Subagents never push.

## Decisions left to the builder (spec §10)

- `GOLDEN_PARTS = 4`, `SLICES = 2`, in one place each (`golden.rs` of the maps tests,
  `jobs/matrix.rs`).
- The heavy filter (Task 2) lists the 11 tests of spec §5.4 by name pattern.
- The slow profile's `slow-timeout = { period = "120s" }`: fewer `SLOW` lines, no termination.
- Artifact names: `slow-archive` (the archive), `slow-expected` (`expected.json`), and
  `slow-junit-<entry id>` per shard; kept one day.
- `opt-level = 3` is measured in Task 11 and adopted only at ≥ 20 % on the longest shard.
- `slow-plan` and `slow-build` stay separate jobs: `slow-build` needs the toolchain cache and the
  full setup, which a cache hit must not pay for.
- The matrix filter of a heavy test always names its binary (`binary_id(=…) & test(=…)`), not only
  when two binaries share the name: one rule, and a later duplicate cannot break it.

## Review Focus

1. **A golden run is added to `GOLDEN_RUNS`** → it lands in part *i* mod 4 and runs; a fast test
   asserts every index is in exactly one part and no part is empty (Task 1).
2. **Two binaries with a test of the same name** → each heavy entry's filter names its binary,
   so neither runs twice nor is skipped (Task 6 fixture has a duplicate).
3. **A shard that dies before uploading its JUnit** → `verdict` is red and names every expected
   test without a report, even when the job result reads `success` (Task 8).
4. **A re-push that changes only `docs/` or `xtask/`** → the hash is the same and the run passes
   from cache; a change to a fixture under `crates/theos-maps/tests/fixtures/` changes the hash
   (Task 4).
5. **A push to `main` or a manual run** → `plan` reports `lookup=false`, so no marker is read,
   and the run stores its marker after a full pass (Task 5).

---

### Task 1: Split the looping tests of `theos-maps`

**ACs:** CE-08S.1 (and the existing CE-28.5, CE-77.1, CE-78.4 tags move to the replacements).

**Files:**
- Modify: `crates/theos-maps/tests/maps/parity.rs`
- Modify: `crates/theos-maps/tests/maps/resolution.rs`
- Modify: `crates/theos-maps/tests/maps/golden.rs`

**Interfaces:**
- Produces the test names Task 2's heavy filter matches:
  `parity::slow_parity_hearth_valley`, `parity::slow_parity_hearth_valley_omega`,
  `parity::slow_parity_fixture_small`, `resolution::slow_resolution_hearth`,
  `resolution::slow_resolution_basin`, `golden::slow_golden_part_0` … `golden::slow_golden_part_3`.

- [ ] **Step 1: Parity.** Replace `outcomes()` with `outcomes_of(recipe: &str) -> Result<Vec<Outcome>, Error>`
  (the 8 seeds of one recipe in `thread::scope`, in `SEEDS` order) and the test with
  `check_recipe(recipe: &str) -> Result<(), Error>`, which loads the reference and catalog, runs
  `compare` for that recipe, writes the table to stderr and asserts no failures with the same
  message as today. Three tests, each `// AC: CE-28.5`, in `RECIPES` order:

```rust
/// The number of `slow_parity_*` tests below: one per entry of `RECIPES`.
const PARITY_TESTS: usize = 3;
const _: () = assert!(RECIPES.len() == PARITY_TESTS, "one slow_parity_ test per recipe");

// AC: CE-28.5
#[test]
fn slow_parity_hearth_valley() -> Result<(), Error> { check_recipe(RECIPES[0]) }
// … slow_parity_hearth_valley_omega → RECIPES[1], slow_parity_fixture_small → RECIPES[2]
```

  Update the module docs ("The runs go in parallel threads…") to say one test per recipe.

- [ ] **Step 2: Resolution.** Same shape: `landscapes_of(pair: &Pair) -> Result<Runs, Error>`
  (4 seeds × 2 runs of one pair in `thread::scope`), `check_pair(pair: &Pair)`, and

```rust
const RESOLUTION_TESTS: usize = 2;
const _: () = assert!(PAIRS.len() == RESOLUTION_TESTS, "one slow_resolution_ test per pair");
#[test] fn slow_resolution_hearth() -> Result<(), Error> { check_pair(&PAIRS[0]) }
#[test] fn slow_resolution_basin() -> Result<(), Error> { check_pair(&PAIRS[1]) }
```

  The old test has no `// AC:` tag; the new ones get none either. Check `PAIRS[0]` is the hearth
  pair and `PAIRS[1]` the basin pair before naming them.

- [ ] **Step 3: Golden.** Add

```rust
/// The number of parts the golden runs are split into, one `slow_golden_part_<k>` test each.
const GOLDEN_PARTS: usize = 4;
/// The part the golden run at `index` of `GOLDEN_RUNS` belongs to.
fn golden_part(index: usize) -> usize { index % GOLDEN_PARTS }
const GOLDEN_PART_TESTS: usize = 4;
const _: () = assert!(GOLDEN_PARTS == GOLDEN_PART_TESTS, "one slow_golden_part_ test per part");
```

  Split `slow_outputs_match_the_golden_hashes_of_this_version` into:
  - a fast test `the_golden_file_holds_exactly_the_golden_runs` (`// AC: CE-77.1`,
    `// AC: CE-78.4`): the generator line and `recorded == expected` with today's message;
  - `check_golden_part(part: usize) -> TestResult`: loads the file, and for every index `i` of
    `GOLDEN_RUNS` with `golden_part(i) == part` checks `run_key(&file.run[i]) == spec_key(spec)`
    (a clear error when the file is short or differs), runs `golden_run`, compares, prints the
    fresh hashes on a mismatch and asserts with today's message (recipe, seed, stage, layer);
  - `slow_golden_part_0` … `slow_golden_part_3`, each `// AC: CE-77.1` and `// AC: CE-78.4`,
    calling `check_golden_part(0..=3)`;
  - a fast test `every_golden_run_is_in_exactly_one_part` (`// AC: CE-08S.1`):

```rust
let mut seen = vec![0_usize; GOLDEN_RUNS.len()];
for part in 0..GOLDEN_PARTS {
    let members: Vec<usize> = (0..GOLDEN_RUNS.len()).filter(|&i| golden_part(i) == part).collect();
    assert!(!members.is_empty(), "part {part} runs nothing");
    for i in members { seen[i] += 1; }
}
assert!(seen.iter().all(|&n| n == 1), "{seen:?}");
```

  Keep the comment above the old test (what a mismatch names, the stderr hashes) on
  `check_golden_part`.

- [ ] **Step 4: Tag the split tests for this phase.** Add `// AC: CE-08S.1` to one parity, one
  resolution and one golden-part test as well (ac-trace for P52 then lists the replacements).

- [ ] **Step 5: Build and list.** Run
  `cargo nextest list -p theos-maps --locked --profile slow` and check that the 9 new names are
  there and the 3 old ones are gone; run `cargo nextest run -p theos-maps --locked` (the fast
  tests, including the two new fast golden tests) — expected PASS.

- [ ] **Step 6: Run the replacements once.** `cargo nextest run -p theos-maps --locked --profile slow
  -E 'test(/slow_(parity|resolution|golden_part)_/)' --success-output final` — expected 9 PASS.
  Save the output (the parity and resolution tables, the timings) to
  `target/p52/split-tables.txt`; the PR compares it with `main`'s last slow run.

- [ ] **Step 7: Commit** — `test(generators): split the looping slow tests per recipe, pair and part (P52)`,
  `Refs: CE-08S.1`.

### Task 2: The heavy test group

**ACs:** CE-08S.2 (configuration half).

**Files:**
- Modify: `gate/nextest.toml` and `.config/nextest.toml` (identical; `lints` checks it)
- Test: `xtask/tests/slow.rs`

**Interfaces:**
- Produces: the nextest test group `slow-heavy` that Task 6 lists with `-E 'group(slow-heavy)'`.

- [ ] **Step 1: Failing test** in `xtask/tests/slow.rs`, reading `gate/nextest.toml` with `toml`:

```rust
// AC: CE-08S.2
#[test]
fn the_heavy_group_runs_one_test_at_a_time_and_takes_every_thread() -> TestResult {
    // [test-groups] slow-heavy has max-threads = 1, and exactly one [[profile.slow.overrides]]
    // puts tests into it, with threads-required = "num-test-threads".
}
```

- [ ] **Step 2: Run** `cargo nextest run -p xtask -E 'test(the_heavy_group)'` — FAIL.

- [ ] **Step 3: Configure** both files: the header comment explains the group (each heavy test
  gets its own CI job; locally it runs alone and its threads get the cores; a new multi-minute
  test is added to the filter); `slow-timeout = { period = "120s" }` in `[profile.slow]`; and

```toml
[test-groups]
slow-heavy = { max-threads = 1 }

[[profile.slow.overrides]]
filter = 'package(theos-maps) & (test(/^parity::slow_parity_/) | test(/^resolution::slow_resolution_/) | test(/^golden::slow_golden_part_/) | test(=recipes::slow_hearth_valley_omega_writes_the_omega_layer) | test(=interiors::slow_builtins_pass_playability_on_seeds_1_to_8))'
test-group = 'slow-heavy'
threads-required = 'num-test-threads'
```

- [ ] **Step 4: Verify** — the test passes;
  `cargo nextest list -p theos-maps --locked --profile slow -E 'group(slow-heavy)'` lists exactly
  11 tests; `cargo nextest run -p xtask -E 'test(/lints|nextest/)'` passes (the copies match).

- [ ] **Step 5: Commit** — `ci(gate): a nextest group for the heavy slow tests (P52)`, `Refs: CE-08S.2`.

### Task 3: Build the slow tests with `-p` everywhere

**ACs:** CE-08S.2 (one build selection), CE-08S.5 (the local gate and `platforms` keep running
them in one job).

**Files:**
- Modify: `xtask/src/checks/cargo_cmds.rs` (`slow_tests`, its tests)
- Modify: `xtask/src/checks/slow/mod.rs` (`run`, module docs)
- Modify: `xtask/src/checks/slow/graph.rs` (module docs only: the build is `-p`, the graph is the
  workspace resolution, a superset — spec §5.5 item 4)

**Interfaces:**
- Produces: `pub fn slow_tests(packages: &[&str]) -> Vec<CargoCommand>` and
  `pub fn slow_packages(members: &[Member]) -> Vec<&str>` (in `slow/mod.rs`: the packages of
  members with `has_slow_tests`, in member order). Tasks 4 and 6 use both.

- [ ] **Step 1: Failing test** — change the `slow_tests()` assertion in
  `test_and_other_commands_match_gate_md` to

```rust
assert_eq!(
    slow_tests(&["theos-maps", "theos-map-format"]),
    [cmd(&["nextest", "run", "--locked", "-p", "theos-maps", "-p", "theos-map-format",
           "--profile", "slow", "--no-tests=warn"], &[])]
);
```

  and add a unit test in `slow/mod.rs` that `slow_packages` keeps only members with slow tests.

- [ ] **Step 2: Run** `cargo nextest run -p xtask -E 'test(/commands_match|slow_packages/)'` — FAIL (compile).

- [ ] **Step 3: Implement.** `slow::run` reads `members(root)` once (also on the pull-request
  path, where `needed_by` reads them: pass them in rather than reading twice — change
  `needed_by`'s body to call a private `needed_by_members(root, pull_request, &members)`), and
  when `slow_packages` is empty returns `Verdict::not_needed(Check::SlowTests, NO_SLOW_TESTS)`
  with `pub const NO_SLOW_TESTS: &str = "no workspace member has slow tests"`. Otherwise it runs
  `slow_tests(&packages)`. Update the doc comments that say `--workspace` (cargo_cmds, slow/mod.rs,
  graph.rs).

- [ ] **Step 4: Verify** — the tests pass; `cargo nextest run -p xtask --test slow` passes;
  `cargo xtask slow-tests` locally runs `cargo nextest run --locked -p theos-maps --profile slow`
  (check the printed command; stop it after it starts if it takes long).

- [ ] **Step 5: Commit** — `ci(gate): build the slow tests of their members only (P52)`, `Refs: CE-08S.2`.

### Task 4: The input hash

**ACs:** CE-08S.4.

**Files:**
- Modify: `xtask/src/git.rs` — `pub fn ls_tree(&self, rev: &str, paths: &[String]) -> Result<Vec<(String, String)>>`
  (`git ls-tree -r <rev> -- <paths…>`: `(path, blob id)` pairs; an empty `paths` lists nothing)
- Modify: `xtask/src/checks/slow/manifest.rs` — `pub fn canonical(text: &str) -> Option<String>`:
  `relevant(text)` written with `toml::to_string`, keys sorted at every level (build a sorted
  copy through `BTreeMap` if `toml::Table` keeps insertion order with the workspace's features);
  `None` when it does not parse
- Create: `xtask/src/checks/slow/hash.rs`
- Test: unit tests in `hash.rs`; `xtask/tests/input_hash.rs` (not `slow_*`)

**Interfaces:**
- Consumes: `members`, `watched_dirs`, `watched_includes`, `ALWAYS`, `slow_packages` (Task 3),
  `graph::read`, `tools::load_pins`.
- Produces:

```rust
/// Raised whenever the hash scheme, or the way the slow tests are built and run, changes.
pub const HASH_VERSION: u32 = 1;
/// The CI files that build and run the slow tests, hashed as blobs.
pub const CI_FILES: [&str; 3] = [".github/workflows/ci.yml", ".github/actions/setup/", ".github/actions/xtask/"];
/// Where the hash runs: `RUNNER_OS` and `RUNNER_ARCH`.
pub struct Runner { pub os: String, pub arch: String }
/// The canonical lines of spec §5.5, sorted.
pub fn input_lines(root: &Path, members: &[Member], runner: &Runner) -> Result<Vec<String>>;
/// SHA-256 over the sorted lines joined with `\n`, as 64 lower-case hex digits.
#[must_use] pub fn hash_of(lines: &[String]) -> String;
/// `hash_of(&input_lines(…)?)`.
pub fn input_hash(root: &Path, members: &[Member], runner: &Runner) -> Result<String>;
```

  (Spec §6 sketches `input_hash(&Git, &Members)`; `root` replaces `&Git` because the manifest and
  the graph are read from the checkout, and the runner is passed in so tests need no env.)

  The lines, exactly:
  1. `version <HASH_VERSION>`
  2. `blob <path> <blob id>` from one `git ls-tree -r HEAD` over: each watched dir as `<dir>/`
     (the root package `""` as `.`), each watched include, each `ALWAYS` entry, each `CI_FILES`
     entry
  3. `manifest <canonical text with newlines escaped as \n>`, or `manifest none` when there is no
     root `Cargo.toml`, `manifest unparsable` when it does not parse
  4. `graph <package> <Entry as Display>` for every entry of `graph::read(root, &slow_packages)`,
     `graph <package> none` for a package the metadata lacks
  5. `tool cargo-nextest <pin>` from `gate/tools.toml`
  6. `runner <os> <arch>`

- [ ] **Step 1: Failing unit tests** in `hash.rs`: `hash_of` is 64 hex digits, does not depend on
  the order of the lines, changes when any line changes (`version 1` vs `version 2`).

- [ ] **Step 2: Failing integration tests** in `xtask/tests/input_hash.rs` (reuse the temp-repo
  helpers of `xtask/tests/slow.rs` by moving them to `xtask/tests/support/` if they are not
  shared yet — a `mod support;` both files use), each `// AC: CE-08S.4`, each computing the hash,
  making one commit, and computing it again:
  - `a_watched_file_changes_the_hash` (a source of the member with slow tests);
  - `a_fixture_of_a_member_with_slow_tests_changes_the_hash` (a file under its `tests/fixtures/`);
  - `an_unwatched_file_keeps_the_hash` (`docs/x.md`, `xtask/src/lib.rs`, a member without slow
    tests that none depends on);
  - `a_counted_manifest_change_changes_the_hash_and_an_ignored_one_does_not`
    (`[profile.dev]` vs `workspace.package.version`);
  - `a_dependency_change_in_the_build_graph_changes_the_hash` (the `enable_big` shape of
    `slow.rs`);
  - `the_nextest_pin_a_ci_file_and_the_toolchain_change_the_hash` (`gate/tools.toml`,
    `.github/workflows/ci.yml`, `rust-toolchain.toml`);
  - `the_runner_changes_the_hash`.

- [ ] **Step 3: Run** `cargo nextest run -p xtask --test input_hash` — FAIL.

- [ ] **Step 4: Implement** `ls_tree`, `canonical`, `hash.rs` (register `pub mod hash;` in
  `slow/mod.rs`). Tool: `sha2::Sha256` + `std::fmt::Write` for hex; `git ls-tree` through `Git`.

- [ ] **Step 5: Verify** — `cargo nextest run -p xtask -E 'test(/hash|ls_tree|canonical/)'` and
  `--test input_hash` pass; clippy for xtask is clean.

- [ ] **Step 6: Commit** — `feat(xtask): an input hash of the slow tests (P52)`, `Refs: CE-08S.4`.

### Task 5: `cargo xtask slow-tests plan`

**ACs:** CE-08S.4 (lookup only on a pull request that needs them), CE-08S.5.

**Files:**
- Create: `xtask/src/checks/slow/jobs/mod.rs` (module docs: the four CI subcommands and the
  env names below), `xtask/src/checks/slow/jobs/plan.rs`
- Modify: `xtask/src/main.rs` — `SlowTests` becomes `SlowTests { #[command(subcommand)] job: Option<SlowJob> }`
  with `enum SlowJob { Plan, Build, Shard, Verdict }`; `None` keeps today's behaviour
  (`slow::run`). Every `SlowJob` is CI only and errors outside GitHub Actions.

**Interfaces:**
- Produces:

```rust
pub struct Plan { pub needed: bool, pub reason: String, pub hash: Option<String>, pub lookup: bool }
/// Pure: a pull request asks `needed`; a push or any other event is always needed, never looked up.
pub fn decide(event: &CiEvent, needed: impl FnOnce(&PullRequestEvent) -> Result<Option<String>>) -> Result<Plan>;
/// Writes `needed=`, `reason=`, `hash=` (empty when not needed) and `lookup=` to `$GITHUB_OUTPUT`.
pub fn run(root: &Path, event: &CiEvent, runner: &Runner, output: &Path, out: &mut dyn Write) -> Result<()>;
```

  Reasons: a push → `"a push to main always runs the slow tests"`; other events →
  `"a manual or scheduled run always runs the slow tests"`. The hash is computed only when needed.

- [ ] **Step 1: Failing tests** in `plan.rs`:
  - `// AC: CE-08S.5` `a_push_and_a_manual_run_are_needed_and_never_looked_up` — `decide` with
    `CiEvent::Push(..)` and `CiEvent::Other` and a `needed` closure that panics if called:
    `needed == true`, `lookup == false`;
  - `// AC: CE-08S.4` `a_pull_request_that_needs_them_is_looked_up` (`Some(reason)` → needed,
    lookup, the reason kept);
  - `a_pull_request_that_cannot_change_them_is_not_needed` (`None` → not needed, reason
    `NOT_NEEDED`, no lookup).
  - `the_outputs_are_one_line_each` — the reason in `$GITHUB_OUTPUT` contains no newline.

- [ ] **Step 2: Run** — FAIL. **Step 3: Implement.** **Step 4: Run** — PASS, plus
  `cargo nextest run -p xtask --test cli` (the CLI help tests, if they list subcommands).

- [ ] **Step 5: Commit** — `feat(xtask): plan the slow-test jobs (P52)`, `Refs: CE-08S.4, CE-08S.5`.

### Task 6: `cargo xtask slow-tests build` — archive, test list, matrix

**ACs:** CE-08S.2.

**Files:**
- Create: `xtask/src/checks/slow/jobs/matrix.rs` (pure), `xtask/src/checks/slow/jobs/build.rs`
- Create: `xtask/tests/fixtures/slow-jobs/list-all.json`, `list-heavy.json` (synthetic, trimmed
  from real `cargo nextest list --message-format json` output: keep its shape exactly, a few tests,
  one heavy test name present in two binaries; the file header can't hold a comment, so name the
  folder's README `xtask/tests/fixtures/slow-jobs/README` and say they are synthetic)

**Interfaces:**
- Consumes: `slow_packages` (Task 3).
- Produces:

```rust
pub const SLICES: usize = 2;
pub const HEAVY_GROUP: &str = "slow-heavy";
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct TestId { pub binary_id: String, pub name: String }
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Entry { pub id: String, pub name: String, pub filter: String, pub partition: String }
/// The tests whose filter-match status is `matches`, from one `nextest list` JSON.
pub fn listed(json: &str) -> Result<Vec<TestId>>;
/// `heavy-1…` one per heavy test (filter `binary_id(=B) & test(=N)`, partition ""), then
/// `slice-1…slice-SLICES` (filter `not group(slow-heavy)`, partition `slice:k/SLICES`); no slices
/// when every listed test is heavy, and `[]` when nothing is listed.
pub fn matrix(all: &[TestId], heavy: &[TestId]) -> Vec<Entry>;
```

  `build::run(root, output, out)`: `cargo nextest archive --locked -p <each> --archive-file
  target/slow-tests/slow.tar.zst`; `cargo nextest list --archive-file … --profile slow
  --message-format json` (all) and the same with `-E 'group(slow-heavy)'` (heavy); writes
  `target/slow-tests/expected.json` (the sorted `TestId`s) and `matrix=<compact JSON>` to
  `$GITHUB_OUTPUT`. Tool: `serde_json` for the list format; cargo through `process::run_cargo`
  with captured stdout (add a capturing variant there if none exists).

- [ ] **Step 1: Failing tests** in `matrix.rs`, each `// AC: CE-08S.2`:
  `each_heavy_test_gets_an_entry_of_its_own`, `the_light_tests_are_sliced`,
  `a_name_in_two_binaries_gets_one_entry_per_binary` (filters name the binary),
  `no_light_tests_means_no_slices`, `nothing_listed_means_an_empty_matrix`,
  `listed_reads_the_nextest_json` (the fixtures; only `matches`).
- [ ] **Step 2: Run** — FAIL. **Step 3: Implement.** **Step 4: Run** — PASS.
- [ ] **Step 5: Probe locally** with a scratch `GITHUB_OUTPUT` and `GITHUB_ACTIONS=true`, plus
  a fake event file: `cargo xtask slow-tests build` builds the archive, `expected.json` holds every
  slow test of `cargo nextest list -p theos-maps --profile slow`, and the matrix has 11 heavy
  entries and 2 slices. Record the archive size in the ledger.
- [ ] **Step 6: Commit** — `feat(xtask): build the slow tests once and plan their shards (P52)`, `Refs: CE-08S.2`.

### Task 7: `cargo xtask slow-tests shard`

**ACs:** CE-08S.2.

**Files:**
- Create: `xtask/src/checks/slow/jobs/shard.rs`

**Interfaces:**
- Produces: `pub fn command(filter: &str, partition: &str) -> Command-like` — program
  `cargo-nextest`, args `nextest run --archive-file target/slow-tests/slow.tar.zst --profile slow
  --no-tests=warn -E <filter>` plus `--partition <partition>` when not empty. `cargo-nextest` is
  called directly, not through `cargo`, so rustup does not install the pinned toolchain on a job
  that needs none. `run(root, out)` reads `SLOW_FILTER` and `SLOW_PARTITION` from the
  environment, runs it, and fails (non-zero exit) when nextest fails. The JUnit lands in
  `target/nextest/slow/junit.xml`.

- [ ] **Step 1: Failing test** `the_shard_runs_its_entry_from_the_archive` (`// AC: CE-08S.2`):
  the args for a heavy entry and for a slice.
- [ ] **Step 2: Run** — FAIL. **Step 3: Implement** (add a runner for a non-cargo program to
  `process.rs` if there is none; reuse `run_cargo`'s handling of exit codes).
- [ ] **Step 4: Probe locally**: with the archive of Task 6, run a slice entry through
  `cargo xtask slow-tests shard` (`SLOW_FILTER='not group(slow-heavy)'`, `SLOW_PARTITION=slice:1/2`)
  and the omega heavy entry; both pass from the archive and write the JUnit. If nextest needs
  `--workspace-remap`, add `--workspace-remap .` and record why.
- [ ] **Step 5: Commit** — `feat(xtask): run one slow-test shard from the archive (P52)`, `Refs: CE-08S.2`.

### Task 8: `cargo xtask slow-tests verdict` and the pass marker

**ACs:** CE-08S.3, CE-08S.4 (only a full pass stores the hash).

**Files:**
- Modify: `xtask/src/checks/ac_trace/junit.rs` — add
  `pub struct Case { pub binary_id: String, pub name: String, pub result: CaseResult }`,
  `pub enum CaseResult { Passed, Failed, Skipped }` and `pub fn cases(xml: &str) -> Result<Vec<Case>>`
  (binary id = the `classname` attribute, else the enclosing `testsuite` name); `parse` becomes a
  fold over `cases`, its tests unchanged. Check the attribute names against a real
  `target/nextest/slow/junit.xml` from Task 7.
- Create: `xtask/src/checks/slow/jobs/marker.rs`, `xtask/src/checks/slow/jobs/verdict.rs`

**Interfaces:**
- Consumes: `TestId` (Task 6), `junit::cases`.
- Produces:

```rust
#[derive(Serialize, Deserialize)] pub struct Marker { pub run_url: String, pub commit: String, pub tests: usize }
pub const MARKER_PATH: &str = "target/slow-tests/pass.json";
pub enum JobResult { Success, Failure, Cancelled, Skipped }   // from "success" | "failure" | …
pub struct Inputs {
    pub plan: JobResult, pub build: JobResult, pub shards: JobResult,
    pub needed: bool, pub reason: String, pub hit: bool,
    pub marker: Option<Marker>, pub expected: Vec<TestId>,
    /// The cases of each shard's report, by the shard's entry id (the artifact folder name).
    pub reports: Vec<(String, Vec<Case>)>,
}
pub struct Outcome { pub verdict: Verdict, pub table: String, pub store: Option<Marker> }
pub fn decide(inputs: &Inputs, here: &Marker) -> Outcome;
```

  `run(root, out)` reads env `SLOW_PLAN_RESULT`, `SLOW_BUILD_RESULT`, `SLOW_SHARD_RESULT`,
  `SLOW_NEEDED`, `SLOW_REASON`, `SLOW_HIT`, the marker at `MARKER_PATH` when `SLOW_HIT` is true,
  `target/slow-tests/expected.json`, every `target/slow-tests/reports/<id>/junit.xml`, and
  `GITHUB_SERVER_URL`/`GITHUB_REPOSITORY`/`GITHUB_RUN_ID`/`GITHUB_SHA` for `here`. It writes the
  verdict through the existing report module (annotations and `$GITHUB_STEP_SUMMARY`), appends the
  table to the summary, writes the marker file and `store=true` to `$GITHUB_OUTPUT` when `store`
  is set (else `store=false`), and exits non-zero on red.

  Rules of `decide`, in order: plan not `Success` → red; not needed → pass with the reason;
  hit → pass naming `marker.run_url` and `marker.commit` (hit without a marker → red); build or
  shards not `Success` → red naming the job and result; then every expected test must appear
  exactly once across reports with `Passed`; a missing, failed, duplicate or unexpected test is
  a finding naming the test (and its shard). `store` is `Some(here)` only when tests ran and
  every check passed. The table has one row per expected test: test, shard, result.

- [ ] **Step 1: Failing tests** in `verdict.rs`, each `// AC: CE-08S.3` unless noted:
  `not_needed_passes_with_the_reason`, `a_cache_hit_passes_with_the_run_that_passed`,
  `every_expected_test_passing_passes_and_stores` (`// AC: CE-08S.4`), `a_failed_test_is_red`,
  `a_cancelled_shard_job_is_red`, `a_missing_report_is_red_even_when_the_jobs_succeeded`,
  `a_test_reported_twice_is_red`, `a_failed_plan_or_build_is_red`,
  `only_a_full_pass_stores_the_marker` (`// AC: CE-08S.4`: no `store` for not-needed, hit or red);
  and in `junit.rs` `cases_carry_the_binary_id`.
- [ ] **Step 2: Run** — FAIL. **Step 3: Implement.** **Step 4: Run** — PASS, and
  `cargo nextest run -p xtask --test ac_trace` (the reader still parses as before).
- [ ] **Step 5: Commit** — `feat(xtask): one verdict for the slow tests (P52)`, `Refs: CE-08S.3, CE-08S.4`.

### Task 9: The slow-test jobs in `ci.yml`

**ACs:** CE-08S.2, CE-08S.3, CE-08S.4, CE-08S.5.

**Files:**
- Modify: `.github/workflows/ci.yml`
- Modify: `xtask/tests/workflows.rs`

- [ ] **Step 1: Failing workflow-shape tests** in `xtask/tests/workflows.rs` (adapt `CI_JOBS`,
  `GUI_JOBS`, `ci_checks`, `commands_of` rather than adding parallel tables):
  - `gate` runs `cargo xtask gate --skip test,coverage,ui,slow-tests` and its `gui-packages` is
    `clippy,docs,lints,ac-trace` (`// AC: CE-08S.2`);
  - `ci_runs_four_jobs_side_by_side` becomes `ci_runs_its_jobs_side_by_side`, keeps
    `// AC: CE-08C.1`, and expects the jobs `gate, test, coverage, ui, slow-plan, slow-build,
    slow-shard, slow-tests`; the first four still have no `needs`;
  - `the_slow_jobs_chain_plan_build_shard_verdict` (`// AC: CE-08S.2`, `// AC: CE-08S.3`):
    `slow-build` needs `slow-plan`; `slow-shard` needs `slow-build`, takes its matrix from
    `fromJSON(needs.slow-build.outputs.matrix)` with `fail-fast: false`; `slow-tests` needs all
    three with `if: always()`;
  - `ci_jobs_run_the_gate_runner` counts `slow-tests` as run by the job `slow-tests`;
  - `the_pass_marker_is_looked_up_and_saved_only_by_hash` (`// AC: CE-08S.4`): the restore step's
    key is `slow-pass-${{ needs.slow-plan.outputs.hash }}` / `steps.plan.outputs.hash`, it runs only
    when `lookup == 'true'`; the save step only when `store == 'true'`;
  - `platforms_never_plans_the_slow_tests` (`// AC: CE-08S.5`): no step of `platforms.yml` runs
    `slow-tests plan` and no step uses `actions/cache` with a `slow-pass-` key.
- [ ] **Step 2: Run** `cargo nextest run -p xtask --test workflows` — FAIL.
- [ ] **Step 3: Write the jobs** (header comment of `ci.yml` updated: the four checks jobs plus the
  slow-test chain, why `slow-shard` is not required, the cache):
  - `slow-plan` (timeout 15): checkout (`fetch-depth: 0`), `./.github/actions/xtask`,
    `rustup toolchain install` (the graph needs cargo), `id: plan` running
    `target/xtask-bin/debug/xtask --root . slow-tests plan` with `RUNNER_OS`/`RUNNER_ARCH` read by
    xtask from the environment, then `id: restore` `actions/cache/restore` of `MARKER_PATH` with
    `key: slow-pass-${{ steps.plan.outputs.hash }}`, `lookup-only: true`,
    `if: steps.plan.outputs.lookup == 'true'`. Job outputs: `needed`, `reason`, `hash`,
    `hit: ${{ steps.restore.outputs.cache-hit == 'true' }}`.
  - `slow-build` (timeout 60): `needs: slow-plan`,
    `if: needs.slow-plan.outputs.needed == 'true' && needs.slow-plan.outputs.hit != 'true'`;
    checkout, setup (`cache-key: slow`, `save-cache` on `main` only, no gui packages),
    `id: build` `cargo xtask slow-tests build`, upload `slow-archive`
    (`target/slow-tests/slow.tar.zst`) and `slow-expected` (`target/slow-tests/expected.json`),
    `retention-days: 1`. Output `matrix`.
  - `slow-shard` (timeout 60): `name: slow-shard (${{ matrix.name }})`, `needs: slow-build`,
    `if: needs.slow-build.outputs.matrix != '[]'`, matrix `include: ${{ fromJSON(needs.slow-build.outputs.matrix) }}`,
    `fail-fast: false`; checkout, `./.github/actions/xtask`, `id: tools` running
    `target/xtask-bin/debug/xtask --root . tools --print-install-spec` into a step output
    (as the setup action does), `taiki-e/install-action` with it, download `slow-archive` to
    `target/slow-tests`, `target/xtask-bin/debug/xtask --root . slow-tests shard` with
    `env: SLOW_FILTER: ${{ matrix.filter }}`, `SLOW_PARTITION: ${{ matrix.partition }}`, then
    `if: always()` upload `slow-junit-${{ matrix.id }}` of `target/nextest/slow/junit.xml`.
  - `slow-tests` (timeout 15): `needs: [slow-plan, slow-build, slow-shard]`, `if: always()`;
    checkout, `./.github/actions/xtask`; when `needs.slow-plan.outputs.hit == 'true'`, restore
    the marker (same key, `fail-on-cache-miss: true`); when `needs.slow-build.result == 'success'`,
    download `slow-expected` to `target/slow-tests` and `pattern: slow-junit-*` to
    `target/slow-tests/reports` (one folder per artifact; strip the `slow-junit-` prefix in xtask
    when reading the folder names); `id: verdict` `target/xtask-bin/debug/xtask --root . slow-tests verdict`
    with the `SLOW_*` env of Task 8 from `needs.*.result` and `needs.slow-plan.outputs.*`; then
    `if: always() && steps.verdict.outputs.store == 'true'` `actions/cache/save` of `MARKER_PATH`
    with `key: slow-pass-${{ needs.slow-plan.outputs.hash }}`.
  - `gate`: `--skip test,coverage,ui,slow-tests`, `gui-packages: clippy,docs,lints,ac-trace`.
- [ ] **Step 4: Run** `cargo nextest run -p xtask --test workflows --test gate_doc` — PASS
  (`gate_doc` will fail until Task 10 if it checks the Job column; then finish it in Task 10).
- [ ] **Step 5: Commit** — `ci(gate): run the slow tests from one build in parallel jobs (P52)`,
  `Refs: CE-08S.2, CE-08S.3, CE-08S.4, CE-08S.5`.

### Task 10: `docs/gate.md`, the ruleset and the status entry

**ACs:** CE-08S.6.

**Files:**
- Modify: `docs/gate.md` §1 (the `slow-tests` row: Job `slow-tests`, command
  `cargo xtask slow-tests` with `-p <members with slow tests>`; the slow-tests text: the four
  jobs, the heavy group, `SLICES`, the input hash and its lines, the cache scope, never from
  cache for push / manual / `platforms` / local; ac-trace in `gate` has no slow result column;
  rule 3's "as the slow tests are built" now says the workspace resolution is a superset of the
  `-p` build), the list of required checks (+ `slow-tests`), and the table of §1's changed-paths
  rules if it names the job
- Modify: `gate/ruleset-main.json` (+ `{ "context": "slow-tests", "integration_id": 15368 }`)
- Modify: `docs/status.md` — "Needs Jann" entry: add `slow-tests` to the required checks of the
  live `main` ruleset when approving the P52 build PR (`cargo xtask github apply` or the
  settings page); until then `settings` reports the difference.

- [ ] **Step 1: Run** `cargo nextest run -p xtask --test workflows --test gate_doc --test settings`
  — the tests that read `gate.md` and the ruleset fail where they disagree.
- [ ] **Step 2: Edit** the three files.
- [ ] **Step 3: Run** the same tests — PASS; `cargo xtask lints` passes.
- [ ] **Step 4: Commit** — `docs(gate): the slow-test jobs, hash and cache (P52)`, `Refs: CE-08S.6`.

### Task 11: Measure `opt-level = 3` (controller, no subagent)

- [ ] Time `cargo nextest run -p theos-maps --locked --profile slow -E 'test(=parity::slow_parity_hearth_valley_omega)'`
  with `opt-level = 2` and with `3` in `[profile.dev.package.theos-maps]`, each after a warm
  build, on 4 test threads (`--test-threads 4` does not cap the test's own threads: run it under
  `start /affinity F` on Windows to give it 4 cores). Adopt `3` only when it is ≥ 20 % faster,
  and then re-check the golden hashes (Task 1 step 6) before committing
  `perf(generators): …`. Record both numbers in the ledger and the PR.

### Task 12: Evidence on the PR (controller)

- [ ] After the push: the run shows `slow-plan` → `slow-build` → 13 shards → `slow-tests` green,
  the omega and parity shards pass from the archive (CARGO_MANIFEST_DIR holds on the runner),
  the golden parts pass (hashes unchanged against `main`), and the parity tables equal those of
  `main`'s last slow run within the printed precision.
- [ ] A second push that changes only `docs/plans/P52-fast-slow-tests.md` passes `slow-tests`
  from cache in under 2 minutes.
- [ ] Record slow-build, the longest shard, total wall time and the cache-hit run in the PR.

Measured on #102, run 46688568272 (1 Dec 2026): slow-plan 0.8 min, slow-build 5.3 min, 13 shards
(longest: parity of `hearth-valley`, 7.8 min), `slow-tests` 0.8 min; push to verdict 14.9 min,
against 42 min before. All four golden parts and all parity and resolution tests passed with the
`-p` build. The golden parts compare every output hash, so their pass shows that the outputs did not change.
