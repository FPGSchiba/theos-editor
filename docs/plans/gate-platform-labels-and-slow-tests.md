# Platform labels and the slow tests — implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `platforms` runs show only the OS jobs they run, so no skipped entry hides a real one;
`slow-tests` on a pull request runs when the dependency tree or the build-relevant part of the
root manifest of a crate with slow tests changes, not on any change to `Cargo.toml`/`Cargo.lock`.

**Architecture:** A new `xtask platforms` subcommand picks the OS entries of a run from the event
and writes them as a matrix; `platforms.yml` becomes one `select` job plus one matrix job. The
`slow-tests` check becomes a folder module: `members` (which members have slow tests, via `syn`),
`manifest` (root `Cargo.toml` compared via `toml`), `tree` (`cargo tree` of a member, compared
between the merge base, checked out in a temporary work tree, and the head).

**Tech Stack:** Rust 2024, `syn` (full, visit), `toml`, `serde_json`, `cargo tree`, `git worktree`,
GitHub Actions matrix (`fromJSON`), `yaml-rust2` in the workflow tests.

**Spec:** `docs/superpowers/specs/2026-11-28-platform-labels-and-slow-tests-design.md`

**Branch / worktree:** `gate/platform-labels-and-slow-tests` in
`.worktrees/gate-labels-slow-tests`. One PR, title `ci(gate): platform labels and the slow tests'
trigger (gate)`. Protected paths: it waits for Jann (no auto-merge).

## Global Constraints

- Gate change, no phase: no ACs, no `// AC:` tags, no `Refs:` or `Phase:` footer. Commits:
  Conventional Commits, summary ≤ 72 characters ending ` (gate)`, footers
  `Claude-Session: 23efbf7f-aafa-4d3a-919c-53a365bd7d00` and
  `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Engineering directives 1–4 of `CLAUDE.md` bind every task (small modules with one job; use
  cargo, `syn`, `toml` — never hand-parse Rust or TOML; the gate never flags ordinary code).
- Safe by default: every doubt (parse error, cargo or git failure, unknown table, new member)
  runs the slow tests; nothing may make them run *less* than the design says.
- Push to `main`, manual and scheduled runs, and the local `cargo xtask gate` keep their current
  slow-tests rules.
- No `unwrap`/`expect` outside tests, no `#[allow]`, errors with `thiserror` (`xtask::Error`).
- No `${{ }}` expression with event text inside a `run:` script; pass values through `env`.
- The check names stay `platforms / windows`, `platforms / macos`, `platforms / macos-intel`.
- No test may have a name segment that starts with `slow_` (the profiles would move it).
- `cargo xtask gate` passes locally (Windows) before the push; push once.

## Review Focus

1. A path dependency prints its absolute path in `cargo tree`; base (temp work tree) and head
   differ only by that path → must compare equal. Test in Task 3.
2. A member with slow tests that does not exist at the merge base (`cargo tree -p` fails there)
   → slow tests run. Test in Task 4.
3. A `workflow_dispatch` payload whose boolean inputs arrive as strings `"true"`/`"false"` or as
   JSON booleans → both read. Test in Task 5.
4. A label other than `windows`/`macos` (`approved`, `needs-jann`) → no OS job and no xtask build
   (the `select` job is skipped). Test in Task 6.
5. A Rust file that does not parse in a member → counts as having slow tests. Test in Task 1.

---

### Task 1: Which members have slow tests, by name, not by text

**Files:**
- Move: `xtask/src/checks/slow.rs` → `xtask/src/checks/slow/mod.rs` (keep `run`, `needed_by`,
  `ALWAYS`, `watched`, `watched_dirs`, `inside`, `NOT_NEEDED`, the module doc)
- Create: `xtask/src/checks/slow/members.rs` (`Member`, `members`, `has_slow_tests`, `MARKER`,
  `GATE_PACKAGE`, moved out of `mod.rs`; re-exported from `slow` so `xtask/tests/slow.rs` keeps
  compiling)
- Modify: `xtask/src/checks/ac_trace/rust_tags.rs` — make `is_test_attribute` `pub(crate)`
- Test: unit tests in `members.rs`; `xtask/tests/slow.rs`

