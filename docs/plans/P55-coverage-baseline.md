# P55 · Coverage without a cold baseline — implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development
> (`CLAUDE.md` makes it the execution method) to implement this plan task by task. Steps use
> checkbox (`- [ ]`) syntax for tracking.

**Goal:** a pull request that changes only non-code paths and gate documents runs `commit-msg`,
`lints`, `ac-trace` and `test -p xtask` and nothing else; a coverage baseline that is not cached
is built in the head's build directory; runs of `main` no longer queue behind each other.

**Architecture:** three small changes to existing code, as the spec says (§5.1):
- `gate/code-paths.toml` gets a third list, `gate_docs`; `code_paths` reads it; `scope` gets a
  third scope `GateDocs`, and everything that asks `scope::runs` (`gate`, `needs`, `ui`) follows;
  `cargo_cmds::test` takes a package selection, which `gate` derives from the scope;
- `coverage::baseline::measure_with` takes the head's build directory as its `--target-dir`;
- the `concurrency` group of `ci.yml` carries the commit for pushes.

**Tech stack:** Rust 2024 xtask (`toml` + `serde` + `globset` for the lists, `syn` for the guard
scan through `checks::slow::includes`, `cargo_metadata` through `process::cargo_metadata`),
`cargo llvm-cov` 0.9.1 (`CARGO_LLVM_COV_TARGET_DIR`), GitHub Actions `concurrency`, `yaml-rust2`
in the workflow tests, `xtask::markdown` in the `docs/gate.md` tests. No new crate.

**Spec:** `docs/specs/phases/P55-coverage-baseline.md` (approved in #100, 6e573575). Its §5 is the
design, §8 the review focus and §9 the rulings. Read it with this plan.

**Starting point:** `origin/main` at 61791e4a. P52 (slow-* jobs in `ci.yml`, `slow-tests` out of
`gate`) and P53 (pr-watch) are built in parallel and touch `docs/gate.md`, `ci.yml` and xtask's
scope and gate code. Whichever merges second merges `origin/main` and keeps both sides; after such
a merge, `GateDocs` must also report P52's `slow-tests` job as not needed.

**Protected paths changed by this phase** (the PR waits for Jann): `gate/code-paths.toml`,
`.github/workflows/ci.yml`, `docs/gate.md`.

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

Phase ACs (umbrella §3 P55), verbatim:

**CE-08V Coverage without a cold baseline**
- CE-08V.1 `gate/code-paths.toml` lists the gate documents: the umbrella spec and `docs/gate.md`,
  which only the gate's own checks and tests read. A pull request or local branch that is not a
  `phase/` branch, whose changed paths all match the non-code list or the gate documents, at
  least one of them a gate document, and none of the always-code list besides them, runs
  `commit-msg`, `lints`, `ac-trace` and `test` for the gate package (`xtask`) only, and reports
  every other check as not needed with the reason; `docs/gate.md` says for each such check why
  a change to these paths cannot affect it.
- CE-08V.2 When the coverage baseline of the merge base is not cached, `coverage` builds it in the
  build directory the head's measurement used, after the head's coverage has been read, so that
  no dependency the head built is built again; the head's verdict and the stored baseline are the
  same as before.
- CE-08V.3 Runs of `ci` for pushes to `main` start at once and never wait for or cancel each
  other; runs for a pull request still cancel the older run of the same pull request.

Reworded by umbrella version 13 (its tests keep their tag):
- CE-08C.2 On a pull request or a local branch that is not a `phase/` branch and whose changed
  paths all match the non-code list of `gate/code-paths.toml` and none of its always-code list,
  `cargo xtask gate` and the CI jobs run `commit-msg` only and report every other check as not
  needed; one whose changed paths are all non-code or gate documents runs the checks of
  CE-08V.1; every other pull request and branch, every push, and every run whose changed paths
  cannot be read run every check.

## Engineering directives (for every subagent brief)

1. Maintainability first: small modules with one job; a new rule is one new case, not a copy.
2. Use what exists: `toml`/`globset` via `globs::glob_set` for the list, `syn` via
   `checks::slow::includes` for the scan, `process::cargo_metadata` for the target directory and
   the members. No hand-written parser.
3. When fixes keep leaking, change the approach (stop and report instead of patching cases).
4. The gate catches everyday shortcuts and never flags ordinary code; no fortress.

Code conventions: no `unwrap`/`expect` outside tests, no `#[allow]`, public items documented,
tests next to the code, `// AC: <id>` above each test that proves an AC. Commits: Conventional
Commits with `Refs:` and `Phase: P55` footers and the Claude trailer (`CONTRIBUTING.md`).
Subagents never push and never run the full `cargo xtask gate`: they run the targeted
`cargo nextest run -p xtask …`, `cargo clippy -p xtask --all-targets --locked -- -D warnings` and
`cargo fmt --all --check`.

## Rulings made while planning

- Ruling: the head's build directory is found as cargo-llvm-cov finds it (`CARGO_LLVM_COV_TARGET_DIR`
  when set, else `<cargo metadata target_directory>/llvm-cov-target`), and the head's command
  stays exactly as it is — the head's verdict must not change (CE-08V.2), and the probe of Task 0
  shows that directory is the one the head fills — if the rule were wrong, the baseline builds in
  a cold directory as before: slower, never wrong.
