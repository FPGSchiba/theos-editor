# Theos content editor — umbrella spec

Status: accepted when this file is merged by Jann · version 19 · 8 Dec 2026 (version 1: 31 Oct 2026;
version 2, 5 Nov 2026, adds the world atlas, quests and art from lore: G19, P20–P28, slices S8 and
S9; version 3, 10 Nov 2026, moves the map generator to Rust in this repo, decision 0003: G1, G4,
G11, G20, P08 rewritten, P09 (with `theos gen`), P22 and P23 adjusted, P29, P30 and slice S10;
version 4, 12 Nov 2026, takes in the map generation research, decision 0004: CE-76.5; P29
becomes settlements and child maps at the state of the art (CE-78 reworded); new P34 Interiors
(CE-80) with the room graph; P30 becomes the generator half of stacked levels (CE-79.1 reworded)
and P45 the Atlas half; new P31 Floor frame and places, P32 Recipe families and P33 Map metrics
and batch tool (CE-81 to CE-83) in a new slice S11; the research track in §5; version 5 splits
P06 into P06 Command layer and repo lock (CE-20, CE-22.2), P46 Git read (CE-21) and P47 Git write
(CE-22.1, CE-22.3), with no AC reworded; version 6 splits P05 into P05 CLI and hook, P48 MCP
read and P49 Releases and the check action, and CE-08R.3 names the run and commit that built a
release instead of build provenance, which GitHub offers private repositories only on GitHub
Enterprise Cloud; version 7, 25 Nov 2026, adds P50 Leaner CI (CE-08C) after the included runner
minutes ran out, and rewords G2, CE-08.3 and CE-08R.6 for it; version 8, the same day, runs
P50's checks in three parallel jobs so CI reports as fast as before: CE-08C.1, CE-08C.2,
CE-08C.5 and CE-08.3 reworded; version 9, 28 Nov 2026, adds P51 Window chrome (CE-84): the
editor's own title bar and menu bar instead of the OS bar, and a page that never scrolls;
version 10, 29 Nov 2026, adds CE-39.5, the theme switch, to P14; version 11, 1 Dec 2026,
adds P52 Fast slow tests (CE-08S): the slow tests split, spread over parallel jobs and skipped
when their inputs already passed; version 12, 1 Dec 2026,
adds P53 PR watch (CE-08W), a watcher of a pull request's checks and mergeability with the
working rules of a public repository, and P54 Platforms on every pull request (CE-08P);
version 13, 1 Dec 2026, adds P55 Coverage without a cold baseline (CE-08V) and rewords CE-08C.2
for it; version 14, 1 Dec 2026, rewords G2 for P54 (CE-08P.2); version 15, 1 Dec 2026, adds P56
Fifteen-minute gate (CE-08T); version 16, 2 Dec 2026, rewords CE-08T.1 and CE-08T.4: pull
request runs restore caches, and the warm times come from the first pull request after P56;
version 17, 4 Dec 2026, adds the crate `theos-build` to G4 (P49: the commit of `--version`); version 18, 4 Dec 2026,
adds the crates `theos-process` and `theos-gen-protocol` to G4 (P09: process trees and the
generator protocol); version 19, 8 Dec 2026, CE-12.1 names the runners of the per-pull-request
checks, because Intel macOS runs only for releases (P49))
Owner of architecture: Jann · Built by: Claude Code with superpowers

This spec defines the whole build as phases. Each phase runs one superpowers cycle:
**phase spec → plan → subagent-driven build → final review loop → PR**
(`.claude/skills/theos-phase/SKILL.md`).

**Precedence:** this file > `docs/architecture.md`, `docs/specs/data-model.md`,
`docs/generators.md`, `docs/gate.md` > phase spec (`docs/specs/phases/`) > plan (`docs/plans/`).
A phase spec adds detail; it never changes an acceptance criterion (AC) defined here. Changing an
AC is an edit of this file and needs Jann's approval.

**Readable copies** of vision, architecture, data model and plan live in Confluence (TOT). Work
sessions cannot reach Confluence; this repo is the source of truth for building.

## 1. Goal

A working content editor for Tower of Theos, without the engine: lore, world, people, story,
concepts and maps as Markdown records in git; checked against canon on every change; edited by
Jann in a desktop app and by Claude through MCP using the same validated commands; with
generative workflows (maps, concept art) built in, including notes that feed the next run; with an
atlas that ties places, people, enemies, spawns and quests to the maps; and with concept art and 2D
assets generated from the lore through prepared pipelines that agents can run.

## 2. Global constraints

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
- **G4** Crates: `theos-content`, `theos-vcs`, `theos-studio`, `theos-map-format`, `theos-maps`,
  `theos-process`, `theos-gen-protocol` (libs); `theos-build` (lib, build-dependency of the binaries only); `theos`, `theos-mcp`,
  `theos-editor` (bins); `xtask`. Paths `crates/<name>`, `xtask/`. UI in `editor-ui/`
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

## 3. Phases

Slices say what Jann can do once their phases are merged; Jira tracks slices.

| Phase | Name | Repo | Slice | Depends on |
|---|---|---|---|---|
| P00 | Foundation and gate | theos-editor | S2 | – |
| P01 | Content layout and templates | tower-of-theos | S1 | – |
| P02 | Records and grammars | theos-editor | S2 | P00 |
| P03 | Kinds, index, search, lenses | theos-editor | S2 | P02 |
| P04 | Validation, lore rules, ledger, formalism mirror | theos-editor | S2 | P03 |
| P05 | CLI and hook | theos-editor | S2 | P04 |
| P06 | Command layer and repo lock | theos-editor | S3 | P04 |
| P07 | Agent sessions, review, MCP propose | theos-editor | S3 | P05, P06, P47, P48 |
| P08 | Map format and terrain generator | theos-editor | S4 | P00 |
| P09 | Generator layer and generator tools | theos-editor | S4 | P07, P08 |
| P10 | Prose editor research | theos-editor | S1 | – |
| P11 | Editor shell and Codex | theos-editor | S5 | P06 |
| P12 | Manuscript editor | theos-editor | S5 | P10, P11 |
| P13 | Changes and Review screens | theos-editor | S5 | P07, P11 |
| P14 | Start and Settings | theos-editor | S6 | P11 |
| P15 | Lenses, Scripts, Graph | theos-editor | S6 | P04, P12 |
| P16 | Generative screens: Concepts, ComfyUI, Maps | theos-editor | S7 | P09, P12 |
| P17 | AI drafts and semantic search | theos-editor | S7 | P04, P15 |
| P18 | Installer, first run, Code preset | theos-editor | S7 | P14, P49 |
| P19 | Comments | theos-editor | S5 | P12, P13 |
| P20 | Content layout for world and art kinds | tower-of-theos | S8 | P01 |
| P21 | World kinds: enemies, spawns, quests | theos-editor | S8 | P07 |
| P22 | Map pins, cameras and frames | theos-editor | S8 | P09 |
| P23 | Map recipes and blockout generator | tower-of-theos | S8 | P08, P29, P34 |
| P24 | Quest screen and flow editor | theos-editor | S8 | P12, P21 |
| P25 | Atlas | theos-editor | S8 | P16, P22, P24 |
| P26 | Style bible and briefs | theos-editor | S9 | P17, P21 |
| P27 | Asset pipelines | theos-editor | S9 | P16, P22, P26 |
| P28 | Workflow catalogue and asset guide | tower-of-theos | S9 | P20, P23 |
| P29 | Settlements and child maps | theos-editor | S8 | P08 |
| P30 | Levels in the generator | theos-editor | S10 | P34 |
| P31 | Floor frame and places | theos-editor | S11 | P08 |
| P32 | Recipe families | theos-editor | S11 | P09, P16, P31 |
| P33 | Map metrics and batch tool | theos-editor | S11 | P32 |
| P34 | Interiors | theos-editor | S8 | P08 |
| P45 | Atlas level switcher | theos-editor | S10 | P25, P30 |
| P46 | Git read | theos-editor | S3 | P05 |
| P47 | Git write | theos-editor | S3 | P06, P46 |
| P48 | MCP read | theos-editor | S2 | P05 |
| P49 | Releases and the check action | theos-editor | S2 | P05, P48 |
| P50 | Leaner CI | theos-editor | S2 | P00 |
| P51 | Window chrome | theos-editor | S5 | P11 |
| P52 | Fast slow tests | theos-editor | S2 | P50 |
| P53 | PR watch | theos-editor | S2 | P50 |
| P54 | Platforms on every pull request | theos-editor | S2 | P53 |
| P55 | Coverage without a cold baseline | theos-editor | S2 | P50 |
| P56 | Fifteen-minute gate | theos-editor | S2 | P54, P55 |