**Interfaces:**
- Produces: `pub fn has_slow_tests(root: &Path, dir: &str, sources: &[String]) -> Result<bool>`
  (same signature, new meaning); `pub fn file_has_slow_tests(path: &str, text: &str) -> bool`.

- [ ] **Step 1: Write the failing unit tests** in `members.rs` for `file_has_slow_tests`:
  - `"#[test]\nfn slow_full_run() {}\n"` → true
  - `"#[tokio::test]\nasync fn slow_x() {}\n"` → true (last path segment `test`)
  - `"mod slow_runs { #[test] fn a() {} }\n"` → true; `"mod slow_runs;\n"` → true
  - path `crates/m/tests/maps/slow_golden.rs`, text `"//! x\n"` → true (file stem)
  - `"fn slow_alias() -> u8 { 1 }\n"` → false (helper, not a test) — the `theos-vcs` case
  - `"// slow_ in a comment\nconst S: &str = \"slow_\";\n"` → false
  - `"fn (\n"` (does not parse) → true
  - nested: `"mod a { mod b { #[test] fn slow_c() {} } }\n"` → true
- [ ] **Step 2:** `cargo nextest run -p xtask -E 'test(file_has_slow_tests)'` → fails to compile
  (function missing).
- [ ] **Step 3: Implement** `file_has_slow_tests`: stem check via `std::path::Path::file_stem`,
  then `syn::parse_file`; on error return true; else a `syn::visit::Visit` that sets a flag on
  an `ItemMod` whose ident starts with `MARKER`, or an `ItemFn` whose ident starts with `MARKER`
  and has an outer attribute for which `rust_tags::is_test_attribute` is true. `has_slow_tests`
  reads each file of the member (as today) and returns true on the first file for which
  `file_has_slow_tests` is true.
- [ ] **Step 4: Add the real-workspace test** to `xtask/tests/slow.rs`:
  `members_of_this_workspace_with_slow_tests` — `slow::members(&root())?` filtered by
  `has_slow_tests` gives exactly `["crates/theos-maps"]`.
- [ ] **Step 5:** `cargo nextest run -p xtask` → all pass (the existing marker tests in
  `xtask/tests/slow.rs` still pass: their fixture is a `#[test] fn slow_full_run`).
- [ ] **Step 6: Commit** `refactor(gate): find slow tests by name with syn (gate)`.

### Task 2: The root manifest, compared outside the parts that cannot change a test

**Files:**
- Create: `xtask/src/checks/slow/manifest.rs`
- Test: unit tests in it

**Interfaces:**
- Produces: `pub const IGNORED: [&str; N]` (dotted paths) and
  `pub fn counts(base: Option<&str>, head: Option<&str>) -> bool` — whether the root `Cargo.toml`
  changed in a part that can change a slow test's outcome. `None` = file missing on that side.

`IGNORED`, exactly: `workspace.members`, `workspace.exclude`, `workspace.dependencies`,
`workspace.lints`, `workspace.metadata`, `workspace.package.version`,
`workspace.package.repository`, `workspace.package.license`, `workspace.package.description`,
`workspace.package.authors`, `workspace.package.homepage`, `workspace.package.readme`,
`workspace.package.keywords`, `workspace.package.categories`, `workspace.package.publish`.

- [ ] **Step 1: Write the failing tests** (base = a small manifest with `[workspace]`
  `resolver = "3"`, `members`, `[workspace.package]` `version`/`edition`,
  `[workspace.dependencies] a = "1"`, `[workspace.lints.rust] x = "deny"`):
  - identical text, or only comments/whitespace/key order changed → false
  - each `IGNORED` path changed (members added, dependency added, lint changed, version bumped)
    → false
  - `edition` changed → true; `resolver` changed → true
  - `[profile.test] opt-level = 3` added → true; `[patch.crates-io]` added → true
  - an unknown new table `[foo]` → true
  - either side does not parse → true; one side `None` and the other `Some` → true;
    both `None` → false
- [ ] **Step 2:** run them → fail (module missing).
- [ ] **Step 3: Implement**: parse both with `toml::Table`, remove every `IGNORED` path (walk
  the dotted segments; a missing segment is fine), compare the two tables with `==`.
