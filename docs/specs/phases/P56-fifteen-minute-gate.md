# P56 · Fifteen-minute gate — phase spec

Status: proposed 1 Dec 2026 · repo of the build: `theos-editor`
Source: `docs/specs/00-umbrella.md` §3 P56, added by umbrella version 15 together with this spec.
Scope and acceptance criteria come from there; this spec decides how. Research with sources:
`research/P56-ci-speed/README.md`.

## 1. Goal

Every check of a pull request, the Windows and macOS jobs of `platforms` included, finishes within
15 minutes of the start of its run, provided the caches of `main`'s latest runs are there. A
session's watch then reports `GREEN` or `WAITING FOR JANN` about 15 minutes after a push, not after
an hour.

## 2. Acceptance criteria (verbatim from the umbrella)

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

## 3. Scope

In: `.github/workflows/ci.yml`, `.github/workflows/platforms.yml`, `.github/actions/setup` (cache
saving and clean-up), xtask's `platforms`, slow-test job and coverage-baseline code, `docs/gate.md`
§1, `CLAUDE.md` if a rule changes.

Out: larger or paid runners (billed even for public repositories); a paid cache above 10 GB;
sharding `coverage` itself (§4.3); Intel macOS (stays manual and before releases); making the OS
checks required.

## 4. Decisions

### 4.1 Decided by Jann (1 Dec 2026)

