# Platform labels and the slow tests — design

Gate change, not a phase. Branch `gate/platform-labels-and-slow-tests`, one PR ending `(gate)`.
It touches protected paths (`.github/`, `xtask/`, `docs/`), so it waits for Jann.

## Why

1. **Labels.** A PR labelled `windows` and `macos` shows one OS as "skipped" while it runs. Each
   label starts its own `platforms` run, and every run lists all three jobs; the jobs it does not
   run are reported as skipped. The PR shows one entry per check name, so a skipped entry of one
   run covers the real job of the other (P34: run 46164661989 ran `macos`, the PR showed it
   skipped). A red run can hide behind it.
2. **Slow tests.** `gate` takes about 30 min when the slow tests run, against 5–17 min for the
   other jobs. Any change to the root `Cargo.toml` or `Cargo.lock` runs them, and almost every
   phase changes those. P11 added the Tauri crates, which `theos-maps` never uses, and still paid
   the full time.

**Goal:** both OS checks visible and truthful on a PR; the slow tests run on a PR only when the
change can alter their outcome. **Non-goals:** speeding up the slow tests themselves, splitting
them into their own CI job (Jann's choice: approach A only). **Anti-goal:** a dependency change that
can alter a slow test's outcome slips through unrun.

## Approaches (picked: A for the slow tests)

Labels — one sensible way (below). Rejected: a run that reads all labels of the PR restarts the
OS that already runs (Windows: 58 min); one workflow file per OS still leaves skipped jobs that
collide by name.

Slow tests:
- **A. Ask cargo what changed (picked).** Compare the dependency tree of every member with slow
  tests at the merge base and the head; manifest changes outside it stop counting.
- B. Slow tests off PRs (main, weekly, `slow` label). Rejected: a dependency bump that breaks the
  goldens turns `main` red after merge.
- C. Own parallel job. Rejected for now: shorter `gate` but just as many runs and more build minutes.

## Design

### 1. `platforms`: only the jobs a run runs

- A job `select` (Linux, seconds) writes the list of OS entries as JSON to its output: the label
  of a `pull_request` `labeled` event → that one OS (any other label → empty list); the schedule →
  `windows`, `macos`; a manual run → the inputs ticked (`macos-intel` only there, as today).
  The label name reaches the script through `env`, never through an expression in `run:`.
- One job with `strategy.matrix.include: fromJSON(needs.select.outputs.matrix)` and
  `name: ${{ matrix.name }}`, so the check names stay `platforms / windows`, `platforms / macos`,
  `platforms / macos-intel`. Each entry carries its runner, cache key, Playwright browser path and
  the `--only` list of checks (`macos-intel`: `test,slow-tests`, no UI).
- The job runs only when the list is not empty (`if:` on the matrix job); an empty list leaves one
  skipped entry under the matrix job's static name, which collides with no OS check.
- Concurrency per entry: `platforms-<PR or run id>-<name>`, cancel in progress on a PR, as today.
- Caching and its rules (save on schedule only) unchanged.

### 2. `slow-tests`: the build graph decides, not the manifest file

On a pull request the slow tests run when one of these holds (else "not needed", with the reason):

1. A file of a member with slow tests, or of a member it depends on, changed (as today), or a
   file such a member includes by literal path (`include_bytes!`, `include_str!`, `include!`,
   `#[path]`, found with `syn`; a non-literal argument is ignored).
2. One of `rust-toolchain.toml`, `.cargo/`, `.config/nextest.toml`, `gate/nextest.toml` changed (as
   today, minus `Cargo.toml` and `Cargo.lock`).
3. **New:** the build graph of a member with slow tests differs between the base commit and the
   checkout. Read from cargo's own resolved graph: `cargo metadata --format-version 1 --locked`
   (via the `cargo_metadata` crate), `resolve.nodes`, walked from the member's package id over
   every dependency edge. The compared set has one entry per package reached: name, version,
   source (a path package as its folder relative to the workspace root, a path outside the root
   absolute) and the features cargo enabled for it. `cargo metadata` unifies features over the
   whole workspace with dev-dependencies, the way `nextest run --workspace` builds the slow
   tests, and an optional dependency that another member's feature turns on is an edge of the
   graph, so it is reached. Features are compared as `cargo metadata` reports them: one
   union per package over host, build-dependencies and all targets, so a feature that moves
   between those units without changing the union is not seen, and a path package outside the
   workspace is compared by name, version and features only, its files are not watched. The slow
   tests on the push to `main` catch both.
   The comparison runs only when a `Cargo.toml` (root or member) or `Cargo.lock` changed; the
   base side is `pull_request.base_sha` (the tip CI merges into), checked out in a temporary
   detached work tree that is removed afterwards. Probe: 0.9 s, 136 packages for `theos-maps`.
   *Pivot in the final review (directive 3):* the first build compared `cargo tree` text, and
   three reviews in a row found packages or features it missed (workspace feature unification,
   vendored path copies, optional dependencies enabled by another member). The resolved graph
   of `cargo metadata` replaces it.
4. **New:** the root `Cargo.toml` differs outside the parts that cannot change a test outcome,
   compared with the `toml` crate on both sides: `workspace.members`, `workspace.exclude`,
   `workspace.dependencies` (covered by 3), `workspace.lints` (checked by `lints`),
   `workspace.metadata` (data for tools, which no build of the slow tests reads) and the
   metadata keys of `workspace.package` (`version`, `repository`, `license`, `description`,
   `authors`, `homepage`, `readme`, `keywords`, `categories`, `publish`). Everything else counts,
   so a new or unknown table runs the slow tests (safe by default), e.g. `[profile.*]`,
   `[patch]`, `edition`.
5. A member with slow tests is new at the head, or `cargo metadata` or git fails on either side → needed,
   with the reason (safe by default).

**Which members have slow tests** (fixes the false match `slow_alias` in `theos-vcs`): parsed with
`syn`, a member has slow tests when one of its `.rs` files is named `slow_*.rs`, declares a
`mod slow_*`, or has a function `slow_*` with an attribute whose last path segment is `test`. The
gate's own package stays excluded. A file that does not parse counts (safe by default).

Push to `main`, manual and scheduled runs, and the local `cargo xtask gate` keep their rules.

### Docs

`docs/gate.md` §1 (slow-tests rule, platforms triggers) and the header comments of
`platforms.yml` and `xtask/src/checks/slow.rs` describe the new rules.

## Left to the builder

Module split inside `xtask/src/checks/` (directive 1: one job per module, e.g. `slow/tree.rs`,
`slow/manifest.rs`, `slow/members.rs`), the exact `select` script (shell + `jq`, or an `xtask`
subcommand if that fits the existing cached-xtask pattern better), and the tests: unit tests
for the manifest comparison and the member detection, a git-fixture test for the tree comparison.

## Calls I made (check these)

- Design doc here, in `docs/superpowers/specs/`: no phase owns this change, and phase folders are
  for phases. Its plan goes to `docs/plans/gate-platform-labels-and-slow-tests.md`.
- Root `Cargo.toml`: a deny-list of what does *not* count, so anything new counts.
- `cargo metadata` only when a manifest or the lock file changed, so other PRs pay nothing extra.