- [ ] **Step 4:** tests pass.
- [ ] **Step 5: Commit** `feat(gate): compare the root manifest's build part (gate)`.

### Task 3: The dependency tree of a member

**Files:**
- Create: `xtask/src/checks/slow/tree.rs`
- Test: unit tests in it

**Interfaces:**
- Consumes: `crate::process::{CargoCommand, capture_cargo}`.
- Produces: `pub fn command(package: &str) -> CargoCommand`;
  `pub fn normalize(output: &str) -> BTreeSet<String>`;
  `pub fn tree(root: &Path, package: &str) -> Result<Option<BTreeSet<String>>>` — `None` when
  cargo fails (the package does not exist there, the lock is out of date).

- [ ] **Step 1: Write the failing tests:**
  - `command("theos-maps").args` equals `["tree", "-p", "theos-maps", "-e", "normal,build,dev",
    "--target", "all", "--prefix", "none", "--locked", "-f", "{p} {f}"]`
  - `normalize` drops the duplicate marker: `"a v1.0.0 x (*)"` and `"a v1.0.0 x"` → one line
    `"a v1.0.0 x"`
  - `normalize` drops an absolute local path: `"theos-map-format v0.0.0 (D:\\w\\crates\\f) "`
    on Windows and `"theos-map-format v0.0.0 (/w/crates/f) "` elsewhere both give
    `"theos-map-format v0.0.0"`; build the absolute path with `std::env::temp_dir()` so the test
    holds on every OS (Review Focus 1)
  - keeps `(proc-macro)` and a git source `(https://github.com/x/y#abc123)`
  - trims trailing spaces; blank lines dropped; result sorted (a `BTreeSet`)
- [ ] **Step 2:** run → fail.
- [ ] **Step 3: Implement**; `tree` runs `capture_cargo(root, &command(package))` and maps
  `Some(text)` → `Some(normalize(&text))`.
- [ ] **Step 4:** tests pass; also a test `tree_of_this_workspace_names_its_dependencies`
  (`tree(&workspace_root, "xtask")?` contains a line starting `syn v2.`).
- [ ] **Step 5: Commit** `feat(gate): read a member's dependency tree with cargo tree (gate)`.

### Task 4: The pull request rule uses the tree and the manifest

**Files:**
- Create: `xtask/src/worktree.rs` — `in_worktree`, `add_worktree`, `clear`, `remove_worktree`
  moved from `xtask/src/checks/coverage/baseline.rs` (unchanged behaviour), registered in
  `lib.rs`; `baseline.rs` calls it
- Modify: `xtask/src/checks/slow/mod.rs`
- Modify: `xtask/src/main.rs` (help text of `SlowTests`)
- Test: `xtask/tests/slow.rs`

**Interfaces:**
- Consumes: Tasks 1–3; `changes::of_pull_request`, `Git::{merge_base, show}`.
- Produces: `pub fn in_worktree<T>(git: &Git, dir: &Path, sha: &str, work: impl FnOnce(&Path) ->
  Result<T>) -> Result<T>`; `ALWAYS` becomes `[&str; 4]` (no `Cargo.toml`, `Cargo.lock`);
  `pub fn needed_by(root: &Path, pull_request: &PullRequestEvent) -> Result<Option<String>>` —
  `Some(reason)` when needed, `None` when not. `run` writes `slow tests needed: <reason>` to
  `out` before running them.

Order of `needed_by` (first hit wins, cheap first): (1) a changed path under `watched_dirs` or
in `ALWAYS` → `"<path> changed"`; (2) neither `Cargo.toml` nor `Cargo.lock` changed → `None`;
(3) `manifest::counts(git.show(merge_base, "Cargo.toml"), fs::read head)` →
`"the root Cargo.toml changed outside <IGNORED list>"`; (4) for each member with slow tests:
head `tree` vs base `tree` in `in_worktree(git, root/target/xtask/slow-tests/base, merge_base,
…)` (one work tree for all members); a `None` on either side →
`"cargo tree of <pkg> failed at <side>"`; unequal → `"the dependency tree of <pkg> changed"`;
(5) `None`.

