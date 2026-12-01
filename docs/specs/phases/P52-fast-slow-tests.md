# P52 · Fast slow tests — phase spec

Status: proposed 1 Dec 2026 · repo of the build: `theos-editor`
Source: `docs/specs/00-umbrella.md` §3 P52, added by umbrella version 11 together with this spec.
Scope and acceptance criteria come from there; this spec decides how.

## 1. Goal

A pull request that changes a map crate waits about as long for the slow tests as for `test` and
`coverage`, roughly ten to fifteen minutes instead of 32–43, with the same tests and the same
verdicts. After P52:

- the four slow tests of `theos-maps` that loop over cases are replaced by tests of one recipe,
  one resolution pair or one part of the golden runs each;
- CI builds the crates with slow tests once, packs the test binaries with
  `cargo nextest archive`, and runs the slow tests from that archive in parallel jobs: one job for
  each heavy test, the light tests partitioned over a few more jobs;
- a new required job `slow-tests` gathers their results and gives the verdict. `gate` keeps every
  other check it runs today;
- a pull request whose slow-test inputs hash to the same value as a run in which every slow test
  passed reuses that verdict and builds nothing.

## 2. Acceptance criteria (verbatim from the umbrella)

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

## 3. Scope

In scope:
- the replacement tests of `crates/theos-maps/tests/maps/{golden,parity,resolution}.rs`;
- the slow profile and the heavy test group in `gate/nextest.toml` and its copy
  `.config/nextest.toml`;
- in xtask, the `slow-tests` subcommands `plan`, `build`, `shard` and `verdict`, and the input
  hash (§5.5);
- the jobs `slow-plan`, `slow-build`, `slow-shard` and `slow-tests` in `ci.yml`. `gate` stops
  running `slow-tests`;
- `docs/gate.md`, `gate/ruleset-main.json`, and the `docs/status.md` entry asking Jann to switch
  the ruleset.

Out of scope:
- `test` and `coverage`: no shared instrumented build, no sharding. They take about 8 minutes,
  which will no longer be the longest path (§4.3);
- caching other checks by their inputs (decided by Jann, §4.1);
- `platforms` and local `cargo xtask gate`: they run the slow tests in one job as today, built
  the same way as in CI (§5.6), with the split tests now spread over nextest's threads;
- the generator itself and its `opt-level`, unless the builder measures a real gain (§10).

## 4. Decisions

### 4.1 Decided by Jann (1 Dec 2026)

- Every pull request that can change the slow tests still runs them all before it merges
  (option C of the brainstorm). Moving them to a merge queue (option B) was rejected: failures
  would show up only after review.
- Spread the work wide: the repository is public (`gh repo view`: `PUBLIC`, 1 Dec 2026), so
  standard runners cost nothing.
- Cache verdicts by input hash for the slow tests only, not for every check.

### 4.2 Measurements (1 Dec 2026)

PR run 46623756114 (P14), all on `ubuntu-latest`, 4 vCPU:

| Job | Setup | Build | Tests | Total |
|---|---|---|---|---|
| `gate` | 1 min | 5 min of cheap checks, then 9.6 min test-profile build of the whole workspace for `slow-tests` | 27 min of slow tests | 42 min |
| `test` | 1 min | 5.6 min | 1 min | 8 min |
| `coverage` | 1 min | 5.6 min | 1.3 min | 8 min |
| `ui` | | | | 2–4 min |

The four looping tests each took 24.5–26 min: `golden::slow_outputs_match_the_golden_hashes…`
(12 golden runs), `parity::slow_built_in_recipes_stay_within_the_0_3_0_range` (3 recipes × 8
seeds, one thread each), `resolution::slow_resolution_does_not_change_the_landscape` (2 pairs ×
4 seeds × 2 runs, one thread each) and `recipes::slow_hearth_valley_omega_writes_the_omega_layer`
(one run). They run at the same time, with about 40 generator threads on 4 cores. The omega run
alone takes **80 s** on a 24-core desktop (`cargo nextest run -p theos-maps --profile slow -E
'test(slow_hearth_valley_omega_writes_the_omega_layer)'`), against 24.5 min in CI.

