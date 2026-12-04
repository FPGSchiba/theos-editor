# The gate

Status: accepted with the umbrella spec; built in phase P00. Binding. Changing this file needs
Jann's approval.

The gate decides what may reach `main`. Code PRs merge on their own when every check is green.
PRs that touch protected paths wait for Jann. Claude works under Jann's GitHub account, so GitHub
cannot tell the two apart: the rules in `CLAUDE.md` that Claude never approves, never weakens
the gate and never merges a waiting PR are part of the gate.

## 1. Required checks

The required status checks on `main` are seven CI jobs: `gate`, `test`, `coverage`, `pr`,
`approval`, `ui` and `slow-tests` (branch protection, administrators included). Each job runs the
checks of the Job column below through `cargo xtask`. A check that fails does not stop the others
of its job, and the job is red when any of its checks is. The job summary of a run is the table of
verdicts, one row per check: passed, failed with its findings, or not needed with the reason. A
check that is not needed counts as passed and is not run, and the job still reports, so a required
check is never missing. When every check runs for a reason other than a change to code (a push, a
manual or scheduled run, a `phase/` branch, a label, changed paths that cannot be read or are
none, lists that cannot be read, a detached head), the summary says why above the table.

| Check | Job | What it runs | OS |
|---|---|---|---|
| `fmt` | `gate` | `cargo fmt --all --check` | Linux |
| `clippy` | `gate` | `cargo clippy --workspace --all-targets --locked -- -D warnings`, and the same with `--features theos-editor/engine` | Linux |
| `test` | `test` | `cargo nextest run --workspace --features theos-editor/engine --locked -E 'package(theos-editor)'`, then `cargo nextest run --workspace --locked` (profile `ci` in CI, `default` locally; both leave out the slow tests; the full run comes last, so its report is the one `ac-trace` reads), and `cargo test --doc --workspace --locked`; for a pull request that changes only gate documents (below), `cargo nextest run -p xtask --locked` with the same profile, then `cargo test --doc -p xtask --locked` | Linux |
| `slow-tests` | `slow-tests` | `cargo xtask slow-tests`: `cargo nextest run --locked -p <each member with slow tests> --profile slow --no-tests=warn`, only the slow tests; on a pull request only when it can change their outcome (below); in CI the jobs `slow-plan`, `slow-build` and `slow-shard` run them and `slow-tests` gives the verdict | Linux |
| `docs` | `gate` | `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked` | Linux |
| `deny` | `gate` | `cargo deny --locked check` (licences, advisories, bans, sources) | Linux |
| `engine-free` | `gate` | `cargo xtask engine-free`: no engine crate in the tree without feature `engine` | Linux |
| `coverage` | `coverage` | `cargo xtask coverage`: per-crate line coverage ≥ floor in `gate/thresholds.toml`, and no crate drops more than the allowed amount below `main` | Linux |
| `lints` | `gate` | `cargo xtask lints`: `[workspace.lints]` in the root `Cargo.toml` equals `gate/lints.toml`; the config files equal their `gate/` copies and exist nowhere else; library and binary code comes only from its crate's `src/`; `cfg` names only what `gate/cfg-names.toml` allows, and no `cfg` is an empty `any()`; no `allow` or `warn` attribute anywhere, outer or inner; no `allow` or `expect` of a guard lint or of `clippy::pedantic`/`clippy::restriction` (§2); no reasonless `#[expect]` or `#[ignore]` anywhere, macro input and code behind another OS's `cfg` included (P00 spec §5.10). | Linux |
| `ac-trace` | `gate` | `cargo xtask ac-trace`: every acceptance criterion of the PR's phase has at least one test tagged `AC: <id>`; no tag names an unknown criterion | Linux |
| `pr-body` | `pr` | `cargo xtask pr-body`: the PR description has every section of the template, filled | Linux |
| `pr-title` | `pr` | `cargo xtask pr-title`: the title is a Conventional Commit ending with `(PNN)`, `(gate)`, `(docs)` or a release title (`CONTRIBUTING.md` §3) | Linux |
| `commit-msg` | `gate` | `cargo xtask commit-msg`: every commit of the PR is a Conventional Commit (`CONTRIBUTING.md` §2) | Linux |
| `approval` | `approval` | fails while the PR touches a protected path and lacks the label `approved` | Linux |
| `ui` | `ui` | the versions of Node 24 and of pnpm (the `packageManager` pin), then `pnpm install --frozen-lockfile`, `svelte-check`, `eslint`, `vitest`, Playwright tests | Linux |

**Linux packages.** The Tauri crates need system libraries to build. `gate/linux-packages.txt`
lists them, one per line. The jobs `gate`, `test` and `coverage` install them with
`apt-get install --no-install-recommends`, through the input `gui-packages` of the setup action.
The downloaded `.deb` files are cached, keyed by the runner image and the list, so a run installs
them without downloading. The setup action asks `cargo xtask needs` first, which decides as the
gate does: a pull request that changes no code installs nothing, the job `test` of one that
changes only gate documents installs nothing either (below), and nothing is installed until
`Cargo.lock` names `webkit2gtk`, the package that links the libraries. The setup action saves the
files only for a job that saves its build cache (`save-cache`), on a push to `main` or the
schedule, and after a miss; a pull request restores them and saves nothing.