- [ ] **Step 1: Write the failing tests** in `xtask/tests/slow.rs` (temporary repos, as the
  existing ones; the fixture workspace needs `Cargo.lock` committed, so run
  `cargo generate-lockfile --offline` in it, with no registry dependencies):
  - `a_new_member_in_the_manifest_does_not_need_the_slow_tests`: the fixture lists its members
    explicitly; the PR adds `crates/other` (no deps) to `members` and regenerates the lock, so
    `Cargo.toml` and `Cargo.lock` both change but the tree of `crates/maps` does not → `None`
    (the P11 case)
  - `a_dependency_of_a_member_with_slow_tests_needs_them`: `crates/maps` gains a path dependency
    on a new member `crates/extra` via `[workspace.dependencies]` → `Some` naming `crates/maps`'s
    package and "dependency tree"
  - `a_profile_change_needs_them`: `[profile.test] opt-level = 1` → `Some`, reason names
    `Cargo.toml`
  - `a_member_with_slow_tests_new_at_the_head_needs_them` (Review Focus 2) → `Some`, either
    path rule (1) or "failed at the merge base"
  - existing `a_pull_request_needs_the_slow_tests_when_it_can_change_them` updated: a change to
    `Cargo.lock` alone with identical trees → `None`
  - after any call, `git worktree list` shows no work tree under `target/xtask/slow-tests`
- [ ] **Step 2:** run → fail.
- [ ] **Step 3: Implement** the move of the work tree helpers (run the coverage tests to show no
  change), then `needed_by` as ordered above, `NOT_NEEDED` reworded to the new rule, the module
  doc and the `SlowTests` help text updated.
- [ ] **Step 4:** `cargo nextest run -p xtask` → pass.
- [ ] **Step 5: Commit** `feat(gate): run the slow tests when their dependency tree changes (gate)`.

### Task 5: `xtask platforms` picks the OS entries of a run

**Files:**
- Create: `xtask/src/platforms.rs`; register in `lib.rs`; `Command::Platforms` in `main.rs`
- Modify: `xtask/src/needs.rs` — make `OUTPUT_FILE` and the step-output appender reusable
  (`pub(crate) fn append_output(file: &Path, line: &str) -> Result<()>`)
- Test: unit tests in `platforms.rs`

**Interfaces:**
- Produces:
  ```rust
  #[derive(Serialize, Clone, PartialEq, Eq, Debug)]
  pub struct Platform { pub name: &'static str, pub runner: &'static str,
      pub checks: &'static str, pub ui: bool, pub browsers_path: &'static str }
  pub const PLATFORMS: [Platform; 3];
  pub fn select(event_name: &str, payload: &serde_json::Value) -> Vec<&'static Platform>;
  pub fn run(output_file: Option<&OsStr>, out: &mut dyn Write) -> Result<bool>;
  ```
  Serialized field names in kebab case (`browsers-path`).

`PLATFORMS`, exactly:
| name | runner | checks | ui | browsers_path |
|---|---|---|---|---|
| `windows` | `windows-latest` | `clippy,test,slow-tests,lints,ac-trace,ui` | true | `~/AppData/Local/ms-playwright` |
| `macos` | `macos-latest` | `clippy,test,slow-tests,lints,ac-trace,ui` | true | `~/Library/Caches/ms-playwright` |
| `macos-intel` | `macos-15-intel` | `test,slow-tests` | false | `""` |

`select`: `schedule` → windows, macos; `workflow_dispatch` → each of `inputs.windows`,
`inputs.macos`, `inputs.macos_intel` that is JSON `true` or the string `"true"`;
`pull_request` → the entry whose name equals `label.name`, only `windows` or `macos`;
anything else → empty. `run` reads `GITHUB_EVENT_NAME`/`GITHUB_EVENT_PATH`, writes
`matrix=<compact JSON array>` to the output file and the same JSON to `out`; outside Actions it
prints the selection for the schedule.

