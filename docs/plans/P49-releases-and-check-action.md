# P49 · Releases and the check action — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A release of `theos` and `theos-mcp` is one decision by Jann (merge the release PR); `--version` names version, commit, schema and protocol; tower-of-theos gets a check action that annotates findings.

**Architecture:** Two pull requests. The **gate PR** (`gate/release-pipeline`, worktree
`.worktrees/P49-gate-release-pipeline`) holds every protected file: release-plz and git-cliff
configuration, `release-plz.yml`, `release.yml`, two composite actions, the `linux` entry of the
OS table, `gate --every`, `ac-trace` on a tag, `xtask release plan|notes`, the tag ruleset, the
label `release`, and the docs. The **build PR** (`phase/P49-releases-and-check-action`, this
worktree) holds `--version`, `actions/theos-check/` and the version `0.1.0-rc.1`. The build PR
starts its code tasks only after the gate PR is merged, because `ac-trace --phase P49` needs the
gate PR's AC tests.

**Tech Stack:** Rust 2024 (xtask, `theos`, `theos-mcp`, `theos-studio`), `clap`, `cargo_metadata`
(+ its `semver`), `pulldown-cmark` via `xtask::markdown`, `yaml-rust2`, `toml`, `serde_json`,
`regex`; release-plz 0.4.3, git-cliff 2.14.2, GitHub Actions (composite actions, problem
matchers), `gh`.