Core track runs in order P00 → P02 → … → P07; the git phases P46 (after P05) and P47 (after P06
and P46) and the MCP read phase P48 (after P05) belong to it and come before P07. P49 can run
beside P06 and P07 once P48 is merged. P01, P08 and P10 can run in parallel sessions in their
own worktrees. UI phases start after P06. P20, P23, P29 and P34 can also run in parallel
sessions once their dependencies are merged. P28 runs in a session linked to Jann's PC, where
ComfyUI runs. The map phases of version 4 run P31 → P32 → P33 after P08 and P09 (decision
0004). Phase numbers P35–P44 are held by proposals of the map generation research
(`research/map-generation/09-proposed-phases.md`) that are not phases yet (§5). P50, P52–P56
change only the gate and can run beside any phase.

Slices: **S1** write lore now (P01, P10) · **S2** canon checks (P00, P02–P05, P48–P50, P52–P56) · **S3**
propose and review (P06, P07, P46, P47) · **S4** maps (P08, P09) · **S5** core UI (P11–P13,
P19, P51) · **S6** complete UI (P14, P15) · **S7** pictures and places (P16–P18) · **S8** the
world on the map (P20–P25, P29, P34) · **S9** art from lore (P26–P28) · **S10** indoor floors
(P30, P45) · **S11** designable floors (P31–P33).

---

### P00 · Foundation and gate

The repo skeleton and the gate of `docs/gate.md`. This phase changes protected paths, so its PR
waits for Jann.

**CE-08 Workspace, CI and gate**
- CE-08.1 The workspace with all crates of G4 (empty, documented) builds and tests in CI on
  Linux and Windows.
- CE-08.2 CI fails when a crate depends on an engine crate without feature `engine`.
- CE-08.3 Every check of `docs/gate.md` §1 (except `ui`) runs in a required status check on
  `main` (`gate`, `test`, `coverage`, `pr` or `approval`); branch protection and repo settings
  match `docs/gate.md` §6.
- CE-08.4 `cargo xtask gate` gives the same verdicts as CI on Windows and Linux.
- CE-08.5 `approval` fails for a PR that touches a protected path without the label `approved`
  and passes once it is added; CI adds `needs-jann` to such PRs.
- CE-08.6 `ac-trace` fails for a phase AC without a tagged test and for a tag naming an unknown AC.
- CE-08.7 `pr-body` fails for a description missing a template section.
- CE-08.8 `coverage` fails when a crate is below its floor or drops more than allowed below `main`.
- CE-08.9 `pr-title` fails for a title that is not a Conventional Commit ending with `(PNN)`,
  `(gate)`, `(docs)` or a release title.
- CE-08.10 `commit-msg` fails when any commit of the PR is not a Conventional Commit.
- CE-08.11 The workspace has one version in `[workspace.package]` that every crate inherits.
- CE-08.12 A scheduled workflow runs `clippy` and `test` on macOS weekly and on demand.

### P01 · Content layout and templates (tower-of-theos)

The PR waits for Jann (content repo).

**CE-01 Content layout**
- CE-01.1 `theos.toml`, `.theos/` and the folder tree of `docs/architecture.md` §2 exist, each
  top-level folder with a README.
- CE-01.2 `.gitattributes` forces LF for `md`, `toml`, `yaml`, `json`, `py`.
- CE-01.3 `.theos/cache` is ignored.
- CE-01.4 The root README says where each kind lives, that system canon stays in Confluence,
  that binaries live in a separate folder the user syncs, and that the clone must be on a local disk.

**CE-03 Record templates**
- CE-03.1 One template per kind in `templates/records/`; a record made from it in Obsidian has
  valid front matter.
- CE-03.2 Obsidian settings in `.obsidian/` point at the templates and treat `[[id]]` links as
  file links; VS Code snippets exist for every kind.

### P02 · Records and grammars

**CE-09 Record model and front-matter patcher**
- CE-09.1 Every record in the fixture corpus round-trips byte for byte.
- CE-09.2 Setting one field changes only that field's lines.
- CE-09.3 Anchors, aliases, tags, multi-line scalars, flow maps and deeper nesting are rejected
  with line and column.
- CE-09.4 CRLF input is read; output is LF.

**CE-10 Body grammars**
- CE-10.1 S-004 of the corpus parses into its beats with their attribute links.
- CE-10.2 Voice blocks, design notes and note callouts parse with their title tokens; note states
  `open`, `resolved by [[id]]` and `dropped` are recognised.
- CE-10.3 A malformed beat attribute, callout title or wikilink reports its line.
- CE-10.4 Bodies round-trip byte for byte.

The fixture corpus starts with the examples of `docs/specs/data-model.md` and synthetic records;
real records are added once the lore import exists.

### P03 · Kinds, index, search, lenses

**CE-11 Kinds and schemas**
- CE-11.1 Every kind of the data model has a schema; every corpus record validates or reports
  exact errors.
- CE-11.2 A link to a kind not allowed for that field is an error.
- CE-11.3 A `schema_version` mismatch gives a clear message.
- CE-11.4 Unknown fields warn.
- CE-11.5 Kinds are registered by editor parts through the registry, not hard-coded in one list.

**CE-12 Index**
- CE-12.1 A full index of 500 records takes under one second on the runners of the
  per-pull-request checks (Linux, Windows and macOS on Apple silicon).
- CE-12.2 Changing one file updates that record and its backlinks only.
- CE-12.3 Duplicate ids, dangling links and file names that differ from ids are findings with paths.
- CE-12.4 Deleting the cache rebuilds the same index.

**CE-13 Search and effective lenses**
- CE-13.1 Full-text search returns ranked records with the matching text.
- CE-13.2 An npc's effective lens shows which layer each value comes from.
- CE-13.3 A child overriding a parent value shows as an override.

### P04 · Validation, lore rules, ledger, formalism mirror

**CE-14 Validator core**
- CE-14.1 A setting that lowers a guardrail is rejected with a message.
- CE-14.2 Findings carry rule, severity, file and line.
- CE-14.3 Validating one record also validates the neighbours it affects.

**CE-15 Lore rules and ledger**
- CE-15.1 never-confirm, no-overshoot, inworld-vocab, reveal-order, requires and three-clue each
  have a passing and a failing fixture.
- CE-15.2 An allowlist entry without a reason is an error.
- CE-15.3 The ledger is built from clue records into the cache and printed by `theos ledger`.
- CE-15.4 A missing binary or a hash mismatch is a warning.
- CE-15.5 A note title with an unknown state, or `addresses` naming a note that does not exist, is
  an error.

**CE-16 Shared Formalism mirror**
- CE-16.1 `canon/formalism/_source.json` (written once by a private session from Confluence)
  generates the records `E1`…`E18`.
- CE-16.2 A record citing `E7` resolves.
- CE-16.3 A hand edit of a mirror record fails the check.
- CE-16.4 Regenerating is idempotent.

### P05 · CLI and hook

Version 6 splits the former P05 (CLI, hook, releases, MCP read) into three phases. P48 builds the
MCP read tools. P49 builds the release pipeline, `--version` and the check action for
tower-of-theos. Where an earlier phase spec hands work to "P05", the MCP read tools mean P48, and
releases and `--version` mean P49. P05 also builds what the hook shares with P47's commit
(CE-22.1): the git runner and the staged snapshot in `theos-vcs`, and the staged check in
`theos-studio`. P05's and P06's phase specs agree on these.