| Question | Decision |
|---|---|
| What the 15 minutes cover | Every check a pull request shows, Windows and macOS included |
| P54 (#111) meanwhile | Merged as built; this phase follows |
| Coverage baseline not cached | Newest cached baseline of a `main` ancestor of the merge base |
| Debug information in CI | `line-tables-only`, set in the workflows only |

### 4.2 Measured on #111 (1 Dec 2026, `ci` run 46724492685, `platforms` run 46724492522)

| Job | Time | Where it goes |
|---|---|---|
| `coverage` | 14.6 min | head build 4.3, tests 2.1, then 6.0 for the baseline of a base commit whose `main` run had not finished |
| `test` | 8.1 min | build 5.0 (workspace crates are never in the cache), tests 1.5 |
| slow-test chain | ≈ 15 min | `slow-plan` 0.8, `slow-build` 4.6, longest shard 8.5 (`slow_parity_hearth_valley_omega`), `slow-tests` 0.8 |
| `windows` | 75 min | no cache: set-up 4, `clippy` 6, test build 15.4, tests 7.3, slow-test build 7, slow tests 30.5 one after another, `ui` 3 |
| `macos` | 61 min | no cache: set-up 2, `clippy` 5, test build 13.7, tests 2.5, slow-test build 6.7, slow tests 26 one after another, `ui` 4 |

Cache: 9.3 of 10 GB, all Linux; several entries under `refs/pull/<n>/merge` (no other run can
restore those) and two versions of most `main` keys. No Windows or macOS cache was left.

### 4.3 Approaches considered

| Part | Options | Chosen, and why |
|---|---|---|
| Cache budget | (a) save from `main` only and delete the replaced entry; (b) pay for more than 10 GB; (c) sccache with the Actions backend | (a): (b) needs a paid plan, (c) uses the same 10 GB and caches no linking |
| Build speed | `line-tables-only` in CI; rust-lld on Windows; Dev Drive on Windows | `line-tables-only` (20–40 % faster builds, half-size caches and archives, backtraces keep file and line). rust-lld and the Dev Drive are probes of the build, kept only if they measurably help (§10) |
| OS jobs | (a) keep one job per OS; (b) build once into a nextest archive, then parallel jobs | (b), the pattern P52 built for Linux's slow tests |
| macOS runners | as many shards as tests allow; a fixed few | a fixed few: a free public repository runs at most 5 macOS jobs at a time, across all pull requests |
| Coverage | (a) nearest cached ancestor baseline; (b) baseline in a parallel job; (c) shard coverage | (a), decided by Jann; (c) has no published merge across machines and would need a spike |

## 5. Design

### 5.1 Parts, and the tool or crate each one uses

| Part | Tool |
|---|---|
| Build caches | `Swatinem/rust-cache` (`save-if`, `shared-key`), the `gh cache delete` API for the replaced entry |
| Debug information | Cargo's `CARGO_PROFILE_DEV_DEBUG` / `CARGO_PROFILE_TEST_DEBUG` environment variables in the workflows |
| Test archive and shards | `cargo nextest archive`, `--archive-file`, `--partition slice:k/n`, `actions/upload-artifact` / `download-artifact` (no compression, one-day retention) |
| Which shards run | `xtask` — the slow-test planner of P52 (`xtask/src/checks/slow/jobs/`), generalised from "slow tests on Linux" to "tests and slow tests on an OS" |
| Verdict per OS | the P52 verdict code (expected tests, JUnit of every shard, no test missing or twice) |
| Coverage baseline | `actions/cache` restore keys plus `git merge-base --is-ancestor` in xtask |

No new crate.

### 5.2 Caches (CE-08T.1)

- `.github/actions/setup` saves only when the run is a push to `main` or the `platforms` schedule
  (`save-if`), and every job passes the same `shared-key` per job and OS. Pull request runs and
  manual runs restore the caches and save none. As built after P56 (4 Dec 2026, decided by Jann):
  a manual run on `main` saves too, so `platforms` can make the Windows and macOS caches between
  two schedules; CE-08T.1's "runs on `main`" covers it.
- After a save, the action deletes the other entries with the same key prefix (the replaced
  version) through `gh cache delete`, so `main` keeps one entry per job and OS.
- `CARGO_PROFILE_DEV_DEBUG=line-tables-only` and `CARGO_PROFILE_TEST_DEBUG=line-tables-only` are
  set at the top of `ci.yml` and `platforms.yml`. `Cargo.toml` stays as it is, so local builds keep
  full debug information.
- Budget after the change (estimated, measured in the build): Linux `gate`, `test`, `coverage`,
  `slow`, `ui` about 2.5 GB; Windows and macOS about 1.5 GB each: well inside 10 GB, so nothing
  evicts the OS caches.

### 5.3 `platforms` per OS (CE-08T.2)

For each selected OS (the selection of P54 is unchanged), `platforms.yml` calls one reusable
workflow (`on: workflow_call`), which holds the jobs below. P49's `release.yml` calls the same
workflow for its OSes (§6). GitHub names the jobs of a called workflow `<caller job> / <called
job>`, so a pull request shows `platforms / windows / build`, `… / shard (<name>)`, `… / checks`,
`… / ui` and `… / verdict`; the single check `platforms / windows` of P54 does not survive.

| Job | Does | Needs |
|---|---|---|
| `<os>-build` | `cargo nextest archive` of the workspace (test profile, `--features theos-editor/engine` as `test` does today), lists the tests and slow tests, writes the shard matrix and the expected-test list; uploads the archive | — |
| `<os>-shard` (matrix) | runs one shard from the archive: each heavy slow test alone, the other slow tests and the ordinary tests in slices | `<os>-build` |
| `<os>-checks` | `clippy`, `lints`, `ac-trace` (they build in check mode, not the test archive) | — |
| `<os>-ui` | `ui` (Node and Playwright, no Rust build) | — |
| `<os>` | gathers the verdicts of all jobs of its OS, the JUnit of every shard against the expected list; writes `platforms result / <os>` | all of the above, `if: always()` |

- The commit statuses `platforms result / <os>` keep their names and stay the one signal per OS
  that the watch and `CLAUDE.md` rely on (decided by Jann, 2 Dec 2026); `CLAUDE.md`'s rule for OS
  failures names the new job names.
- macOS: at most four jobs per pull request run at the same time besides the verdict (build and
  checks and ui, then the shards). The shard count per OS comes from `PLATFORMS` (Windows 4, macOS
  3 to start), so a pull request does not take all 5 macOS runners.
- Doc tests (`cargo test --doc`) run in `<os>-checks`, since nextest does not run them.
- The test archive is an artifact of the run, kept one day.

As built:

- The jobs are `platforms / <os> / build`, `… / shard (<name>)`, `… / checks`, `… / ui` and
  `… / verdict` of the called workflow `os-checks.yml`.
- The doc tests run in `build`, right after the test archive with its selection and no features:
  cargo compiles nothing again (measured 8.8 s). In `checks` they rebuilt the whole test profile,
  7–11 min on a cold runner.
- `checks` runs only for a platform that has gate checks (`gate-checks`).
- A shard extracts the archive into the workspace (`--extract-to . --extract-overwrite`), the
  same path as the build, because the tests start their binaries from compile-time paths
  (`CARGO_BIN_EXE_*`).
- A shard starts `cargo-nextest` directly, so it does not get what `cargo nextest run` gives the
  tests. A shard that installs the toolchain sets `RUSTUP_TOOLCHAIN` and `CARGO` to the pinned
  toolchain itself, so a test that runs cargo in a fixture outside the workspace uses the pinned
  toolchain, not the runner's default.

### 5.4 Coverage baseline (CE-08T.3)

`coverage` restores the baseline cache by its exact key (merge base) and else by the key prefix.
xtask reads the commit of the restored baseline from the file and accepts it only when that commit
is an ancestor of the merge base (`git merge-base --is-ancestor`); the verdict names the commit it
compared against. Otherwise it measures the baseline as P55 does. The baseline of a pull request is
never stored.

### 5.5 Linux

- `test` and the slow-test chain get `line-tables-only` and the cache rules; nothing else changes.
- The slow-test chain is the Linux floor: its longest test took 8.5 minutes; with `slow-build`
  faster and `slow-plan` beside it, the chain must fit in 15 minutes. If it does not, the build
  splits that test (a later phase) and `docs/gate.md` says so; the budget is not raised.

### 5.6 How each AC is proven

| AC | Proof |
|---|---|
| CE-08T.1 | `workflows.rs`: every rust-cache step saves only on `main` pushes or the schedule; one shared key per job and OS; the clean-up step after a save; the `CARGO_PROFILE_*_DEBUG` env in both workflows; a test that `Cargo.toml`'s profiles have no `debug` key change. Live: `gh cache list` after the build PR's first `main` run shows one entry per job and OS. |
| CE-08T.2 | xtask unit tests of the planner per OS (heavy tests alone, slices, shard count from `PLATFORMS`), of the verdict (a missing, a duplicate, a failed job); `workflows.rs` pins the job graph per OS and the verdict job name. Live: the build PR's own `platforms` run. |
| CE-08T.3 | xtask tests in a git test repository: an exact baseline is used; an ancestor's baseline is used and named; a non-ancestor's baseline is refused and the baseline measured. |
| CE-08T.4 | The build PR's description lists the cold times of its runs (`gh run view`); `docs/gate.md` §1 states the budget and those times. A test in `gate_doc.rs` pins that §1 names the 15-minute budget. After the merge and the next `platforms` schedule, the first pull request that touches code is measured, and a docs pull request adds its warm times to §1. The cold times cannot be warm on the build PR: the new debug setting changes every cache key, and only `main` saves caches. |

## 6. Interfaces

- `xtask::platforms::Platform` gains the shard count; the slow planner becomes a planner for an OS
  and a set of tests (tests, slow tests).
- The commit statuses `platforms result / <os>` stay; the jobs of an OS are
  `platforms / <os> / build`, `shard (<name>)`, `checks`, `ui`, `verdict`.
- The reusable workflow is P49's interface (agreed with P49's session, 2 Dec 2026): inputs are one
  OS entry as `xtask platforms` prints it (P49's release-only `linux` entry and `macos-intel`
  included), `every` (run every check whatever the event, no slow-test narrowing, as
  `gate --every`) and `status` (write `platforms result / <os>`: `platforms` only). It needs only
  `contents: read` unless `status` is on, takes no secrets, checks out the caller's ref with full
  history, saves no cache, and fails when any job of its OS fails or is cancelled. Concurrency is
  the caller's, so a push or label on a pull request never cancels a release run.