**Fifteen-minute budget.** Every check of `ci` and `platforms` of a pull request that touches code
finishes within 15 minutes of its run's start, with the caches of `main` restored. Time spent
waiting for a runner does not count: it depends on GitHub, not on the gate. The build pull request
of the phase records the cold times (no cache restored) in the table below; the warm times follow
in a docs pull request after the build has run on `main`. The budget is the aim of phase P56
(`docs/specs/phases/P56-fifteen-minute-gate.md`); it is not a required check.

| Check | Build PR, cold | Warm |
|---|---|---|
| `gate` | 6.9 min | — |
| `test` | 12.9 min | — |
| `coverage` | 21.7 min (baseline measured: no cached baseline under the new key) | — |
| `ui` | 3.7 min | — |
| `slow-tests` | 2.8 min (not needed by the change) | — |
| `platforms / windows` | 29.7 min to the verdict (build 21.4, of it 17 compiling) | — |
| `platforms / macos` | 20.4 min to the verdict (build 13.6, of it 11 compiling) | — |

Cold times are of #116 at a374fad0 (3 Dec 2026, `ci` and `platforms` runs of that commit): every cache
key was new, so nothing was restored.

**Build caches.** Every cache is restored by every run and saved only by a push to `main`, a
manual run on `main` and the schedule; a pull request writes none. A manual run of `platforms` on
`main` is how the Windows and macOS caches are made between two schedules. The condition (`SAVES`) is written once in the actions, not
in the jobs: the setup action saves the Rust build cache (`save-if` of `Swatinem/rust-cache`), the
xtask binary (input `save-xtask`, passed only by the job `gate`) and the Linux packages, and the
ui action saves the pnpm store and the browsers, so a job cannot write a cache by passing the
wrong input. The input `cache-key` of the setup action is required. The keys are per job and OS:
`gate`, `test`, `coverage` and `slow` on Linux, and `<os>-build` for each OS and `<os>-checks` for those
that have checks (the job `shard` needs no build cache, and the job `ui` of an OS restores the
cache of its `checks`). Each key is a family of caches: the same job saves under a
new key whenever its inputs change, and the job `caches` prunes the entries it replaces (below).
`ci`, `platforms`, `pr` and `approval` set `CARGO_PROFILE_DEV_DEBUG` and
`CARGO_PROFILE_TEST_DEBUG` to `line-tables-only`, so a debug build carries line tables for
backtraces but no full debug information, which makes the build and its cache smaller;
`os-checks.yml` sets the same, because the `env` of its caller does not reach it. The root
`Cargo.toml` is unchanged: the profiles there stay as they were, so local builds and the release
profile are not affected.

**Coverage baseline.** `coverage` compares each crate with the merge base of the pull request and
`main`. A baseline is a cache entry per commit of `main`, with the key
`coverage-<tools hash>-<sha>`, the hash being that of `rust-toolchain.toml` and `gate/tools.toml`.
The job restores by the prefix `coverage-<tools hash>-`, so it finds the entries of earlier commits
too, and never one of another toolchain. The file in the entry is named by the commit, the
toolchain and the cargo-llvm-cov version (`xtask/src/checks/coverage/baseline.rs`) and holds its
commit and the numbers per crate. `coverage` takes the entry of the merge base; when that is not
cached, the entry of the nearest ancestor of the merge base that is (the fewest commits between
them, then the smaller sha). Only when no ancestor is cached does it measure the baseline of the
merge base in a temporary work tree. It does so after the head's export has been read
(`xtask/src/checks/coverage/mod.rs`), so the head's numbers are already in memory, and it builds in
the head's build directory: `CARGO_LLVM_COV_TARGET_DIR` when it is set, else `llvm-cov-target` in
cargo's target directory. Cargo reuses the dependencies the head built, so only the workspace
crates are compiled again. Only a push to `main` saves (`stores_head`, and the save step of the
job): its own entry and the ones it restored, pruned to the entry of `HEAD` and its nearest
ancestors, `KEEP` (30) entries in all. A pull request stores nothing. The verdict carries one of
three notes: the baseline is the merge base, from the cache; it is the nearest cached ancestor,
which the note names; or it is the merge base, measured, because neither it nor an ancestor was
cached.