**CE-17 CLI and hook**
- CE-17.1 `theos check | ledger | new | schema | hook install` with `--json` output.
- CE-17.2 The hook refuses a commit with a never-confirm violation and checks the staged snapshot.

### P06 · Command layer and repo lock

The first of the three phases that version 5 made of the command layer and git; P46 reads git and
P47 writes it. The repo lock is built here with its first writer: the commands of this phase write
under it, and P47's git writes take the same lock (architecture §8).

**CE-20 Command layer**
- CE-20.1 A blocking finding rejects the command and leaves files untouched.
- CE-20.2 Undo restores the bytes.
- CE-20.3 Renaming an id updates every inbound link in one command.

**CE-22 Git write and repo lock** (CE-22.1 and CE-22.3 in P47)
- CE-22.2 The repo lock keeps two writers apart across processes.

### P07 · Agent sessions, review, MCP propose

**CE-23 Agent sessions**
- CE-23.1 Two parallel sessions never touch the human working tree or each other.
- CE-23.2 Ids reserved by two sessions never collide.
- CE-23.3 Propose calls of a paused session fail with "paused".
- CE-23.4 Closing a session removes its worktree and keeps its branch until reviewed.

**CE-24 Review core**
- CE-24.1 Approval aborts when the merged result has errors.
- CE-24.2 A change to a canon truth or a `never` truth is high significance.
- CE-24.3 Approval waits and names the record when the human has uncommitted edits to it.
- CE-24.4 Reject keeps the branch and marks the entry.

**CE-25 Review CLI**
- CE-25.1 `theos review list | show | approve | reject --note` approves a proposal end to end.
- CE-25.2 `show` prints the word diff and findings.

**CE-26 MCP propose tools**
- CE-26.1 `codex_propose`, `script_propose`, `review_list` exist; every proposal appears in
  `theos review list`.
- CE-26.2 A proposal touching a locked record fails with the reason.
- CE-26.3 A proposal with blocking findings returns them and commits nothing.

### P08 · Map format and terrain generator

The first part of the Rust map generator of decision 0003: the package format and the terrain
kind of `theos_maps` 0.3.0, which this generator replaces. Before the build, a gate PR adds the two
crates to the gate's crate lists and bans the std float methods (decision 0003 §12).

**CE-76 Map package format** (`theos-map-format`, `docs/map-package.md`)
- CE-76.1 A package written by `theos-map-format` and read back gives the same manifest, layers
  and features, and its bytes follow `docs/map-package.md` §1–§5 (checked against a fixture
  package).
- CE-76.2 A package whose `format_version` has an unknown major is refused with a message naming
  both versions; fields, entries, layers and feature kinds the reader does not know are ignored.
- CE-76.3 A synthetic package with two stacked levels round-trips with every layer and feature on
  its level; on a map with levels, a layer or feature without a level, or with a level the frame
  does not list, is rejected.
- CE-76.4 `theos-map-format` depends on no other crate of this workspace.
- CE-76.5 A package whose `requires` names a capability the reader does not implement is refused
  with a message naming it.

**CE-28 theos-maps terrain generator**
- CE-28.1 `describe` gives the name `theos-maps`, the generator's own version, `produces: ["map"]`
  and the recipes with their inputs: the built-in terrain recipes converted from `theos_maps`
  0.3.0 (`hearth-valley`, `hearth-valley-omega`, `fixture-small`) and the recipes of a given
  folder, where a recipe of the folder wins over a built-in one with the same id.
- CE-28.2 `run` reports a progress event per stage and ends with a manifest carrying the frame,
  the outputs `base`, `truth`, `inworld`, `geology`, `resources`, `features` and `package` (plus
  the extra renders a recipe asks for), and results with each constraint under the keys of
  `docs/generators.md` §3 and `pass`.
- CE-28.3 A recipe whose stage order leaves a stage without an input fails before the first stage
  runs, with a message naming the stage and the missing layer; an unknown stage or recipe input
  fails the same way.
- CE-28.4 Cancelling a run stops it at its next cancel point, within one second at 384², and
  leaves no files behind; a stage that panics ends the run as failed with the panic's message.
- CE-28.5 For each built-in recipe over seeds 1–8, the constraints pass at least as often as with
  `theos_maps` 0.3.0, and the medians of relief, lake share, river share, vegetation cover and
  median precipitation stay within the tolerances the phase spec sets around the 0.3.0 reference,
  recorded as fixtures.
- CE-28.6 Every feature has an `id`, `properties.kind` and `properties.type` as in
  `docs/map-package.md` §5; lakes carry `surface_m`, and rivers are lines with width, discharge
  and bed height; the `base` render lies exactly on the frame (a feature at a known position lands
  on the expected pixel).
- CE-28.7 The omega detuning stage of 0.3.0 is a stage of the generator; `hearth-valley-omega`
  writes the `omega` layer.

**CE-77 Determinism** (G20)
- CE-77.1 For fixed recipes and seeds, the hashes of every layer after every stage, of the
  `features` output and of the package bytes equal the golden hashes on Linux x64, Windows x64,
  and macOS on Apple silicon and Intel.
- CE-77.2 Golden hashes are kept per generator version: outputs that differ from the golden hashes
  of the current version fail a test, and the tool that records golden hashes refuses to overwrite
  those of an existing version.

### P09 · Generator layer and generator tools

**CE-29 Generator layer**
- CE-29.1 Generators registered in the settings (a part's default, the user's settings or
  `.theos/settings.toml`) are described and listed with their recipes.
- CE-29.2 A run over N seeds produces N candidate runs; keeping one writes a version record with
  outputs copied to the binaries folder and hashed.
- CE-29.3 Cancel stops a process generator's whole process tree on Windows, Linux and macOS, and a
  built-in generator's run at its next cancel point; partial outputs are discarded.
- CE-29.4 The built-in map generator runs in-process, each seed on a worker thread of its own,
  without Python, uv or network; a run that panics ends as a failed run and the editor keeps
  running.
- CE-29.5 `cargo xtask generator-check` passes for a conforming process generator and names the
  violation for one that breaks the protocol (both test fixtures).
- CE-29.6 Open notes of the parent are in the run request when the generator accepts notes.
- CE-29.7 Everything works with a fake generator used in tests, not only theos-maps.

**CE-30 Generator and note tools over MCP and the CLI**
- CE-30.1 `gen_catalogue` and `gen_runs` read; `gen_run`, `gen_pick`, `note_add`, `note_resolve`
  propose.
- CE-30.2 Claude runs four seeds of a recipe and reads the results per seed.
- CE-30.3 Picks and notes from agents land as review entries.
- CE-30.4 `theos gen list`, `theos gen describe <generator>` and
  `theos gen run <generator> <recipe> --seeds … --out <dir> [--recipe-file <path>]` use the same
  generator layer as the editor and MCP; `run` writes each seed's outputs and results and a contact
  sheet of all seeds to the folder, and never writes records or the binaries folder.

### P10 · Prose editor research

Output: a decision record in `docs/decisions/` (protected, Jann approves).

**CE-06 Choose the prose editor component**
- CE-06.1 Comparison of CodeMirror 6, ProseMirror/Tiptap, Milkdown, Lexical and Monaco on:
  byte-stable Markdown, front matter untouched, inline link chips, callouts with their own look,
  beat headings with attribute lines, spell check and IME, long documents, Svelte 5 integration,
  licence, maintenance. Sources cited.
- CE-06.2 Prototypes of the top two load and save the corpus; saved bytes are compared and
  reported.
- CE-06.3 A recommendation Jann can accept or reject.

### P11 · Editor shell and Codex

From this phase the gate includes `ui` (added by an approved gate PR inside this phase).