The other 21 slow tests take 1–90 s each. `theos-maps` builds at `opt-level = 2` in dev and test
already (`Cargo.toml`, `[profile.dev.package.theos-maps]`).

### 4.3 Approaches considered

**How the verdict is reached** (decided by Jann, §4.1):

| | What | Wait per PR | Trade-off |
|---|---|---|---|
| A | Everything on the PR, fanned out | ~11–13 min | Simple. Re-pushes pay again |
| B | Slow tests in a merge queue | ~8 min | Failures show up after review. Adds a merge queue to the gate |
| **C** | A plus a verdict cache by input hash | ~11–13 min, seconds on a repeat | Small xtask addition |

**How a looping test becomes several:**

| | What | Verdict |
|---|---|---|
| **1** | Hand-written `#[test]` functions, one per recipe, pair or golden part, each calling a shared helper; a `const` assertion ties the number of functions to the case list | **Chosen.** `ac-trace` and `has_slow_tests` find plain `#[test]` functions with `syn`, so tags and detection keep working |
| 2 | A `harness = false` target with `libtest-mimic` producing one trial per case at runtime | Rejected: `ac-trace` cannot see those tests, so the `// AC:` tags of CE-28.5, CE-77.1 and CE-78.4 would dangle |
| 3 | One test per recipe×seed writing its outcome, and a last step that compares across seeds | Rejected for now: parity and resolution compare medians over the seeds, so the outcomes would have to travel between runners as artifacts. Kept in §11 for when one recipe gets too slow |
| 4 | A `macro_rules!` generating the tests | Rejected: `syn` does not expand macros, so `ac-trace` would not see the generated tests |

**How tests are spread over jobs** (nextest 0.9.150, the pinned version):

| | What | Verdict |
|---|---|---|
| a | `--partition slice:k/N` over all slow tests | Rejected alone: round-robin by name can put two heavy tests in one job |
| b | Bin packing by the durations of the last run on `main` | Rejected for now: nextest has no time-based balancing, so it needs duration history and custom code |
| **c** | A nextest test group `slow-heavy`: each of its tests gets its own job (filter `test(=name)`); the light tests go into `slice:k/M` | **Chosen.** Plain nextest configuration. A new heavy test is one filter line |

## 5. Design

### 5.1 Parts, and the tool or crate each one uses

| Part | Tool / crate |
|---|---|
| Splitting the tests | Plain `#[test]` functions, a `const` assertion |
| Test groups, partitions, threads | nextest configuration: `[test-groups]`, `[[profile.slow.overrides]]` with `test-group` and `threads-required`, `--partition slice:`, the filterset `group()` |
| Building once, running anywhere | `cargo nextest archive` / `cargo nextest run --archive-file` |
| Listing the tests in the archive | `cargo nextest list --archive-file … --message-format json`, read with `serde_json` |
| Moving archives and reports between jobs | `actions/upload-artifact` / `actions/download-artifact`, pinned by SHA like every action |
| The pass marker | `actions/cache/restore` and `actions/cache/save`, pinned by SHA |
| Input hash | `sha2` (already a dependency of the workspace), over git blob ids from `git ls-tree` and over canonical text from the existing `manifest` and `graph` modules |
| Merging JUnit reports | The existing `ac_trace::junit` reader (`quick-xml`) |
| Which tests are slow, which members have them, whether a PR needs them | The existing `checks::slow` (`members`, `needed_by`, `graph`, `manifest`, `includes`), unchanged |

Custom code is needed only to plan the jobs (the matrix), to hash the inputs, and to turn the
gathered reports into one verdict. No tool does those for this gate.

### 5.2 CI after P52

```text
ci.yml (pull_request, push to main, workflow_dispatch)
  gate        every check but test, coverage, ui and slow-tests   (unchanged otherwise)
  test        unchanged
  coverage    unchanged
  ui          unchanged
  slow-plan   cached xtask → needed? reason, hash, cache hit?
  slow-build  if needed and no hit: build members with slow tests, archive, list tests, matrix
  slow-shard  matrix from slow-build: download archive, run one heavy test or one slice, upload JUnit
  slow-tests  always: gather plan, shard results and JUnit → verdict, job summary; on a full pass
              store the hash
```

