# P56 · Fifteen-minute gate — implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development
> (`CLAUDE.md` makes it the execution method) to implement this plan task by task. Steps use
> checkbox (`- [ ]`) syntax for tracking.

**Goal:** every check of a pull request, Windows and macOS included, finishes within 15 minutes of
the start of its run when `main`'s caches are there: only `main` and the `platforms` schedule save
build caches and a clean-up keeps one entry per job and OS; CI builds carry line tables only; each
OS builds one nextest archive and runs tests and slow tests from it in parallel shards beside its
checks and `ui` jobs; `coverage` falls back to the nearest cached ancestor baseline.

**Architecture:** P52's slow-test job code (`xtask/src/checks/slow/jobs/`) is generalised into
`xtask/src/shards/` (archive and list commands, a matrix over named suites, the shard run, a plan
file, the tests verdict); the Linux slow chain and the new per-OS jobs both use it. The per-OS jobs
live in ONE reusable workflow, `.github/workflows/os-checks.yml` (`on: workflow_call`), that
`platforms.yml` calls once per selected OS (a matrix caller, as P54's `platform` job) and P49's
`release.yml` calls for its four OSes. xtask gains `platforms build|shard|verdict`,
`prune-caches`, and the coverage baseline search.

**Tech stack:** GitHub Actions (`workflow_call`, `Swatinem/rust-cache` `save-if`/`shared-key`,
`actions/cache/{restore,save}`, `actions/{upload,download}-artifact`), `gh cache list/delete`
(gh 2.102: `--ref`, `--key`, `--sort created_at`), cargo-nextest 0.9.150 (`archive`, `list
--archive-file`, `run --archive-file --partition slice:k/n`), Rust 2024 xtask (`serde_json`,
`quick-xml` through `ac_trace::junit`, `thiserror`), `git merge-base --is-ancestor`, `git rev-list
--count`. No new crate.

**Spec:** `docs/specs/phases/P56-fifteen-minute-gate.md` (approved in #114, merged 9cc83d89).

**Starting point:** `origin/main` at `9cc83d89`. P49's gate PR #88 (`gate/release-pipeline`,
waiting for Jann) changes the same files; see the ruling "Merging with #88".

## Global Constraints

Umbrella §2, verbatim:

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

Phase ACs, verbatim (umbrella §3 P56):

**CE-08T Fifteen-minute gate**
- CE-08T.1 Only runs on `main` and the `platforms` schedule save build caches, one per job and OS,
  and a run that saves one deletes the cache of the same job and OS it replaces; pull request runs
  restore those caches and save none. CI builds set `line-tables-only` debug information through the
  workflows; the `Cargo.toml` profiles are unchanged.
- CE-08T.2 For each OS, `platforms` builds the tests once into a nextest archive and runs, in
  parallel jobs, the tests and the slow tests from it in shards (each heavy test alone), `clippy`
  with `lints` and `ac-trace`, and `ui`; one job per OS gathers the verdicts, fails when a job
  failed or an expected test is missing or ran twice, and writes `platforms result / <os>`.
- CE-08T.3 When the coverage baseline of the merge base is not cached, `coverage` uses the newest
  cached baseline of a `main` commit that is an ancestor of the merge base, says which in its
  verdict, and measures the baseline only when no such baseline is cached.
- CE-08T.4 On a pull request that touches code, with the caches of `main`'s latest runs, every
  check of `ci` and `platforms` finishes within 15 minutes of the start of its run, time spent
  waiting for a runner excluded; `docs/gate.md` §1 states the budget, the cold times measured on
  the build PR, and the warm times measured on the first pull request that touches code after the
  build PR's merge and the next `platforms` schedule, added by a docs pull request.

## Build rules (every task, every subagent)

- `CLAUDE.md` engineering directives 1–4 and code conventions apply: small files with one job,
  public items documented, no `unwrap`/`expect` outside tests, errors through `crate::Error`, no
  `#[allow]`. Directive 1 here: the per-OS chain reuses P52's code through `xtask/src/shards/`;
  there is no second copy of the matrix, shard or verdict logic.
- TDD: the failing test first, then the code. Every test that proves an AC carries `// AC: <id>`
  on the line above `#[test]`. P52's existing tests keep their `CE-08S.*` tags.
- No shell in xtask: `gh`, `git`, `cargo` and `cargo-nextest` through `std::process::Command`
  (`crate::process`, `crate::git::Git`, `github::gh_cli`). Paths through `std::path`.
- Workflow run steps take values only through `env:` (test `no_expressions_in_run_steps`); every
  run step of `os-checks.yml` has `shell: bash`. Actions stay pinned by SHA (the existing pins).
- `xtask/tests/workflows.rs` pins every workflow; a workflow change and its test change land in
  the same commit.
- Checks per task: `cargo nextest run -p xtask`, `cargo clippy -p xtask --all-targets --locked --
  -D warnings`, `cargo fmt --check`, and `RUSTDOCFLAGS="-D warnings" cargo doc -p xtask --no-deps`
  for tasks that add public items. Do not run the full `cargo xtask gate` locally; CI runs it.
- Subagents commit on the branch and never push.
- Commits: Conventional Commits with footers `Refs: CE-08T.<n>[, …]` and `Phase: P56` and the
  trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>` (`CONTRIBUTING.md` §2). Scopes:
  `xtask` for xtask code, `gate` for workflows and actions (type `ci`, i.e. `ci(gate): …`), `docs`
  for documents.

## Review Focus (spec §8)

1. A pull request or manual run that saves a cache: every rust-cache, `actions/cache/save` and
   UI/package save goes through the one condition `SAVES` (Task 1
   `every_save_waits_for_main_or_the_schedule`); a tag push (release) saves nothing.
2. The clean-up deleting an entry another job restores: `prune-caches` runs only as the last job
   of a `main` push or schedule run and deletes only entries of `refs/heads/main` that are not the
   newest of their family (Task 2 `only_the_older_entries_of_a_family_go`); a restore that loses
   the race is a cache miss, never a failure.
3. A shard plan that leaves a test out or runs it twice: the verdict compares every suite's listed
   tests with every shard's JUnit, keyed by suite (Task 4 `a_test_in_two_suites_is_two_tests`,
   `a_slice_partition_covers_every_test_once`); doc tests run in `build`, not in a shard.
4. A verdict that passes when a shard job was cancelled, skipped or never started (Task 5
   `a_cancelled_job_is_red_and_writes_no_status`, `a_skipped_shard_is_red_unless_nothing_was_listed`).
5. A restored baseline from another branch, or a file without its commit (Task 3
   `a_non_ancestor_is_refused_and_measured`, `a_file_without_its_commit_is_ignored`).
6. Windows paths in the archive and Playwright's folder per OS: shards check out at the same path
   as the build on every runner of an OS, so no `--workspace-remap` (Task 6 pins it); the browsers
   folder comes from the OS entry.
7. The release (P49) calling `os-checks.yml`: no save, no status, no concurrency of its own, no
   `statuses: write` requested by any called job (Task 6 `the_release_can_call_os_checks`).

## Rulings made while planning

- Ruling: the per-OS jobs are ONE reusable workflow `.github/workflows/os-checks.yml`, called by
  `platforms.yml`'s matrix job `platform` (name `${{ matrix.name }}`) once per selected OS —
  Jann's constraint for P49's reuse, and each call is an independent set of jobs, so Windows never
  waits for macOS — GitHub names the jobs of a called workflow `<caller job name> / <called job
  name>`, so the exact check `platforms / windows` cannot survive: the checks become
  `platforms / windows / build`, `… / shard (<entry>)`, `… / checks`, `… / ui` and
  `… / verdict`. `windows` and `macos` stay the first name segment, and the commit statuses
  `platforms result / <os>` stay exactly as P54 left them; those are what the watch and
  `CLAUDE.md` rely on. `CLAUDE.md`'s OS-check rule is reworded to `platforms / <os> / …` (Task 7).
  Spec §5.3/§6 named the jobs `<os>-build` etc.; this supersedes it. The first push of the build PR
  confirms the names live (Task 8). Cost if wrong: only names in docs and tests change.
- Ruling: `os-checks.yml` declares no workflow-level `permissions` and no permissions on `build`
  and `verdict` (they inherit the caller's token); `shard`, `checks` and `ui` downgrade to
  `contents: read` — a called job may not request more than its caller grants, so a
  `statuses: write` inside would make P49's `contents: read` release invalid — platforms' caller
  grants `statuses: write`, the release grants `contents: read`; the status steps run only when
  the input `status` is true. Test `no_pull_request_target_and_least_privilege` is adapted for a
  called workflow. Cost: none beyond the adapted test.
- Ruling: concurrency stays in the callers — P49 asked that a pull request push or label never
  cancels a release dry run — `platform` keeps P54's group `platforms-<pr|run_id>-<os>` with
  `cancel-in-progress` on pull requests; `os-checks.yml` has no `concurrency` key (test). A newer
  leg cancels the older leg's whole set of jobs.
- Ruling: inputs of `os-checks.yml` are `platform` (string, required: ONE OS entry as JSON, the
  shape of one element of `xtask platforms` / `xtask platforms --all`), `every` (boolean, default
  false) and `status` (boolean, default false); no outputs — P49 needs only job success, which
  fails when the verdict fails or is cancelled — platforms passes `every: false` and `status: <pull
  request from this repository>`; the release passes `every: true`, `status: false`.
- Ruling: Linux needs (P49's `linux` entry) are derived inside from `runner.os == 'Linux'`:
  `browser-deps` for `ui`, `gui-packages` for `build`/`checks`, and an `apt-get install` of
  `gate/linux-packages.txt` in `shard` (the test binaries load the GUI libraries) — no name
  coupling to `linux` — a Linux release run installs uncached packages per shard (release-only).
- Ruling: `Platform` gains `shards: usize` (the shard matrix's `max-parallel`) and
  `gate_checks: &'static str` (the checks of the `checks` job). Windows 4, macOS 3 (spec), Intel 2;
  P49's `linux` 4. Every heavy slow test keeps a shard of its own (CE-08T.2); `max-parallel`, not
  the entry count, is what keeps macOS inside its 5 runners — tuned from measured times (Task 8).
- Ruling: one tests archive per OS (`cargo nextest archive --workspace`, or `-p xtask` under the
  gate-documents scope) holds the tests and the slow tests; a second, filtered archive
  `engine.tar.zst` (`--workspace --features theos-editor/engine -E 'package(theos-editor)'`) keeps
  the engine-feature run that `test` does today — `theos-editor` has `cfg(feature = "engine")`
  code and tests — one extra build of `theos-editor` per OS.
- Ruling: suites `tests` (profile `ci`, `SLICES` slices), `engine` (profile `ci`, one entry) and
  `slow` (profile `slow`, one entry per heavy test, `SLICES` slices of the rest); `SLICES` stays 2.
  Expected tests and reports are keyed by (suite, test), so the engine run of a `theos-editor`
  test is not "ran twice".
- Ruling: the build job copies its own xtask binary into the artifact
  (`target/platform/xtask[.exe]`); shards run it after `chmod +x target/platform/xtask*` (artifacts
  lose the mode bit) — the cached-xtask action has a Linux-only path and a miss would build xtask
  in every shard — the verdict job runs on `ubuntu-latest` with the cached xtask (pure data work;
  frees a macOS runner).
- Ruling: doc tests run in `build`, right after the tests archive, with the scope rule of `test`
  (`cargo_cmds::doc_tests(packages)`, extracted from `test`; `platforms::doc_tests::commands`) —
  spec §5.3 — the same selection and no features, so cargo reuses the archive's build and only
  rustdoc compiles (probe: 0 `Compiling` lines after the archive); their outcome goes into the
  plan (`doc_tests`), not the build job's result, so a red doc test does not stop the shards, and
  the verdict folds it into `test` — every leg runs `build`, so every leg runs them (CE-08R.6). The
  first design ran them in `checks` on every leg; the live cold run measured that as a second
  full `test`-profile build (10m 49s Windows, 7m 08s macOS) for about 4 s of doc tests (R4-I1).
- Ruling: status rule of the verdict: `platforms verdict` writes `status=success|failure|none`;
  `none` when a job of the leg ended `cancelled` while the verdict step itself ran (a newer leg
  replaced it; that leg writes its own status); the status step writes `error` when the output is
  empty (the verdict step did not run: the run was cancelled, or xtask crashed). `pending` is the
  first step of `build`. Cost if GitHub reports a timed-out job as `cancelled`: no status for it,
  the red `… / verdict` still shows.
- Ruling: the clean-up is a last job `caches` in `ci.yml` (push to `main`) and `platforms.yml`
  (schedule), running `cargo xtask prune-caches` — rust-cache saves in its post step, so no step of
  the setup action runs after the save — it keeps the newest entry of each family on
  `refs/heads/main` (`xtask::caches::FAMILIES`) and deletes the rest. Families: `v0-rust-<key>-`
  for every build cache key, `xtask-bin-Linux-`, `ui-<os>-`, `linux-packages-Linux-`; not
  `coverage-` (Task 3 keeps a bounded file set) and not `slow-pass-` (content-addressed markers
  that older bases still need). On pull requests `caches` shows as skipped. Cost: a skipped entry
  on every pull request.
- Ruling: the save condition lives inside the actions (`SAVES` =
  `(github.event_name == 'push' && github.ref == 'refs/heads/main') || github.event_name ==
  'schedule'`), ANDed with the action's `save-cache` input, which stays for jobs that only restore
  (`ui`'s setup, `approval`, the xtask action's fallback) — no job can pass a condition that saves
  on a pull request — `cache-key` becomes required.
- CE-08T.1 and CE-08T.4 are quoted as reworded by umbrella version 16 (erratum PR #115, decided by
  Jann on 2 Dec 2026): pull request runs restore the caches and save none; the build PR records
  cold times, and a docs PR after the next `platforms` schedule adds the warm ones.
- Ruling: `CARGO_PROFILE_DEV_DEBUG` / `CARGO_PROFILE_TEST_DEBUG` go at the top of `ci.yml`,
  `platforms.yml`, `pr.yml` and `approval.yml` — rust-cache hashes `CARGO_*` variables into its
  key, and `pr`/`approval` restore `gate`'s cache when they build xtask — and `os-checks.yml`
  inherits nothing from its caller's `env`, so it sets them too.
- Ruling: the coverage baseline file becomes `{"commit": "<sha>", "crates": {…}}`; a file whose
  `commit` is missing or differs from its name's sha is ignored. The cache key becomes
  `coverage-<tools hash>-<sha>` with restore prefix `coverage-<tools hash>-`, so a prefix restore
  never crosses toolchains; only a push to `main` saves it. Each `main` save holds the restored
  files plus its own, pruned to the 30 nearest ancestors of `HEAD` (`KEEP = 30`).
- Ruling: the nearest ancestor is found by `is_ancestor(commit, merge_base)` per cached file, then
  the smallest `rev-list --count <commit>..<merge_base>` (ties: smaller sha) — the spec's tool —
  at most 30 files, two git calls each.
- Ruling: rust-lld on Windows is probed in Task 8 (`CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER=
  rust-lld.exe` on Windows legs) and kept only if `build`'s build step is ≥ 10 % faster; the Dev
  Drive is not probed in P56 (a third-party action in every Windows job plus moved cache paths) —
  listed for a later phase. Cost: up to 10–25 % of Windows build time left.
- Ruling: `slow-plan` stays before `slow-build` on Linux (0.8 min; it saves the build on a
  pass-cache hit and on not-needed); chain estimate 0.8 + ~3 + 8.5 + 0.8 min.
- Ruling: `--every` (P49) — if #88 is not on `main` when Task 0 starts, Task 0 ports exactly its
  xtask `--every` pieces with #88's names and signatures, so the later merge meets identical hunks.
- Ruling (merging with #88): shared files are `platforms.yml`, `xtask/src/platforms.rs`,
  `main.rs`, `scope.rs`, `gate.rs`, `checks/slow/mod.rs`, `needs.rs`, `xtask/tests/workflows.rs`
  and `docs/gate.md` (Tasks 0, 5, 6, 7). If #88 merges first, P56 merges `origin/main` before the
  final review and: keeps #88's `linux` entry, `--all`, `--every`, `release plan`; gives `linux`
  `shards: 4, gate_checks: ""`; replaces `platform`'s body (#88's composite `os-checks` action) by
  the call of `os-checks.yml`; turns `release.yml`'s `test` job into a matrix caller of
  `os-checks.yml` (`platform: ${{ toJSON(matrix) }}`, `every: true`, `status: false`,
  `permissions: contents: read`, its name `test ${{ matrix.name }}` unchanged) and deletes
  `.github/actions/os-checks` with its tests; keeps #88's release tests. If P56 merges first, #88's
  session does the same from its side (noted in `docs/status.md`).

## Interfaces

- `os-checks.yml` (`workflow_call`): inputs `platform` (JSON object: `name`, `runner`, `checks`,
  `ui`, `browsers-path`, `shards`, `gate-checks`), `every`, `status`. Jobs `build`,
  `shard` (matrix), `checks` (`gate --only`, when `gate-checks` is not empty; the doc tests run
  in `build`), `ui` (when `ui`), `verdict`
  (`ubuntu-latest`, `if: always()`). P49's `release.yml` calls it for its four OSes —
  `windows`, `macos`, `macos-intel`, `linux` — from `xtask platforms --all`, with `every: true` and
  `status: false`; it gets no outputs, only the caller job's success.
- Artifacts per call: `<os>-build` (`target/platform/` without `engine.tar.zst`: `tests.tar.zst`,
  `expected.json`, `xtask[.exe]`), `<os>-plan` (`expected.json` alone, for the verdict),
  `<os>-engine` (`engine.tar.zst`, only the engine's shard downloads it; none when only the gate
  package is built), `<os>-junit-<entry id>`; one-day retention, compression 0 for the archives.
- Switching `release.yml` to `os-checks.yml` (P49's notes, 2 Dec 2026; whoever lands second does
  it): the caller's matrix of `uses:` jobs keeps `fail-fast: false`, and `build: needs: test` stays,
  so a red or cancelled OS blocks the release; the release's `linux` leg restores a cache `main`
  saves (today ci's `test` key; if `os-checks.yml` derives the key from the entry, `linux` maps to
  a key `main` saves, or the Linux build is cold); update `xtask/tests/workflows.rs`
  (`release_tests_every_os_before_it_builds`, the `RELEASE_*` exception lists, `ALL_WORKFLOWS`,
  `step_kind`/`LOCAL_ACTIONS` knowing `./.github/actions/os-checks`, the platforms-job tests that
  follow steps into that action) and the docs naming the action (`docs/gate.md` "Release
  workflows", `docs/release.md` §2 and §4, an erratum line for P49 spec §5.5); `ac-trace` on a
  tag reads `GITHUB_REF`, which a called workflow inherits from its caller.
- xtask: `platforms` (select, unchanged output `matrix=`), `platforms build [--every]`,
  `platforms shard`, `platforms verdict`, `prune-caches`.

## File structure

| File | Job |
|---|---|
| `xtask/src/shards/mod.rs` (new) | module doc; `Suite` names `TESTS`, `ENGINE`, `SLOW` |
| `xtask/src/shards/commands.rs` (new) | archive and list `CargoCommand`s, the shard `Program` (from `slow/jobs/build.rs`, `shard.rs`) |
| `xtask/src/shards/matrix.rs` (moved from `slow/jobs/matrix.rs`) | `TestId`, `Entry`, `SuiteRun`, `listed()`, `matrix()` |
| `xtask/src/shards/plan.rs` (new) | `Plan` (`expected.json`): suites, entries, not-needed reasons, the doc tests' outcome |
| `xtask/src/shards/verdict.rs` (new) | `JobResult` (moved), `tests_findings()`, `table()`, report reading (from `slow/jobs/inputs.rs`) |
| `xtask/src/checks/slow/jobs/*` | slow chain on top of `shards` |
| `xtask/src/platforms.rs` → `xtask/src/platforms/mod.rs` | table and select (as today) |
| `xtask/src/platforms/{build,shard,verdict}.rs` (new) | the three CI commands |
| `xtask/src/platforms/doc_tests.rs` (new) | the doc tests `build` runs, by scope |
| `xtask/src/caches.rs` (new) | `FAMILIES`, `stale()`, `run()` |
| `xtask/src/github/{mod,gh_cli,fake}.rs` | trait `ActionsCaches` |
| `xtask/src/checks/coverage/{baseline,mod}.rs` | file format, `find`, prune, verdict note |
| `xtask/src/git.rs` | `is_ancestor`, `count` |
| `xtask/src/checks/cargo_cmds.rs` | `doc_tests(packages)` |
| `.github/actions/{setup,ui,xtask}/action.yml` | `SAVES`, required `cache-key` |
| `.github/workflows/{ci,platforms,pr,approval}.yml`, `os-checks.yml` (new) | jobs |
| `xtask/tests/workflows.rs`, `xtask/tests/gate_doc.rs`, `xtask/tests/slow.rs` | pins |
| `docs/gate.md` §1, `CLAUDE.md`, workflow header comments | docs |

---

### Task 0: `--every` (only when #88 is not on `main`)

**ACs:** none new (P49's; keeps P56 mergeable with #88).

- [ ] `git log origin/main --oneline -- xtask/src/scope.rs | head` — if `for_run(root, ci, every)`
  exists on `main`, skip this task.
- [ ] Otherwise copy from `git show origin/gate/release-pipeline:<path>` (PowerShell: Git Bash
  mangles the colon) exactly these items with #88's names, doc comments and tests:
  `scope::EVERY_NOTE`, `scope::for_run(root, ci, every: bool)`; `slow::narrowed_by_event(ci,
  every) -> Option<&PullRequestEvent>` and `slow::run(root, ci, every, out)`; `gate`'s
  `Selection.every` and its threading into `run_check`; `cargo xtask gate --every` in `main.rs`;
  the `for_run(…, false)` call sites in `needs.rs`, `checks/ui.rs`, `platforms.rs`. Not #88's
  `ac_trace` tag handling, `linux` entry or `--all`.
- [ ] Checks; commit `feat(xtask): run every check on request (P56)` with `Refs: CE-08T.2`.

### Task 1: Cache saves and line tables

**ACs:** CE-08T.1.

**Files:** `.github/actions/setup/action.yml`, `.github/actions/ui/action.yml`,
`.github/actions/xtask/action.yml`, `.github/workflows/{ci,platforms,pr,approval}.yml`,
`xtask/tests/workflows.rs`.

- [ ] Failing tests in `workflows.rs` (each `// AC: CE-08T.1`):
  - `const SAVES: &str = "(github.event_name == 'push' && github.ref == 'refs/heads/main') ||
    github.event_name == 'schedule'";`
  - `every_save_waits_for_main_or_the_schedule`: rust-cache `save-if` is
    `${{ inputs.save-cache == 'true' && (SAVES) }}`; the xtask save `if` is
    `inputs.save-xtask == 'true' && (SAVES)`; the Linux-packages save and the ui action's save
    `if`s contain `(SAVES)`; no workflow passes an expression to `save-cache` or `save-xtask`
    (only the literals `'false'`/`true`).
  - `every_setup_names_its_cache_key`: `cache-key` is `required: true` without a default; every
    `uses: ./.github/actions/setup` passes one; the keys are `gate`, `test`, `coverage`, `slow` in
    `ci.yml` and `${{ fromJSON(inputs.platform).name }}-build` / `-checks` in `os-checks.yml`
    (that file arrives in Task 6; the test reads it when it exists).
  - `ci_builds_carry_line_tables`: `env` of `ci.yml`, `platforms.yml`, `pr.yml`, `approval.yml`
    (and `os-checks.yml`) is exactly `{CARGO_PROFILE_DEV_DEBUG: line-tables-only,
    CARGO_PROFILE_TEST_DEBUG: line-tables-only}`.
  - `cargo_profiles_set_no_debug`: parse the root `Cargo.toml` with `toml`; no table under
    `profile` (nested included) has a `debug` key, and `[profile.dev.package."*"]` and
    `[profile.dev.package.theos-maps]` are as today (`opt-level` 1 and 2).
  - Replace `no_pull_request_job_saves_a_build_cache` and `setup_inputs_of_every_job` expectations
    accordingly.
- [ ] Run; implement; run. `ci.yml` jobs drop their `save-cache:` expressions; `gate` passes
  `save-xtask: true`; the xtask action's fallback passes `cache-key: gate`, `save-cache: 'false'`.
- [ ] Commit `ci(gate): save build caches only from main and the schedule (P56)`.

### Task 2: Pruning replaced caches

**ACs:** CE-08T.1.

**Interfaces — Produces:**

```rust
// github/mod.rs
pub struct CacheEntry { pub id: u64, pub key: String, pub created_at: String }
pub trait ActionsCaches {
    /// Entries of `git_ref` whose key starts with `prefix`, newest first.
    fn list_caches(&self, git_ref: &str, prefix: &str) -> Result<Vec<CacheEntry>>;
    fn delete_cache(&self, id: u64) -> Result<()>;
}
// caches.rs
pub const MAIN_REF: &str = "refs/heads/main";
pub const FAMILIES: [&str; N] = ["v0-rust-gate-", "v0-rust-test-", "v0-rust-coverage-",
    "v0-rust-slow-", "v0-rust-windows-build-", "v0-rust-windows-checks-", "v0-rust-macos-build-",
    "v0-rust-macos-checks-", "v0-rust-macos-intel-build-", "v0-rust-macos-intel-checks-",
    "xtask-bin-Linux-", "ui-Linux-", "ui-Windows-", "ui-macOS-", "linux-packages-Linux-"];
#[must_use] pub fn stale<'a>(family: &str, entries: &'a [CacheEntry]) -> Vec<&'a CacheEntry>;
pub fn run(caches: &dyn ActionsCaches, out: &mut dyn Write) -> Result<bool>;
```

`GhCli`: `gh cache list --ref <ref> --key <prefix> --sort created_at --order desc --limit 100
--json id,key,createdAt` and `gh cache delete <id>`. `run` prints `kept <key>` / `deleted <key>`
per entry and returns `false` when a delete failed (the others still run).

- [ ] Failing tests (`// AC: CE-08T.1`): `only_the_older_entries_of_a_family_go` (three entries,
  newest kept by `created_at`, not by list order); `an_entry_of_another_family_is_untouched`
  (`v0-rust-macos-build-` vs `v0-rust-macos-intel-build-…`); `no_family_is_a_prefix_of_another`;
  `run_lists_main_only` (fake records `MAIN_REF` for every list call);
  `a_failed_delete_fails_the_run_but_not_the_rest`; gh argument tests in `gh_cli.rs`
  (`cache_list_arguments`).
- [ ] Failing workflow test `the_caches_job_prunes_after_the_savers` (`// AC: CE-08T.1`):
  `ci.yml` job `caches`: `needs: [gate, test, coverage, ui, slow-build]`, `if: always() &&
  github.event_name == 'push' && github.ref == 'refs/heads/main'`, `permissions: {actions: write,
  contents: read}`, steps checkout, xtask action, `target/xtask-bin/debug/xtask --root .
  prune-caches` with `GH_TOKEN: ${{ github.token }}`; `platforms.yml` job `caches`: `needs:
  platform`, `if: always() && github.event_name == 'schedule'`, the same steps. A test that every
  `cache-key` value of the workflows (with `<os>` expanded over `PLATFORMS`) has its family.
  Adapt `token_reaches_only_the_steps_that_call_github` and `every_job_has_a_timeout` (15).
- [ ] Implement (`Command::PruneCaches`); run; commit `feat(xtask): prune replaced caches on main
  (P56)` and the workflow part `ci(gate): …` (one commit each is fine).

### Task 3: Coverage baseline of the nearest cached ancestor

**ACs:** CE-08T.3.

**Interfaces — Produces:**

```rust
// git.rs
pub fn is_ancestor(&self, ancestor: &str, descendant: &str) -> Result<bool>; // exit 0 / 1, else error
pub fn count(&self, range: &str) -> Result<u64>; // rev-list --count
// coverage/baseline.rs
pub(crate) const KEEP: usize = 30;
pub(crate) enum Source { Exact, Ancestor, Measured }
pub(crate) struct Baseline { pub commit: String, pub coverage: Coverage, pub source: Source }
pub(crate) fn find(llvm: &dyn Llvm, root: &Path, merge_base: &str, cache_dir: &Path)
    -> Result<Option<Baseline>>;
pub(crate) fn measure_with(…same…) -> Result<Option<Baseline>>; // find, else measure (P55 path)
pub(crate) fn store(…) -> Result<()>; // writes the head entry, then prunes to KEEP ancestors of HEAD
pub(crate) fn note(baseline: &Baseline, merge_base: &str) -> String;
```

File: `{"commit": "<40 hex>", "crates": {…}}`, name unchanged. Notes (sha cut to 12):
- Exact: `baseline: the merge base <mb>, from the cache`
- Ancestor: `baseline: <c>, the nearest cached ancestor of the merge base <mb>, which is not cached`
- Measured: `baseline: the merge base <mb>, measured: no cached baseline of it or of an ancestor`

`evaluate` pushes the note into the verdict's notes.

- [ ] Failing tests in `baseline.rs` with the existing git test repository and `FakeLlvm` (each
  `// AC: CE-08T.3`): `an_exact_baseline_is_used`, `an_ancestor_s_baseline_is_used_and_named`
  (two cached ancestors: the nearer wins; `llvm.runs == 0`; note text),
  `a_non_ancestor_is_refused_and_measured` (a file of a commit on another branch),
  `a_file_without_its_commit_is_ignored` (old plain-map format and a `commit` that differs from
  the name), `another_toolchain_s_file_is_not_a_candidate`, `store_keeps_the_nearest_ancestors`
  (31 commits → 30 files). Tests in `git.rs` for `is_ancestor` (true, false, unknown sha is an
  error) and `count`.
- [ ] Workflow test `coverage_restores_by_prefix_and_only_main_saves` replacing
  `coverage_restores_and_saves_the_baseline_cache` (`// AC: CE-08T.3`): `actions/cache/restore`
  with `path: target/xtask/coverage/cache`, `key: coverage-${{ hashFiles('rust-toolchain.toml',
  'gate/tools.toml') }}-${{ github.event.pull_request.base.sha || github.sha }}`, `restore-keys:
  coverage-${{ hashFiles('rust-toolchain.toml', 'gate/tools.toml') }}-`; after the gate step an
  `actions/cache/save` with the same path and key and `if: github.event_name == 'push' &&
  github.ref == 'refs/heads/main'`.
- [ ] Implement; run; commit `feat(xtask): coverage uses the nearest cached ancestor baseline
  (P56)` and `ci(gate): …`.

### Task 4: `xtask/src/shards/` from P52's slow jobs

**ACs:** CE-08T.2 (new tests); P52's tests keep `CE-08S.*`.

**Interfaces — Produces:**

```rust
// shards/mod.rs
pub const TESTS: &str = "tests"; pub const ENGINE: &str = "engine"; pub const SLOW: &str = "slow";
pub const SLICES: usize = 2;
// shards/matrix.rs
pub struct Entry { pub id: String, pub name: String, pub suite: String, pub archive: String,
    pub profile: String, pub filter: String, pub partition: String }
pub struct SuiteRun<'a> { pub suite: &'a str, pub archive: &'a str, pub profile: &'a str,
    pub all: &'a [TestId], pub heavy: &'a [TestId], pub slices: usize }
#[must_use] pub fn matrix(runs: &[SuiteRun<'_>]) -> Vec<Entry>;
// shards/commands.rs
pub fn archive(selection: &[&str], file: &str) -> CargoCommand; // selection: "-p", "x"… or "--workspace", …
pub fn list(archive: &str, profile: &str, heavy: bool) -> CargoCommand;
pub fn shard(entry_env: &ShardEnv) -> Program;
pub struct ShardEnv { pub archive: String, pub profile: String, pub filter: String, pub partition: String }
pub fn shard_env(var: impl Fn(&str) -> Option<String>) -> Result<ShardEnv>; // SHARD_ARCHIVE, SHARD_PROFILE required
// shards/plan.rs
pub struct Plan { pub suites: BTreeMap<String, Vec<TestId>>, pub entries: Vec<Entry>,
    pub not_needed: BTreeMap<String, String> } // check name -> reason
pub fn write(path: &Path, plan: &Plan) -> Result<()>; pub fn read(path: &Path) -> Result<Plan>;
// shards/verdict.rs
pub enum JobResult { … as today … }
pub fn read_reports(dir: &Path, prefix: &str) -> (Vec<(String, Vec<Case>)>, Vec<String>);
pub fn tests_findings(plan: &Plan, suites: &[&str], reports: &[(String, Vec<Case>)]) -> Vec<Finding>;
pub fn table(plan: &Plan, suites: &[&str], reports: &[(String, Vec<Case>)]) -> String;
```

Matrix rules: per suite, `<suite>-heavy-<n>` per heavy test (filter `binary_id(=B) & test(=N)`,
partition empty, name `B N`); then, when a non-heavy test is listed, `slices` entries `<suite>-<k>`
(name `<suite> k/n`, partition `slice:k/n`, filter `not group(slow-heavy)` when the suite has heavy
tests, else empty); with `slices == 1` and no heavy tests one entry `<suite>` (no partition).
Shard command: `cargo-nextest nextest run --archive-file <a> --extract-to . --extract-overwrite`
`--profile <p> --no-tests=warn [-E <filter>] [--partition <p>]`, run in the workspace root: the
archive is extracted where it was built, because tests start binaries from compiled-in absolute
paths (`env!("CARGO_BIN_EXE_<bin>")`). JUnit: `target/nextest/<profile>/junit.xml`. A report folder
`<prefix><entry id>` maps to its suite through `plan.entries`; an unknown id is a finding.

- [ ] Failing tests (`// AC: CE-08T.2`): `a_test_in_two_suites_is_two_tests`,
  `heavy_tests_get_an_entry_each_per_suite`, `a_whole_suite_is_one_entry`,
  `a_slice_partition_covers_every_test_once` (verdict over reports of every slice),
  `a_missing_test_a_duplicate_and_a_failure_are_findings`, `a_report_of_an_unknown_shard_is_a_finding`,
  `the_shard_command_omits_an_empty_filter`. Move P52's matrix/listed/verdict tests with the code.
- [ ] Slow chain on top: `slow-tests build` writes `target/slow-tests/expected.json` as a `Plan`
  with suite `slow` only; ids become `slow-heavy-<n>` / `slow-<k>`; `slow-tests shard` reads
  `SHARD_*`; `slow-tests verdict` keeps its plan/hit/marker rules and calls `tests_findings` /
  `table`. `ci.yml` `slow-shard` passes `SHARD_ARCHIVE: ${{ matrix.archive }}`, `SHARD_PROFILE:
  ${{ matrix.profile }}`, `SHARD_FILTER`, `SHARD_PARTITION`, uploads
  `target/nextest/${{ matrix.profile }}/junit.xml`. Update `workflows.rs` and `tests/slow.rs`.
- [ ] Run; commit `refactor(xtask): shards shared by the slow tests and the platforms (P56)`.

### Task 5: `xtask platforms build|shard|verdict`

**ACs:** CE-08T.2.

**Interfaces — Produces:**

```rust
// platforms/mod.rs — Platform gains:
pub shards: usize,            // max-parallel of `shard`
pub gate_checks: &'static str, // the `checks` job's `gate --only`; "" = no `checks` job
// windows: 4, "clippy,lints,ac-trace"; macos: 3, same; macos-intel: 2, ""  (linux after #88: 4, "")
#[derive(Deserialize)] pub struct Entry { name, runner, checks, ui, browsers_path, shards, gate_checks } // owned, kebab-case
pub fn entry_from_env(var: impl Fn(&str) -> Option<String>) -> Result<Entry>; // PLATFORM (JSON)
// platforms/build.rs
pub const DIR: &str = "target/platform";
pub fn plan(scope: &Scope, slow: Option<String> /* None: slow not needed, with reason */, …) -> Plan;
pub fn run(root: &Path, ci: Option<&CiEvent>, every: bool, output: &Path, out: &mut dyn Write) -> Result<()>;
// platforms/shard.rs
pub fn run(root: &Path) -> Result<bool>; // shards::commands::shard(shard_env(env))
// platforms/doc_tests.rs
pub fn commands(scope: &Scope) -> Option<Vec<CargoCommand>>; // None: the scope runs no `test`
// platforms/verdict.rs
pub enum Status { Success, Failure, None }
pub struct Inputs { pub platform: Entry, pub jobs: Vec<(String, JobResult)>, pub plan: Option<Plan>,
    pub reports: Vec<(String, Vec<Case>)>, pub unreadable: Vec<String> }
pub struct Outcome { pub jobs: Vec<Finding>, pub test: Verdict, pub slow: Verdict, pub table: String, pub status: Status }
pub fn decide(inputs: &Inputs) -> Outcome;
pub fn gather(root: &Path, var: impl Fn(&str) -> Option<String>) -> Inputs;
```

`build`: scope `scope::for_run(root, ci, every)`; `test` runs → `test_packages` (Workspace: archive
`--workspace --locked` to `tests.tar.zst` plus the engine archive; Gate: `-p xtask`); slow
needed when the scope runs `slow-tests`, a member has slow tests and
`slow::narrowed_by_event(ci, every)` is `None` or `needed_by` gives a reason (lists with profile
`slow`, all and heavy, from `tests.tar.zst`); otherwise `not_needed` holds the reason
(`slow::NOT_NEEDED`, `NO_SLOW_TESTS`, `scope::not_needed_reason`). Writes `expected.json`, copies
`std::env::current_exe()` to `target/platform/xtask` + `std::env::consts::EXE_SUFFIX`, runs the
doc tests right after the tests archive and its lists (before the engine archive, whose features
would rebuild the workspace) and records their failures in the plan's `doc_tests` (`None` when
`test` does not run), appends
`matrix=<entries>` to the step outputs.
`verdict` rules in order: any job `Cancelled` → red, `Status::None`; a job not `Success` → red,
`Failure` (`shard` `Skipped` is a success only when `plan.entries` is empty; `checks` and `ui` are
expected only when the entry has `gate_checks` / `ui`, and their env var is then required); an
unreadable plan or report → red; `test` = findings of suites `tests`+`engine` and of the doc tests
(each recorded failure, or a missing outcome) (or not needed with the plan's reason), `slow` =
findings of `slow` (or not needed); `Success` when all pass. Env:
`PLATFORM` (JSON), `BUILD_RESULT`, `SHARD_RESULT`, `CHECKS_RESULT`, `UI_RESULT`; reports under
`target/platform/reports/<os>-junit-<id>/junit.xml`. Writes `status=…`, the job table and both
verdicts to the summary; exit code red unless `Success`.
`select` (`cargo xtask platforms`) is unchanged apart from the two new fields in its JSON.

- [ ] Failing tests (each `// AC: CE-08T.2`): `windows_and_macos_shard_counts_and_checks`
  (4/3/2, gate checks a subset of `checks`, and `checks` minus gate checks minus `ui` ⊆
  {`test`,`slow-tests`}); `the_entry_round_trips_through_json`; build plan tests in a git test
  repository as `platforms.rs` does: `a_code_change_plans_tests_engine_and_slow`,
  `a_gate_docs_change_plans_xtask_only`, `a_label_run_still_narrows_the_slow_tests`,
  `every_plans_the_slow_tests_on_a_docs_change`; command tests for both archives;
  verdict: `a_cancelled_job_is_red_and_writes_no_status`, `a_failed_checks_job_is_red`,
  `a_skipped_shard_is_red_unless_nothing_was_listed`, `intel_expects_no_checks_or_ui_job`,
  `a_missing_test_fails_the_os`, `all_green_is_success`; doc tests:
  `doc_tests_follow_the_test_scope` (Gate → `-p xtask`, DocsOnly → not needed).
- [ ] Implement (`Command::Platforms { job: Option<PlatformJob> }`, bare = select); run; commit
  `feat(xtask): per-OS build, shards and verdict for platforms (P56)`.

### Task 6: `os-checks.yml` and the `platforms` caller

**ACs:** CE-08T.2, CE-08T.1.

`os-checks.yml` (header comment explains the jobs, the inputs, permissions and P49's use):

| Job (name) | Runs on | Needs / if | Steps |
|---|---|---|---|
| `build` (`build`) | `fromJSON(inputs.platform).runner` | — | pending status (if `inputs.status`); checkout `fetch-depth: 0`; setup `cache-key: <os>-build`, `gui-packages: ${{ runner.os == 'Linux' && 'test' \|\| 'false' }}`; `cargo xtask platforms build` (+`--every` via env `EVERY`); upload `<os>-build` (`target/platform/`, retention 1, compression 0) |
| `shard` (`shard (${{ matrix.name }})`) | same | `build`; `needs.build.outputs.matrix != '[]'`; `max-parallel: fromJSON(inputs.platform).shards`, `fail-fast: false` | checkout `fetch-depth: 0` only for entries with a toolchain (else `1`); download `<os>-build` to `target/platform`; engine shard (`matrix.suite == 'engine'`) also downloads `<os>-engine`; `chmod +x target/platform/xtask*`; Linux only: `sudo apt-get update` + install `gate/linux-packages.txt`; `rustup toolchain install` only for entries with a toolchain; nextest-only tools spec from `target/platform/xtask --root . tools --print-install-spec --tool cargo-nextest` + install-action; `target/platform/xtask --root . platforms shard` with `SHARD_*` (extracts the archive with `--extract-to . --extract-overwrite`); upload JUnit `<os>-junit-${{ matrix.id }}` `if: always()` |
| `checks` (`checks`) | same | `fromJSON(inputs.platform)['gate-checks'] != ''` | checkout; setup `cache-key: <os>-checks`, Linux gui-packages as `build`; `cargo xtask gate --only "$CHECKS"` (`--every` when `EVERY`) |
| `ui` (`ui`) | same | `fromJSON(inputs.platform).ui` | checkout; setup `cache-key: <os>-checks`, `save-cache: 'false'`; `cargo xtask needs ui`; ui action (`browsers-path`, `browser-deps: ${{ runner.os == 'Linux' }}`) when needed; `cargo xtask ui` |
| `verdict` (`verdict`) | `ubuntu-latest` | all four; `if: always()` | checkout; xtask action; download `<os>-plan` when `build` succeeded; download `<os>-junit-*` to `target/platform/reports`; `xtask --root . platforms verdict` (env above); status step |

Timeouts: build 150, shard 60, checks 60, ui 30, verdict 15. No `concurrency`. Status step:
`if: ${{ always() && inputs.status && steps.verdict.outputs.status != 'none' }}`, env
`STATE: ${{ steps.verdict.outputs.status }}`, run `STATE="${STATE:-error}"; gh api --method POST
"repos/$GITHUB_REPOSITORY/statuses/$SHA" -f state="$STATE" -f context="platforms result / $NAME"
-f description="finished with $STATE" -f target_url="$GITHUB_SERVER_URL/$GITHUB_REPOSITORY/actions/runs/$GITHUB_RUN_ID"`
(`SHA` = `github.event.pull_request.head.sha`, `NAME` = the entry's name). The pending step keeps
P54's command.

`platforms.yml`: `select` unchanged; `platform` becomes `name: ${{ matrix.name }}`, `needs:
select`, `if: needs.select.outputs.matrix != '[]'`, `strategy` as today, P54's concurrency,
`permissions: {contents: read, statuses: write}`, `uses: ./.github/workflows/os-checks.yml`,
`with: {platform: ${{ toJSON(matrix) }}, every: false, status: ${{ github.event_name ==
'pull_request' && github.event.pull_request.head.repo.full_name == github.repository }}}`; plus
`caches` (Task 2).

- [ ] Failing tests (`// AC: CE-08T.2` unless noted): `os_checks_is_a_called_workflow_with_three_inputs`;
  `os_checks_job_graph` (ids, names, needs, ifs, runner expressions, `max-parallel`);
  `platform_calls_os_checks_per_selected_os`; `shards_run_from_the_build_s_archive_at_the_same_path`
  (no `--workspace-remap`, checkout path default); `the_verdict_runs_always_on_linux`;
  `os_checks_has_no_concurrency_and_requests_no_statuses` (`shard`/`checks`/`ui` have
  `permissions: {contents: read}`, `build`/`verdict` none); `the_status_steps_follow_the_input`;
  `the_release_can_call_os_checks` (no `secrets`, no save expression, `status` defaults false);
  `os_checks_saves_only_through_setup` (`// AC: CE-08T.1`). Adapt P54's platform tests
  (`platform_work_steps`, `PLATFORM_*` constants, `EXPECTED_PLATFORMS`) to the new graph; keep
  `select` tests unchanged.
- [ ] Implement; run; commit `ci(gate): per-OS build, shards, checks and ui from one called
  workflow (P56)`.

### Task 7: Documents

**ACs:** CE-08T.4 (budget test), and the docs of CE-08T.1–3.

- [ ] Failing test in `gate_doc.rs` (`// AC: CE-08T.4`):
  `gate_md_states_the_fifteen_minute_budget` — the paragraph of §1 starting with
  `**Fifteen-minute budget.**` (read with the Markdown reader, `paragraph_starting`) contains
  `15 minutes`, `waiting for a runner` and `` `platforms` ``.
- [ ] `docs/gate.md` §1: the budget paragraph (every check of `ci` and `platforms` of a pull
  request that touches code, with `main`'s caches, within 15 minutes of its run's start, runner
  waits excluded) followed by a table `| Check | Build PR, cold | Warm |` filled in Task 8;
  rewrite "Linux packages" (save rule), "Coverage baseline" (key, file with its commit, nearest
  ancestor, `KEEP`, only `main` saves, the three notes), "Runs of `ci`" (the `caches` job), a new
  "Build caches" paragraph (`SAVES`, keys per job and OS, families, line tables, `Cargo.toml`
  unchanged), "Windows and macOS" (the called workflow, job names `platforms / <os> / …`, shards
  and `max-parallel`, the verdict on Linux, statuses, `every`/`status` inputs, P49's reuse), the
  `slow-shard` bullet (suites, `SHARD_*`). Header comments of `ci.yml`, `platforms.yml`,
  `os-checks.yml` and the actions say the same.
- [ ] `CLAUDE.md` CI section: the OS checks are `platforms / <os> / …` and `platforms result /
  <os>`. `docs/status.md` P56 row stays `building` until Task 8.
- [ ] Run `cargo nextest run -p xtask --test gate_doc --test workflows`; commit `docs(docs): the
  fifteen-minute gate in gate.md (P56)` with `Refs: CE-08T.1, CE-08T.2, CE-08T.3, CE-08T.4`.

### Task 8: Verify, review, PR, live proof (controller)

**ACs:** all; CE-08T.4 live.

- [ ] If #88 merged meanwhile: `git merge origin/main` and apply the ruling "Merging with #88".
- [ ] `cargo nextest run -p xtask`, `cargo clippy -p xtask --all-targets --locked -- -D warnings`,
  `cargo fmt --check`, `RUSTDOCFLAGS="-D warnings" cargo doc -p xtask --no-deps`,
  `cargo xtask ac-trace --phase P56` (every CE-08T id has a test). Read every output.
- [ ] Final review loop (`CLAUDE.md`), with this plan's Review Focus in the package.
- [ ] `docs/status.md`: P56 `pr-open` (scope `docs`), push, open the PR (`ci(gate): fifteen-minute
  gate (P56)`; it touches protected paths: no auto-merge, `needs-jann` comes from `approval`),
  watch with `cargo xtask pr-watch <n>` under Monitor.
- [ ] Live, first push: the check names are `windows / build`, `windows / shard (…)`,
  `windows / checks`, `windows / ui`, `windows / verdict` and the same for `macos`
  (`gh pr checks <n>`), and `platforms result / windows|macos` are written; record in the PR.
- [ ] Measure each run: `gh run view <id> --json createdAt,startedAt,jobs` → per job `startedAt`,
  `completedAt`; a check's time = its `completedAt` − the run's `startedAt` − the runner waits on
  its path (each job's `startedAt` − the latest `completedAt` of its needs, or of the run start).
  Also record artifact sizes (`gh api repos/{owner}/{repo}/actions/runs/<id>/artifacts`), shard
  times per OS and the longest test per OS. The build PR's runs are cold (the new keys and the
  debug env exist on `main` only after the merge); fill the "cold" column of §1.
- [ ] rust-lld probe on Windows (ruling); keep or revert by a new commit, with the numbers in the
  PR. Tune `shards` per OS if a leg exceeds 15 minutes for lack of runners; never raise the budget.
- [ ] After the merge: `gh cache list --ref refs/heads/main` after the first `main` run shows one
  entry per family (CE-08T.1 live); after the next Monday schedule, the first pull request that
  touches code gives the warm times, which a `docs(docs)` PR writes into the "Warm" column. List
  that follow-up and any check over 15 minutes in `docs/status.md`.