**CE-32 Editor shell**
- CE-32.1 The app opens a project and shows the rail of `docs/architecture.md` §6.
- CE-32.2 Shortcuts (Ctrl on Windows and Linux, Cmd on macOS) and a command palette.
- CE-32.3 Builds with and without the `engine` feature (the feature is empty).
- CE-32.4 IPC types for the UI are generated from Rust; a mismatch fails the build.

**CE-33 Codex view**
- CE-33.1 A floor shows as on `docs/ui/screens/01-main.html`.
- CE-33.2 Backlinks are derived.
- CE-33.3 Search jumps to a record.

### P12 · Manuscript editor

**CE-34 Manuscript editor core** (on the component chosen in P10)
- CE-34.1 Saving leaves untouched bytes identical.
- CE-34.2 An external change reloads a clean record and offers a merge for a dirty one.
- CE-34.3 Field undo hands over to command undo on save.

**CE-35 Link chips, autocomplete, callouts**
- CE-35.1 `[[` suggests ids of the kinds allowed at that place.
- CE-35.2 A dangling link shows as an error.
- CE-35.3 Voice blocks render in the in-world style and flag developer words inline; note and
  design callouts render with their own look.

### P13 · Changes and Review screens

**CE-36 Changes** (`docs/ui/screens/08-git.html`)
- CE-36.1 Commit is blocked on errors in the staged snapshot.
- CE-36.2 History follows renames.
- CE-36.3 Pull conflicts are listed by record and handed to the merge tool.

**CE-37 Review** (`docs/ui/screens/07-review.html`)
- CE-37.1 Approve and reject behave exactly as the CLI.
- CE-37.2 Pausing a session stops its propose calls.
- CE-37.3 There is no bulk approve.

### P14 · Start and Settings

**CE-38 Start screen** (`docs/ui/screens/09-start.html`)
- CE-38.1 Recent and pinned projects; a missing project shows as missing.
- CE-38.2 A new content project creates `theos.toml` and the tree.
- CE-38.3 "From an existing folder" adds `theos.toml` to a folder.
- CE-38.4 The game kind is shown and disabled.

**CE-39 Settings** (`docs/ui/screens/10-settings.html`)
- CE-39.1 Each value shows its layer.
- CE-39.2 Guardrails have no Off.
- CE-39.3 Secrets go to the OS credential store.
- CE-39.4 The binaries folder is set per machine; generators are listed with their status.
- CE-39.5 The user picks Grid Noir, Grid Light or the system's preference; the choice is a user
  setting, applies to every window at once, and 3D viewports and map stages stay Grid Noir.

### P15 · Lenses, Scripts, Graph

**CE-40 Lenses** (`docs/ui/screens/02-lens.html`)
- CE-40.1 The effective lens shows each value's origin.
- CE-40.2 What a holder believes is derived, not stored.

**CE-41 Scripts** (`docs/ui/screens/04-script.html`)
- CE-41.1 Beats reference clues through `reveals::`.
- CE-41.2 A never-confirm finding shows on the beat that causes it.

**CE-42 Graph** (`docs/ui/screens/05-graph.html`)
- CE-42.1 Links around a record with kind filter and depth.
- CE-42.2 Colours come from Theos UI tokens.

### P16 · Generative screens: Concepts, ComfyUI, Maps

**CE-43 Concepts** (`docs/ui/screens/06-concepts.html`)
- CE-43.1 Versions with lineage, rating keep/kill/mix, pick per state.
- CE-43.2 Notes: add to the concept or a version, see open notes beside the versions, resolve a
  note from a later version.
- CE-43.3 Images load from the binaries folder; a missing or changed file shows as such.

**CE-44 ComfyUI adapter**
- CE-44.1 Workflow templates with named slots in `tower-of-theos/tools/comfy/workflows/` are
  listed as recipes.
- CE-44.2 A run produces concept versions with lineage and outputs in the binaries folder.
- CE-44.3 ComfyUI being down gives a clear message within 5 seconds, not a hang.
- CE-44.4 The same runs are available through the `gen_*` MCP tools.

**CE-45 Maps** (`docs/ui/screens/11-maps.html`)
- CE-45.1 Run seeds with live progress and cancel.
- CE-45.2 Results per seed side by side; pick marks the canon version for its map.
- CE-45.3 Notes as in Concepts.
- CE-45.4 The screen works for any generator that produces maps (tested with the fake generator).

### P17 · AI drafts and semantic search

**CE-46 LLM client and compile preview**
- CE-46.1 The prompt carries only what the speaking lens may know.
- CE-46.2 Text of `never` truths is never in a prompt (tested).
- CE-46.3 Every lore rule runs on the draft before it is shown.
- CE-46.4 Drafts carry the AI marker.

**CE-47 Suggested commit messages**
- CE-47.1 A suggestion is a marked draft the human edits; nothing is committed without them.

**CE-48 Semantic search and near-duplicate warning**
- CE-48.1 Embeddings are cached and rebuilt on change.
- CE-48.2 A new truth or belief close to an existing one warns with the match.

### P18 · Installer, first run, Code preset

**CE-49 Installer and first run**
- CE-49.1 The release workflow attaches a Windows installer and a universal macOS disk image
  (Tauri bundler) to every release; the app's version is the workspace version.
- CE-49.2 First run checks git, uv, the binaries folder and ComfyUI, and says what is missing.

**CE-50 Code preset**
- CE-50.1 Plain files open in a code view.
- CE-50.2 "Open in VS Code" for the current file.

### P19 · Comments

Comments on passages of a record, as designed in `docs/decisions/0002-comments-on-text.md`. Its
agent tools need the wording for G7 and CE-23.1 proposed in decision 0002 §10, which Jann settles
before this phase starts. The UI references for the margin, Review and Changes are added in this
phase's spec PR (G18).

**CE-51 Comment threads and anchors**
- CE-51.1 A record's threads are read from `.theos/comments/<id>.toml`; a comment file that does
  not parse is a finding with its path, and its record still opens.
- CE-51.2 After an edit made outside the editor, a passage that moved is found again, an edited
  passage attaches as changed, and a deleted passage is orphaned, never attached elsewhere.

**CE-52 Comment commands**
- CE-52.1 Opening, replying to, resolving, reopening and deleting a thread, and editing or
  withdrawing a comment, are commands with undo; none changes a record's bytes.
- CE-52.2 A comment written by an MCP process while the editor writes another to the same file
  is kept, and so is the editor's.
- CE-52.3 Renaming an id renames its comment file in the same command; deleting a record keeps
  its threads, which show as orphaned.

**CE-53 Comments over MCP**
- CE-53.1 `comment_list` and `comment_read` work over stdio; `comment_read` returns the passage
  with its lines and every comment with its author and time; threads on locked records are
  flagged and threads on `never` truths are marked, as in CE-18.3.
- CE-53.2 `comment_open` and `comment_reply` add comments under the session's name and change no
  record; agents cannot resolve, reopen, edit, withdraw or delete, and the comment tools of a
  paused session fail with "paused".
- CE-53.3 `comment_propose` creates a review entry linked to its thread; approving it resolves
  the thread, rejecting it keeps the thread open with the note.

**CE-54 Comments in the editor**
- CE-54.1 Selecting a passage and adding a comment opens a thread in the margin next to it;
  replying, resolving and reopening work there, and every comment shows its author and time.
- CE-54.2 A thread's passage follows typing, undo and outside changes; saving re-anchors exactly
  the threads whose passage moved or changed, and no others.
- CE-54.3 A thread whose passage is gone is listed as detached, with its quote, and can be
  re-attached or resolved.
- CE-54.4 An agent's comment or proposal appears in the open record without a reload and is
  marked as the agent's.
- CE-54.5 A review entry shows the threads its proposal resolves; Changes lists comment files
  apart from record changes.

### P20 · Content layout for world and art kinds (tower-of-theos)

The PR waits for Jann (content repo).

**CE-55 Layout and templates for the new kinds**
- CE-55.1 `enemies/` and `art/` exist with READMEs; quests live in `story/quests/` and spawns under
  their floor or location; the root README's table lists `enemy`, `spawn`, `quest` and `style`;
  `theos.toml` enables the part `atlas`.
