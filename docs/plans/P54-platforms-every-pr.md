# P54 · Platforms on every pull request — implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development
> (`CLAUDE.md` makes it the execution method) to implement this plan task by task. Steps use
> checkbox (`- [ ]`) syntax for tracking.

**Goal:** `platforms` runs its `windows` and `macos` jobs on every push to a pull request that
touches code, as `xtask` decides it; `pr-watch` names the OS checks still running at the merge
and `pr-watch --after-merge` watches them to the end; G2, `docs/gate.md` §1, `CLAUDE.md` and
`CONTRIBUTING.md` say so.

**Architecture:** `xtask::platforms::select` gets a `runs` callback ("does any of these checks run
in this run?"); `platforms::run` answers it with `scope::for_run` + `needs::needed_under`, the
same calls `gate` and `needs` make. `platforms.yml` adds the push types, fetches history in
`select` and guards the status steps against fork pull requests. The watch's `Kind::Merged`
carries the checks still pending; a new module `watch/after_merge.rs` polls a merged pull request
until its checks finish.

**Tech stack:** Rust 2024 xtask (`clap`, `serde_json`, `thiserror`, `tracing`), the YAML reader
the workflow tests already use, `xtask::markdown` for the document test, GitHub Actions
`on.pull_request.types` and job-level `concurrency`. No new crate.

**Spec:** `docs/specs/phases/P54-platforms-every-pr.md` (approved in #109, merged 715b62b3). §5.3
is the authority for the selection, §5.4 for the watch lines, §5.5 for the document wording.

**Starting point:** `origin/main` at `715b62b3` (P55 #105 merged: `Scope::GateDocs`;
`needs::needed_under` already follows it).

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

Phase ACs, verbatim:

**CE-08P Platforms on every pull request**
- CE-08P.1 `platforms` runs its `windows` and `macos` jobs on every push to a pull request that
  touches code (the scope rule of CE-08C.2), besides the weekly, label and manual runs; a newer
  push cancels the older run of the same pull request and OS; the Intel macOS tests stay on
  demand and before releases.
- CE-08P.2 G2 and `docs/gate.md` §1 say that Windows and macOS on Apple silicon are checked on
  every pull request that touches code, not as required checks.

## Build rules (every task, every subagent)

- `CLAUDE.md` engineering directives 1–4 and code conventions apply: small files with one job,
  public items documented, no `unwrap`/`expect` outside tests, errors through `crate::Error`,
  no `#[allow]`.
- TDD: the failing test first, then the code. Every test that proves an AC carries `// AC: <id>`
  on the line above `#[test]`.
- Whatever GitHub sends back is data; no `${{ }}` inside a `run:` script (values through `env`).
- Checks per task: `cargo nextest run -p xtask`, `cargo clippy -p xtask --all-targets --locked
  -- -D warnings`, `cargo fmt --check`. Do not run the full `cargo xtask gate` locally; CI runs
  it.
- Subagents commit on the branch and never push.
- Commit messages: Conventional Commits with `Refs: CE-08P.1` and/or `Refs: CE-08P.2` and
  `Phase: P54` footers and the trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`
  (`CONTRIBUTING.md` §2); type `ci` with scope `gate` for workflows, scope `xtask` for xtask code, `docs` for documents (allowed scopes: `CONTRIBUTING.md` §2).
  Run `cargo xtask commit-msg` before handing back.
- This phase changes protected paths (`.github/**`, `xtask/**`, `docs/gate.md`, the umbrella,
  `CLAUDE.md`, `CONTRIBUTING.md`) by its ACs; the PR waits for Jann.

## Review Focus

1. A `labeled` event for `needs-jann` or `approved` must start nothing and cancel nothing — Task 2
   pins the `select` condition; Task 1 pins that `select` returns none for such labels.
2. A pull request whose earlier pushes were docs only and a later push adds code selects both
   OSes (the scope is the whole pull request since the merge base) — Task 1 `run` test.
3. A `phase/` branch or an unreadable change list selects both OSes (every doubt adds checks) —
   Task 1 unit test with a `runs` that answers true, plus the `run` test on a `phase/` branch.
4. A fork pull request: the status steps do not run, so a read-only token cannot turn the job
   red — Task 2 pins the guard on both steps.
5. `--after-merge` on a merged pull request with no pending check ends at once with the final
   line; on an open pull request it says so and ends — Task 3 tests.

## Rulings made while planning

- Ruling: `Platform.checks` stays the comma-separated string the matrix passes to `gate --only`,
  and gains `check_list()` that parses it with `Check::from_name` — the matrix JSON and the
  workflow tests stay as they are — a typo in the table would drop a check silently, so a test
  asserts every name parses.
- Ruling: the scope is computed lazily (`std::cell::OnceCell`) inside `run`, only for a pull
  request event that is not `labeled` — schedule, manual and label runs touch no git — none.
- Ruling: `Kind::Merged` becomes `Kind::Merged { running: Vec<String> }`, names formatted like the
  `FAIL` line (`<workflow> / <name>`, or the name alone for a commit status) — one place words
  check names — none.
- Ruling: `--after-merge` exits 0 when it ended on a merged or closed pull request (whatever the
  checks said) and 1 when the pull request is open or not found — Monitor reads lines, not codes;
  the code only tells a script that the mode did not apply — none.
- Ruling: G2's rewording bumps the umbrella to version 14 with a status entry, as version 7 did
  for its G2 rewording — the umbrella records every change of a G — none.

## File structure

| File | Change |
|---|---|
| `xtask/src/platforms.rs` | `check_list()`, `select(.., runs)`, `run(root, ..)` with the scope |
| `xtask/src/main.rs` | `Platforms` doc comment; `run_platforms(&root, ..)`; `PrWatch --after-merge` |
| `.github/workflows/platforms.yml` | types, `select` condition and history, fork guard, header |
| `xtask/tests/workflows.rs` | the platform tests follow the new workflow and `select` |
| `xtask/src/watch/state.rs`, `lines.rs`, `events.rs`, `mod.rs`, `tests.rs` | `Merged { running }` and its line |
| `xtask/src/watch/after_merge.rs` (new) | the `--after-merge` loop and its lines |
| `docs/specs/00-umbrella.md` | G2 and the version line |
| `docs/gate.md` | §1 `platforms` paragraph |
| `CLAUDE.md`, `CONTRIBUTING.md` | label rules, command table, tests line |
| `xtask/tests/gate_doc.rs` | the CE-08P.2 document test |

---

### Task 1: The selection asks the scope

**Files:**
- Modify: `xtask/src/platforms.rs`, `xtask/src/main.rs` (`Platforms` doc, `run_platforms`)
- Modify: `xtask/tests/workflows.rs` (the helpers `selected` and `platform_checks` call the new API)
- Test: `xtask/src/platforms.rs` `#[cfg(test)]`

**Interfaces:**
- Produces: `impl Platform { pub fn check_list(&self) -> Vec<Check> }`;
  `pub fn select(event_name: &str, payload: &Value, runs: &dyn Fn(&[Check]) -> bool) -> Vec<&'static Platform>`;
  `pub fn run(root: &Path, output_file: Option<&OsStr>, out: &mut dyn Write) -> Result<bool>`.
- Consumes: `scope::for_run(root, Some(&CiEvent)) -> Scope`,
  `needs::needed_under(&Scope, &Path, &[Check]) -> bool`,
  `ci::parse_event(name, json) -> Result<CiEvent>`.

- [ ] **Step 1: Write the failing tests** (in `platforms.rs`; `names` gets a `runs` argument)

```rust
const ALL: &dyn Fn(&[Check]) -> bool = &|_| true;
const NOTHING: &dyn Fn(&[Check]) -> bool = &|_| false;

// AC: CE-08P.1
#[test]
fn a_push_to_a_pull_request_that_touches_code_runs_windows_and_macos() {
    for action in ["opened", "synchronize", "reopened"] {
        let payload = json!({"action": action});
        assert_eq!(names("pull_request", &payload, ALL), ["windows", "macos"], "{action}");
        assert_eq!(names("pull_request", &payload, NOTHING), NONE, "{action}");
    }
}

// AC: CE-08P.1
#[test]
fn the_question_names_the_checks_of_each_platform() {
    let asked = std::cell::RefCell::new(Vec::new());
    let runs = |checks: &[Check]| { asked.borrow_mut().push(checks.to_vec()); true };
    select("pull_request", &json!({"action": "synchronize"}), &runs);
    assert_eq!(*asked.borrow(), [PLATFORMS[0].check_list(), PLATFORMS[1].check_list()]);
}

// AC: CE-08P.1
#[test]
fn a_label_selects_its_platform_whatever_the_scope() {
    let label = |name: &str| json!({"action": "labeled", "label": {"name": name}});
    assert_eq!(names("pull_request", &label("windows"), NOTHING), ["windows"]);
    assert_eq!(names("pull_request", &label("needs-jann"), ALL), NONE);
    assert_eq!(names("pull_request", &label("approved"), ALL), NONE);
}

// AC: CE-08P.1
#[test]
fn no_pull_request_event_selects_intel() {
    for payload in [json!({"action": "synchronize"}),
                    json!({"action": "labeled", "label": {"name": "macos-intel"}})] {
        assert!(!names("pull_request", &payload, ALL).contains(&"macos-intel"));
    }
}

#[test]
fn every_check_name_of_the_table_parses() {
    for platform in &PLATFORMS {
        assert_eq!(platform.check_list().len(), platform.checks.split(',').count(), "{}", platform.name);
    }
}
```

The existing tests keep their assertions and pass `ALL` (schedule and manual runs never ask). In
`a_pull_request_runs_the_platform_its_label_names`, drop the line that expects `{"action":
"opened"}` to select none: the new push test replaces it.

Add a `run`-level test, `// AC: CE-08P.1` `fn run_selects_from_the_pull_requests_changes()`, with
`crate::git::testing::{init_repo, commit, git}`: a repo with the real `gate/code-paths.toml`
(`include_str!("../../gate/code-paths.toml")`) and `README.md`, committed, then
`update-ref refs/remotes/origin/main <commit>`; branch `docs/x` adds `docs/a.md` → a
`synchronize` payload (a full `pull_request` object as `ci::parse_event` needs: number, title,
base and head sha, head ref) selects none; a second commit on the branch adds `src/lib.rs` →
selects `windows`, `macos`; the docs-only head on a branch `phase/P54-x` → selects both. Split
the env reading out of `run` into
`fn run_with(root: &Path, event_name: &str, payload_text: Option<&str>, output_file: Option<&OsStr>, out: &mut dyn Write) -> Result<bool>`
so the test passes the event directly (no env mutation in tests).

- [ ] **Step 2: Run them, expect compile failures** — `cargo nextest run -p xtask platforms`

- [ ] **Step 3: Implement**
  - `check_list`: `self.checks.split(',').filter_map(Check::from_name).collect()`.
  - `select`: `"pull_request"` → when `payload["action"] == "labeled"` the label rule of today;
    otherwise `["windows", "macos"]` filtered by `runs(&platform.check_list())`.
  - `run_with`: for `pull_request` with an action other than `labeled`, parse the `CiEvent` with
    `ci::parse_event` and answer `runs` with `needs::needed_under(scope, root, checks)`, `scope`
    a `OnceCell<Scope>` filled by `scope::for_run(root, Some(&event))` on first use. A payload
    that does not parse is an `Error::Parse`, as an unreadable payload is today.
  - `main.rs`: `Command::Platforms => return run_platforms(&root, &mut out)`; the doc comment says
    a push to a pull request selects `windows` and `macos` when the run's scope runs any of their
    checks.
  - `workflows.rs`: `selected(event, label, inputs)` passes `&|_| true` and adds
    `"action": "labeled"` to the payload when `label` is not empty, `"synchronize"` otherwise;
    `platform_checks` may call `check_list()`.

- [ ] **Step 4: Run** `cargo nextest run -p xtask`, clippy, fmt — all pass.

- [ ] **Step 5: Commit** `feat(xtask): platforms select from the scope (P54)` with `Refs: CE-08P.1`.

### Task 2: The workflow runs on every push

**Files:**
- Modify: `.github/workflows/platforms.yml`
- Test: `xtask/tests/workflows.rs`

**Interfaces:**
- Consumes: Task 1 (`select` answers `[]` for a docs-only push, so no matrix job is created).

- [ ] **Step 1: Change the tests first**
  - `SELECT_IF` becomes
    `"github.event_name != 'pull_request' || github.event.action != 'labeled' || github.event.label.name == 'windows' || github.event.label.name == 'macos'"`.
    In `select_starts_no_job_for_another_label`, the local `runs` closure takes the action too: a
    pull request event that is not `labeled` runs `select`; a `labeled` one only for `windows` or
    `macos`. Keep the `after_marker` pin on the two labels; replace the `starts_with` assertion
    with the new prefix.
  - Rename `macos_runs_weekly_on_demand_and_by_label_on_apple_silicon` to
    `macos_runs_weekly_on_demand_by_label_and_on_every_push`, tag `// AC: CE-08C.6, CE-08.12, CE-08P.1`,
    and assert `strings(&on["pull_request"]["types"])? == ["opened", "synchronize", "reopened", "labeled"]`.
  - `a_newer_label_run_cancels_the_older_one` → `a_newer_run_cancels_the_older_one_of_the_same_pr_and_os`,
    tag `// AC: CE-08C.6, CE-08P.1`; group and `cancel-in-progress` values unchanged (the group
    already holds the pull request number and the OS).
  - `history_is_fetched_where_commits_or_the_merge_base_are_read`: `select` now reads history
    (the scope reads the changed paths since the merge base): expect `fetch-depth: 0` on its
    checkout.
  - `the_platform_job_writes_its_result_as_a_status`, tag `// AC: CE-08P.1`:
    `PLATFORM_STATUS_PENDING_IF` becomes
    `"github.event_name == 'pull_request' && github.event.pull_request.head.repo.full_name == github.repository"`,
    `PLATFORM_STATUS_RESULT_IF` becomes
    `"${{ always() && github.event_name == 'pull_request' && github.event.pull_request.head.repo.full_name == github.repository }}"`.
  - `the_matrix_carries_every_property_of_a_platform` keeps `save-cache == ON_SCHEDULE` (pull
    request runs save nothing; spec §4.1).
  - `intel_runs_only_on_demand`: add `assert!(!intel("pull_request", "", &[]))` (a push).

- [ ] **Step 2: Run** `cargo nextest run -p xtask --test workflows` — the changed tests fail.

- [ ] **Step 3: Change `platforms.yml`**: the four types; the `select` `if`; `fetch-depth: 0` on
  `select`'s checkout; the fork guard on both status steps (the exact strings above); the header
  comment rewritten for: pushes to a pull request that touches code (decided by
  `xtask platforms` from the scope, as `gate` decides it); labels as a deliberate request on any
  pull request; a newer push or label cancels the older run of the same pull request and OS; the
  fork guard; pull request runs restore the scheduled cache and save none; `select` fetches
  history because the scope reads the merge base. Keep every sentence that is still true.

- [ ] **Step 4: Run** `cargo nextest run -p xtask` — all pass; clippy, fmt.

- [ ] **Step 5: Commit** `ci(gate): platforms on every push that touches code (P54)` with
  `Refs: CE-08P.1`.

### Task 3: The watch reports the OS checks after the merge

**Files:**
- Modify: `xtask/src/watch/state.rs`, `lines.rs`, `events.rs`, `mod.rs`, `tests.rs`; `xtask/src/main.rs`
- Create: `xtask/src/watch/after_merge.rs`

**Interfaces:**
- Produces: `Kind::Merged { running: Vec<String> }`;
  `pub fn after_merge::watch(github: &dyn PullRequests, sleeper: &mut dyn Sleeper, options: &Options, out: &mut dyn Write) -> Result<Outcome>`;
  `Outcome::NotMerged(String)` (the open-pull-request line);
  CLI `cargo xtask pr-watch [<pr>] [--interval <s>] [--after-merge]`.
- Consumes: the existing `poll`, `DigestCache`, `write_line`, `fail_lines` (`fail_lines` gets an
  `action: &str` parameter; the open-PR watch passes `"fix, check locally, push"`).

Exact lines (spec §5.4):
- merged with pending checks: `pr #<n> · MERGED · still running: <a>, <b> · watch them: cargo xtask pr-watch <n> --after-merge`
- merged without: `pr #<n> · MERGED · stop watching; clean up the worktree` (unchanged)
- `--after-merge` progress: `pr #<n> · PENDING · <done>/<all> checks` (on start and when `done` changes)
- `--after-merge` failure: `pr #<n> · FAIL <name> · <link> · fix on a new branch from main`, then the digest lines
- `--after-merge` end: `pr #<n> · AFTER MERGE · all <all> checks passed` or `pr #<n> · AFTER MERGE · <k> failed`
- `--after-merge` on an open pull request: `pr #<n> · not merged · use cargo xtask pr-watch <n>`; on a closed one: `pr #<n> · CLOSED · stop watching`

- [ ] **Step 1: Write the failing tests** (`watch/tests.rs` with the fake GitHub, and unit tests in
  `lines.rs`), each `// AC: CE-08P.1`:
  - `a_merge_with_running_checks_names_them_and_the_follow_up` — merged; `platforms / windows`
    pending, status `platforms result / macos` pending, `ci / gate` pass → the one line above
    with `still running: platforms / windows, platforms result / macos`.
  - `a_merge_without_running_checks_prints_the_line_of_today`.
  - `after_merge_reports_progress_failures_and_the_end` — polls: merged with 1/3 done; 2/3 with
    `platforms / windows` failed; 3/3 → lines, in order, `PENDING · 1/3 checks`, `PENDING · 2/3 checks`,
    `FAIL platforms / windows · <link> · fix on a new branch from main` + digest,
    `AFTER MERGE · 1 failed`; outcome `Ended`.
  - `after_merge_with_nothing_running_ends_at_once` → `AFTER MERGE · all 3 checks passed`, one poll.
  - `after_merge_on_an_open_pull_request_says_so` → `NotMerged` with the open line; on a closed
    one → the `CLOSED` line and `Ended`.
  - `after_merge_retries_github_errors` — as the open watch: an error is retried, the fifth in a
    row is printed once.

- [ ] **Step 2: Run** `cargo nextest run -p xtask watch` — fails to compile.

- [ ] **Step 3: Implement**: `classify` fills `running` with the pending checks
  (`Bucket::Pending`) of a merged pull request; `events` treats `Merged { .. }` as it treats
  `Merged` today; the open watch still ends on `Merged { .. }`. `after_merge::watch` reuses
  `poll` and the digest cache, remembers the failures already printed, and ends when no check is
  pending. `main.rs`: `--after-merge` flag on `PrWatch` (doc: "Watch the checks of a merged pull
  request until they finish"); exit code as the planning ruling says.

- [ ] **Step 4: Run** `cargo nextest run -p xtask`, clippy, fmt — all pass.

- [ ] **Step 5: Commit** `feat(xtask): watch the checks after a merge (P54)` with `Refs: CE-08P.1`.

### Task 4: The documents

**Files:**
- Modify: `docs/specs/00-umbrella.md` (G2 and the version line), `docs/gate.md` (§1
  `platforms` paragraph), `CLAUDE.md`, `CONTRIBUTING.md` §4
- Test: `xtask/tests/gate_doc.rs`

- [ ] **Step 1: Write the failing test** in `gate_doc.rs`:

```rust
// AC: CE-08P.2
#[test]
fn g2_and_the_gate_say_windows_and_macos_run_on_every_pull_request_that_touches_code() -> TestResult {
    let umbrella = fs::read_to_string(root()?.join("docs/specs/00-umbrella.md"))?;
    let gate_md = fs::read_to_string(root()?.join("docs/gate.md"))?;
    let g2 = /* the list item of umbrella §2 that starts with "**G2**" */;
    let platforms = /* the paragraph of gate.md §1 that starts with "**Windows and macOS**" */;
    for (name, text) in [("G2", g2), ("gate.md §1", platforms)] {
        let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(flat.contains("every pull request that touches code")
            || flat.contains("every PR that touches code"), "{name}: {flat}");
        assert!(flat.contains("Apple silicon"), "{name}");
        assert!(flat.contains("not required")
            || flat.contains("only the Linux checks are required"), "{name}");
        assert!(!flat.contains("until P54"), "{name}");
    }
    Ok(())
}
```

  Find the item and the paragraph with `xtask::markdown` (sections, then the block that starts
  with the marker); if it has no list or paragraph reader, split the section body at blank lines
  and at `\n- ` — no Markdown parsing beyond that split.

- [ ] **Step 2: Run** `cargo nextest run -p xtask --test gate_doc` — fails.

- [ ] **Step 3: Write the documents** (spec §5.5; the wording within it is the builder's):
  - G2: "Every PR is checked on Linux; Windows and macOS on Apple silicon are checked on every PR
    that touches code, weekly, on demand (a label on the PR) and before every release, and macOS
    on Intel on demand and before every release; only the Linux checks are required
    (`docs/gate.md` §1)." The umbrella's first line goes to version 14 with today's date, and its
    version list gains "version 14, <date>, rewords G2 for P54 (CE-08P.2)".
  - `docs/gate.md` §1, the `**Windows and macOS**` paragraph: checked on every pull request that
    touches code (the rule of "Pull requests that change no code", decided by
    `cargo xtask platforms`), weekly, on a label and on demand; a newer push cancels the older run
    of the same pull request and OS; not required checks, so a pull request does not wait for
    them; the watch reports them before and after the merge (`pr-watch --after-merge`); pull
    request runs restore the build cache of the last scheduled run and save none; fork pull
    requests get no status. Drop "are not in the per-PR checks" and "(until P54 changes the
    trigger)".
  - `CLAUDE.md` "CI and pull requests": the label bullet becomes "OS checks run on every pull
    request that touches code. Never add the labels `windows` or `macos` and never start
    `platforms` by hand unless Jann asks."; the table gains
    `| MERGED · still running | Monitor: cargo xtask pr-watch <n> --after-merge; a red OS check is fixed in a pull request of its own and listed under "Needs Jann" until then |`.
    "Code conventions": "Per PR, CI runs on Linux; Windows and macOS run on every pull request
    that touches code (not required) and weekly." Drop the label sentence; keep "`cargo xtask
    gate` runs on Windows before any phase is claimed done".
  - `CONTRIBUTING.md` §4: "Tests run on Linux for every pull request, on Windows and macOS for
    every pull request that touches code, weekly, on demand (the labels `windows` and `macos`) and
    before every release".
  - `xtask/tests/working_rules.rs` reads `CLAUDE.md`; it must still pass.

- [ ] **Step 4: Run** `cargo nextest run -p xtask` — all pass.

- [ ] **Step 5: Commit** `docs: platforms on every pull request (P54)` with `Refs: CE-08P.2`.

### Task 5: Verify, review, open the PR, prove it live (controller, not a subagent)

- [ ] `cargo nextest run -p xtask`, clippy, fmt, `cargo xtask ac-trace --phase P54` — CE-08P.1 and
  CE-08P.2 each have a passing test. Read the output.
- [ ] Final review loop (`CLAUDE.md`).
- [ ] `docs/status.md`: P54 `pr-open` with the build PR number; Needs Jann entries if any (the
  macOS red state, if still red).
- [ ] Push, open `ci(gate): platforms on every pull request (P54)` with the template filled;
  protected paths: `.github/workflows/platforms.yml`, `xtask/**`, `docs/gate.md`,
  `docs/specs/00-umbrella.md`, `CLAUDE.md`, `CONTRIBUTING.md`. No auto-merge.
- [ ] Watch with `cargo xtask pr-watch <n>` under Monitor. Live proof: the PR's own push starts
  `windows` and `macos` (the PR changes code); link both runs and their
  `platforms result / <os>` statuses in the description in the one allowed edit.