`slow-tests` is the required check. The `slow-shard` jobs are not required: their number varies,
and `slow-tests` reports for them, which is the usual aggregator pattern. Every decision is made
in xtask. The workflow passes job results and outputs to xtask through `env:` only, never through
`${{ }}` in a `run:` line, as in the rest of the gate.

### 5.3 The replacement tests (CE-08S.1)

- **Parity.** One test per entry of `RECIPES`, for example `slow_parity_hearth_valley`. Each
  calls `check_recipe(recipe)`, which runs that recipe's 8 seeds in `thread::scope` and makes
  today's comparison for that recipe. The reference checks that read only the fixture (the
  `SPEC_TABLE` test) stay as they are.
- **Resolution.** One test per entry of `PAIRS`, for example `slow_resolution_hearth`, running
  that pair's 4 seeds × 2 runs.
- **Golden.** The check that the golden file holds exactly `GOLDEN_RUNS` reads a file and runs
  nothing, so it becomes a fast test. The hash comparison is split into `GOLDEN_PARTS` parts:
  part *k* runs every golden run whose index *i* satisfies *i* mod `GOLDEN_PARTS` = *k*, so every
  run lands in exactly one part by construction. There is one `slow_golden_part_<k>` per part.
- **Coverage of the list.** Next to each set of replacement tests, a `const` assertion ties the
  number of tests to the length of the case list (`RECIPES.len()`, `PAIRS.len()`,
  `GOLDEN_PARTS`). A new recipe without its test does not compile, and the error points at the
  tests.
- **Tags and names.** Every replacement test carries the `// AC:` tags of the test it replaces and
  a name segment starting with `slow_`. A failure message still names the recipe, the seed and
  the metric, as today.
- `recipes::slow_hearth_valley_omega_writes_the_omega_layer` is one run already and stays as it
  is.

### 5.4 Jobs and the matrix (CE-08S.2, CE-08S.3)

- **Heavy group.** In `gate/nextest.toml` (and its copy):
  `[test-groups] slow-heavy = { max-threads = 1 }`, plus a `[[profile.slow.overrides]]` that
  puts the replacement tests, the omega test and other multi-minute tests in `slow-heavy` with
  `threads-required = "num-test-threads"`. Inside a job, a heavy test then runs alone and its own
  threads get the cores. Locally the group keeps the heavy tests from running on top of each
  other.
- **`slow-plan`** runs the cached xtask (`.github/actions/xtask`) with the toolchain installed,
  because the graph rule runs `cargo metadata`. `xtask slow-tests plan` writes these outputs:
  `needed`, `reason`, `hash`. A push to `main` and a manual run are always needed and are never
  looked up (CE-08S.5). Then `actions/cache/restore` looks up the key `slow-pass-<hash>` and
  restores the pass marker when it exists.
- **`slow-build`** runs when `needed` is true and the cache missed. It uses
  `.github/actions/setup` with its own cache key `slow`, saved on `main` only. Then
  `xtask slow-tests build`:
  1. runs `cargo nextest archive --locked -p <each member with slow tests> --archive-file
     slow.tar.zst` (the same package selection as every other slow-test build, §5.6), so the
     archive holds no Tauri crate and the shard jobs need no GUI packages;
  2. lists the slow tests with `cargo nextest list --archive-file … --profile slow`;
  3. writes the matrix: one entry `{name, filter}` for each heavy test, where the filter is
     `test(=<name>)` and the binary id is included when two binaries share a test name, plus
     `SLICES` entries with the filter `not group(slow-heavy)` and partition `slice:k/SLICES`;
  4. writes the list of expected tests (`expected.json`).

  The archive and `expected.json` are uploaded as one artifact, kept for one day.
- **`slow-shard`** (matrix, `fail-fast: false`) checks out the same commit, installs nextest at
  its pin and fetches the cached xtask. `xtask slow-tests shard` then runs
  `cargo nextest run --archive-file slow.tar.zst --profile slow` with the entry's filter and
  partition, and uploads its JUnit. It needs no Rust toolchain. The checkout path is the same on
  every Linux runner, so no remapping is needed.