- CE-55.2 One template and one VS Code snippet per new kind; a record made from each has valid
  front matter; the map template has empty `## Pins` and `## Cameras` sections.
- CE-55.3 `repo_checks` cover the new folders, templates and snippets on Ubuntu and Windows.

**CE-56 Guides for agents**
- CE-56.1 `tools/guides/place-on-the-atlas.md` and `tools/guides/write-a-quest.md` explain pins,
  cameras and quest steps as `docs/specs/data-model.md` §9.5–9.7 define them, each with one worked
  example marked as synthetic.

### P21 · World kinds: enemies, spawns, quests

CE-11.1 (P03) covers the kinds of the data model as they stood in umbrella version 1. Enemy, spawn
and quest get their schemas here, style in P26.

**CE-57 Enemies and spawns**
- CE-57.1 `enemy` and `spawn` have schemas registered by their editor parts; every corpus record of
  these kinds validates or reports exact errors.
- CE-57.2 A spawn's `of` accepts enemy, faction, people and npc and rejects any other kind; a
  `threat` outside 1–5 is an error.

**CE-58 Quest steps and flow**
- CE-58.1 A corpus quest parses into its steps with every attribute of data model §9.5; steps are
  addressable as `Q-012#2`; the body round-trips byte for byte.
- CE-58.2 An unreachable step, a path that never reaches `ends::`, a `next::`, `on::` or `after::`
  naming a missing step, and a loop without `repeat:: true` are each findings with their line.
- CE-58.3 never-confirm, no-overshoot and reveal-order run on every path of a quest: a fixture
  whose second branch overshoots a truth fails while its first branch alone would pass.
- CE-58.4 A step's `at` outside the quest's `where`, a revealed clue whose `where` lacks the step's
  place, and a dialogue whose speaker is neither in the step's `with` nor the giver are findings.
- CE-58.5 A step with `on::` outcomes and a `dialogue::` reports every outcome that has no section
  in that dialogue.
- CE-58.6 A step with `quest::` completes with that quest; quests that contain each other through
  `quest::` are a finding.

**CE-59 Quests over MCP**
- CE-59.1 `quest_flow` returns a quest's steps, arrows, paths and findings over stdio.
- CE-59.2 `quest_propose` creates a review entry; a proposal with blocking findings returns them
  and commits nothing.
- CE-59.3 A dialogue lists the quest steps that use it, a spawn the steps that fight it, and a
  place the quests that pass through it, all derived.

### P22 · Map pins, cameras and frames

**CE-60 Frames and features**
- CE-60.1 Keeping a map run writes the manifest's `frame` into the version record; a version
  without one is shown as unframed and refuses pins with a message.
- CE-60.2 The `features` output is read as GeoJSON with the `geojson` crate; feature ids, types and
  positions are available to queries; a missing or malformed layer is a warning, never an error.

**CE-61 Pins and cameras**
- CE-61.1 `## Pins` and `## Cameras` parse into their lines; every line round-trips byte for byte;
  a malformed line reports its line and column.
- CE-61.2 Findings: a location or spawn pinned on a map that is not for its place or a place above
  it; a record pinned twice on one map; a `feature` missing from the features layer; coordinates
  outside 0–1; a camera id used twice on one map; on a map whose frame lists levels, a pin without
  a `level` or with a level the frame does not list.
- CE-61.3 Pins of a child map appear on its parent map at the position its frame gives (fixture: a
  settlement inside a floor, correct within 0.5 m).
- CE-61.4 A map whose `placed_on` is not its picked version warns once; re-bind moves feature-bound
  pins to the nearest feature of the same type, keeps free pins and marks them for checking, in
  one command with undo.
- CE-61.5 The index answers "pins of a map", projected pins included, and "maps a record appears
  on"; 2 000 pins come back in under 100 ms on the CI runners, and changing one map updates only
  its entries.

**CE-62 Atlas over MCP**
- CE-62.1 `atlas_read` returns a map's pins, cameras, features and unplaced records, or the maps a
  record appears on; `atlas_place` proposes placing, moving and removing pins and adding cameras as
  review entries.
- CE-62.2 Everything in this phase works with the fake generator's maps, not only theos-maps.

### P23 · Map recipes and blockout generator (tower-of-theos)

The PR waits for Jann (content repo). The frame and features of map runs, which this phase built
in umbrella version 2, are built by the map generator in P08 and P29 (decision 0003).

**CE-63 Map recipes in the content project**
- CE-63.1 `tools/maps/recipes/` holds the project's map recipes as TOML, with a README;
  `tools/README.md` names the built-in map generator and this folder instead of `theos_maps`.
- CE-63.2 `repo_checks` fail for a recipe file that is not valid TOML, on Ubuntu and Windows.

**CE-64 theos_blockout**
- CE-64.1 `tools/theos_blockout` is a protocol-1 process generator run with uv and Python 3.12 on
  Windows and Linux, and on macOS or with the gap documented; `cargo xtask generator-check` passes
  for it.
- CE-64.2 From a settlement or interior map package (`.theosmap`, `docs/map-package.md`) it builds
  a scene whose buildings, streets and walls match the package's features within one map cell;
  from the `height` and `water` layers and the lake shapes it builds terrain with lake surfaces.
- CE-64.3 From a blockout script it builds the scene the script describes (synthetic fixture).
- CE-64.4 For each camera of its `cameras` input it writes clay, depth and canny renders at the
  requested size; the same input gives the same bytes on the same OS.
- CE-64.5 It runs without a GPU.

### P24 · Quest screen and flow editor

**CE-65 Quest screen** (`docs/ui/screens/14-quest.html`)
- CE-65.1 A quest shows as on the reference: a flow drawn from its body and laid out
  automatically, every finding on its step, and the generated paths beside it.
- CE-65.2 Adding a step, an arrow or an outcome on the diagram writes the body through the command
  layer with undo; untouched bytes stay identical.
- CE-65.3 A main-quest step with `quest::` opens that quest's flow as a sub-flow.
- CE-65.4 The selected step's attributes and prose are edited in the manuscript editor below the
  diagram.

### P25 · Atlas

Adds Atlas to the rail of every screen (`docs/architecture.md` §6).

**CE-66 Tower view** (`docs/ui/screens/13-atlas-tower.html`)
- CE-66.1 Bands and floors show as on the reference, with each floor's trial, side quests, counts,
  map and checks, and the main-quest thread across the floors; clicking a floor opens its map.
- CE-66.2 The tier filter hides what a player at that tier does not know yet.

**CE-67 Map views** (`docs/ui/screens/12-atlas.html`)
- CE-67.1 Floor, settlement and interior views show the picked version of the map for that place,
  with a breadcrumb back up; the layers Places, NPCs, Spawns, Quests, Lore and Concepts switch on
  and off.
- CE-67.2 The tier filter hides quests, clues and places not revealed at the chosen tier.
- CE-67.3 Clicking a place opens its panel with lore, people, quests, nearby spawns, concepts and
  its own map; "Open map" drills down.
- CE-67.4 Dragging a record from Unplaced places it and dragging a pin moves it; both are commands
  with undo.
- CE-67.5 Clicking a quest highlights its route, branches drawn as forks, and opens its flow in a
  drawer; hovering a step highlights its pin, and the other way round.
- CE-67.6 Placements proposed by an agent show as proposed until they are reviewed.

### P26 · Style bible and briefs

**CE-68 Style records**
- CE-68.1 `style` has a schema; the effective style of a concept resolves through `extends` and
  shows where each section comes from.
- CE-68.2 A change to a locked style is a high-significance review entry; no MCP tool locks or
  unlocks a style.
- CE-68.3 `refs` are binary references, checked like every other (CE-15.4).

**CE-69 Briefs**
- CE-69.1 A brief for a record, concept type and tier is built from a `template` with
  `purpose: prompt` out of the record and its `## Look`, its place chain, the people living there,
  the effective style and the concept's open notes (data model §9.9).