**Runs of `ci`.** Each push to `main` has a concurrency group of its own, named by its commit, so
it starts at once and never waits for or cancels a run of `main` on another commit. A manual run
also has one group per commit and cancels nothing: it never waits for a run on another commit,
and it shares its group with the push of the same commit, so the later of the two waits for the
earlier. A pull request has one group per number, and a new push cancels its older run
(`.github/workflows/ci.yml:34`). Two runs of `main` may save the same build cache at the same
time; one save wins and the other is skipped, which is harmless. The last job of a run on `main` is
`caches`: it waits for every job that saves a cache and runs whatever they did, and for each family
of caches on `main` (`FAMILIES` in `xtask/src/caches.rs`: the Rust build caches per job and OS,
the xtask binary, the pnpm store and browsers, the Linux packages) it keeps the newest entry and
deletes the older ones (`cargo xtask prune-caches`), so a save removes the entry it replaces. The
caches of pull requests are not touched. The schedule run of `platforms` has the same job for the
caches of the OS jobs.

**Slow tests** are tests that take minutes, such as the map generator's parity and golden runs
(P08 spec §5.14). A test is slow when a segment of its name, the path nextest shows, starts with
`slow_`: `maps::parity::slow_recipes_match`, or every test in a module `slow_runs`. The nextest
profiles in `gate/nextest.toml` split the suite: `default` and `ci` leave the slow tests out, and
the profile `slow` runs only them, so every test runs in exactly one of `test` and `slow-tests`.
In CI the slow tests run in four jobs of `ci.yml` beside `gate`, `test` and `coverage`, so `gate`
does not wait for them (`cargo xtask gate --skip test,coverage,ui,slow-tests`):

- `slow-plan` decides whether the run needs the slow tests (the rule below), computes their input
  hash and, on a pull request that needs them, looks up a pass of that hash in the cache.
- `slow-build` builds the members with slow tests once into a nextest archive, lists their slow
  tests and writes a plan that holds the matrix of shards and the tests expected of each suite
  (`xtask/src/shards/plan.rs`). It does not run when the tests are not needed or the cache has a
  pass.
- `slow-shard` is a matrix job that runs one shard from the archive, through the environment
  `SHARD_ARCHIVE`, `SHARD_PROFILE`, `SHARD_FILTER` and `SHARD_PARTITION` of its matrix entry: each
  heavy test alone, and `SLICES` (`xtask/src/shards/mod.rs`, now 2) slices of the rest, split by
  nextest's `--partition`. `platforms` uses the same shard code for its suites (below). The heavy tests are the test group `slow-heavy` in `gate/nextest.toml`: the tests
  that take minutes, such as the map generator's parity, resolution and golden parts. A new
  multi-minute test is added to the filter of the override there. The number of shards varies
  with the tests, so `slow-shard` is not a required check.
- `slow-tests` is the required check. It gathers the plan, the job results, the expected tests
  and every shard's JUnit into one verdict: it passes when the tests are not needed, when the
  cache has a pass, or when every expected test ran once and passed; a failed or cancelled job, a
  missing report, or a missing or duplicate test fails it. It writes the table `### Tests` to the
  job summary, one row per test with the columns Suite, Test, Shard and Result.

Locally, `cargo xtask gate` runs `slow-tests` in one nextest run. The heavy group runs alone and
takes every thread (`threads-required`), so it does not oversubscribe the machine.
`coverage` uses the profile `default` and so measures without the slow tests. A test that is not
slow has no name segment that starts with `slow_`, or `test` would leave it out.

`ac-trace` adds a result column to its table when nextest wrote reports: it merges the report of
the profile `ci` (`default` locally) with that of `slow`, so a criterion proven only by a slow
test shows `pass` or `FAIL` from the slow run. A report that is missing adds nothing, so a slow
test that did not run shows `–`; no pass is ever claimed that did not happen. `cargo xtask gate`
runs `ac-trace` after `test` and `slow-tests` for that reason. In CI, `ac-trace` runs in the job
`gate`, which has neither `test` nor `slow-tests` (their reports stay in their own jobs), so its
table has no result column. The verdict never depends on the column, because `test` and
`slow-tests` fail for a failing test; the `slow-tests` summary shows the slow results.

On a pull request, `slow-tests` runs the slow tests only when the pull request can change their
outcome, and prints the reason when it runs them (`slow tests needed: <reason>`). A workspace
member has slow tests when a `.rs` file of it has a `#[test]` function `slow_*`, a `mod slow_*`,
a macro invocation with a name `slow_*` in its tokens (such as `proptest!`) or the file name
`slow_*.rs`; the files are parsed with `syn`, so a comment, a string or a helper function that
contains `slow_` does not count, and a file that does not parse counts. The crate `xtask` itself
never counts. The first of these decides:

1. The pull request changes, since its merge base, a file of a member with slow tests, of a member
   such a member depends on, a file such a member includes by literal path (`include_bytes!`,
   `include_str!`, `include!` or `#[path = "…"]`, resolved against the folder of the file that
   holds it, found with `syn`; a non-literal argument such as `concat!(env!(…))` is ignored), or
   one of `rust-toolchain.toml`, `.cargo/`, `.config/nextest.toml` and `gate/nextest.toml` (the
   compiler, cargo and the nextest profiles that pick the slow tests).
