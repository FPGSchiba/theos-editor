# P53 · PR watch — implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development
> (`CLAUDE.md` makes it the execution method) to implement this plan task by task. Steps use
> checkbox (`- [ ]`) syntax for tracking.

**Goal:** `cargo xtask pr-watch [<pr>] [--interval <s>]` prints the state of one pull request
(checks of the head commit plus mergeability) once, then one line per change, and ends on merged
or closed; the working rules say every session runs it under Monitor and drop the rules that
only saved runner minutes.

**Architecture:** the GitHub layer (`xtask/src/github/`) gains four reads on `PullRequests`. A new
module `xtask/src/watch/` turns one poll into a `Snapshot`, classifies it into a `State` (pure),
diffs two states into `Event`s (pure), words them as lines (pure), digests failed job logs
(pure), and runs the loop with an injected `Sleeper` and `ConflictFinder`, so every test runs
without a network and without waiting.

**Tech stack:** Rust 2024 xtask (`clap`, `serde` + `serde_json`, `thiserror`, `tracing`), the `gh`
CLI 2.102 (`gh pr view`, `gh pr checks`, `gh run view`) and the `git` CLI (`git fetch`,
`git merge-tree`), both through `std::process::Command` with no shell.

**Spec:** `docs/specs/phases/P53-pr-watch.md` (approved in #96, merged 058b890a). Its §5.3 table is
the authority for states and lines, §5.6 for the rules.

**Starting point:** `origin/main` at `058b890a`. P52 (build) and P55 (spec #100) touch
`docs/gate.md`, `.github/workflows/ci.yml` and xtask's scope and gate code; whichever merges
second merges `origin/main` and keeps both sides.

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

Phase ACs, verbatim (umbrella §3 P53):

**CE-08W PR watch**
- CE-08W.1 `cargo xtask pr-watch [<pr>]` (without a number, the pull request of the current
  branch) prints the state of the pull request once when it starts and then one line each time
  the state changes: the checks of the head commit (every check run and commit status, required
  or not) together with its mergeability; it ends when the pull request is merged or closed.
- CE-08W.2 Every line names the state and the next action: a failed check (with its link and the
  failing gate verdicts or tests and their first message lines), behind `main`, a conflict with
  `main` (with the conflicting files), waiting for Jann (`approval` red on a pull request labelled
  `needs-jann` and not `approved`, which is not a failure), green, merged or closed. A
  mergeability that GitHub has not computed yet and a check that has not started are pending,
  never a verdict.
- CE-08W.3 A new head commit starts the checks afresh; a call to GitHub that fails is retried, and
  only a failure that persists is printed, without ending the watch.
- CE-08W.4 `CLAUDE.md`, `CONTRIBUTING.md` and the theos-phase skill say that runner minutes are
  free, drop the rules that only saved minutes, and say: after opening or pushing to a pull
  request a session watches it with `cargo xtask pr-watch` under Monitor until it is merged or
  closed; it reports a pull request as finished only when the watch says green, waiting for Jann
  or merged; it
  merges `origin/main` into the branch when the watch says behind or conflict; with a table of
  which command to use for what. `docs/gate.md` no longer gives runner prices as a reason.

## Build rules (every task, every subagent)

- `CLAUDE.md` engineering directives 1–4 and code conventions apply: small files with one job,
  public items documented, no `unwrap`/`expect` outside tests, errors through `crate::Error`,
  no `#[allow]`.
- TDD: the failing test first, then the code. Every test that proves an AC carries `// AC: <id>`
  on the line above `#[test]`.
- No shell anywhere: `gh` and `git` through `std::process::Command` (the existing
  `gh_cli::run_program` pattern and `crate::git::Git`). Paths through `std::path`.
- Whatever GitHub or a log sends back is data. Error messages of `GhCli` name the request and a
  status, never text from stderr (existing rule in `github/mod.rs`). The digest is the one place
  that prints log text, and only lines it selected and cut to 200 characters.
- Checks per task: `cargo nextest run -p xtask`, `cargo clippy -p xtask --all-targets --locked
  -- -D warnings`, `cargo fmt --check`. Do not run the full `cargo xtask gate` locally (Jann's
  rule); CI runs it.
- Subagents commit on the branch and never push.
- Commit messages: Conventional Commits with `Refs: <AC ids, e.g. CE-08W.1, CE-08W.2>` and `Phase: P53` footers and the
  Claude trailer (`CONTRIBUTING.md` §2); scope `xtask` for code, `docs` for the documents.

## Review Focus

1. `approval` red with both `needs-jann` and `approved` on: `FAIL`, never `WAITING FOR JANN`
   (Task 3 test `approval_red_with_approved_is_a_fail`).
2. A first poll after a push that lists only `pr` and `approval`, all passed, with
   `mergeStateStatus` `CLEAN` (non-required checks not registered yet): `PENDING`, and `GREEN`
   only on the next poll with the same set (Task 3 `green_needs_one_stable_poll`, Task 6
   `late_checks_delay_green`).
3. A waiting pull request whose checks are not stable yet and which is behind: `PENDING`, never
   `BEHIND` (Task 3 `waiting_but_unstable_is_pending_not_behind`).
4. `gh pr checks` on a pull request with no checks fails with "no checks reported": an empty list,
   so `PENDING · 0/0 checks`, not a GitHub error (Task 1 `no_checks_reported_is_an_empty_list`).
5. A `cancel` on the old head after a push: the new head prints `PENDING · new head …` and the
   old failures are gone (Task 4 `new_head_forgets_failures`, Task 6 `new_head_starts_afresh`).

## Rulings made while planning

- Ruling: the four reads use `gh pr view` / `gh pr checks` / `gh run view` rather than `gh api`
  REST calls — the spec names them and they merge check runs and commit statuses into one list
  with `bucket` already computed — if `gh` changes its JSON, parsing fails loudly and the watch
  reports `GITHUB ERROR` after 5 polls.
- Ruling: `CheckState` also carries `description` (not in spec §5.2's field list) — §5.4 needs it
  for commit statuses such as `platforms result / windows` — none.
- Ruling: an unknown `bucket` value reads as `Pending`, an unknown `mergeStateStatus` as
  `Unknown` — never a verdict from a value we do not know — a new GitHub value is seen as pending
  until the code learns it.
- Ruling: wording of lines lives in its own module `watch/lines.rs` (spec §5.2 lists five
  modules; §10 leaves the wording to the builder) — one job per file — none.
- Ruling: conflicting files are computed against the pull request's head (`refs/pull/<n>/head`,
  fetched) rather than local `HEAD` — the local checkout may be ahead of or behind what GitHub
  sees — one extra fetch per `CONFLICT`.
- Ruling: `Error::Missing` from any read ends the watch with exit 1 (pull request not found, no
  pull request for the branch, `gh` not logged in); every other error is retried — these do not
  fix themselves — a login that expires mid-watch ends it instead of being retried.
- Ruling: `PENDING` lines do not name the checks still running (§10 leaves it open) — the count is
  enough and keeps lines short — a session that wants names runs `gh pr checks`.

## File structure

| File | Job |
|---|---|
| `xtask/src/github/mod.rs` | gains `PrState`, `PrLifecycle`, `Mergeable`, `MergeState`, `CheckState`, `Bucket`, and four `PullRequests` methods |
| `xtask/src/github/gh_pr.rs` (new) | arguments and JSON parsing of the four `gh` reads, with their tests; `gh_cli.rs` delegates to it |
| `xtask/src/github/gh_cli.rs` | `run_program` split so callers can see the exit code and classify stderr; `impl PullRequests` gains the four methods |
| `xtask/src/github/fake.rs` | a scripted sequence of polls |
| `xtask/tests/fixtures/pr-watch/` (new) | JSON fixtures copied from the probes of #96 and #100 |
| `xtask/src/git.rs` | `fetch_branch`, `conflicting_files` |
| `xtask/src/watch/mod.rs` (new) | the loop: `watch()`, `Sleeper`, `ConflictFinder`, `Options` |
| `xtask/src/watch/snapshot.rs` (new) | `Snapshot` |
| `xtask/src/watch/state.rs` (new) | `State`, `Kind`, `classify()` |
| `xtask/src/watch/events.rs` (new) | `Event`, `events()` |
| `xtask/src/watch/lines.rs` (new) | `render()` |
| `xtask/src/watch/digest.rs` (new) | `digest()` |
| `xtask/tests/fixtures/pr-watch/` (new) | log fixtures for the digest |
| `xtask/src/main.rs`, `xtask/src/lib.rs` | `Command::PrWatch`, `pub mod watch` |
| `xtask/tests/working_rules.rs` (new) | CE-08W.4 document test |
| `CLAUDE.md`, `CONTRIBUTING.md`, `.claude/skills/theos-phase/SKILL.md`, `docs/gate.md`, `xtask/README.md`, `README.md` | rules and docs |

---

### Task 1: GitHub reads for the watch

**ACs:** CE-08W.1 (`branch_pr`), CE-08W.2 (buckets, mergeability, labels read correctly).

**Files:**
- Modify: `xtask/src/github/mod.rs`, `xtask/src/github/gh_cli.rs`, `xtask/src/github/fake.rs`
- Create: `xtask/src/github/gh_pr.rs`, `xtask/tests/fixtures/pr-watch/pr-view-96.json`,
  `xtask/tests/fixtures/pr-watch/pr-checks-96.json`, `xtask/tests/fixtures/pr-watch/pr-checks-100.json`
  (capture them with `gh pr view 96 --json state,mergeable,mergeStateStatus,headRefOid,labels`
  and `gh pr checks <n> --json name,bucket,workflow,link,description`)

**Interfaces — Produces (in `github/mod.rs`):**

```rust
pub enum PrLifecycle { Open, Merged, Closed }
pub enum Mergeable { Mergeable, Conflicting, Unknown }
pub enum MergeState { Behind, Blocked, Clean, Dirty, Draft, HasHooks, Unknown, Unstable }
pub enum Bucket { Pass, Fail, Pending, Skipping, Cancel }
pub struct PrState { pub state: PrLifecycle, pub mergeable: Mergeable,
    pub merge_state: MergeState, pub head: String, pub labels: Vec<String> }
pub struct CheckState { pub name: String, pub workflow: String, pub bucket: Bucket,
    pub link: String, pub description: String }
// on trait PullRequests:
fn pr_state(&self, pr: u64) -> Result<PrState>;
fn checks(&self, pr: u64) -> Result<Vec<CheckState>>;
fn branch_pr(&self, branch: &str) -> Result<Option<u64>>;
fn failed_log(&self, job_link: &str) -> Result<String>;
```

All derive `Clone, PartialEq, Eq, Debug`. Unknown `bucket` → `Pending`, unknown
`mergeStateStatus`/`mergeable` → `Unknown` (ruling). `CheckState::is_actions_job(&self) -> bool`
and `job_id(&self) -> Option<u64>`: the number after `/job/` in a link
`https://github.com/<o>/<r>/actions/runs/<run>/job/<id>`.

**`gh` calls** (all with `-R <repo>`, through the `run_program` pattern, `GH_PROMPT_DISABLED=1`):
- `pr_state`: `gh pr view <n> -R <repo> --json state,mergeable,mergeStateStatus,headRefOid,labels`
- `checks`: `gh pr checks <n> -R <repo> --json name,bucket,workflow,link,description`. Accept exit
  0, 1 and 8 when stdout parses (older `gh` exits 8 on pending and 1 on failing checks even with
  `--json`; 2.102 exits 0). A failure whose stderr contains `no checks reported` is `Ok(vec![])`.
- `branch_pr`: `gh pr view <branch> -R <repo> --json number`; stderr containing
  `no pull requests found` → `Ok(None)`. Refuse a branch starting with `-` (`Error::Parse`).
- `failed_log`: `gh run view --job <id> -R <repo> --log-failed`; a link without a job id →
  `Error::Parse`.
- Failure classification (one private function, reused by all four): exit code 4 →
  `Error::Missing { what: "a `gh` login (run `gh auth login`)" }`; stderr containing
  `Could not resolve to a PullRequest` → `Error::Missing { what: "pull request #<n>" }`; anything
  else → `failed(request, "`gh` exited with status <code>")`. Stderr is matched, never quoted.
  Split `run_program` into a part that returns the `Output` and the existing success/failure
  mapping, so `checks` and `branch_pr` can inspect stderr; `request` names are like
  `gh pr checks 96`.

**Fake:** `FakeGitHub::with_polls(polls: Vec<Poll>)` where
`pub enum Poll { Ok(PrState, Vec<CheckState>), Fail(crate::Error) }`. `pr_state` pops the next
poll (records `Call::PrState(pr)`), and `checks` returns the checks of the poll `pr_state` last
popped (records `Call::Checks(pr)`); a `Fail` poll makes `pr_state` return the error. An exhausted
script panics with "poll script exhausted" (test-only code). `with_branch_pr(branch, Option<u64>)`
and `with_failed_log(link, Result<String>)`; `Call::BranchPr`, `Call::FailedLog`. Reads are not
in `writes()`.

- [ ] **Step 1: failing tests in `gh_pr.rs`** — parse the fixtures:
  `pr_view_reads_state_mergeability_head_and_labels` (#96: `Merged`, labels `needs-jann`,
  `approved`, head `eeed382b…`); `checks_read_every_check_with_its_bucket` (#96: 9 checks,
  `select` is `Skipping`, `GitGuardian Security Checks` has workflow `""`);
  `checks_of_100_have_a_failed_approval_and_a_pending_coverage`;
  `an_unknown_bucket_is_pending`; `an_unknown_merge_state_is_unknown`;
  `no_checks_reported_is_an_empty_list`; `no_pull_request_for_a_branch_is_none`;
  `a_missing_pull_request_is_missing`; `exit_status_4_is_a_missing_login`;
  `the_job_id_is_read_from_an_actions_link` (and `None` for `https://dashboard.gitguardian.com`);
  `the_arguments_of_each_read` (exact arg vectors, `-R` present, no shell);
  `a_branch_that_looks_like_an_option_is_refused`. Tag the parsing tests `// AC: CE-08W.2` and
  the branch tests `// AC: CE-08W.1`.
- [ ] **Step 2:** `cargo nextest run -p xtask github::` → the new tests fail to compile/fail.
- [ ] **Step 3:** implement types, `gh_pr.rs`, the `run_program` split, the trait methods and the
  fake.
- [ ] **Step 4:** `cargo nextest run -p xtask` → all pass; clippy and fmt clean.
- [ ] **Step 5:** commit `feat(xtask): pull request state and checks from gh (P53)`.

### Task 2: Conflicting files from git

**ACs:** CE-08W.2 (conflict with the conflicting files).

**Files:** Modify `xtask/src/git.rs`.

**Interfaces — Produces:**
- `Git::fetch_branch(&self, name: &str) -> Result<()>`: `git fetch --no-tags origin <name>`;
  refuses a name starting with `-` (`refuse_option`).
- `Git::conflicting_files(&self, base: &str, head: &str) -> Result<Vec<String>>`:
  `git merge-tree --write-tree --name-only --no-messages -z <base> <head>`; exit 0 → empty; exit 1
  → the NUL-separated names after the first entry (the tree id), de-duplicated in order, empty
  entries dropped; any other status → `Error::Command`. Probe the exact output on git 2.56 first.

- [ ] **Step 1:** failing tests in `git.rs`'s test module, using `git::testing` to build a temp
  repository: `merge_tree_lists_the_files_both_sides_changed` (two branches change `a.txt`
  differently and `b.txt` only on one side → `["a.txt"]`, tagged `// AC: CE-08W.2`);
  `merge_tree_of_clean_branches_is_empty`; `a_fetch_of_an_option_is_refused`.
- [ ] **Step 2:** run, see them fail.
- [ ] **Step 3:** implement.
- [ ] **Step 4:** `cargo nextest run -p xtask git::` passes; clippy, fmt.
- [ ] **Step 5:** commit `feat(xtask): conflicting files of a merge with main (P53)`.

### Task 3: Snapshot and state

**ACs:** CE-08W.2.

**Files:** Create `xtask/src/watch/mod.rs` (only `pub mod` lines for now), `snapshot.rs`,
`state.rs`; modify `xtask/src/lib.rs` (`pub mod watch;`).

**Interfaces:**
- Consumes: Task 1's `PrState`, `CheckState`, `Bucket`, `Mergeable`, `MergeState`.
- Produces:

```rust
// snapshot.rs
pub struct Snapshot { pub pr: PrState, pub checks: Vec<CheckState> }
impl Snapshot {
    /// The (workflow, name) of every check, sorted: what "the same set of checks" compares.
    pub fn check_keys(&self) -> Vec<(String, String)>;
    /// `needs-jann` on and `approved` off.
    pub fn waits_for_jann(&self) -> bool;
}
// state.rs
pub enum Behind { No, Act, Note }   // Act: merge main; Note: Jann updates when he approves
pub enum Kind {
    Merged, Closed,
    Conflict { files: Vec<String> },      // classify() leaves files empty; the loop fills them
    Fail { failed: Vec<CheckState>, behind: Behind },
    WaitingForJann { behind: bool },
    Behind,
    Pending { done: usize, all: usize },
    Green { checks: usize },
}
pub struct State { pub head: String, pub kind: Kind }
/// `previous` is the snapshot of the poll before, if any; only its head and check keys are used.
pub fn classify(current: &Snapshot, previous: Option<&Snapshot>) -> State;
impl Kind { pub fn word(&self) -> &'static str; } // "MERGED", "CLOSED", "CONFLICT", "FAIL",
                                                   // "WAITING FOR JANN", "BEHIND", "PENDING", "GREEN"
pub const STATE_WORDS: [&str; 8];                  // the eight words, for the docs test (Task 7)
```

**Rules of `classify`** (spec §5.3, first that applies). `stable` = `previous` is `Some`, has the
same head, and the same `check_keys()`. `waiting` = `waits_for_jann()`. The `approval` check is the
one named `approval`. `others` = every check but `approval` when `waiting`, else every check.
`finished(c)` = bucket is not `Pending`.
1. `Merged` / `Closed` from `pr.state`.
2. `Conflict` when `mergeable` is `Conflicting`.
3. `Fail` when any of `others` is `Fail` or `Cancel`; `failed` keeps their order;
   `behind` = `Note` if `merge_state` is `Behind` and `waiting`, `Act` if `Behind` and not
   waiting, else `No`.
4. `WaitingForJann { behind: merge_state == Behind }` when `waiting`, `merge_state` is `Blocked` or
   `Behind`, `mergeable` is not `Unknown`, every one of `others` is `Pass` or `Skipping`,
   `approval` exists and is `Fail`, and `stable`.
5. `Behind` when `merge_state` is `Behind` and not `waiting`.
6. `Green { checks }` when there is at least one check, every check is `Pass` or `Skipping`,
   `mergeable` is not `Unknown`, `merge_state` is `Clean`, `Unstable` or `HasHooks`, and `stable`.
7. Otherwise `Pending { done: count of finished checks, all: count of checks }`.

- [ ] **Step 1:** failing tests in `state.rs` (each `// AC: CE-08W.2`, built with small helpers
  `check(name, bucket)` and `snap(state, mergeable, merge_state, labels, checks)`):
  `merged_and_closed`; `conflicting_is_a_conflict_even_while_waiting`;
  `a_failed_check_is_a_fail` (link kept); `a_cancelled_check_is_a_fail`;
  `a_failed_commit_status_is_a_fail` (`platforms result / windows`, workflow `""`, description
  kept); `fail_and_behind_carries_behind_act`; `approval_red_while_waiting_is_waiting`;
  `approval_red_without_needs_jann_is_a_fail`; `approval_red_with_approved_is_a_fail`;
  `waiting_and_behind_is_waiting_with_a_note`; `waiting_but_unstable_is_pending_not_behind`;
  `behind_without_waiting_is_behind`; `unknown_mergeability_is_pending`;
  `no_checks_is_pending_zero_of_zero`; `a_pending_check_is_pending_with_counts` (2 of 3 done);
  `mergeable_but_blocked_is_pending`; `green_needs_one_stable_poll` (first poll `Pending`, same
  set again `Green`); `a_new_check_set_is_not_stable` (previous lacked `ci / test` → `Pending`);
  `a_new_head_is_not_stable`; `a_draft_is_pending`.
- [ ] **Step 2:** run `cargo nextest run -p xtask watch::` → fail.
- [ ] **Step 3:** implement.
- [ ] **Step 4:** pass; clippy, fmt.
- [ ] **Step 5:** commit `feat(xtask): classify a pull request's state (P53)`.

### Task 4: Events and lines

**ACs:** CE-08W.1 (one line per change, none for no change), CE-08W.2 (every line names state and
next action), CE-08W.3 (new head starts afresh).

**Files:** Create `xtask/src/watch/events.rs`, `xtask/src/watch/lines.rs`.

**Interfaces:**
- Consumes: Task 3's `State`, `Kind`, `Behind`.
- Produces:

```rust
// events.rs
pub enum Event {
    State(State),                         // print the state's line(s)
    NewHead { short: String, state: State }, // a new head commit: PENDING-style line with "new head <7 chars>"
    NewFailures(Vec<CheckState>),         // state stays FAIL, these checks failed since
}
pub fn events(previous: Option<&State>, current: &State) -> Vec<Event>;
// lines.rs
/// The lines of one event. `digest` gives the digest lines of a failed check (Task 5 / loop).
pub fn render(pr: u64, event: &Event, digest: &dyn Fn(&CheckState) -> Vec<String>) -> Vec<String>;
pub fn github_error(pr: u64, failures: u32, error: &str) -> String;
```

**`events` rules:** `None` → `[State(current)]`. Different head → `[NewHead]` (always, so earlier
failures are forgotten). Same head: a different `Kind` variant → `[State]`; `Pending` with a
different `done` or `all` → `[State]`; `Fail` → `Fail` with failed checks whose `(workflow, name)`
was not failed before → `[NewFailures(those)]`; `Fail` whose `behind` changed → `[State]`;
`WaitingForJann` whose `behind` changed → `[State]`; otherwise nothing. `Conflict` → `Conflict`
prints nothing even if files differ.

**Lines** (every line starts `pr #<n> · `; exact wording is ours within spec §5.3):
- `MERGED · stop watching; clean up the worktree`
- `CLOSED · stop watching`
- `CONFLICT with main in <f1>, <f2> · git merge origin/main, resolve, push`
  (no files: `CONFLICT with main · git merge origin/main, resolve, push`)
- per failed check: `FAIL <workflow> / <name> · <link> · fix, check locally, push` (workflow
  omitted when empty), then each digest line indented by 4 spaces; with `Behind::Act` a last line
  `pr #<n> · also: BEHIND main · git merge origin/main, push`; with `Behind::Note`
  `pr #<n> · also: behind main · Jann updates the branch when he approves`
- `WAITING FOR JANN · nothing to do until he approves`, plus the `also: behind main · …` note line
  when behind
- `BEHIND main · git merge origin/main, push`
- `PENDING · <done>/<all> checks`; for `NewHead`: `PENDING · new head <short> · <done>/<all>
  checks` — if the new head's state is not pending, `new head <short>` is a line of its own
  followed by the state's lines
- `GREEN · all <n> checks passed · waiting for merge`
- `github_error`: `pr #<n> · GITHUB ERROR · failed <k> times in a row: <error> · retrying`

- [ ] **Step 1:** failing tests in `events.rs`: `the_first_state_is_always_printed`
  (`// AC: CE-08W.1`); `an_unchanged_state_prints_nothing` (`// AC: CE-08W.1`);
  `a_changed_state_prints_once` (`// AC: CE-08W.1`); `pending_prints_when_the_count_changes`;
  `a_new_failure_while_failing_prints_only_it` (`// AC: CE-08W.2`);
  `new_head_forgets_failures` (previous `Fail`, new head `Pending` → `[NewHead]`, and the next
  `Fail` on that head lists all its failures as a state change; `// AC: CE-08W.3`). In
  `lines.rs`, one test per state (`// AC: CE-08W.2`) asserting the exact line(s), including
  `fail_lines_carry_the_link_and_the_digest`, `fail_and_behind_prints_also`,
  `waiting_and_behind_prints_the_note`, `conflict_lists_the_files`, and
  `every_line_starts_with_the_pull_request`.
- [ ] **Step 2:** run → fail. **Step 3:** implement. **Step 4:** pass; clippy, fmt.
- [ ] **Step 5:** commit `feat(xtask): events and lines of the pr watch (P53)`.

### Task 5: Digest of a failed job's log

**ACs:** CE-08W.2 (failing gate verdicts or tests and their first message lines).

**Files:** Create `xtask/src/watch/digest.rs` and fixtures
`xtask/tests/fixtures/pr-watch/log-gate-fail.txt`, `log-nextest-fail.txt`, `log-cargo-error.txt`.
Fixtures are real `--log-failed` output: fetch one of each from a failed run of this repository
with `gh run view --job <id> --log-failed` (find runs with
`gh run list --status failure --limit 30`); if no run of a kind exists, write a synthetic log in
the same format (prefix `<job>\t<step>\t<timestamp> `) and say so in a first comment line of the
fixture (it is skipped by the filter because it matches no rule).

**Interfaces — Produces:**
`pub fn digest(log: &str) -> Vec<String>`: strip the `<job>\t<step>\t` prefix and the leading
ISO timestamp from each line, then keep, in order:
- rows of the gate's verdict table whose verdict cell is `FAIL` (find the exact table format in
  `xtask/src/report.rs` and match on its cells, not on a guess);
- nextest lines containing `FAIL [`, and for each `panicked at` line it and the line after it;
- lines starting with `error[` or `error:`;
- lines containing `##[error]`;
the first 10, each cut to 200 characters (on a char boundary), de-duplicated in order. Nothing
found → `["(no failure lines found in the log; open the link)"]`.
`pub const MAX_LINES: usize = 10; pub const MAX_CHARS: usize = 200;`

- [ ] **Step 1:** failing tests, each `// AC: CE-08W.2`: `a_gate_table_gives_its_fail_rows`,
  `a_nextest_failure_gives_the_test_and_its_panic`, `a_cargo_error_gives_the_error_line`,
  `actions_error_lines_are_kept`, `at_most_ten_lines_of_at_most_200_chars` (a long non-ASCII line
  does not panic), `a_log_with_nothing_found_says_so`.
- [ ] **Step 2:** fail. **Step 3:** implement. **Step 4:** pass; clippy, fmt.
- [ ] **Step 5:** commit `feat(xtask): digest of a failed job's log (P53)`.

### Task 6: The loop and the command

**ACs:** CE-08W.1, CE-08W.3.

**Files:** Modify `xtask/src/watch/mod.rs`, `xtask/src/main.rs`; test in `watch/mod.rs`
(the fake is `#[cfg(test)]` inside the library) and `xtask/tests/cli.rs` (help only).

**Interfaces:**
- Consumes: Tasks 1–5.
- Produces:

```rust
pub trait Sleeper { fn sleep(&mut self, duration: Duration); }
pub struct RealSleeper;                       // std::thread::sleep
pub trait ConflictFinder { fn files(&mut self, pr: u64, head: &str) -> Result<Vec<String>>; }
pub struct GitConflicts { pub git: Git }      // fetch_branch("main"), fetch_pull_head(pr), then
                                              // conflicting_files("origin/main", head)
pub struct Options { pub pr: u64, pub interval: Duration }
pub const DEFAULT_INTERVAL: Duration;         // 30 s
pub const MIN_INTERVAL: Duration;             // 10 s
pub const ERRORS_BEFORE_REPORT: u32;          // 5
pub enum Outcome { Ended, NotFound(String) }  // NotFound carries the reason line
pub fn watch(github: &dyn PullRequests, conflicts: &mut dyn ConflictFinder,
             sleeper: &mut dyn Sleeper, options: &Options, out: &mut dyn Write) -> Result<Outcome>;
/// The pull request to watch: `given`, else the one of the current branch.
pub fn resolve_pr(github: &dyn PullRequests, git: &Git, given: Option<u64>) -> Result<Result<u64, String>>;
```

**Loop:** each poll reads `pr_state` then `checks` into a `Snapshot`. On success: reset the error
count; classify against the previous snapshot; if the kind is `Conflict` and the previous state's
kind was not, fill `files` from `ConflictFinder` (an error gives files `["(files not available:
<error>)"]`); compute `events(previous_state, &state)` (after a reported GitHub error,
`previous_state` is `None`, so the state is printed again); render with a digest closure that
calls `failed_log` once per job link (cache by link in a `HashMap`; a non-job check gives
`[description]` or nothing when empty; a log error gives `["(log not available: <error>)"]`);
write every line and `flush()` after each event; on `Merged`/`Closed` return `Ended`. On error:
`Error::Missing { what }` → write nothing and return `NotFound(format!("pr #{pr} · cannot watch:
missing {what}"))`; otherwise count it, and when the count reaches exactly 5 write
`github_error`. Sleep `interval` after every poll that did not end the watch.

**CLI:** `Command::PrWatch { pr: Option<u64>, #[arg(long, default_value_t = 30)] interval: u64 }`
named `pr-watch`. An interval below 10 → error message and exit 1 (clap `value_parser` range).
`main` builds `GhCli::for_checkout(&root, None)`, `resolve_pr` (no branch / detached `HEAD` →
`no pull request: HEAD is not on a branch`; `branch_pr` `None` → `no pull request for branch
<name>`; both printed to stderr, exit 1), then `watch` with `RealSleeper` and `GitConflicts`;
`Ended` → `Ok(true)`, `NotFound(reason)` → print to stderr, `Ok(false)`.

- [ ] **Step 1:** failing loop tests with `FakeGitHub::with_polls`, a `CountingSleeper` (records
  durations, never waits) and a `FakeConflicts` (returns given files, counts calls):
  - `prints_the_state_first_then_one_line_per_change` — polls Pending(0/2), Pending(0/2),
    Pending(2/2 CLEAN, first set), Green, Merged → exact output lines; no line for the repeat
    (`// AC: CE-08W.1`)
  - `ends_on_merged` and `ends_on_closed` — returns `Ended`, sleeper called polls−1 times
    (`// AC: CE-08W.1`)
  - `late_checks_delay_green` — poll 1 only `pr`, `approval` passed CLEAN → PENDING; poll 2 adds
    `ci / test` pending → PENDING 2/3; poll 3 all pass; poll 4 same → GREEN (`// AC: CE-08W.1`)
  - `pr_watch_without_a_number_uses_the_branch` — `resolve_pr(None)` on a temp repo on branch
    `phase/x` with `with_branch_pr("phase/x", Some(7))` → `Ok(Ok(7))`; `None` → the message
    `no pull request for branch phase/x` (`// AC: CE-08W.1`)
  - `new_head_starts_afresh` — Fail on head A, then Pending on head B → `new head` line, then a
    Fail on B prints its failures (`// AC: CE-08W.3`)
  - `four_errors_print_nothing_five_print_one_then_the_state` — 5 `Fail` polls, then Pending,
    then Merged → exactly one GITHUB ERROR line after the 5th, then the PENDING line, never a
    second error line for a 6th; the loop did not end on errors (`// AC: CE-08W.3`)
  - `a_missing_pull_request_ends_with_not_found` (`// AC: CE-08W.1`)
  - `a_conflict_prints_the_files_once` — two Conflict polls → `ConflictFinder` called once, files
    in the line (`// AC: CE-08W.2`)
  - `a_failed_job_log_is_read_once_per_job` — the same failed check over 3 polls → one
    `Call::FailedLog` (`// AC: CE-08W.2`)
  - `waiting_for_jann_keeps_watching_and_reports_a_later_conflict` (`// AC: CE-08W.2`)
  In `xtask/tests/cli.rs`: `pr_watch_help_names_the_interval` and
  `an_interval_below_ten_seconds_is_refused` (runs the binary; no network is reached because
  argument parsing fails first).
- [ ] **Step 2:** fail. **Step 3:** implement. **Step 4:** `cargo nextest run -p xtask` passes;
  clippy, fmt.
- [ ] **Step 5:** smoke test by hand: `cargo xtask pr-watch 96` prints `pr #96 · MERGED · …` and
  exits 0; `cargo xtask pr-watch 99999` exits 1 with the missing reason. Report both outputs.
- [ ] **Step 6:** commit `feat(xtask): pr-watch command (P53)`.

### Task 7: The working rules

**ACs:** CE-08W.4.

**Files:** Modify `CLAUDE.md`, `CONTRIBUTING.md` §1, `.claude/skills/theos-phase/SKILL.md`
step 3, `docs/gate.md` §1 (the paragraph at lines 117–119), `xtask/README.md` and `README.md`
(where they list xtask commands); create `xtask/tests/working_rules.rs`.

Content: exactly spec §5.6. In `CLAUDE.md`, the section "CI minutes" becomes "CI and pull
requests" with the bullets of §5.6 and the "which command for what" table as written there;
the `Commands` block gains `cargo xtask pr-watch <n>`; the code-conventions paragraph's
`(see "CI minutes")` points to "CI and pull requests". Keep: subagents never push, no
`needs-jann` by hand, `platforms` by label for the OS touched (until P54). Drop the four rules
§5.6 lists. `CONTRIBUTING.md` §1: replace "the runs cost money" and its two bullets by: push when
CI feedback helps; merge `origin/main` when the watch says `BEHIND` or `CONFLICT` (never rebase a
pushed branch); a pull request that waits for Jann is updated by his "Update branch". The skill's
step 3: replace the two cost sentences by the watch rule (Monitor, re-arm, finished only on
`GREEN`/`WAITING FOR JANN`/`MERGED`, merge main on `BEHIND`/`CONFLICT`). `docs/gate.md` §1: drop
the prices; the reason for Windows and macOS not running per PR is run time and the per-OS build,
until P54 changes the trigger. Keep P52's and P55's text if it is there after a merge.

**Test** (`xtask/tests/working_rules.rs`, read with `xtask::markdown` like `gate_doc.rs`), all
`// AC: CE-08W.4`:
- `claude_md_has_the_ci_and_pull_requests_section` — a `##` section "CI and pull requests"
  exists, "CI minutes" does not; its body contains `cargo xtask pr-watch`, `Monitor`,
  `origin/main`, and each of `GREEN`, `WAITING FOR JANN`, `MERGED`.
- `the_command_table_names_every_state` — the section has a table whose header is
  `When | Command` and whose first column, read across all rows, contains every word of
  `xtask::watch::state::STATE_WORDS` except `CLOSED` (spec §5.6's table has no `CLOSED` row; a
  row may name several words, such as `GREEN` / `MERGED`).
- `no_document_says_minutes_are_paid` — none of the four files contains `minutes are paid`,
  `cost money`, `$0.0`, or `next to merge` / `next in line`.
- `contributing_and_the_skill_name_the_watch` — both contain `pr-watch`.
- [ ] **Step 1:** write the test; run → fails. **Step 2:** edit the documents. **Step 3:** test
  passes; run `cargo xtask lints` and `cargo xtask needs` if it exists for docs, and read the
  output. **Step 4:** commit `docs: rules for watching pull requests (P53)` (scope `docs`).

### Task 8: Verify, open the PR, prove it live (controller, not a subagent)

- [ ] `cargo nextest run -p xtask`, clippy, fmt, `cargo xtask ac-trace --phase P53` — every
  CE-08W AC has a passing test. Read the output.
- [ ] Final review loop (`CLAUDE.md`).
- [ ] `docs/status.md`: P53 `pr-open`; Needs Jann entries if any.
- [ ] Push once, open `feat(xtask): pr watch (P53)` with the template filled (ACs, rounds,
  rulings, protected paths: `CLAUDE.md`, `CONTRIBUTING.md`, `.claude/skills/theos-phase/SKILL.md`,
  `docs/gate.md`). No auto-merge.
- [ ] Run `cargo xtask pr-watch <n>` under Monitor on the PR; paste its lines from push to
  `WAITING FOR JANN` into the description (spec §5.7), in the one allowed edit.