- Ruling: `tools` installs the same pinned tools under `GateDocs` as today — one less special case
  in `setup`; the install is cached and takes seconds — a few seconds per gate-document PR.
- Ruling: `gate_docs` matches exactly (letter case included), unlike `always_code` — a path in
  another case is then not a gate document, but stays code through `always_code`, so the doubt
  adds checks — none.
- Ruling: the guard test flags every string literal in a non-xtask member that ends with a
  `gate_docs` path, plus every include macro that resolves to one, not only `read_to_string`
  calls — a superset is simpler and catches `root.join("docs/gate.md")` too; a path assembled
  from parts is left to review (engineering directive 4) — a false alarm costs one renamed
  literal.

## Tasks

### Task 0: Probe — does a baseline in the head's build directory reuse its dependencies?

Done by the controller before Task 6, not by a subagent. In the phase worktree:
`cargo llvm-cov nextest --workspace --locked --no-report --no-tests=pass -E 'none()'` (head), then
a detached work tree of an older `main` commit built with
`CARGO_LLVM_COV_TARGET_DIR=<head>/target/llvm-cov-target` and the same command. Record: the
directory the head filled, the `Compiling` lines and wall time of both builds. Expected: the
baseline compiles only workspace crates (and dependencies whose version differs between the two
`Cargo.lock`s). The numbers go into the ledger and the PR. If the baseline recompiles
dependencies, stop and diagnose (superpowers:systematic-debugging) before Task 6.

### Task 1: the `gate_docs` list

**ACs:** CE-08V.1

**Files:** `gate/code-paths.toml`, `xtask/src/code_paths.rs`, any test that builds a lists file
from a TOML literal (`rg -n "always_code = " xtask`).

- [ ] Tests first (`code_paths.rs`):
  - `// AC: CE-08V.1` `the_gate_documents_are_listed`: the real file's `gate_docs()` is
    `["docs/specs/00-umbrella.md", "docs/gate.md"]`; `is_gate_doc` is true for both, false for
    `docs/status.md`, `docs/specs/phases/P55-coverage-baseline.md`, `CONTRIBUTING.md`,
    `docs/GATE.md`.
  - `// AC: CE-08V.1` `every_gate_document_is_always_code`: each `gate_docs` entry of the real file
    is not non-code (`is_non_code` false), so every other rule still treats it as code.
  - `missing_keys_are_an_error` and the shape message cover a file without `gate_docs`;
    `a_bad_glob_is_named_by_its_list` covers a bad `gate_docs` pattern; `the_lists_are_kept_in_file_order`
    covers `gate_docs()`.