2. The root `Cargo.toml` changes, compared with the base commit (the tip of the base branch the
   CI checkout merges the pull request into), outside the paths in `manifest::IGNORED`
   (`xtask/src/checks/slow/manifest.rs`: members, dependency versions, lints, metadata and the
   descriptive `workspace.package` keys). The rest of the manifest (the resolver, the edition,
   profiles, patches, unknown tables) counts; a manifest that does not parse counts.
3. `Cargo.lock` or any `Cargo.toml` (also one of a member without slow tests) changes and the
   build graph of a member with slow tests differs between the base commit and the checkout
   (`xtask/src/checks/slow/graph.rs`). The graph is read from cargo's resolved graph,
   `cargo metadata --format-version 1 --locked`: every package reached from the member over the
   edges of `resolve.nodes` (every kind and target), with name, version, source (the folder of a
   path package relative to the workspace root, absolute outside it) and the features cargo turns
   on in it. That resolution is the one of the whole workspace, a superset of what the build of the
   slow tests with `-p` turns on, so a change that matters to that build is always seen: a
   feature another member turns on in a shared dependency is in its features, and an optional
   dependency such a feature turns on is an edge, so it is reached. Features are compared as
   cargo metadata reports them, one union per package over host, build-dependencies and all
   targets, so a feature that moves between those units without changing the union is not seen;
   and a path package outside the workspace is compared by name, version and features only, its
   files are not watched. The slow tests on the push to `main` catch both. The base commit is
   checked out, not built, in a temporary work tree. A `cargo metadata` that fails on either
   side, a base commit that cannot be checked out, or a member with slow tests that is new,
   counts. The base commit, not the merge base, so that what the base branch changed since the
   pull request left it does not count as the pull request's.

**Input hash and cache.** When a pull request needs the slow tests, `slow-plan` also computes the
SHA-256 of a sorted text of every input that can change their outcome
(`xtask/src/checks/slow/hash.rs`), one line per input: `version` (`HASH_VERSION`, raised whenever
the scheme or the way the tests are built and run changes); `blob <path> <git blob id>` for every
file at `HEAD` under each member with slow tests and each member they depend on, every file they
include by literal path, `ALWAYS` (`rust-toolchain.toml`, `.cargo/`, `.config/nextest.toml`,
`gate/nextest.toml`) and the CI files that build and run the tests (`ci.yml`,
`.github/actions/setup/`, `.github/actions/xtask/`); `manifest`, the root `Cargo.toml` without
the `manifest::IGNORED` paths in a canonical order; `graph`, every entry of the build graph of
each member with slow tests; `tool cargo-nextest <pin>` from `gate/tools.toml`; and `runner`
(`RUNNER_OS`, `RUNNER_ARCH`). A pass is a marker of a few bytes of JSON (the run, the commit and
the number of tests) that `slow-tests` stores with `actions/cache/save` under the key
`slow-pass-<hash>` after a full pass. A later pull request with the same hash finds the key,
skips `slow-build` and `slow-shard`, and `slow-tests` reports the pass of the earlier run. GitHub
lets a pull request read the caches of its own ref and of `main` and write only its own, so a pull
request reuses its earlier passes and those of `main`; the marker is not a build cache. When the
hash cannot be computed, the tests run without a cache.

The slow tests never run from the cache on a push to `main` or a manual run: they always run and
store their hash. `platforms` has no `slow-plan` and no pass marker: the job `build` of an OS
decides by the rule below and plans the slow shards itself. A local `cargo xtask gate` always runs
them.

A change to the rest of the gate, to `xtask/` or to the workflows does not count, and `Cargo.toml`
and `Cargo.lock` do not count by changing alone: a new member, or a dependency that no member with
slow tests reaches, leaves the slow tests out. Otherwise `slow-tests` is reported as not needed,
with the reason, without building anything. The job `slow-tests` runs and reports on every pull
request either way (`if: always()`), so the required check is never missing. A push to `main`, a manual run and
the `platforms` schedule always run the slow tests; so does `cargo xtask gate` outside CI, unless
the change touches no code (the rule below). Inside a CI job, `cargo xtask gate` hands
`slow-tests` the event, so on a pull request, a `platforms` run started by a label included, the
rule above decides, with one exception: a run with `--every` (only `release.yml` sets it) runs
the slow tests whatever the change touches, as it runs every check.