- CE-69.2 A brief for T1 holds nothing revealed only after T1 (fixture), and text of a `never`
  truth is never in a brief (tested; G9).
- CE-69.3 `brief_compose` returns over MCP the same brief the editor shows.
- CE-69.4 A prompt drafted by the LLM client is marked AI, stays editable, and is stored in the
  version's `inputs` when a run starts.

### P27 · Asset pipelines

**CE-70 Pipelines and stages**
- CE-70.1 Pipelines in `tools/comfy/pipelines/*.toml` are listed with their stages; a stage naming
  an unknown workflow, slot or slot source is a finding with its line.
- CE-70.2 Running a stage produces concept versions whose `from` is the previous stage's pick and
  whose `inputs` name the pipeline and the stage; a stage with `pick = "auto"` runs on without a
  pick.
- CE-70.3 The slot sources of `docs/generators.md` §8 resolve; one that does not stops the run
  before it starts and names the source.
- CE-70.4 A workflow whose nodes or models ComfyUI lacks shows as not ready, with the missing names,
  from `/object_info` and `/models` (recorded responses in tests).
- CE-70.5 A pipeline refuses a concept whose `for` lacks a record it needs, and sets the concept's
  `type`.

**CE-71 Generating in the editor** (`docs/ui/screens/15-generate.html`)
- CE-71.1 "Generate concept" on a record or an atlas place opens the screen as on the reference:
  family, pipeline, brief, prompt, the cameras of the place's maps and the readiness checks.
- CE-71.2 The Concepts screen shows a concept's pipeline as its stage strip, as on
  `docs/ui/screens/06-concepts.html`.

**CE-72 Pipelines and guides over MCP**
- CE-72.1 `pipeline_list` and `pipeline_run` work over stdio; Claude runs a whole pipeline for a
  place with a pick per stage, and its picks land as review entries.
- CE-72.2 The guides in `tower-of-theos/tools/guides/*.md` are served as MCP prompts and listed by
  `project_info`.

### P28 · Workflow catalogue and asset guide (tower-of-theos)

The PR waits for Jann (content repo). The phase runs in a session linked to Jann's PC, where
ComfyUI runs. The PR carries one proof sheet per asset family (the outputs of one full pipeline
run, in the binaries folder); Jann's judgement of them is a review item of the PR, not an AC.

**CE-73 Workflow catalogue**
- CE-73.1 The workflows `klein-compose`, `zimage-cn-compose`, `klein-ref-look`, `krea-finish`,
  `zimage-4k`, `crop-detail` and `color-match` exist in API format with sidecars as in
  `docs/generators.md` §7.
- CE-73.2 Workflows for the families characters, NPCs in a scene, creatures, items and clothes, and
  in-world maps exist the same way.
- CE-73.3 Every sidecar slot maps to an input of an existing node, checked against a recorded
  `/object_info`, and every model is listed with its file name, folder and source.
- CE-73.4 Every sidecar records the peak VRAM measured at the default size, and none exceeds 16 GB.

**CE-74 Pipelines and the asset guide**
- CE-74.1 One pipeline per asset family of the asset guide, each valid against
  `docs/generators.md` §8.
- CE-74.2 `tools/guides/asset-workflow.md` says which pipeline serves which family, how picks and
  notes drive the next stage, and what fits in 16 GB.

### P29 · Settlements and child maps

Settlement maps in `theos-maps` at the state of the art, as P08 is for terrain (decision 0004).
This phase's spec chooses the method after reading its main sources (street fields, blocks and
parcels) and running its probes; where a probe fails, the spec may port 0.3.0's method for that
part and says why. Interiors are P34.

**CE-78 theos-maps settlements and child maps**
- CE-78.1 Settlement maps run from a built-in settlement recipe, with the renders `base` and
  `plan`, and packages whose layers and features follow `docs/map-package.md` §4.4 and §5
  (buildings, streets, walls, gates, landmarks).
- CE-78.2 A child map runs from a parent package (`from`) and one of its settlement features (an
  input of type `feature`); its frame carries `origin_m` in the parent's frame and `parent` with
  the parent package's hash and the feature id; the same parent, feature, seed and inputs give the
  same child.
- CE-78.3 For seeds 1–8, the built-in settlement recipe passes its constraints at least as often as
  0.3.0's settlement recipe did on the same seeds, recorded as a fixture.
- CE-78.4 The golden hashes of CE-77.1 cover a settlement and a settlement's child map.

### P30 · Levels in the generator

Stacked levels in `theos-maps`: layers addressed by level and name in the world, the runner and
the `Stage` contract, and indoor floors with storeys on top of each other (decision 0003 §7,
decision 0004). The Atlas shows levels in P45.

**CE-79 Indoor floors**
- CE-79.1 An indoor-floor recipe builds an interior with at least two stacked levels: the frame
  lists the levels, every layer and feature carries its level, and stairs, ladders, lifts and drops
  connect levels.
- CE-79.2 The playability analysis covers paths across levels: every room is reachable from the
  start, lock and key are solvable, and drops go one way only.
- CE-79.4 The golden hashes of CE-77.1 cover an indoor floor with levels.

### P31 · Floor frame and places

What every floor's map needs before band-specific work (decision 0004). A map shows one region of
a floor, and that region carries the hub and both gates. Where the floor's rim or the Bore crosses
it, its cells are `void`. `void` and the frame's edges come as a format capability named in
`requires` (`docs/map-package.md` §6).

**CE-81 Floor frame and places**
- CE-81.1 A recipe can declare a round outline and a hole; the package carries a `void` mask and
  names it in `requires`; for seeds 1–8 of a synthetic recipe with a central hole, no feature, road
  or site lies in a `void` cell, and every river line that reaches the hole or the outline ends
  there.
- CE-81.2 `frame.edges` names each side's kind (`rim`, `wall`, `open`), and `void` holds exactly
  the cells outside the declared outline or inside the hole.
- CE-81.3 A terrain recipe asks for counts of `chime`, `gate-up` and `gate-down`; a run that places
  fewer fails the constraint `features.<type>`.
- CE-81.4 When a recipe asks for a hub, exactly one settlement carries `hub: true`, and a Chime lies
  within a walking time of it that the recipe sets.

### P32 · Recipe families

One recipe per band instead of one per floor (decision 0004): inputs, inheritance and curves.
Placing required features and trial sites is not in this phase; it waits in the research track (§5).

**CE-82 Recipe families**
- CE-82.1 A recipe with `extends` and a `floor` input expands to a concrete recipe by a pure
  function; the package's `recipe` is the expanded one, and the same floor and seed give the same
  package bytes.
- CE-82.2 A numeric parameter may be a curve over an input, with linear, smoothstep and step easing;
  a fixture checks the expanded values at five inputs.
- CE-82.3 An input of type `number` or `enum` (`docs/generators.md` §3) set in the Maps screen, in
  `theos gen run` and through the adapter reaches the generator unchanged and is recorded in the
  manifest's `inputs`; a value outside its declared range or values is refused before the run.
- CE-82.4 A recipe can override one stage's seed; only that stage's and later stages' layer hashes
  change.
- CE-82.5 With the run option `stop_early`, a run ends after the first stage that finalises a
  failing constraint and returns results with every evaluated constraint and `pass: false`;
  without the option a run behaves as before.

### P33 · Map metrics and batch tool

Measuring floors and reviewing many of them (decision 0004): metric stages, the extra terrain
metrics and the snapshot export moved from P08, and a batch command with sheets and a table.

**CE-83 Map metrics and batches**
- CE-83.1 Metric stages report under `summary.stages.<id>`: walking time from the gate down to each
  Chime and to the gate up; the number of edge-disjoint routes between the gates and the detour of
  the second; the narrowest walkable width on each main route; the visible area and the longest
  sightline from each place; the largest flat disc; each can be named in `[constraints]`.
- CE-83.2 Line of sight uses integer stepping and exact comparisons; the golden hashes cover the
  metric layers.