**Spec:** `docs/specs/phases/P49-releases-and-check-action.md` (approved, #85). Read it with this
plan; section numbers below (§5.x) are the spec's.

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

- CE-17.3 A GitHub Action for tower-of-theos runs the released `theos check` and shows findings.
- CE-08R.1 Pushes to `main` keep one release PR up to date with the next version and a
  `CHANGELOG.md` section generated from the Conventional Commits since the last tag.
- CE-08R.2 Merging the release PR creates exactly one annotated tag `vX.Y.Z` on `main`; all
  crates carry that version; nothing is published to crates.io.
- CE-08R.3 The tag builds `theos` and `theos-mcp` for Windows, Linux and macOS (universal
  binary) with `--locked` and publishes them with `SHA256SUMS` in a GitHub Release whose notes
  are the changelog section, the macOS first-start steps and a link to the workflow run and the
  commit that built them.
- CE-08R.6 The release workflow runs the full test suite on Windows, Linux and macOS (Apple
  silicon and Intel) first and creates no release if any platform fails.
- CE-08R.4 A tag with `-rc.N` produces a GitHub pre-release.
- CE-08R.5 `theos --version` and `theos-mcp --version` print the version, the commit, the data
  model `schema_version` and the generator protocol version.

Project rules every task follows (CLAUDE.md): engineering directives 1–4; no `unwrap`/`expect`
outside tests; no `#[allow]`; public items documented; LF in files we write; tests carry
`// AC: <id>` above `#[test]`; commits are Conventional Commits with `Refs:`, `Phase: P49` (phase
branch only) and `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`; gate-branch commits use
scope `gate`, `release` or `xtask` and no `Phase:` footer. Subagents never push. Do not run the full
`cargo xtask gate` locally (Jann, 29 Nov): run the task's tests and `cargo xtask commit-msg`; CI
runs the gate.

## Review Focus

1. **A push to `main` that is not a release PR's merge, right after one that is** — the merge is
   still tagged, and the later push creates no tag (Task G6: `release` job has no concurrency
   group; test asserts it).
2. **A tag run** (detached `HEAD`, `push` event): `ac-trace` passes without a phase and every
   check runs; the dry run never reaches this path (Task G2 tests).
3. **`theos check` lines with a colon in the message, a project-relative path with spaces, and a
   position-less finding** — each line matches exactly one matcher with the right groups; notes
   and the summary on stderr match nothing (Task B2 tests).
4. **Tags `v0.1.0-beta.1`, `v1.0`, and a tag that differs from `Cargo.toml`** — `release plan`
   fails with a message naming the tag and the version (Task G4 tests).
5. **A `CHANGELOG.md` whose section heading carries a link and a date**
   (`## [0.1.0](https://…) - 2026-12-01`), and a version that appears only inside another
   section's text — `release notes` picks the heading by version only (Task G5 tests).

---

## Part 1 — gate PR (`gate/release-pipeline`)

Set up once: `git worktree add .worktrees/P49-gate-release-pipeline -b gate/release-pipeline
origin/main` from the main checkout. Every task G1–G9 works there. The ledger for both PRs is
`.superpowers/P49-ledger.md` in this (the phase) worktree.

### Task G1: The `linux` entry and `platforms --all`

**ACs:** CE-08R.6

**Files:**
- Modify: `xtask/src/platforms.rs` (table, `select`, `run`)
- Modify: `xtask/src/main.rs` (`Command::Platforms { all: bool }`)
- Modify: `xtask/tests/workflows.rs` (`EXPECTED_PLATFORMS`, `the_platform_table_is_windows_macos_and_intel`)

**Interfaces:**
- Produces: `pub const PLATFORMS: [Platform; 4]` with a fourth entry
  `Platform { name: "linux", runner: "ubuntu-latest", checks: "test,slow-tests,ui", ui: true, browsers_path: "~/.cache/ms-playwright" }`;
  `pub fn all() -> Vec<&'static Platform>`;
  `pub fn run(all: bool, output_file: Option<&OsStr>, out: &mut dyn Write) -> Result<bool>` —
  with `all` it writes every entry, without it the event's selection as today.
  CLI: `cargo xtask platforms [--all]`.

- [ ] **Step 1: Write the failing tests** in `platforms.rs`:
  - `// AC: CE-08R.6` `all_lists_every_os_of_a_release`: names of `all()` ==
    `["windows", "macos", "macos-intel", "linux"]`, and every entry's `checks` contains `test` and
    `slow-tests`.
  - `no_platforms_run_selects_linux`: for `schedule`, `workflow_dispatch` with every input true
    (including a `linux` input), and `pull_request` with label `linux`: `linux` is not in
    `names(...)`.
  - `the_all_flag_writes_every_entry`: `write_matrix`-style call through `run(true, Some(file), …)`
    without `GITHUB_EVENT_*`: the file holds `matrix=` with four entries.
  - In `workflows.rs`: `EXPECTED_PLATFORMS` gains the `linux` tuple; rename the test to
    `the_platform_table_is_windows_macos_intel_and_linux` and keep its assertions over the four.
- [ ] **Step 2: Run** `cargo nextest run -p xtask platforms` — expected FAIL (no `all`, table of 3).
- [ ] **Step 3: Implement.** `select` filters out `linux` explicitly for every event (the manual-run
  branch reads inputs by name, so a stray `linux` input must not select it). `run(all, …)`
  skips reading the event when `all`.
- [ ] **Step 4: Run** `cargo nextest run -p xtask platforms workflows` — PASS (the existing
  `platforms` workflow tests still pass: `platforms.yml` does not change in this task).
- [ ] **Step 5: Commit** `ci(gate): the linux entry and platforms --all` with `Refs: CE-08R.6`.

### Task G2: `gate --every` and `ac-trace` on a tag

**ACs:** CE-08R.6

**Files:**
- Modify: `xtask/src/scope.rs` (`for_run` takes `every: bool`)
- Modify: `xtask/src/gate.rs` (`Selection { only, skip, every: bool }`, passes it to `for_run`)
- Modify: `xtask/src/main.rs` (`Gate { …, #[arg(long)] every: bool }`; every other caller of `for_run` passes `false`)
- Modify: `xtask/src/checks/ac_trace/mod.rs` (`run`)

**Interfaces:**
- Produces: `pub fn for_run(root: &Path, ci: Option<&CiEvent>, every: bool) -> Scope`; with
  `every` it returns `Scope::Every { note: Some(EVERY_NOTE) }` before anything else, where
  `pub const EVERY_NOTE: &str = "--every was given (a release run): every selected check runs";`.
- Produces: `pub fn tag_of(github_ref: Option<&str>) -> Option<&str>` in `ac_trace/mod.rs`:
  `Some(name)` for `refs/tags/<name>`, else `None`. In `run`, a detached `HEAD` with
  `tag_of(std::env::var("GITHUB_REF").ok().as_deref())` being `Some` runs `run_phase(root, None, …)`
  instead of the error; the note says "the run is for the tag <name>, which has no phase".

- [ ] **Step 1: Write the failing tests:**
  - `scope.rs` `// AC: CE-08R.6` `every_runs_every_check_under_a_pull_request`: a temp repo
    whose PR changes only `docs/x.md` (reuse the helpers of the existing docs-only test);
    `for_run(root, Some(&pr_event), true)` == `Scope::Every { note: Some(EVERY_NOTE.into()) }`,
    and with `false` == `Scope::DocsOnly`.
  - `ac_trace` `tag_of_reads_only_tag_refs`: `refs/tags/v0.1.0-rc.1` → `Some("v0.1.0-rc.1")`;
    `refs/heads/main`, `None`, `refs/tags/` → `None`.
  - `ac_trace` `// AC: CE-08R.6` `a_detached_head_at_a_tag_checks_without_a_phase`: a temp repo
    with a detached `HEAD`; the function under test takes the ref as a parameter
    (`fn branch_for(root, ci, github_ref: Option<&str>) -> Result<BranchKind or phase None>`), so
    the test passes `Some("refs/tags/v0.1.0")` and gets no phase; with `None` it still errors with
    "HEAD is detached".
- [ ] **Step 2: Run** `cargo nextest run -p xtask scope ac_trace` — FAIL.
- [ ] **Step 3: Implement** as in Interfaces. Factor the branch decision out of `run` into
  `branch_for` so the env read stays in `run` only.
- [ ] **Step 4: Run** `cargo nextest run -p xtask` — PASS.
- [ ] **Step 5: Commit** `ci(gate): run every check on request and trace a tag without a phase`,
  `Refs: CE-08R.6`.

### Task G3: The shared `os-checks` action

**ACs:** CE-08R.6 (structure; the workflow tests are the proof)

**Files:**
- Create: `.github/actions/os-checks/action.yml`
- Modify: `.github/workflows/platforms.yml` (the `platform` job's work steps become one step)
- Modify: `xtask/tests/workflows.rs` (`platform_work_steps`, `step_kind`, `PLATFORM_*_AT`,
  `PLATFORM_UI_IF`, `LOCAL_ACTIONS`, and the tests that read the moved steps)

**Interfaces:**
- Produces: composite action `./.github/actions/os-checks` with inputs (all strings):
  `checks` (required), `cache-key` (required), `ui` (`'true'|'false'`, default `'false'`),
  `browsers-path` (default `''`), `browser-deps` (default `'false'`), `save-cache`
  (default `'false'`), `every-check` (default `'false'`), `gui-packages` (default `'false'`).
  Steps: setup (`cache-key`, `save-cache`, `gui-packages`) → `cargo xtask needs ui` with id
  `needs` when `inputs.ui == 'true'` → UI action when
  `inputs.ui == 'true' && steps.needs.outputs.needed == 'true' && hashFiles('editor-ui/package.json') != ''`
  (with `save-cache`, `browsers-path`, `browser-deps`) → `cargo xtask gate --only "$CHECKS"`, plus
  ` --every` when `inputs.every-check == 'true'` (as an env-driven bash branch, no expression in
  `run`, per `no_expressions_in_run_steps`).
- `platforms.yml` `platform` job: status step, checkout, `uses: ./.github/actions/os-checks` with
  `checks: ${{ matrix.checks }}`, `cache-key: ${{ matrix.name }}`, `ui: ${{ matrix.ui }}`,
  `browsers-path: ${{ matrix.browsers-path }}`, `save-cache: ${{ github.event_name == 'schedule' }}`,
  result step. Behaviour unchanged.

- [ ] **Step 1: Change the tests first:** the `platform` job now has 4 steps (pending, checkout,
  os-checks, result); a helper `os_checks_steps()` parses `.github/actions/os-checks/action.yml`
  and the tests that indexed the old work steps (`the_matrix_carries_every_property_of_a_platform`,
  `platforms_run_ui_on_windows_and_macos`, the UI-condition and gate-command checks) assert the
  same facts against the action's steps and the `with:` of the job's os-checks step.
  `step_kind` learns `./.github/actions/os-checks` → `"os-checks"`. `LOCAL_ACTIONS` gains the
  action with its conditioned steps. Add `boolean_inputs_are_compared_as_strings`: every `if:` in
  `os-checks` that names an input compares it with `== 'true'`. Nothing asserted before is
  dropped; each moved assertion keeps its message.
- [ ] **Step 2: Run** `cargo nextest run -p xtask --test workflows` — FAIL (action missing).
- [ ] **Step 3: Write** the action and the new `platform` job; move the comment block of
  `platforms.yml` that explains the steps into the action's description.
- [ ] **Step 4: Run** `cargo nextest run -p xtask --test workflows` — PASS.
- [ ] **Step 5: Commit** `ci(gate): share the steps of one OS in the os-checks action`,
  `Refs: CE-08R.6`.

### Task G4: `xtask release plan`

**ACs:** CE-08R.2, CE-08R.4

**Files:**
- Create: `xtask/src/release/mod.rs` (subcommand enum, registration), `xtask/src/release/plan.rs`
- Modify: `xtask/src/lib.rs` (`pub mod release;`), `xtask/src/main.rs` (`Command::Release { #[command(subcommand)] command: release::Command }`)

**Interfaces:**
- Produces:
  ```rust
  pub struct Plan { pub version: semver::Version, pub prerelease: bool, pub publish: bool }
  pub fn plan(tag: Option<&str>, workspace: &[(String, semver::Version)]) -> Result<Plan>
  pub fn workspace_versions(root: &Path) -> Result<Vec<(String, semver::Version)>> // cargo_metadata, without xtask
  ```
  `plan(Some("v0.1.0-rc.1"), ws)` → version 0.1.0-rc.1, `prerelease: true`, `publish: true`.
  `plan(None, ws)` → the shared workspace version, `publish: false`.
  Errors (`Error::Parse` with a message naming the input): tag without `v`; not SemVer (`v1.0`);
  a pre-release part other than `rc.N` with N a positive integer (`v0.1.0-beta.1`, `v0.1.0-rc`);
  any package whose version differs from the tag (message names the package and both versions);
  packages that disagree among themselves on a dry run.
  CLI: `cargo xtask release plan [--tag <name>]`. Under GitHub Actions the tag is
  `GITHUB_REF_NAME` when `GITHUB_REF_TYPE == "tag"` and `GITHUB_EVENT_NAME == "push"`; a
  `workflow_dispatch` at a tag is a dry run (`publish: false`). It writes
  `version=`, `prerelease=`, `publish=` and `matrix=` (from `platforms::all()`) to the step
  outputs with `github_output::append_output`, and the same four as one JSON object to stdout.

- [ ] **Step 1: Write the failing tests** in `plan.rs` (table-driven over a fake workspace of two
  packages):
  - `// AC: CE-08R.4` `an_rc_tag_is_a_prerelease`: `v0.1.0-rc.1` → prerelease true;
    `v0.1.0` and `v1.2.3` → false.
  - `// AC: CE-08R.4` `other_prerelease_parts_fail`: `v0.1.0-beta.1`, `v0.1.0-rc`, `v0.1.0-rc.0`.
  - `// AC: CE-08R.2` `a_tag_must_match_every_crate`: workspace `0.1.0`, tag `v0.1.1` → error
    whose text contains `theos` and `0.1.0`; `1.0`-style tags (`v1.0`) fail; a tag without `v` fails.
  - `// AC: CE-08R.2` `the_real_workspace_shares_one_version`: `workspace_versions(repo root)`
    has every `crates/*` package, no `xtask`, and one version.
  - `a_dry_run_publishes_nothing`: `plan(None, ws).publish == false`.
  - `the_event_decides_the_tag`: a pure helper `tag_from_env(event, ref_type, ref_name) -> Option<String>`:
    (`push`,`tag`,`v1.0.0`) → Some; (`workflow_dispatch`,`tag`,…) → None; (`pull_request`,…) → None.
- [ ] **Step 2: Run** `cargo nextest run -p xtask release::plan` — FAIL.
- [ ] **Step 3: Implement** with `cargo_metadata::semver` (no new dependency).
- [ ] **Step 4: Run** the tests — PASS.
- [ ] **Step 5: Commit** `feat(xtask): release plan reads the tag and the workspace version`
  (type `ci` if the commit-msg check refuses `feat` on a gate branch), `Refs: CE-08R.2, CE-08R.4`.

### Task G5: `xtask release notes`

**ACs:** CE-08R.3

**Files:**
- Create: `xtask/src/release/notes.rs`

**Interfaces:**
- Produces: `pub fn notes(changelog: &str, version: &semver::Version, run_url: &str, commit: &str) -> Result<String>`;
  `pub const MACOS_STEPS: &str` — the two bullets of `docs/release.md` §7 under a heading
  `### macOS: first start`, verbatim:
  ```
  - App: right-click **Theos Editor** › **Open** once, or allow it under System Settings › Privacy & Security.
  - CLI: `xattr -d com.apple.quarantine theos theos-mcp` after unpacking.
  ```
  Output: the section's body (heading line excluded), a blank line, `MACOS_STEPS`, a blank line,
  `Built by [run <id>](<run_url>) from commit [`<commit>`](<repo>/commit/<commit>).` — the repo URL
  is the `run_url` up to `/actions/`. The section is the level-2 heading (via
  `xtask::markdown::sections(text, 2)`) whose text contains the version as a whole token
  (`[0.1.0]`, `0.1.0`, `v0.1.0`, with an optional link and ` - <date>`), never a prefix
  (`0.1.0` must not pick `0.1.0-rc.1`). No section → `Error::Missing` naming the version.
  CLI: `cargo xtask release notes --version <v> --run-url <url> --commit <sha> [--changelog CHANGELOG.md]`, stdout only.

- [ ] **Step 1: Write the failing tests:**
  - `// AC: CE-08R.3` `the_notes_hold_the_section_the_macos_steps_and_the_run`: a changelog with
    `## [Unreleased]`, `## [0.1.0-rc.1](https://x/compare/…) - 2026-12-01` (two groups), and
    `## [0.0.9]`; the notes hold the rc section's groups, not 0.0.9's, contain `MACOS_STEPS`, the
    run URL and the full commit hash.
  - `a_version_is_not_a_prefix_of_another`: asking `0.1.0` with only `0.1.0-rc.1` present fails.
  - `a_missing_section_fails`: error text contains the version.
  - `// AC: CE-08R.3` `the_macos_steps_are_those_of_release_md`: `docs/release.md` §7 contains
    both bullet texts of `MACOS_STEPS`.
- [ ] **Step 2: Run** — FAIL. **Step 3: Implement.** **Step 4: Run** — PASS.
- [ ] **Step 5: Commit** `feat(xtask): release notes from the changelog section`, `Refs: CE-08R.3`.

### Task G6: release-plz, git-cliff and `release-plz.yml`

**ACs:** CE-08R.1, CE-08R.2

**Files:**
- Create: `release-plz.toml` (spec §5.2, with `pr_body`), `cliff.toml`, `CHANGELOG.md` (header only:
  `# Changelog` and one line pointing to `docs/release.md`), `.github/actions/changelog/action.yml`,
  `.github/workflows/release-plz.yml`, `xtask/src/release/config.rs` (tests only + pin reader)
- Modify: `gate/tools.toml` (new table `[release]` with `release-plz = "0.4.3"`,
  `git-cliff = "2.14.2"`; `cargo xtask tools` keeps checking `[tools]` only — test it),
  `xtask/src/tools.rs` (`--print-install-spec --table <name>`, default `tools`),
  `xtask/tests/workflows.rs` (`ALL_WORKFLOWS` += `release-plz.yml`; named exceptions)

**Interfaces:**
- `cliff.toml`: `[git] conventional_commits = true, filter_unconventional = true, tag_pattern = "v[0-9].*"`,
  `commit_parsers` for `feat`→Features, `fix`→Fixes, `perf`→Performance, `docs`→Documentation,
  `revert`→Reverts, breaking (`body = ".*BREAKING CHANGE.*"` or `!`) →
  Breaking changes first, and `skip = true` for `refactor|test|build|ci|chore`; `commit_preprocessors`
  turning a trailing `(#N)` into a link `([#N](https://github.com/FPGSchiba/theos-editor/pull/N))`.
  Verify keys against git-cliff 2.14.2 by running it locally on a scratch clone (download the
  release binary into the scratchpad, like the spec's release-plz probe).
- Every job of `release-plz.yml` that calls `cargo xtask` gets it from `./.github/actions/xtask`
  (the cached binary of `main`) and runs `target/xtask-bin/debug/xtask --root . …`, so no job
  builds the workspace.
- `.github/actions/changelog`: inputs `version` (required), `base` (default `origin/main`). Steps:
  install git-cliff with `taiki-e/install-action` (pinned SHA, tool spec read from
  `gate/tools.toml [release]` through `cargo xtask tools --print-install-spec --table release`),
  `git show "$BASE:CHANGELOG.md" > CHANGELOG.md`, then
  `git cliff --unreleased --tag "v$VERSION" --prepend CHANGELOG.md`.
- `release-plz.yml`: `on: push: branches [main]` and `pull_request: types [synchronize]` (the
  changelog job only, `if: startsWith(github.head_ref, 'release-plz-')`); `permissions:
  contents: read`. Jobs:
  - `release` (push only, no `concurrency`): checkout `fetch-depth: 0`, App token
    (`actions/create-github-app-token`, `app-id: ${{ secrets.RELEASE_APP_ID }}`,
    `private-key: ${{ secrets.RELEASE_APP_PRIVATE_KEY }}`), `release-plz/action` `command: release`
    with `version` from the pin, `GITHUB_TOKEN` = App token.
  - `release-pr` (push only, `needs: release`, `concurrency: { group: release-plz-pr, cancel-in-progress: false }`):
    token, `release-plz/action` `command: release-pr`, then checkout of
    `fromJSON(steps.release-pr.outputs.pr).head_branch` with the App token kept, the changelog
    action with the workspace version (`cargo metadata` via `cargo xtask release plan`'s JSON),
    commit as the App's bot (`git -c user.name="<slug>[bot]" -c user.email="<id>+<slug>[bot]@users.noreply.github.com"`,
    the id from `gh api /users/<slug>[bot] --jq .id`) and push only when `git diff --quiet` fails.
    Message `chore(release): changelog of v<version>`.
  - `changelog` (pull_request on `release-plz-*` only, same concurrency group): the last half of
    `release-pr` against the PR's branch.
- Produces: `pub fn release_pins(root: &Path) -> Result<BTreeMap<String, String>>` (reads
  `[release]`), and `tools --print-install-spec --table release`.

- [ ] **Step 1: Write the failing tests** in `config.rs` (read the real files with `toml`):
  - `// AC: CE-08R.1` `// AC: CE-08R.2` `release_plz_toml_is_git_only_and_tags_once`: `git_only`,
    `release_always = false`, `changelog_update = false`, `git_release_enable = false`,
    `git_tag_name = "v{{ version }}"` in `[workspace]`; exactly one `[[package]]` with
    `git_tag_enable = true`, named `theos-editor`; `xtask` with `release = false`;
    `features_always_increment_minor = true`; `pr_name = "chore(release): v{{ version }}"`.
  - `// AC: CE-08R.2` `every_crate_inherits_the_one_version_and_publishes_nothing`: every
    `crates/*/Cargo.toml` has `version.workspace = true`; the root `[workspace.package]` has
    `publish = false`.
  - `// AC: CE-08R.1` `cliff_keeps_the_changelog_types`: the set of commit types with a group ==
    `{feat, fix, perf, docs, revert}`, the skipped set == `{refactor, test, build, ci, chore}`,
    and `regex::Regex::new(tag_pattern)` matches `v0.1.0-rc.1` and `v1.2.3` but not `0.1.0`.
  - `the_release_pins_are_used_everywhere`: every `version:` / tool spec of release-plz and
    git-cliff in `.github/**` equals `release_pins`.
  - `the_release_pr_body_passes_pr_body`: take `pr_body` from `release-plz.toml`, remove Tera
    tags with `regex` (`\{%.*?%\}` and `\{\{.*?\}\}`, dot-all), run
    `checks::pr_body::check_body(template, Some(&rendered))` — passes.
  - `release_commits_pass_commit_msg`: `chore(release): v0.1.0-rc.1` and
    `chore(release): changelog of v0.1.0-rc.1` give no `problems` on branch `release-plz-2026-12-01`
    (call `commit_msg`'s message rules, making `problems` `pub(crate)` if needed).
  - In `workflows.rs`: `// AC: CE-08R.1` `release_plz_runs_release_then_the_release_pr_on_main`
    (job order, `needs`, triggers, the `release` job has no `concurrency`, the PR jobs share
    `release-plz-pr`); `ALL_WORKFLOWS` += `release-plz.yml`; the named exceptions of spec §5.6
    for `token_reaches_only_the_steps_that_call_github` and
    `only_the_approval_checkouts_keep_the_git_credentials`, each in a `const` list with a test
    that the list is exactly those steps.
- [ ] **Step 2: Run** `cargo nextest run -p xtask release workflows` — FAIL.
- [ ] **Step 3: Write** the files. Probe locally before committing: on a scratch clone, run
  release-plz 0.4.3 `update` and git-cliff 2.14.2 `--unreleased --tag v0.1.0` and read the output;
  a `feat(ui)` commit touching only `editor-ui/` must appear. Note the probe in the ledger.
- [ ] **Step 4: Run** — PASS.
- [ ] **Step 5: Commit** `ci(release): release-plz and the changelog from every commit`,
  `Refs: CE-08R.1, CE-08R.2`.

### Task G7: `release.yml`

**ACs:** CE-08R.3, CE-08R.6, CE-08R.4

**Files:**
- Create: `.github/workflows/release.yml`
- Modify: `xtask/tests/workflows.rs` (`ALL_WORKFLOWS` += `release.yml`, new tests, named exceptions)

**Interfaces:**
- Consumes: `cargo xtask release plan` outputs (G4), `release notes` (G5), `os-checks` with
  `every-check: 'true'` (G3), the changelog action (G6), `platforms::all()` via `plan`'s `matrix`.
- Triggers: `push: tags: ['v*']`; `pull_request: types: [labeled]` with job-level
  `if: github.event_name != 'pull_request' || github.event.label.name == 'release'`;
  `workflow_dispatch`. `permissions: contents: read`;
  `concurrency: { group: release-${{ github.event.pull_request.number || github.ref }}, cancel-in-progress: ${{ github.event_name == 'pull_request' }} }`.
- Jobs and needs: `plan` → `test` (matrix `fromJSON(needs.plan.outputs.matrix)`, `fail-fast: false`,
  checkout `fetch-depth: 0`, os-checks with `cache-key: ${{ matrix.name == 'linux' && 'test' || matrix.name }}`,
  `save-cache: 'false'`, `every-check: 'true'`, `browser-deps` true on linux, `gui-packages` =
  the entry's checks on linux) → `build` (matrix of three: windows-latest
  `x86_64-pc-windows-msvc` zip; ubuntu-latest `x86_64-unknown-linux-gnu` tar.gz; macos-latest
  both Apple targets, `lipo -create`, `codesign -s -`, `universal-apple-darwin` tar.gz) →
  `assemble` (download, `sha256sum * > SHA256SUMS`, changelog action on a dry run, notes, upload
  `release-<version>` with `retention-days` 7 or 90) → `publish` (`if: needs.plan.outputs.publish == 'true'`,
  `permissions: contents: write`; create, or upload `--clobber` + edit when `gh release view`
  succeeds; `--prerelease` from `plan`). `plan` on a dry run installs release-plz from the pin and
  runs `release-plz update` before `release plan`; on a tag it runs `release notes` once as a
  pre-check. Archive name: `theos-<built version>-<target>.<ext>` holding `theos[.exe]` and
  `theos-mcp[.exe]`; the built version comes from `cargo xtask release plan` in the build job's own
  checkout.

- [ ] **Step 1: Write the failing tests** in `workflows.rs`:
  - `// AC: CE-08R.6` `release_tests_every_os_before_it_builds`: `test` uses the matrix from
    `plan`, `fail-fast: false`, runs os-checks with `every-check: 'true'`; `build` needs `test`;
    `assemble` needs `build`; `publish` needs `assemble`.
  - `// AC: CE-08R.3` `release_builds_both_binaries_locked_for_three_targets`: every build command
    contains `--release --locked -p theos -p theos-mcp`; the targets are exactly the three of
    `docs/release.md` §3 (read the table with `xtask::markdown`); the macOS job runs `lipo -create`
    and `codesign -s -`.
  - `// AC: CE-08R.3` `release_publishes_the_archives_sums_and_notes_only_on_a_tag`: `publish`'s
    `if` is exactly the plan output check; its command names `SHA256SUMS` and `--notes-file`.
  - `// AC: CE-08R.4` `release_marks_an_rc_as_prerelease`: the publish step passes
    `--prerelease` exactly when `PRERELEASE == 'true'` (env from `plan`).
  - `release_runs_on_the_label_on_demand_and_on_tags`: triggers as above, no `pull_request`
    `paths`, no `synchronize`.
  - Exceptions: `no_step_condition_except_the_cache_ones` learns the `publish` job's condition and
    the dry-run-only steps by name; `token_reaches_only_the_steps_that_call_github` learns the
    `gh release` step.
- [ ] **Step 2: Run** `cargo nextest run -p xtask --test workflows` — FAIL.
- [ ] **Step 3: Write** `release.yml`. All `actions/*` and third-party actions pinned by SHA
  (`actions_pinned_by_sha`); no expression inside a `run:` (env instead).
- [ ] **Step 4: Run** — PASS.
- [ ] **Step 5: Commit** `ci(release): the release workflow with its dry run`,
  `Refs: CE-08R.3, CE-08R.4, CE-08R.6`.

### Task G8: Tag ruleset and the label `release`

**ACs:** CE-08R.2

**Files:**
- Modify: `gate/ruleset-tags.json` (`{ "type": "creation" }`; `bypass_actors: [{ "actor_id": <App id>, "actor_type": "Integration", "bypass_mode": "always" }]`)
- Modify: `gate/repo-settings.toml` (label `release`, colour `fbca04`, description
  "Run the release workflow's dry run on this pull request")
- Modify: the settings tests in `xtask/src/github/settings.rs` if they pin the label set or the
  ruleset rules.

**The App id is Jann's (spec §8).** Write the label now. Write the ruleset change only when Jann
has given the id; until then the PR description lists it as the one open item, and the ledger
says so. Never guess an id.

- [ ] **Step 1: Test** `// AC: CE-08R.2` `only_the_app_creates_release_tags` in `settings.rs`:
  `ruleset-tags.json` has rules `creation`, `update`, `deletion` and exactly one bypass actor of
  type `Integration`. Add with the ruleset change.
- [ ] **Step 2–4:** red, change, green (`cargo nextest run -p xtask settings`).
- [ ] **Step 5: Commit** `ci(gate): only the release app creates tags` / `ci(gate): the label release`.

### Task G9: Documentation

**Files:**
- Modify: `docs/release.md` (§2 flow with git-cliff and `release_always`; §4 the configuration as
  built; §6 "a commit of Jann's on the release PR makes the next push to `main` reopen it from
  `main`: edit just before merging"; the dry run, its label and `workflow_dispatch`)
- Modify: `docs/gate.md` (§1: `release-plz.yml`, `release.yml`, label `release`, `gate --every`,
  `ac-trace` on a tag, the release PR body; §5 unchanged; the tag ruleset)
- Modify: `CONTRIBUTING.md` §5 (tags are created by the release App through the pipeline)

- [ ] **Step 1:** Write the docs. Keep `gate_md_names_the_job_that_runs_each_check` and the other
  doc-reading tests green: `cargo nextest run -p xtask` — PASS.
- [ ] **Step 2: Commit** `docs(gate): the release pipeline in release.md, gate.md and CONTRIBUTING`.

### Gate PR: review, label, PR

- [ ] Final review loop (CLAUDE.md) over `gate/release-pipeline` against the spec.
- [ ] `cargo xtask commit-msg` on the branch — pass.
- [ ] Push once; open the PR `ci(release): the release pipeline (gate)` with the template filled
  (ACs: the gate PR's tests; Protected paths: every file of G1–G9; open item: the App id if not
  given). Do not enable auto-merge.
- [ ] After the review loop, add the label `release` once for the dry run; read its result and
  link the run and the artifact in the PR (one description edit, at the end).

---

## Part 2 — build PR (`phase/P49-releases-and-check-action`, this worktree)

Starts after the gate PR is merged: merge `origin/main` into this branch first.

### Task B1: `--version` for both binaries

**ACs:** CE-08R.5

**Files:**
- Create: `crates/theos-studio/build_commit.rs` (build-script code, not a module of the crate)
- Create: `crates/theos/build.rs`, `crates/theos-mcp/build.rs`
- Create: `crates/theos-studio/src/build_info.rs`; Modify: `crates/theos-studio/src/lib.rs`
  (`pub mod build_info; pub use build_info::{BuildInfo, GENERATOR_PROTOCOL};`)
- Modify: `crates/theos/src/main.rs`, `crates/theos-mcp/src/main.rs` (clap `version` +
  `long_version`)
- Test: `crates/theos/tests/cli/version.rs` (+ `mod version;` in `cli/main.rs`),
  `crates/theos-mcp/tests/mcp/version.rs` (+ registration)

**Interfaces:**
- `build_commit.rs`: `fn emit_commit()` — the whole logic of spec §5.9: env `THEOS_COMMIT` first;
  else `git rev-parse HEAD` in `CARGO_MANIFEST_DIR`; `cargo:rerun-if-env-changed=THEOS_COMMIT`;
  `cargo:rerun-if-changed=` for `--git-path HEAD`, `--git-path packed-refs`, and on an attached
  HEAD `--git-path <git symbolic-ref -q HEAD>`, each joined to `CARGO_MANIFEST_DIR`;
  `cargo:rustc-env=THEOS_COMMIT=<sha or unknown>`. Never panics; every failure → `unknown`.
  Each binary's `build.rs`: `include!("../theos-studio/build_commit.rs"); fn main() { emit_commit(); }`.
- `theos_studio::GENERATOR_PROTOCOL: u32 = 1`.
- `pub struct BuildInfo { pub binary: &'static str, pub version: &'static str, pub commit: &'static str, pub schema_version: i64, pub generator_protocol: u32 }`,
  `pub fn build_info(binary: &'static str, version: &'static str, commit: &'static str) -> BuildInfo`
  (fills schema from `theos_content::SCHEMA_VERSION`), `impl Display` printing exactly:
  ```
  <binary> <version>
  commit <commit>
  schema_version <n>
  generator protocol <n>
  ```
  (no trailing newline; clap adds one). Each binary builds the string once
  (`LazyLock<String>` or a `const fn`-free helper) and sets `#[command(version, long_version = …)]`.

- [ ] **Step 1: Write the failing tests:**
  - `build_info.rs` unit: `display_has_four_lines_in_order` (fixed inputs → exact text).
  - `// AC: CE-08R.5` `theos_version_names_version_commit_schema_and_protocol`: run
    `theos --version`; stdout lines 1–4 match `^theos 0\.\d+\.\d+(-rc\.\d+)?$` (use
    `env!("CARGO_PKG_VERSION")` literally instead of a pattern), `^commit ([0-9a-f]{40}|unknown)$`,
    `schema_version 1`, `generator protocol 1`; and in this git checkout the commit equals
    `git rev-parse HEAD` of the repo (skip-free: the test is in a git checkout under CI and locally).
  - `// AC: CE-08R.5` the same for `theos-mcp --version`.
  - `short_version_stays_one_line`: `theos -V` prints one line `theos <version>`.
- [ ] **Step 2: Run** `cargo nextest run -p theos -p theos-mcp -p theos-studio version` — FAIL.
- [ ] **Step 3: Implement.** Probe the staleness case by hand before committing: in this worktree,
  `cargo build -p theos`, make an empty commit, build again, `theos --version` shows the new
  commit; note it in the ledger.
- [ ] **Step 4: Run** — PASS.
- [ ] **Step 5: Commit** `feat(cli): version, commit, schema and protocol in --version`,
  `Refs: CE-08R.5`, `Phase: P49`.

### Task B2: The check action

**ACs:** CE-17.3

**Files:**
- Create: `actions/theos-check/action.yml`, `actions/theos-check/theos-check.json`,
  `actions/theos-check/README.md`
- Test: `crates/theos/tests/cli/check_action.rs` (+ `mod check_action;`)
- Fixture (if no existing project gives both line forms): `crates/theos/tests/fixtures/check-action/`
  — a synthetic project (marked synthetic in its `theos.toml` comment) with one record that has
  an error at a position and one finding without a position.

**Interfaces:**
- Matcher file: `{"problemMatcher": [{"owner": "theos-check-position", "pattern": [{"regexp": "^([^:]+):(\\d+):(\\d+): (error|warning) ([^:\\s]+): (.*)$", "file": 1, "line": 2, "column": 3, "severity": 4, "code": 5, "message": 6}]}, {"owner": "theos-check", "pattern": [{"regexp": "^([^:]+): (error|warning) ([^:\\s]+): (.*)$", "file": 1, "severity": 2, "code": 3, "message": 4}]}]}`.
- `action.yml` as spec §5.10: inputs `token` (required), `project` (`.`), `args` (`''`); one bash
  step per spec step; ref and repo from `github.action_ref`/`github.action_repository` via `env`,
  falling back to parsing `$GITHUB_ACTION_PATH`; archive by `runner.os`/`runner.arch`;
  `gh release download`; checksum of its own line (`grep " $ARCHIVE\$" SHA256SUMS | sha256sum -c -`,
  `shasum -a 256 -c -` on macOS); unpack; add matcher, run, keep the code, remove both owners, exit.

- [ ] **Step 1: Write the failing tests:**
  - `// AC: CE-17.3` `every_finding_line_matches_one_matcher_with_its_fields`: run
    `theos check <fixture>`; load the matcher JSON with `serde_json`, compile both regexps with
    `regex`; for each stdout line exactly one matcher matches; for the positioned line the groups
    equal the path, line, column, `error`, the rule and the message that `theos check --json` gives
    for the same finding; for the position-less line likewise without line/column. stderr lines
    match no matcher.
  - `// AC: CE-17.3` `a_colon_in_the_message_stays_in_the_message`: a synthetic line
    `a b/c.md:3:7: warning rule-x: see: this` → file `a b/c.md`, message `see: this`.
  - `// AC: CE-17.3` `the_action_downloads_the_released_archive_and_checks_it`: parse `action.yml`
    with `yaml-rust2` (dev-dependency of `theos` if missing; it is in the workspace): the archive
    names it can pick are exactly the three of `docs/release.md` §3 (with `<version>` → the tag
    without `v`); a `gh release download` step comes before the step that runs `theos check`; the
    checksum command comes before the unpack; the matcher file it adds exists.
- [ ] **Step 2: Run** `cargo nextest run -p theos check_action` — FAIL.
- [ ] **Step 3: Write** the three files (and the fixture if needed).
- [ ] **Step 4: Run** — PASS.
- [ ] **Step 5: Commit** `feat(cli): the theos-check action with its problem matcher`,
  `Refs: CE-17.3`, `Phase: P49`.

### Task B3: First version, status, PR

**Files:**
- Modify: root `Cargo.toml` (`[workspace.package] version = "0.1.0-rc.1"`), `Cargo.lock`
  (`cargo update --workspace --offline`)
- Modify: `docs/status.md` (P49 `in-progress` with the plan commit; `pr-open` before the PR;
  Needs Jann list per spec §8)

- [ ] **Step 1:** Set the version, update the lock, run `cargo nextest run -p theos -p theos-mcp`
  (the version tests use `CARGO_PKG_VERSION`) — PASS. Commit `chore(release): start at 0.1.0-rc.1`,
  `Refs: CE-08R.2`, `Phase: P49`.
- [ ] **Step 2:** Final review loop over the branch; `cargo xtask ac-trace --phase P49` shows all
  seven ACs with passing tests; `cargo xtask commit-msg` — pass.
- [ ] **Step 3:** Set P49 `pr-open`; push once; open `feat(release): releases and the check action (P49)`
  with the template filled. No protected path, so enable auto-merge.