- [ ] `gate/code-paths.toml`: add, after `always_code`, a commented list
  `gate_docs = ["docs/specs/00-umbrella.md", "docs/gate.md"]` (comment: the documents only the
  gate's own checks and tests read; a change that touches only these and non-code paths runs the
  gate's checks only, `docs/gate.md` §1; each entry stays in `always_code`).
- [ ] `code_paths.rs`: `Lists` gets `gate_docs: Vec<String>` (required, `deny_unknown_fields`
  stays); `CodePaths` gets `gate_docs` and `gate_docs_set` (exact case, like `non_code`), and
  `pub fn is_gate_doc(&self, path: &str) -> bool` and `pub fn gate_docs(&self) -> &[String]`.
  Update the module docs and the shape message to name the three lists.
- [ ] Fix every TOML literal in tests that now lacks `gate_docs`.
- [ ] Run `cargo nextest run -p xtask code_paths` and clippy; commit
  `feat(gate): the list of gate documents (P55)`.

### Task 2: the `GateDocs` scope

**ACs:** CE-08V.1, CE-08C.2

**Files:** `xtask/src/scope.rs`, `xtask/src/gate.rs`, `xtask/src/checks/ui.rs`.

- [ ] Tests first (`scope.rs`, each `// AC: CE-08V.1` and the reworded rule also `CE-08C.2`):
  - umbrella only → `GateDocs`; umbrella + `docs/status.md` → `GateDocs`; `docs/gate.md` +
    `docs/specs/phases/P55-coverage-baseline.md` → `GateDocs`;
  - `docs/status.md` only → `DocsOnly` (unchanged);
  - umbrella + an `.rs` file → `every()`; umbrella + `gate/code-paths.toml` → `every()`;
    `docs/gate.md` + `gate/code-paths.toml` → `every()` (spec §8);
  - umbrella on a `phase/` branch → `Every` with the phase-branch note;
  - unreadable changes → `Every` with a note (as today);
  - `runs` under `GateDocs`: true for exactly `Tools`, `CommitMsg`, `Lints`, `AcTrace`, `Test`;
    false for every other `Check` (iterate over `GATE_ORDER` and the PR-only checks);
  - `not_needed_reason(&Scope::GateDocs)` names the gate documents and `docs/gate.md §1`;
    `not_needed_reason(&Scope::DocsOnly)` is today's `NOT_NEEDED_REASON` text;
  - `every_note(&Scope::GateDocs)` is `None`;
  - a local run on a `docs/x` branch with a committed umbrella change → `GateDocs` (`for_run`
    with `None`, through `docs_repo`).
- [ ] `scope.rs`: `Scope::GateDocs` (documented); `decide` gets rule 3 of spec §5.2 after the
  docs-only rule: every path `is_non_code || is_gate_doc`, at least one `is_gate_doc` →
  `GateDocs`. `runs` becomes a `match` on the scope with no wildcard over `Scope`; the checks of
  `GateDocs` live in one `const GATE_DOCS_CHECKS: [Check; 5]`. Replace the public constant use by
  `pub fn not_needed_reason(scope: &Scope) -> &'static str` with `GATE_DOCS_REASON` = "the change
  touches only non-code paths and gate documents, which only the gate's own checks and tests read
  (docs/gate.md §1)" (keep `NOT_NEEDED_REASON` as the docs-only text). Module docs name the three
  scopes.
- [ ] `gate.rs` (`run_scoped`) and `checks/ui.rs` (line ~136) use `scope::not_needed_reason(scope)`.
  Extend the gate test that iterates over scopes (~line 621) with `Scope::GateDocs`, and add a
  `run_scoped` test: under `GateDocs` the selected checks `clippy, test, lints` give
  `clippy` not needed with `GATE_DOCS_REASON`, and `test`, `lints` run.
- [ ] Run `cargo nextest run -p xtask scope gate ui` and clippy; commit
  `feat(gate): a scope for gate-document changes (P55)`.

### Task 3: `test` for the gate package only

**ACs:** CE-08V.1

**Files:** `xtask/src/checks/cargo_cmds.rs`, `xtask/src/gate.rs`, `xtask/src/scope.rs`,
`xtask/src/main.rs`.

- [ ] Tests first (`cargo_cmds.rs`):
  - `// AC: CE-08V.1` `test_for_the_gate_package_runs_xtask_only`: `test(ci, Packages::Gate)` is
    exactly `cargo nextest run -p xtask --locked --profile <ci|default>` then
    `cargo test --doc -p xtask --locked`, for both profiles; no command has `--workspace` or
    `--features`.
  - the existing tests call `test(ci, Packages::Workspace)` and stay as they are.
  - `scope.rs`: `// AC: CE-08V.1` `test_packages(&Scope::GateDocs) == Packages::Gate`, and
    `Workspace` for `DocsOnly` and `Every`.
  - `gate.rs`: under `GateDocs` the `test` verdict carries the note
    "test: the gate package only (gate documents changed)" (test through `run_check`'s
    commands, with the runner injected as the existing `run_scoped` tests do; do not run cargo).
- [ ] `cargo_cmds.rs`: `pub enum Packages { Workspace, Gate }` (documented; `Gate` is the crate
  `slow::members::GATE_PACKAGE` names, or a local `const GATE_PACKAGE: &str = "xtask"` if that
  module is private — make one the source and use it in both places).
  `pub fn test(ci: bool, packages: Packages)`; `commands_for(check, ci, packages)`;
  `pub fn run(check, root, ci, packages, out)`. The `Workspace` form is unchanged.
- [ ] `scope.rs`: `pub fn test_packages(scope: &Scope) -> Packages`.
- [ ] `gate.rs`: `run` decides the scope once and passes it to `run_check`, which hands
  `scope::test_packages(scope)` to `cargo_cmds::run`, and adds the note to the `test` verdict when
  the selection is `Gate`. `main.rs`'s `cargo xtask test` subcommand keeps `Packages::Workspace`.
- [ ] `docs/gate.md` is Task 8; do not touch it here.
- [ ] Run `cargo nextest run -p xtask cargo_cmds gate scope` and clippy; commit
  `feat(gate): test the gate package only for gate documents (P55)`.

### Task 4: `xtask needs` — no GUI packages for `test` under `GateDocs`

**ACs:** CE-08V.1

**Files:** `xtask/src/needs.rs`.

- [ ] Tests first (`needs.rs`, `// AC: CE-08V.1`), with a repository whose branch `docs/x`
  changes `docs/specs/00-umbrella.md` (and a variant with `docs/status.md` too), as a pull
  request event:
  - `needs test` without `--requires-package` → `true` (the test job runs `test`);
  - `needs --requires-package webkit2gtk test` with a lock naming `webkit2gtk` → `false` (it
    builds only xtask);
  - `needs --requires-package webkit2gtk clippy,docs,slow-tests,lints,ac-trace` → `true` (`lints`
    and `ac-trace` read the whole workspace);
  - `needs coverage` → `false`; `needs ui` → `false`;
  - the same `--requires-package webkit2gtk test` on a code change → `true` (unchanged).
- [ ] `needs.rs`: with `requires_package`, a check counts only when it runs and builds the
  workspace: `Test` under `scope::test_packages(scope) == Packages::Gate` builds no crate that
  links the package. Keep it one small function (`builds_the_workspace(scope, check)`), documented
  with the reason; the module docs say so.
- [ ] Run `cargo nextest run -p xtask needs` and clippy; commit
  `feat(gate): no GUI packages for the gate package's tests (P55)`.

### Task 5: guard — no member but xtask reads a gate document

**ACs:** CE-08V.1

**Files:** new `xtask/src/gate_doc_readers.rs` (registered in `lib.rs`),
`xtask/src/checks/slow/mod.rs` (make `includes` reachable: `pub mod includes` or a `pub use` of
`includes_of`), `xtask/tests/gate_doc.rs`.

- [ ] Tests first (unit tests in the new module, on texts, no file system):
  - `include_str!("../../../docs/gate.md")` in `crates/a/src/lib.rs` is a reader of
    `docs/gate.md` (resolved through `includes_of`);
  - `std::fs::read_to_string(root.join("docs/specs/00-umbrella.md"))` is a reader (a string
    literal that ends with a gate-document path, `\` taken as `/`);
  - `"docs/status.md"`, `"gate.md"`, a comment `// docs/gate.md` and a file that does not parse
    are not;
  - integration test in `xtask/tests/gate_doc.rs`, `// AC: CE-08V.1`
    `no_member_but_xtask_reads_a_gate_document`: over the real workspace, the readers outside
    `xtask` are none; the message names file and path when there is one.
- [ ] Module: `pub fn readers_in(path: &str, text: &str, gate_docs: &CodePaths) -> Vec<String>`
  (the gate documents one `.rs` file reads) and
  `pub fn readers(root: &Path, paths: &CodePaths) -> Result<Vec<Reader>>` over the `.rs` files of
  every workspace member except `xtask` (members and their folders from `process::cargo_metadata`,
  files through `files::repo_files` or what `slow::members` uses, `target/` never read). `Reader`
  holds the file and the gate document. The string-literal scan is a `syn::visit::Visit` over
  `LitStr`, in this module.
- [ ] Run `cargo nextest run -p xtask gate_doc` and clippy; commit
  `test(gate): no member but xtask reads a gate document (P55)`.

### Task 6: the warm baseline

**ACs:** CE-08V.2

**Files:** `xtask/src/checks/coverage/mod.rs`, `xtask/src/checks/coverage/baseline.rs`.
Starts after Task 0's probe is recorded.

- [ ] Tests first:
  - `baseline.rs` `// AC: CE-08V.2`: `measure_with(llvm, root, sha, cache_dir, build_dir)` runs
    the work tree's tests with `build_dir` as the target directory (the fake records it; replace
    the `ends_with("target")` assertion);
  - `mod.rs` `// AC: CE-08V.2` `the_baseline_builds_in_the_heads_build_directory_after_the_head_is_read`:
    with the recording `FakeLlvm`, `evaluate` on a pull request whose base is not cached runs the
    head with no target directory, then the baseline with `llvm.build_dir(root)`; the baseline run
    sees the head's export already parsed (the fake deletes or rewrites `head.json` in the
    baseline run, and the verdict still uses the head's numbers);
  - `mod.rs` `// AC: CE-08V.2`: the verdict and the cached baseline file are the same as before
    for the existing cases (the current tests keep passing unchanged apart from the fake's
    target-directory assertion);
  - `CargoLlvm::build_dir` rule as a pure function: `head_build_dir(env, target_directory)` gives
    `CARGO_LLVM_COV_TARGET_DIR` when set and non-empty, else `<target_directory>/llvm-cov-target`.
- [ ] `Llvm` gets `fn build_dir(&self, root: &Path) -> Result<PathBuf>`: the directory
  `cargo llvm-cov` builds the head in (the ruling above). `CargoLlvm` reads it from
  `cargo_metadata(root, …).target_directory` and the environment. `evaluate` asks for it after
  parsing the head and hands it to `measure_with`; `measure_with` no longer uses
  `work.join("target")`. Update the module docs of `baseline.rs` and `mod.rs` (`WORK_DIR` no longer
  has `target`) and `ci.yml`'s comment above `coverage` stays true.
- [ ] Run `cargo nextest run -p xtask coverage` and clippy; commit
  `perf(gate): build a missing baseline in the head's build directory (P55)`.

### Task 7: `main` runs side by side

**ACs:** CE-08V.3

**Files:** `.github/workflows/ci.yml`, `xtask/tests/workflows.rs`.

- [ ] Test first: `triggers_and_concurrency_follow_the_spec` asserts for `ci.yml` the group
  `${{ github.workflow }}-${{ github.event.pull_request.number || github.sha }}` with
  `cancel-in-progress: ${{ github.event_name == 'pull_request' }}`, tagged `// AC: CE-08V.3`;
  `pr.yml` keeps its group (`|| github.ref`), asserted separately.
- [ ] `ci.yml`: the new group, with a comment: a push has its own group per commit, so runs of
  `main` start at once and never cancel each other; a pull request keeps one group per number and
  cancels its older run.
- [ ] Run `cargo nextest run -p xtask --test workflows`; commit
  `ci: runs of main side by side (P55)`.

### Task 8: `docs/gate.md`

**ACs:** CE-08V.1, CE-08V.2, CE-08V.3, CE-08C.4

**Files:** `docs/gate.md`, `xtask/tests/gate_doc.rs`.

- [ ] Tests first (`gate_doc.rs`, `// AC: CE-08V.1`):
  - `gate_md_lists_the_gate_documents_of_gate_toml`: the list items of the new subsection
    "Pull requests that change only gate documents" equal `CodePaths::gate_docs()`;
  - `gate_md_explains_every_check_a_gate_document_change_skips`: its one table has a row for
    every check of `GATE_ORDER` with `!scope::runs(&Scope::GateDocs, check)`, and no empty cell;
  - the existing two tests of "Pull requests that change no code" keep passing.
- [ ] `docs/gate.md` §1:
  - in "Pull requests that change no code": the order of the rules gains the gate-document rule
    (CE-08C.2 as reworded), pointing to the new subsection;
  - new subsection "Pull requests that change only gate documents" (level 3, after the first):
    the `gate_docs` list exactly as in the file; which checks run (`commit-msg`, `lints`,
    `ac-trace`, `test` with `-p xtask`, and `tools`); the job layout (`test` installs no GUI
    packages, `gate` still does, because `lints` and `ac-trace` read the whole workspace;
    `coverage` and `ui` report not needed); a table: one row per skipped check (`fmt`, `clippy`,
    `docs`, `deny`, `engine-free`, `coverage`, `ui`, `slow-tests`), what it reads, and why the
    umbrella and `docs/gate.md` cannot change its verdict (spec §4.2: only xtask reads them; the
    guard test `no_member_but_xtask_reads_a_gate_document` keeps that true); and why `clippy` is
    safe although `xtask/src/umbrella.rs` includes the umbrella (in tests, as a string; a text
    change cannot break compilation or a lint, and `test -p xtask` runs those tests);
  - the `test` command list gains the gate-package form;
  - the coverage baseline paragraph: a missing baseline is built in the head's build directory
    after the head's result is read, so only workspace crates are compiled again;
  - the concurrency of `ci`: pushes to `main` have one group per commit; a pull request cancels
    its older run.
- [ ] Run `cargo nextest run -p xtask --test gate_doc` and `cargo xtask lints`; commit
  `docs(gate): gate-document scope, warm baseline, main concurrency (P55)`.

### Task 9: verify

Controller: `cargo fmt --all --check`, `cargo clippy -p xtask --all-targets --locked -- -D warnings`,
`cargo nextest run -p xtask`, `cargo xtask lints`, `cargo xtask ac-trace --phase P55` (every
CE-08V AC has a tagged test). The full gate runs in CI (memory: gate remote only) and once on
Windows before the phase is claimed done.

## Evidence for the PR (after the build PR is open)

- Task 0's probe numbers (local) and the build PR's `coverage` log if its base is not cached.
- The next spec PR's run under `GateDocs`: time per job.
- Two merges to `main` close together whose runs overlap (CE-08V.3).