- CE-83.3 Every terrain summary reports hypsometry, a slope histogram, the drainage-area
  distribution, the pit count and the breaching volume.
- CE-83.4 The run option `snapshots` writes the layers of the named stages as snapshot layers
  (`docs/map-package.md` §4.5); a run that does not ask for them writes the same package bytes as
  before.
- CE-83.5 The batch command writes, for a recipe family over floors and seeds, a contact sheet per
  floor, a family sheet and a table of every metric by floor; the same inputs give the same files
  and the same ranking.
- CE-83.6 The table flags every pair of neighbouring floors whose metric differs by more than a
  bound the family sets.

### P34 · Interiors

Interior maps on one level in `theos-maps` at the state of the art (decision 0004). This phase's
spec chooses the method after reading its main sources (cyclic mission graphs) and running its
probes. Rooms and connections are a shared value that other kinds can write later.

**CE-80 theos-maps interiors**
- CE-80.1 Interior maps run from built-in recipes (`choir-hall-ruin` among them), with the renders
  `base`, `blueprint` and `graph`, and packages whose layers and features follow
  `docs/map-package.md` §4.4 and §5 (rooms as polygons, doors, connections, the critical route).
- CE-80.2 For seeds 1–8 of each built-in interior recipe, every interior passes the playability
  analysis: every room carved and reachable, lock and key solvable with one-way drops.
- CE-80.3 The interior stages read rooms and connections from a `room_graph` value; a test stage
  that writes a hand-made graph yields an interior that passes the playability analysis.
- CE-80.4 A ruin's child map runs from a parent package and its ruin feature, with the frame and
  repeatability of CE-78.2.
- CE-80.5 The golden hashes of CE-77.1 cover an interior and a ruin's child map.

### P45 · Atlas level switcher

The Atlas side of stacked levels (decision 0004). The UI reference for the level switcher is added
in this phase's spec PR (G18).

**CE-79 Indoor floors** (continued from P30)
- CE-79.3 The Atlas shows a map with levels one level at a time, with a level switcher; a pin
  shows on its own level only.

### P46 · Git read

The read side of git in `theos-vcs`, on the git runner that P05 builds for the hook: the git
version, status, history and diffs.

**CE-21 Git read**
- CE-21.1 A renamed record keeps its history.
- CE-21.2 Field diff shows old and new per field; prose diff is word-level.
- CE-21.3 A missing or too-old git gives a clear message.

### P47 · Git write

Staging, committing and syncing, under P06's repo lock. The commit checks the staged snapshot
with the same check as P05's hook.

**CE-22 Git write and repo lock** (continued from P06)
- CE-22.1 Commit is blocked on errors in the staged snapshot and allowed with warnings.
- CE-22.3 Push errors show git's message; credentials only through the system helper.

### P48 · MCP read

The MCP server `theos-mcp` with its read tools, built on the queries that P05 adds to
`theos-studio` for the CLI.

**CE-18 MCP read tools**
- CE-18.1 `project_info`, `codex_search`, `codex_read`, `codex_list`, `codex_graph`,
  `ledger_check` work over stdio from Claude Code.
- CE-18.2 Claude answers "what does Mother Ilse believe" from records alone.
- CE-18.3 Locked records are readable and flagged; truths with target `never` are marked in every
  result.

### P49 · Releases and the check action

The release pipeline of `docs/release.md`, `--version` for both binaries, and the GitHub Action
that runs `theos check` for tower-of-theos. Settled with Jann on 12 Nov 2026:

- **Gate PR first.** The pipeline's files are protected: `.github/**`, `release-plz.toml`,
  `cliff.toml`, `CHANGELOG.md`, `gate/**` and `xtask/**`. A gate PR adds them before the build,
  as P08's did. Jann creates the GitHub App whose token release-plz uses, because pull requests
  and tags made with the workflow token start no workflows. The tag ruleset lets only that App
  create `v*` tags.
- **The check action lives in this repository**, at `actions/theos-check/`, with a problem
  matcher for the lines `theos check` prints. tower-of-theos uses it at a release tag, and the tag
  selects the binary it downloads. Adopting it there waits for the first release and for three
  steps by Jann:
  - turn on access to this repository's actions for his other private repositories;
  - add a read-only token for this repository's releases as a tower-of-theos secret;
  - add the job to tower-of-theos's workflow.
- **Proof before the first release:**
  - configuration tests;
  - `release.yml` also runs on its gate PR and on demand without creating a release: the tests on
    all three platforms, the builds, the universal binary, `SHA256SUMS` and the notes, kept as
    workflow artifacts;
  - the real release PR appears once the gate PR is merged.

  Jann's first release, `v0.1.0-rc.1`, proves the tag, the GitHub Release and the pre-release end
  to end.
- **Build provenance.** GitHub's artifact attestations are available to private repositories
  only on GitHub Enterprise Cloud. `release.yml` adds them once the repository is public.

**CE-17 CLI and hook** (continued from P05: the check action)
- CE-17.3 A GitHub Action for tower-of-theos runs the released `theos check` and shows findings.

**CE-08R Release pipeline** (`docs/release.md`)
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

### P50 · Leaner CI

The gate on fewer runner minutes, with the same checks and the same verdicts. On 3–12 Nov 2026
the gate used the included $18 of GitHub Actions usage in ten days, mostly on setting up thirteen
small jobs per push; GitHub has refused every job since. Settled with Jann on 25 Nov 2026: CI
runs the checks of `cargo xtask gate` in three parallel jobs and reports as fast as before, while
`approval` and `pr` start from a cached xtask; a pull request that changes only paths no check
reads runs only the
checks those paths can affect; `platforms` runs one job per OS and tests macOS on Intel only on
demand and before releases. This phase changes protected paths, so its PR waits for Jann, who
switches the required checks of the live ruleset when he approves it.

**CE-08C Leaner CI**
- CE-08C.1 CI runs the checks of `cargo xtask gate` in three jobs side by side: `test` runs
  `test`, `coverage` runs `coverage`, and `gate` runs every other check; `pr-title` and `pr-body`
  run in one job `pr`; the job summary of each job lists every check it ran with its verdict.
- CE-08C.2 On a pull request or a local branch that is not a `phase/` branch and whose changed
  paths all match the non-code list of `gate/code-paths.toml` and none of its always-code list,
  `cargo xtask gate` and the CI jobs run `commit-msg` only and report every other check as not
  needed; one whose changed paths are all non-code or gate documents runs the checks of
  CE-08V.1; every other pull request and branch, every push, and every run whose changed paths
  cannot be read run every check.
- CE-08C.3 Every path outside the code that a check reads counts as code: the umbrella spec,
  `docs/gate.md`, `CONTRIBUTING.md`, `.github/**`, every `*.ts` file, and every `Cargo.toml`,
  `Cargo.lock`, toolchain, clippy, rustfmt or cargo configuration file in any folder.
- CE-08C.4 `docs/gate.md` lists the non-code and always-code paths exactly as
  `gate/code-paths.toml` does, and says for every check that a non-code pull request does not
  run why such a change cannot affect it.
- CE-08C.5 `pr` and `approval` take xtask from a cache that `main` saves, and no job of a pull
  request saves a build cache.
- CE-08C.6 `platforms` runs the checks of one OS in one job; its weekly and label runs test macOS
  on Apple silicon; the Intel macOS tests run only on demand; a newer label run for the same pull
  request and OS cancels the older one.

### P51 · Window chrome

The editor's own window chrome instead of the OS title bar, which Jann found ugly above P11's
shell, and a page that never scrolls. Settled with Jann on 28 Nov 2026: on Windows and Linux one
Theos title bar row carries the mark, an in-window menu bar, the breadcrumb as the drag region,
the validator pip and the window controls; on macOS the native traffic lights stay, inset in the
Theos title bar, and the system menu bar carries the same menus. The phase first proposes the
layout (spec PR), then changes the design documents (`design/theos-ui/`, `docs/ui/`) in their
own PR, then builds it. Depends on P11.