- **`slow-tests`** (`if: always()`, `needs: [slow-plan, slow-build, slow-shard]`) downloads every
  JUnit and `expected.json`, then runs `xtask slow-tests verdict`:
  - not needed: passed, with the reason;
  - cache hit: passed, with the run URL and commit from the marker;
  - otherwise passed only if `slow-build` succeeded, every `slow-shard` job succeeded, and every
    expected test reported a pass;
  - anything else (a failure, a cancel, a missing report, a test that appears twice) is red, and
    the summary names it.

  The job summary is the table of every slow test with its job and result. On a pass where the
  tests actually ran, the job writes the marker and `actions/cache/save` stores it as
  `slow-pass-<hash>`.
- **Sizing.** Today that is about 11 heavy jobs (3 parity, 2 resolution, 4 golden parts, omega,
  the interiors playability test) and `SLICES = 2` slice jobs. GitHub's Free plan runs 20 jobs at
  once per account. The 13 shard jobs plus the 6 other jobs of a run stay under that, and when
  several PRs run at once, extra jobs wait in the queue instead of failing.
  `SLICES` and `GOLDEN_PARTS` are constants, one place each.

### 5.5 Input hash and cache (CE-08S.4, CE-08S.5)

The hash is SHA-256 over a canonical, sorted text of these lines:

1. `version <HASH_VERSION>`, a constant raised whenever the scheme changes;
2. `blob <path> <git blob id>` for every file tracked at `HEAD` (`git ls-tree -r HEAD`) under the
   folder of each member with slow tests, under each workspace member such a member depends on,
   every file they include by literal path (`includes`), and every path of `ALWAYS`
   (`rust-toolchain.toml`, `.cargo/`, `.config/nextest.toml`, `gate/nextest.toml`);
3. `manifest <text>`: the root `Cargo.toml` without the `manifest::IGNORED` paths, as
   `manifest::counts` already reads it, written out in a canonical order;
4. `graph <entry>`: every entry of `graph::read` for each member with slow tests, sorted
   (name, version, source, features). `graph::read` reports the features of the whole
   workspace's resolution, a superset of what the `-p` build turns on, so a change that matters to
   the build always changes the hash; one that only the rest of the workspace sees reruns the
   tests needlessly, which is the safe direction;
5. `tool cargo-nextest <pin>` from `gate/tools.toml`;
6. `blob` lines for the CI files that build and run the slow tests: `.github/workflows/ci.yml`,
   `.github/actions/setup/**`, `.github/actions/xtask/**`;
7. `runner <RUNNER_OS> <RUNNER_ARCH>`.

These are the inputs of the rule in `docs/gate.md` (§1, slow tests needed) as absolute content
instead of a diff, plus the items CE-08S.4 adds. On a pull request the checkout is GitHub's merge
commit, so the hash describes exactly the tree the tests would run on.

**Where the cache lives.** GitHub lets a pull request's run read caches from its own ref and from
the base branch, and write only to its own ref. So a pull request reuses its own earlier passes
(a re-push that only changed docs, `xtask`, or another crate) and the passes of `main`. A fork
cannot write anything another branch reads. The marker is a few bytes of JSON (`run_url`,
`commit`, `tests`). It is not a build cache, so CE-08C.5, which says no pull request job saves a
build cache, still holds.

**Order on a pull request.** First `needed_by`: if the slow tests are not needed, that's the
answer, as today. Otherwise the hash lookup: a hit is "passed from cache". Otherwise the jobs run.

**Never from cache** (CE-08S.5): a push to `main` and `workflow_dispatch` always run the slow
tests and store their hash; `platforms` and local `cargo xtask gate` do not use `slow-plan` at
all.

### 5.6 `ac-trace`, `gate` and local runs

- **`ac-trace` in `gate`.** It no longer has the slow JUnit, so its table has no result column.
  That is what happens today on every pull request that does not need the slow tests, and its
  verdict never depends on the column. The `slow-tests` summary shows the slow results.