- [ ] **Step 1: Write the failing tests:** schedule → `["windows","macos"]`; dispatch with
  `{"windows":"true","macos":"false","macos_intel":"true"}` → `["windows","macos-intel"]`, and
  with JSON booleans the same (Review Focus 3); label `macos` → `["macos"]`; label `approved`
  → `[]`; label `macos-intel` → `[]` (on demand only); `push` → `[]`; the JSON of one entry
  equals `{"name":"windows","runner":"windows-latest","checks":"…","ui":true,
  "browsers-path":"~/AppData/Local/ms-playwright"}`; `run` with a temp output file writes one
  line starting `matrix=[`.
- [ ] **Step 2:** run → fail. **Step 3:** implement. **Step 4:** pass.
- [ ] **Step 5: Commit** `feat(gate): pick the platforms of a run in xtask (gate)`.

### Task 6: `platforms.yml` creates only the jobs it runs

**Files:**
- Modify: `.github/workflows/platforms.yml`
- Modify: `xtask/tests/workflows.rs` (the platform model: `PLATFORM_JOBS`, `runner_for`,
  `commands_of`, `runs`, `condition_of`, `assert_condition_text` and the tests that use them)

Workflow shape:
- job `select` (`name: select`, `ubuntu-latest`, `timeout-minutes: 15`), `if: github.event_name
  != 'pull_request' || github.event.label.name == 'windows' || github.event.label.name ==
  'macos'`; steps: checkout (no history), `./.github/actions/xtask`, `id: select` running
  `target/xtask-bin/debug/xtask --root . platforms`; `outputs.matrix`.
- job `platform` (`name: ${{ matrix.name }}`), `needs: select`, `if:
  needs.select.outputs.matrix != '[]'`, `runs-on: ${{ matrix.runner }}`, `timeout-minutes: 150`,
  `strategy: { fail-fast: false, matrix: { include: ${{ fromJSON(needs.select.outputs.matrix) }} } }`,
  `concurrency: { group: platforms-${{ github.event.pull_request.number || github.run_id }}-${{ matrix.name }}, cancel-in-progress: ${{ github.event_name == 'pull_request' }} }`;
  steps as today with `cache-key: ${{ matrix.name }}`, `save-cache: ${{ github.event_name ==
  'schedule' }}`, the `needs ui` step and the UI action only `if: matrix.ui`, `browsers-path:
  ${{ matrix.browsers-path }}`, and the gate step `env: CHECKS: ${{ matrix.checks }}`,
  `shell: bash`, `run: cargo xtask gate --only "$CHECKS"`.
- The header comment explains why (one job per entry, so no skipped entry covers a real check).

- [ ] **Step 1: Rewrite the platform tests first:** the platform model reads `PLATFORMS` from
  `xtask::platforms` instead of `PLATFORM_JOBS`; assert: two jobs `select`, `platform`; the
  `select` condition names exactly the labels `windows` and `macos` (Review Focus 4); the matrix
  is `fromJSON(needs.select.outputs.matrix)`; `runs-on`, cache key, browsers path and the
  `--only` list all come from `matrix.*`; the concurrency group ends in `matrix.name`; no `run:`
  holds `${{`; the existing trigger tests (`on.schedule`, `workflow_dispatch` inputs,
  `pull_request: labeled`) keep their assertions.
- [ ] **Step 2:** `cargo nextest run -p xtask --test workflows` → fail.
- [ ] **Step 3:** rewrite `platforms.yml`. **Step 4:** pass.
- [ ] **Step 5: Commit** `ci(gate): create only the platform jobs a run runs (gate)`.

### Task 7: Docs and the full gate

**Files:**
- Modify: `docs/gate.md` §1 (the slow-tests paragraph "On a pull request, `slow-tests` runs…",
  the "Windows and macOS" paragraph, the §-table row `slow-tests` at line ~170 that cites
  `xtask/src/checks/slow.rs:46`), `platforms.yml` header, `xtask/src/checks/slow/mod.rs` doc

- [ ] **Step 1:** rewrite those passages to the new rules (tree, manifest with the `IGNORED`
  list, `syn` member detection; `select` + matrix, why skipped entries are gone). Keep
  `xtask/tests/gate_doc.rs` green.
- [ ] **Step 2:** `cargo xtask gate` on Windows → every check `pass` or `not needed`; read the
  output.
- [ ] **Step 3: Commit** `docs(gate): the new platforms and slow-tests rules (gate)`.