**Windows and macOS** are checked on every pull request that touches code (the rule of "Pull
requests that change no code" below, decided by `cargo xtask platforms`), weekly, on a label and on
demand. They are not required checks, so a pull request does not wait for them; the watch reports
them before and after the merge (`cargo xtask pr-watch <n> --after-merge`). The runners are
`windows-latest` and `macos-latest` (Apple silicon), and `macos-15-intel` only on demand. Each OS
is one call of the reusable workflow `os-checks.yml` from `platforms.yml`, so no OS waits for another, and the
release workflow (P49) calls the same workflow for each of its OSes with the input `every`. The
call has five jobs, shown as `platforms / <os> / …`:

- `build` builds the tests once on the runner: one nextest archive of the tests and the slow tests,
  one of the engine tests, and the xtask binary. It lists the tests from the build it just made
  (no archive is extracted to be listed), runs the doc tests of `test` on that build (the same
  selection and features, so only rustdoc compiles; nextest cannot run them), plans the shards
  (the code of the slow chain, `xtask/src/shards/`) and hands the archives and the plan on as
  artifacts, the engine archive apart. Every leg runs `build`, so every leg runs the doc tests. A
  failing doc test does not fail `build`, so the shards still run: its outcome goes into the plan,
  and the verdict judges it with `test`.
- `shard (<entry>)` runs one slice of the archive, extracted into the workspace at the path it
  was built in (tests start binaries from the paths compiled into them), with at most
  `shards` of them at once per OS (`max-parallel`, the field of `PLATFORMS` in
  `xtask/src/platforms/mod.rs`). An entry is a heavy slow test alone, a slice of the other slow
  tests, a slice of `test` or the engine tests, in this order, so the longest jobs start first. A
  shard builds nothing, has no build cache and installs only nextest at its pin; the entries whose
  tests run cargo (`test` and the engine tests) also get the toolchain and the history, and only
  the engine's shard downloads the engine archive.
- `checks` runs the checks that read what the compiler builds on the machine, `clippy`, `lints`
  and `ac-trace` (`gate-checks`), where the platform has any; the Intel runner and the release's
  Linux have none.
- `ui` runs the `ui` check where the platform has it (from P11).
- `verdict` runs on Linux and always runs. It judges the results of the four jobs, the plan and
  the JUnit of every shard, and writes the same `### Tests` table as `slow-tests`: it fails when a
  job failed, a planned test is missing, ran twice or failed, or the doc tests failed or have no
  outcome in a plan that runs `test`.

The Intel runner (`macos-intel`) runs `test` and `slow-tests` only. The triggers: every push to a pull request that
touches code (the job `select` picks `windows` and `macos` when the run's scope runs any of their
checks; a newer push cancels the older call of the same pull request and OS); Monday 04:00 UTC for
`windows` and `macos`; the label `windows` or `macos` added to a PR (each label runs its own OS,
also for a change that touches no code); a manual run with the inputs `windows` and `macos` (on by
default) and `macos_intel` (off). A job `select` runs `cargo xtask platforms` (the table
`PLATFORMS` with each OS's runner, checks, shards and browsers folder) and the matrix job
`platform` makes one call per selected OS. A run started by one label therefore has no skipped job
of the other OS; such a job would show as skipped under the same name and cover the real check of
the other run on the PR. Any other label skips `select` and costs nothing. The rule for pull
requests that change no code (below) does not apply there: a label or a manual run is a deliberate
request, and the input `every` of `os-checks.yml` does the same for a release run. Only the
schedule and a manual run on `main` save the build caches of an OS (keys `<os>-build` and
`<os>-checks`, see "Build caches"), and their last job `caches` prunes the entries they replaced;
a pull request restores them and saves nothing. Pull requests from forks
get no status.

The PR page shows the jobs of one `platforms` run per commit, and every label starts a run, so each
call also writes its result as the commit status `platforms result / <os>` on the PR's head commit
(the input `status`, set only for a pull request of this repository): `pending` first, then
`success` or `failure` from the `verdict`, or `error` when the verdict did not run to its end; a
call that a newer one cancels writes nothing. That way no OS's result is hidden. The full test
suite is `test` and `slow-tests` together; `release.yml` runs both on all four runners before every
release (`docs/release.md`). These runs are not required checks. A red run is fixed before the next
release; it is listed in `docs/status.md` under "Needs Jann" until then. `lints` and `ac-trace` run
there too because they read what the compiler builds on the machine they run on, and code behind
`#[cfg(windows)]` or `#[cfg(target_os = "macos")]` is only built there.

### Release workflows

Two workflows build the release (`docs/release.md`). Neither is a required check.

| Workflow | Triggers | Cost |
|---|---|---|
| `release-plz.yml` | push to `main`; push to the branch of a release PR | one short Linux job per run, but each push to `main` also re-runs the release PR's full PR checks (`ci`, `pr`, `approval`), up to twice, the first run cancelled but billed; the release PR's jobs share one concurrency group |
| `release.yml` | tag `v*`; label `release`; manual run | the test suite on four runners, then three builds; the dry run costs the same without `publish` |

The label `release` on a PR runs the dry run of `release.yml`: everything but `publish`, with the
files kept as a workflow artifact. Any other label skips at the job `plan` and costs nothing.
`release.yml` tests every OS through the reusable workflow `os-checks.yml` (the jobs of
`platforms.yml`, one call per entry of `xtask platforms --all`) with its input `every`, which
passes `--every` to its build (and so its doc tests) and checks: `--every` runs each selected check whatever
the change touches, so the rule for pull requests that change no code (below) never applies
there. A call fails when its verdict fails, and the release's `build` waits for every call. No
call of a tag saves a build cache (a manual dry run on `main` does): Windows and macOS restore
what the `platforms` schedule saved, Linux
restores `ci`'s `test` and `gate` caches, which `main` saves, and Intel macOS builds cold. `ac-trace` on a tag ref (`refs/tags/v*`) checks the tags
against the umbrella without a phase, because a tag has no `phase/` branch. The release PR's body
is written by release-plz (`pr_body` in `release-plz.toml`) with the six sections of the PR
template, so `pr-body` passes. Only the release App creates a `v*` tag
(`gate/ruleset-tag-creation.json`, `docs/release.md` §4).

`cargo xtask gate` runs every check except `pr-body`, `pr-title` and `approval` locally, on
Windows and Linux, with the same results as CI (`commit-msg` checks the commits since `main`).
`slow-tests` runs the slow tests there whenever the change touches code, so the local gate is
never more lenient than CI. The rule for pull requests that change no code (below) applies
locally too, judged on the working tree: the current branch and every path changed since the merge
base with `origin/main`, committed or not, untracked files included, so uncommitted code always
counts. Claude runs the gate before claiming a phase is done.

### Pull requests that change no code

A pull request that changes only paths no check reads needs only `commit-msg`; every other check
is reported as not needed. `cargo xtask gate` decides, inside the job that always runs and
reports, so a skipped check is never a missing required check. It reads `gate/code-paths.toml`,
which holds two lists of globs. A path is non-code when it matches the first list and not the
second. The first list:

- `docs/**`
- `research/**`
- `design/**`
- `README.md`
- `CLAUDE.md`
- `.claude/**`

The second list is the paths that are code although the first list matches them. It wins in any
folder, and it ignores letter case, because the tool configs are found in any case:

- `docs/specs/00-umbrella.md`
- `docs/gate.md`
- `**/*.ts`
- `**/Cargo.toml`
- `**/Cargo.lock`
- `**/rust-toolchain`
- `**/rust-toolchain.toml`
- `**/clippy.toml`
- `**/.clippy.toml`
- `**/rustfmt.toml`
- `**/.rustfmt.toml`
- `**/.cargo/**`
- `**/.gitignore`
- `**/.gitattributes`
- `design/theos-ui/**`

The file `gate/code-paths.toml` itself is always code, whatever the lists say, so a pull request
cannot make its own change to the lists skip the tests that guard them.

Every other path is code: `CONTRIBUTING.md`, `.github/**`, `gate/**`, `xtask/**`, and every new
folder or root file, until someone lists it in a protected PR. The rule, in this order: a branch
called `phase/…` runs every check, because `ac-trace` reads the phase from the branch. Changed
paths that cannot be listed (a missing commit, git failing) run every check, with a note, and so
does no changed path at all. Only non-code paths run `commit-msg` and nothing else. Only non-code
paths and gate documents, at least one of them a gate document, run the checks of the next
subsection. Anything else runs every check. The changed paths are those of the whole pull
request since its merge base with `main`, never those of the last push or of its base, and a
rename counts as a deletion and an addition. The base is not used because a base change starts no
`ci` run, so a verdict made against an old base could stay green. A push to `main`, a manual run,
a `platforms` run started by a label and a detached head have no rule: every check runs. Every
doubt adds checks; none removes one.

A non-code change cannot alter a skipped check, because no check reads such a path. This is what
each check reads, with the place in the code:

| Check | What it reads | Why a non-code path cannot change its verdict |
|---|---|---|
| `fmt` | the workspace `.rs` files (`xtask/src/checks/cargo_cmds.rs:40`) | no non-code path is Rust code |
| `clippy` | the workspace, and by `include_str!` the umbrella (`xtask/src/umbrella.rs:287`) and the PR template (`xtask/src/checks/pr_body.rs:129`, `xtask/tests/pr_body.rs:10`) | the umbrella is always code, and `.github/**` is code |
| `test`, `coverage` | `docs/gate.md` (`xtask/tests/settings.rs:79`, `xtask/tests/workflows.rs:1411`, `xtask/tests/approval.rs:579`), `CONTRIBUTING.md` (`xtask/tests/commit_msg.rs:436`), the workflows, and the files `clippy` includes; no crate takes a doc file into its docs (no `doc = include_str!`), so no doc test reads one | `docs/gate.md` is always code, and the others are code |
| `docs` | the workspace sources, through rustdoc (`xtask/src/checks/cargo_cmds.rs:150`) | no non-code path is Rust code |
| `deny` | the Cargo files, `deny.toml` and the advisory database (`xtask/src/checks/cargo_cmds.rs:159`) | Cargo files and `deny.toml` are code; a new advisory is not caused by the pull request and shows at the next code PR and the next push to `main` |
| `engine-free` | `cargo metadata` and `gate/engine-crates.toml` (`xtask/src/checks/engine_free.rs:42`) | both are code |
| `lints` | every file name, for `Cargo.toml` and the tool configs in any folder (`xtask/src/checks/lints/config_files.rs:168`, `:243`), and the mirrored files of `gate/` (`:39`) | those names are always code, whatever the folder and the case |
| `ac-trace` | the umbrella (`xtask/src/umbrella.rs:20`), every `.ts` file (`xtask/src/checks/ac_trace/mod.rs:311`, `:328`) and the branch (`:259`) | the umbrella and `.ts` files are always code, and a `phase/` branch runs every check |
| `tools` | `gate/tools.toml` (`xtask/src/tools.rs:21`) | code |
| `ui` | `editor-ui/**`, `editor-ui/e2e/ipc/*.json` and the design system `design/theos-ui/**`, which the UI imports (`xtask/src/checks/ui.rs`) | all of it is code: no path of `editor-ui/` is in the first list, and `design/theos-ui/**` is in the second |
| `slow-tests` | its own changed-paths rule (`xtask/src/checks/slow/mod.rs`: `needed_by`, `ALWAYS`) | it only watches workspace crates, the files listed there and the root manifest and build graph rules above |

`commit-msg` always runs. `pr-title`, `pr-body` and `approval` always run too, in jobs of their
own that the rule does not touch. They read the pull request, and the files they read are code:
`pr-body` reads `.github/pull_request_template.md`, and `approval` reads
`gate/protected-paths.toml` and `gate/repo-settings.toml` of the base commit. The tests
`gate_md_lists_the_code_paths_of_gate_toml` and
`gate_md_explains_every_check_a_docs_change_skips` keep the lists and the table in step with
`gate/code-paths.toml` and with the checks.

### Pull requests that change only gate documents

Two documents are code, but only the gate's own checks and tests read them. `gate/code-paths.toml`
lists them as `gate_docs`, which match exactly as written, letter case included
(`xtask/src/code_paths.rs:90`):

- `docs/specs/00-umbrella.md`
- `docs/gate.md`

They stay in the second list of the subsection above, so every other rule treats them as code.
The rule is decided after the one above (`decide`, `xtask/src/scope.rs:107`), so a pull request
without a gate document stays a pull request that changes no code. A pull request or a local
branch that is not a `phase/` branch, whose changed paths are all non-code or gate documents, at
least one of them a gate document, runs `commit-msg`, `lints`, `ac-trace` and `test`. It also runs
`tools`, which installs what they need (`xtask/src/scope.rs:28`). `test` tests the gate package
only: `cargo nextest run -p xtask --locked` with the profile `ci` in CI and `default` locally,
then `cargo test --doc -p xtask --locked` (`xtask/src/checks/cargo_cmds.rs:86`). The summary
says so with the note "test: the gate package only (gate documents changed)". Every other check is
reported as not needed, with the reason "the change touches only non-code paths and gate
documents, which only the gate's own checks and tests read (docs/gate.md §1)"
(`xtask/src/scope.rs:24`).

The jobs: `test` builds only xtask and installs no GUI packages, because `cargo xtask needs` knows
that `test` under this rule builds no Tauri crate (`xtask/src/needs.rs:34`). `gate` still installs
them and checks the whole workspace, because `lints` and `ac-trace` read the shared view of the
workspace (`xtask/src/view/`), and `ac-trace` collects tags from every crate. `coverage` and `ui`
report not needed, as on a pull request that changes no code. Every job still runs and reports, so
no required check is missing.

Only xtask reads a gate document. The test `no_member_but_xtask_reads_a_gate_document`
(`xtask/tests/gate_doc.rs`) keeps that true: it fails when a `.rs` file of another workspace member
includes a gate document or has a string literal that ends with its path or is its file name
(`xtask/src/gate_doc_readers.rs:102`). This is what each skipped check reads, and why a change to a
gate document cannot change its verdict:

| Check | What it reads | Why a gate document cannot change its verdict |
|---|---|---|
| `fmt` | the workspace `.rs` files (`xtask/src/checks/cargo_cmds.rs:40`) | a gate document is not Rust code |
| `clippy` | the workspace, and by `include_str!` the umbrella (`xtask/src/umbrella.rs:287`) | the include is in xtask's tests (`#[cfg(test)]`, `xtask/src/umbrella.rs:281`) and holds the umbrella as a string; a change of its text cannot break compilation or a lint, and `test` runs those tests |
| `docs` | the workspace sources, through rustdoc (`xtask/src/checks/cargo_cmds.rs:150`) | a gate document is not Rust code, and no crate takes one into its docs (no `doc = include_str!`) |
| `deny` | the Cargo files, `deny.toml` and the advisory database (`xtask/src/checks/cargo_cmds.rs:159`) | none of them is a gate document; a new advisory is not caused by the pull request and shows at the next code PR and the next push to `main` |
| `engine-free` | `cargo metadata` and `gate/engine-crates.toml` (`xtask/src/checks/engine_free.rs:42`) | neither is a gate document |
| `coverage` | the line coverage of the workspace's tests, and the baseline of the merge base (above) | no member but xtask reads a gate document, so the tests of the others run the same lines; xtask's tests that read one run in `test`, and the push to `main` measures the merged commit again |
| `ui` | `editor-ui/**` and the design system `design/theos-ui/**` (`xtask/src/checks/ui.rs`) | neither gate document is in those folders |
| `slow-tests` | its own changed-paths rule (`xtask/src/checks/slow/mod.rs`: `needed_by`, `ALWAYS`) | xtask never counts, no member with slow tests reads a gate document, and neither document is one of the paths it watches |

`pr-title`, `pr-body` and `approval` run as on every pull request, in jobs the rule does not touch.
The tests `gate_md_lists_the_gate_documents_of_gate_toml` and
`gate_md_explains_every_check_a_gate_document_change_skips` keep the list and the table in step
with `gate/code-paths.toml` and with the checks.

## 2. Lints (`gate/lints.toml`, mirrored into `Cargo.toml`)

At least: `unsafe_code = "forbid"`, `missing_docs = "deny"`, `clippy::all` and
`clippy::pedantic` as warnings (errors under `-D warnings`), `clippy::unwrap_used`,
`clippy::expect_used`, `clippy::panic`, `clippy::todo`, `clippy::unimplemented`,
`clippy::dbg_macro`, `clippy::print_stdout`, `clippy::print_stderr` denied outside tests and
binaries' `main` (use `#[expect(…, reason = "…")]` where one is justified). Four lints guard the
others: `unexpected_cfgs` is forbidden, and `clippy::allow_attributes`,
`clippy::allow_attributes_without_reason` and `clippy::ignore_without_reason` are denied (derives
such as clap's allow the lint groups that contain them, so they cannot be forbidden). `lints`
refuses every `allow` and `warn` attribute in our code, and every `allow` or `expect` that names
one of the four or the groups `clippy::pedantic` and `clippy::restriction` that contain them. It
also asks for a reason on every `#[expect]` and `#[ignore]`, also where clippy does not look, so
none of the four can be switched off. The result: no `#[allow]` or `#[warn]` anywhere, a reason
on every `#[expect]` and `#[ignore]`, and no unknown cfg name. Lint levels live only in
`gate/lints.toml`. P00 writes the final list; later changes need approval.

## 3. Thresholds (`gate/thresholds.toml`)

| Item | Start value |
|---|---|
| Line coverage, library crates | 80 % |
| Line coverage, binary crates (`theos`, `theos-mcp`, `theos-editor`) | 60 % |
| Largest allowed drop of a crate below `main` | 1.0 percentage point |

Raising a floor is welcome and still a protected change. Lowering one is never done to make a PR
pass.

## 4. Acceptance-criterion tags

A test proves a criterion by a comment directly above it:

```rust
// AC: CE-09.1
#[test]
fn imported_records_round_trip_byte_for_byte() { … }
```

Several: `// AC: CE-09.1, CE-09.3`. TypeScript tests use the same comment. Criteria are defined
only in `docs/specs/00-umbrella.md`.

## 5. Protected paths — Jann approves

- `CLAUDE.md`, `.claude/**`, `CONTRIBUTING.md`
- `docs/**`, except `docs/plans/**` and `docs/status.md`
- `.github/**`, `gate/**`, `xtask/**`, `deny.toml`, `rust-toolchain.toml`, `.cargo/**`
- `CHANGELOG.md`, `release-plz.toml`, `cliff.toml` (so every release PR waits for Jann)
- `design/**`
- the `[workspace.lints]` table of the root `Cargo.toml` (checked by `lints`)

Flow: CI adds the label `needs-jann` to such a PR and `approval` fails. Jann reviews and adds the
label `approved`; the check re-runs and auto-merge completes. Only Jann adds `approved`.
`needs-jann` stays on: CI adds it back, and removing it only starts another run.

Crate-level READMEs and rustdoc are not protected; they are reviewed in the phase reviews.

## 6. Merging

- Squash merge only, linear history, branch deleted after merge.
- Branches must be up to date with `main` before merging.
- No direct pushes, force pushes or deletions on `main`, for administrators too.
- Claude enables auto-merge on its PRs that do not touch protected paths; the PR merges when all
  checks pass.
- Release PRs are merged by Jann only. Tags are created only by the release pipeline
  (`docs/release.md`); nobody creates, moves or deletes a tag by hand. Two rulesets hold this for
  `v*` tags. `gate/ruleset-tags.json` has the rules `update` and `deletion` and no bypass actor.
  `gate/ruleset-tag-creation.json` has the rule `creation`, and the release App is its only bypass
  actor. They are two rulesets because a bypass actor bypasses every rule of its ruleset.

## 7. Process requirements outside CI

- Every phase follows `.claude/skills/theos-phase/SKILL.md`.
- The final whole-branch review loops until a fresh reviewer reports nothing worth fixing; every
  finding is fixed or ruled, and after 5 rounds a last fix wave and a targeted review end it as
  best effort (CLAUDE.md, decision 0005).
- The PR description carries the final review summary, every ruling Claude made, and the open
  findings of a loop that hit its cap.
- A PR that touches protected paths lists every protected path it changes, including those its
  review fixes changed; Jann's approval covers them (decision 0006).