- **`cargo xtask gate --skip …` in `gate`** gains `slow-tests` in its skip list.
- **One package selection everywhere.** `cargo_cmds::slow_tests` changes from `--workspace` to
  `-p <each member with slow tests>` (from `members`), for the local gate, `platforms`,
  CI and, once P49 adds it, `release.yml` alike. With resolver 3 a `-p` build can turn on fewer features in shared
  dependencies than the workspace build (the builder check found `bytes`, `brotli-decompressor`
  and others), and building the whole workspace's features for one package needs the unstable
  `-Zfeature-unification` (probed on cargo 1.99.1: ignored without it). So every slow-test run
  builds the same way, and a verdict means the same thing in each place.
- **Locally**, `cargo xtask gate` still runs `slow-tests` in one nextest run. The heavy group
  keeps it from oversubscribing the machine, and splitting the tests lets the work spread over all
  the cores.

### 5.7 `docs/gate.md`, the ruleset and the switch-over (CE-08S.6)

- `docs/gate.md` §1: the `slow-tests` row gets the Job column `slow-tests`; the slow-tests text
  describes the jobs, the heavy group, the hash, the cache and when the cache is never used; the
  list of required checks gains `slow-tests`.
- `gate/ruleset-main.json` gains `slow-tests`.
- Jann adds `slow-tests` to the live ruleset when he approves the build PR (an entry under "Needs
  Jann" in `docs/status.md`). Until then, the build PR itself shows that the new jobs run and
  report.

### 5.8 How each AC is proven

| AC | Proof |
|---|---|
| CE-08S.1 | The replacement tests carry the old tags. Fast tests in xtask check `GOLDEN_PARTS` coverage (every index in exactly one part, a pure function). The `const` assertions are compile-time checks. The build PR's run shows every replacement passing |
| CE-08S.2 | xtask unit tests: the matrix from a fixture `nextest list` JSON (heavy tests get one entry each, slices cover the rest, duplicate names get the binary id). A workflow-shape test (as P50 did) checks that `gate` skips `slow-tests` and `slow-shard` takes its matrix from `slow-build`. Evidence: the build PR's run |
| CE-08S.3 | xtask unit tests of `verdict` for each case: not needed, cache hit, all pass, a failed test, a cancelled job, a missing report, a duplicate |
| CE-08S.4 | xtask unit tests: the hash changes when a watched blob, the manifest's counted part, a graph entry, the nextest pin, a CI file or `HASH_VERSION` changes, and does not change for an unwatched file. A test checks that `plan` never reports a lookup for `push` or `workflow_dispatch`. Evidence: two runs of the build PR, the second passing from cache |
| CE-08S.5 | The same `plan` test. `platforms` and the local gate do not call `plan`, checked by the workflow-shape test and the gate's check list |
| CE-08S.6 | The docs and ruleset diff, and the existing `lints` check that `docs/gate.md` names every check and its job |

### 5.9 Speed

Expected on a pull request that changes `theos-maps`:
- `slow-plan`: under 1 min;
- `slow-build`: about 4–6 min, because it builds `theos-maps` and its dependencies only, not the
  Tauri crates;
- `slow-shard`: about 1 min of setup plus the longest test, probably parity of
  `hearth-valley-omega` (8 seeds on 4 cores, two rounds of about 2–3 min);
- `slow-tests`: under 1 min.

That makes about 11–13 minutes from the push, against 42, with `test` and `coverage` at about 8.
A repeat push whose inputs did not change: under 2 minutes. The build PR records the real
numbers.

## 6. Interfaces

- `cargo xtask slow-tests plan|build|shard|verdict`: CI only; each subcommand reads the event and
  its inputs from the environment and writes its outputs to `$GITHUB_OUTPUT` and the job summary.
- `xtask::checks::slow::hash::input_hash(&Git, &Members) -> Result<Hash>`: public, so that a later
  phase can reuse it, for example for a merge queue.
- `gate/nextest.toml`: the test group `slow-heavy`. A future multi-minute test is added to its
  filter.
- The required check `slow-tests`.

## 7. Risks

| Risk | Mitigation |
|---|---|
| The hash misses an input, and a stale pass hides a failure | Inputs come from the same modules as `needed_by`, plus the CI files. `main` never uses the cache, so a miss shows up on the next push to `main`. `HASH_VERSION` invalidates every marker at once |
| A test is in the archive but never runs | `verdict` compares the tests reported against `expected.json` and is red for any missing one |
| The account's concurrent-job limit queues shards | Extra jobs wait instead of failing. Sizing in §5.4 |
| Tests read `env!("CARGO_MANIFEST_DIR")`, the build-time path, from the archive | The path is the same on every Linux runner. The build PR's run proves it |
| One recipe outgrows a single runner | §11: outcomes per seed and a compare step |
| A slow-test job fails before it uploads a report | `slow-tests` reads the jobs' results as well as the reports |

## 8. Review Focus — inputs most likely to break it

- A pull request that changes only `xtask/`: `needed_by` says not needed, so no build runs.
- A pull request that changes only `crates/theos-maps/tests/fixtures/…`: the blob lines change, so
  it is not a cache hit.
- A `Cargo.lock` bump of a dependency that `theos-maps` reaches: graph lines change, so it is not
  a hit.
- A re-push that changes only a doc under `docs/`: same hash, so it is a hit.
- A heavy test renamed without updating the group filter: it lands in a slice. That is slower but
  still runs, and `expected.json` still lists it.
- A golden run added to `GOLDEN_RUNS`: it lands in part *i* mod `GOLDEN_PARTS` without a new test.
- A shard cancelled by a newer push: the newer run reports, and the cancelled one is red but
  superseded.
- The first build PR run with `-p`: golden hashes and parity numbers equal those of `--workspace`
  on `main`; any difference is a feature-unification effect to explain before merge.
- Two tests with the same name in two binaries: the matrix filter includes the binary.
- `push` to `main`: always runs, never looks up, and stores the marker.

## 9. Rulings (Claude's calls)

- Ruling: the runner image version is not hashed — it changes about weekly and the generator is
  pure Rust — a library update that changes results would be caught by the next push to `main`.
- Ruling: the `xtask` source is not hashed, apart from `HASH_VERSION` — today's rule ignores
  `xtask/` too, and xtask does not build or run the tests' code — a change to how the slow tests
  are run that should invalidate markers must raise `HASH_VERSION`, and review checks for that.
- Ruling: `ac-trace` in `gate` shows no slow result column — its verdict never depends on it, and
  `slow-tests` shows those results — a reader of `gate`'s table looks one job further.
- Ruling: `test` and `coverage` stay unchanged — they are not on the longest path after P52 —
  revisit if they become the long pole.
- Ruling: slow tests are built with `-p <members with slow tests>` everywhere instead of
  `--workspace` — CI then needs no GUI build or packages for them, and all places build alike;
  workspace feature unification for a subset is nightly-only — if a workspace-only feature of a
  shared dependency changed a generator result, the `-p` build would not see it; the generator
  is pure Rust and its golden hashes on the build PR show any change.
- Ruling: heavy tests are listed in a nextest filter rather than balanced by duration — plain
  configuration beats custom bin packing at this size — a new slow test added outside the filter
  lands in a slice job.

## 10. Left to the builder

- The exact `slow-heavy` filter, `SLICES`, `GOLDEN_PARTS` (start at 4), the artifact names and the
  slow profile's `slow-timeout` (fewer "SLOW" log lines).
- Measuring `opt-level = 3` for `theos-maps` in dev and test. Adopt it only when the longest shard
  is at least 20% faster, and record the numbers.
- Whether `slow-plan` can share a step with `slow-build` without losing the "builds nothing on a
  hit" property.

## 11. Later (not in P52)

- One test per recipe×seed with the comparison in a final step (approach 3), once a recipe's
  shard is the long pole.
- Duration-based shard balancing from the JUnit of `main`.
- `CLAUDE.md` and `docs/gate.md` still describe the repository as private with paid minutes. Now
  that it is public, the "push once" and "Windows and macOS only weekly" rules can be revisited,
  in their own docs PR.