### Task 8 (pivot, directive 3): the build graph from `cargo metadata`

Three final reviews in a row found packages or features the `cargo tree` comparison missed
(C1 workspace feature unification, I1 vendored path copies, round-2 I-1 optional dependencies
turned on by another member). Jann approved replacing it with cargo's resolved graph
(design §2 rule 3, revised).

**Files:**
- Create: `xtask/src/checks/slow/graph.rs`
- Delete: `xtask/src/checks/slow/tree.rs`, `xtask/src/checks/slow/normalize.rs` (and their tests)
- Modify: `xtask/src/checks/slow/mod.rs` (`trees_differ`, `difference`, reasons, module doc),
  `xtask/tests/slow.rs`, `docs/gate.md` §1 (rule 3 text and the slow-tests table row)

**Interfaces:**
- Consumes: `crate::process::cargo_metadata(root, false, true, false) -> Result<Metadata>`
  (`cargo_metadata` crate; `Metadata::resolve`, `Node { id, deps, features }`, `NodeDep::pkg`,
  `Package { id, name, version, source, manifest_path }`).
- Produces:
  ```rust
  /// One package of a member's build graph, as compared between the two sides.
  #[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
  pub struct Entry { pub name: String, pub version: String, pub source: String,
                     pub features: Vec<String> /* sorted */ }
  /// The build graph of each package in `packages`, read once from `cargo metadata` at `root`:
  /// `None` for a package the metadata does not have; Err only when cargo fails.
  pub fn read(root: &Path, packages: &[&str]) -> Result<BTreeMap<String, Option<BTreeSet<Entry>>>>;
  /// The closure of `package` over `resolve.nodes`, from a parsed `Metadata` (pure, unit-tested).
  pub fn closure(metadata: &Metadata, package: &str) -> Option<BTreeSet<Entry>>;
  ```
  `source`: registry/git → the `Package::source` string; path package (no source) → its folder
  (manifest parent) relative to the workspace root with `/`, or the absolute path when outside.
  In `mod.rs`, a cargo failure on either side → `Some("cargo metadata failed at <side>: …")`
  (needed); a git failure creating the base work tree stays "could not check out the base
  commit"; unequal sets → `Some("the build graph of <pkg> changed: <first differing entry>")`.
  The trigger (any `Cargo.toml` or `Cargo.lock` changed), `base_sha` as the base side, the work
  tree path and the removal guarantees stay as they are.

- [ ] **Step 1: Tests first.** Unit tests of `closure` on a small `Metadata` parsed from a JSON
  fixture string (hand-written, minimal): reaches transitive deps; includes an optional dep that
  is in `deps` of the node; path source becomes relative; features sorted; unknown package →
  `None`. Behaviour tests in `xtask/tests/slow.rs` (keep every existing one, adapt reason texts):
  - the round-2 I-1 case: `vendor/helper` (excluded from the workspace, path dependency) is an
    optional dependency of `format` behind feature `big`; on `main` member `extra` (no slow
    tests) turns `big` on; the PR bumps only `helper`'s version (its `Cargo.toml`) and the lock
    → `Some`, reason names the build graph
  - the C1 case (feature turned on by `extra/Cargo.toml` only) → `Some`
  - the P11 case (new member, no shared deps changed) → `None`
  - a lock-only regeneration with no graph change → `None`
- [ ] **Step 2:** run → fail. **Step 3:** implement; delete `tree.rs`, `normalize.rs`.
- [ ] **Step 4:** `cargo fmt`, `cargo clippy -p xtask --all-targets -- -D warnings`,
  `cargo nextest run -p xtask` → pass.
- [ ] **Step 5:** docs/gate.md §1 rule 3 and the table row describe the graph; ≤ 100 columns.
- [ ] **Step 6: Commit** `fix(gate): compare the slow tests' build graph from cargo metadata (gate)`.

### After the tasks

Final judged review loop (`CLAUDE.md`), then one push and the PR (template filled, rulings
listed, no auto-merge). Proof of the label fix needs one labelled run of this PR with both
labels; ask Jann whether to spend it (Windows ≈ 60 min, macOS ≈ 35 min), since `CLAUDE.md` puts
OS labels only on PRs with OS code.