**CE-84 Window chrome**
- CE-84.1 On Windows and Linux the window has no OS title bar: the Theos title bar holds the
  window controls (minimize, maximize or restore, close), drags the window, maximizes and
  restores it on double-click, and the window still resizes from its edges; on Windows 11 the
  maximize button shows the snap-layout flyout. On macOS the native traffic lights sit inset in
  the Theos title bar.
- CE-84.2 The commands of the command table are listed by menu, each with its keys from the one
  keymap: in a menu bar in the title bar on Windows and Linux, and in the system menu bar on
  macOS. On Windows and Linux, Alt or F10 focuses the menu bar, the arrow keys move and Esc
  leaves it.
- CE-84.3 The page never scrolls: at every window size from the minimum size up, the shell fills
  the window exactly and only window bodies scroll.
- CE-84.4 The window keeps its size, position and maximized state between starts, and cannot be
  made smaller than its minimum size.
- CE-84.5 `design/theos-ui/` and `docs/ui/` describe the title bar, the menu bar, the window
  controls and the scrollbars in both themes, and the build uses only what they describe.

### P52 · Fast slow tests

The slow tests on a pull request in about ten minutes instead of half an hour, with the same
tests and the same verdicts. Measured on 1 Dec 2026: the job `gate` took 32–43 minutes on a pull
request that changes a map crate, 27 of them for four slow tests of `theos-maps` that each loop
over many recipes, seeds or golden runs and compete for the four cores of one runner (the omega
run alone takes 80 seconds on a desktop, and 24.5 minutes there). The repository is public, so
standard runners cost nothing. Settled with Jann on 1 Dec 2026: every pull request that can
change the slow tests still runs them all before it merges, split into tests of one recipe, pair
or part each and spread over parallel jobs from one build; and a pull request whose slow-test
inputs are the same as those of a run in which every slow test passed reuses that verdict. Only
the slow tests are cached by their inputs. This phase changes protected paths, so its PR waits
for Jann, who adds `slow-tests` to the required checks of the live ruleset when he approves it.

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

### P53 · PR watch

A watcher that tells a session when its pull request needs it, and the working rules of a public
repository. Sessions push and then lose track: nothing tells them that a check failed, that a
check which is not required (such as `platforms`) is red, or that their pull request fell behind
`main` or conflicts with it because another session merged first. The repository is public since
November 2026, so runner minutes no longer cost money and the rules written to save them
(`CLAUDE.md` "CI minutes", `CONTRIBUTING.md` §1, the theos-phase skill) slow the work down for
nothing. Settled with Jann on 1 Dec 2026: one command, `cargo xtask pr-watch`, watches both the
checks and the mergeability of one pull request and prints a line only when something changes;
a rule makes every session run it under Claude Code's Monitor after opening or pushing to a pull
request, with a table of which command to use for what. This phase changes protected paths, so
its PR waits for Jann.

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

### P54 · Platforms on every pull request

Windows and macOS on Apple silicon checked on every pull request that touches code, now that
their runners are free on a public repository. The checks stay not required, so a slow Windows
run never holds a merge; P53's watch reports them, so a red OS check is seen. Depends on P53.
This phase changes protected paths, so its PR waits for Jann.

**CE-08P Platforms on every pull request**
- CE-08P.1 `platforms` runs its `windows` and `macos` jobs on every push to a pull request that
  touches code (the scope rule of CE-08C.2), besides the weekly, label and manual runs; a newer
  push cancels the older run of the same pull request and OS; the Intel macOS tests stay on
  demand and before releases.
- CE-08P.2 G2 and `docs/gate.md` §1 say that Windows and macOS on Apple silicon are checked on
  every pull request that touches code, not as required checks.

### P55 · Coverage without a cold baseline

Spec and gate-document pull requests in about five minutes instead of twenty. Measured on 1 Dec
2026: `coverage` took 19.5 minutes on #94 and #96, which change only the umbrella spec and a phase
spec. The umbrella and `docs/gate.md` count as code (CE-08C.3), so those pull requests ran every
check; and because the run of `main` that stores the coverage baseline of their base commit was
still queued behind the previous run of `main`, `coverage` measured the baseline itself, in an
empty build directory: 9.4 minutes of building every dependency again and 2.5 of tests, on top of
the pull request's own 7. Settled with Jann on 1 Dec 2026: a pull request that changes only
non-code paths and gate documents runs only the checks that read them; a baseline that is not
cached is built where the dependencies already are; and runs of `main` no longer wait for each
other. This phase changes protected paths, so its PR waits for Jann.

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

### P56 · Fifteen-minute gate

Every check of a pull request in at most fifteen minutes, the Windows and macOS jobs included.
Measured on #111, 1 Dec 2026: `coverage` 14.6 minutes, 6 of them measuring a baseline that was not
cached yet; the slow-test chain about 15; Windows 75 and macOS 61, because both run every check
one after another in one job, the slow tests 30 and 26 minutes of it, and build cold: the 10 GB Actions cache held 9.3 GB of
Linux caches, many of them saved by pull request runs that no other run can restore, so the
Windows and macOS caches were evicted. Settled with Jann on 1 Dec 2026: only `main` and the
`platforms` schedule save build caches; CI builds carry line tables instead of full debug
information; each OS job is split into parallel jobs built from one test archive; `coverage`
compares against the newest cached baseline of an ancestor of the base. This phase changes
protected paths, so its PR waits for Jann.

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

---

## 4. Work outside the build

Done by Jann with Claude in a private session (Confluence and Jira are not reachable from the
work sessions). Each item lands in tower-of-theos or Confluence, not in this repo.

| Item | What |
|---|---|
| CE-02 | Content Data Model — done (`docs/specs/data-model.md`). |
| CE-04 | Import the 12 lore pages as 12 topic records; extract first truths, beliefs and clues as proposals; frozen banners on the Confluence pages. |
| CE-05 | Split the false Seal into atomic truths with reveal targets; update the plugin's canon rule. |
| CE-07 | Decision pages in Confluence for the decision log; Workspace Crate Architecture page. |
| CE-16S | Write `canon/formalism/_source.json` from Shared Formalism (needed by P04). |
| CE-19, CE-27, CE-31 | theos-design plugin: read through MCP (after P48), propose through MCP (after P07), maps through the generator tools (after P09), quests, the atlas and pipelines through their tools and the guides in `tools/guides/` (after P21, P22, P27). |
| CE-75 | Move the style bible (`style.yaml` v2 and its reference crops) from Drive into `art/` style records (after P20). |

## 5. Later (not planned)

Dragging a clue to another floor; graph paths between two records; who-wrote-what view; keymap
editor; Assets, Layout and AI presets (engine part); bulk approve; the game engine as a map
generator. From version 2: tuning fields for enemies and spawns (stats, spawn tables, timers,
loot) with the engine part; exporting pins, spawns and quests to the engine (as GeoJSON beside
the map package, `docs/map-package.md` §9); NPC schedules and NPCs that move; polygon areas on
maps; tiled map images beyond 4K; 3D assets (meshes, textures); a LoRA per main character if faces
drift between images; runtime dialogue built from quest step context. From version 3: refining
baked maps at a finer scale in the engine; generating dungeons or detail from a seed in the game;
the blockout generator in Rust. From version 4, the map generation research track
(`research/map-generation/09-proposed-phases.md`, decision 0004), each to become a phase with
criteria once its main sources are read and its probe has run: fortification and districts (P35);
steering by layers and field mixing (P36); a ruin pass (P37); needle peaks and forest classes
(P38); floating ground (P39); the cavern kind (P40); city tiers, transit and city scale (P42);
giant trees (P43, last); band recipe families in `tower-of-theos` (P44); placing required features
and trial sites, where a guardian arena is one option, not a rule; promoting settlements at road
junctions; regions with a recommended power and danger zones; ring layouts; larger places as a
parent map with child maps; per-level grids; stored volumes. From version 7: self-hosted runners
on Jann's homelab (Proxmox) for Windows and Linux jobs (P50 spec §11).