## 7. Risks

- **macOS concurrency.** Five macOS jobs for the whole repository: two pull requests at once
  already queue. Queue time is outside the budget by CE-08T.4, but the watch waits for it.
- **The longest slow test** (8.5 min on Linux, unknown on Windows and macOS) sets a floor no
  sharding removes.
- **Artifact storage.** The test archive of each OS is uploaded once per run; the research could
  not confirm whether public repositories are exempt from the artifact quota. One-day retention
  and no compression of an already compact archive keep it small; the build measures it.
- **Cold first runs.** The first pull request after a `Cargo.lock` change builds without a cache;
  CE-08T.4 measures with `main`'s caches, so such a run may exceed 15 minutes.
- **P55's `GateDocs` scope and P54's selection** must keep working; the build merges `main` first.

## 8. Review Focus — inputs most likely to break it

- A pull request run that tries to save a cache (any job missing `save-if`).
- The clean-up deleting the cache another job is restoring at that moment.
- A shard plan that leaves a test out or runs it twice (doc tests included).
- A verdict job that passes when a shard job was cancelled or never started.
- A restored baseline whose commit is on another branch, or a baseline file without its commit.
- Windows paths in the archive (`--workspace-remap`) and Playwright's browser folder per OS.

## 9. Rulings (Claude's calls)

- Ruling (decided by Jann, 2 Dec 2026): one reusable workflow per OS, shared with P49's release;
  the single check name `platforms / <os>` gives way to the called workflow's job names, and the
  statuses `platforms result / <os>` stay — none known.
- Ruling: shard counts per OS in `PLATFORMS`, starting Windows 4 and macOS 3 — inside the 5-runner
  macOS cap with build and checks — tuned in the build from measured times.
- Ruling: `clippy`, `lints` and `ac-trace` share one job per OS — they share a check build — a slow
  `clippy` on Windows could become the longest job; the build measures it.
- Ruling: no sharding of `coverage` now — no published merge across machines; the ancestor
  baseline removes the 6 extra minutes — `coverage` stays near 8 minutes and grows with the code.

## 10. Left to the builder

- Whether rust-lld on Windows and a Dev Drive help, measured; kept only with a gain.
- The exact shard counts after measuring.
- How the clean-up finds the replaced entry (key prefix and `ref`).

## 11. Later (not in P56)

- Sharding `coverage` with `cargo llvm-cov report` over merged profiles from several jobs.
- Splitting the longest slow test if the Linux chain stays near the budget.
