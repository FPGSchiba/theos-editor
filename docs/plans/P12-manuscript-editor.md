# P12 · Manuscript editor — implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to
> implement this plan task by task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Write and Source mode on CodeMirror 6 in the Codex record window, beside P11's Read mode.
They come with:
- live checking of unsaved text from Rust;
- `[[` suggestions by slot;
- an editable front matter;
- saves through P06 with undo handed over to P06's command undo;
- a file watcher with reload and a three-way merge.

**Architecture:** Rust owns every meaning of the text. A new `theos_studio::draft` module holds
these queries, built on P02's parser, P03's index preview and slots, P06's commands and git's
`merge-file`:
- `open`, `check`, `suggest`, `patch`;
- `save`, `undo`, `redo`;
- `merge`.

`theos_studio::watch` wraps `notify`. Thin IPC commands in `theos-editor` map them. The UI holds:
- one CodeMirror `EditorView` per open tab;
- a compartment that switches Write and Source;
- decorations drawn from the newest draft answer, plus Lezer's Markdown marks for display only;
- widgets that mount P11's Svelte components.

**Tech stack:**
- Rust: Tauri =2.12.5, tauri-specta, `notify` + `notify-debouncer-full`, `git merge-file`
  through `theos-vcs`.
- UI: Svelte 5, CodeMirror 6 (`@codemirror/view`, `state`, `commands`, `language`,
  `lang-markdown`, `merge`, `@lezer/markdown`).
- Tests: Vitest, Playwright with the recorded IPC.

**Spec:** `docs/specs/phases/P12-manuscript-editor.md` (merged #81). Decision 0001
(`docs/decisions/0001-prose-editor.md`) and P10's prototype
`research/P10-prose-editor/app/src/adapters/codemirror/` are the pattern source. They are read,
never imported (spec §5.1).

## Global Constraints

Umbrella G1–G16, verbatim:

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

The phase ACs, verbatim:

**CE-34 Manuscript editor core** (on the component chosen in P10)
- CE-34.1 Saving leaves untouched bytes identical.
- CE-34.2 An external change reloads a clean record and offers a merge for a dirty one.
- CE-34.3 Field undo hands over to command undo on save.

**CE-35 Link chips, autocomplete, callouts**
- CE-35.1 `[[` suggests ids of the kinds allowed at that place.
- CE-35.2 A dangling link shows as an error.
- CE-35.3 Voice blocks render in the in-world style and flag developer words inline; note and
  design callouts render with their own look.

From the spec and CLAUDE.md, binding on every task:
- **Rust owns meaning.** No TypeScript copy of P02's grammar or of a P03 or P04 rule:
  - links, slots, findings, callout and beat regions and front-matter rows come from `draft`;
  - Lezer is used only for display marks (emphasis, headings, code, quotes, Markdown links).
- **G5 in the editor:** nothing in the UI rewrites text it was not asked to change. A save is
  P06's `Write` of the document as it is.
- **One keymap** (`editor-ui/src/lib/keymap.ts`):
  - no key combination anywhere else;
  - **tokens only** (no colour, font or size outside `design/theos-ui/tokens.css`);
  - `textDim`, never `textMute`, for meaningful text;
  - **`invoke` only in `src/lib/ipc/`**.
- **Shared shell files** (spec §5.13) get additive changes only: new rows, new entries, one mount
  line. No rename, no reorder, no restyle.
- **Offsets** on the wire are UTF-16 code units of the LF text (`theos_content::text::utf16`).
- **No unsafe code**, no `#[allow]`, no unwrap/expect outside tests. Library errors are typed
  (`thiserror`) and logged with `tracing`.
- **Engineering directives 1–4** of CLAUDE.md:
  - one module per job;
  - existing tools first, each named below;
  - change the approach when fixes leak;
  - the gate catches shortcuts.
- **Commits:** Conventional Commits with the scopes `cargo xtask commit-msg` allows (content, vcs, studio, editor, ui, docs, …), a `Refs:` footer naming the AC ids the commit serves (`Refs: CE-34.1, CE-35.2`), `Phase: P12` and the Claude trailer.
  Run `cargo xtask commit-msg` before each push. Subagents never push.
- **Checks before a push:** the tests of the code changed, `pnpm --dir editor-ui check`, `lint`,
  `test` and `e2e` for UI tasks. Do not run the full `cargo xtask gate` locally: CI runs it
  (Jann, 29 Nov 2026).
- **Dependencies:** pin the newest release that is at least 14 days old (exact `=` pins for UI
  packages, as P11 does). Record each chosen version in the ledger.

## Review Focus

1. **A selection that crosses into the front matter, then undo and redo.** Select-all + type,
   paste across `---`, Backspace at body start; undo must restore exactly the bytes before.
   Test in Task 9.
2. **Draft answers that arrive late.** Type, delete, type within the debounce; the marks must sit
   on the current words and never on stale offsets. Test in Task 10.
3. **Mod+Z right after a merge or a reload** must undo the merge (editor history), not a P06
   command. After a reload there is nothing in the editor's history, so it goes to the command
   undo. Right after a save it must be a command undo. Tests in Tasks 15 and 16.
4. **Non-ASCII text before a link or a developer word** (`ä`, an emoji): the UTF-16 offsets must
   land the chip and the mark on the right characters. Tests in Tasks 3 and 11.
5. **A watcher event for the app's own save** must not show the merge bar or reload the tab.
   Test in Task 16.

---

## Part A — Rust

### Task 1: `links_with_slots` in `theos-content`

**Files:**
- Create: `crates/theos-content/src/index/slotted.rs`
- Modify: `crates/theos-content/src/index/mod.rs` (`pub mod slotted; pub use slotted::{SlottedLink, links_with_slots};`), `crates/theos-content/src/index/rows.rs` (no logic change: `Front`'s links and `body_links` stay; `slotted` calls `rows`)
- Test: in `slotted.rs` (`#[cfg(test)]`)

**Interfaces:**
- Produces:
  ```rust
  /// A link of a record with the slot it fills.
  pub struct SlottedLink { pub slot: Slot, pub target: String, pub fragment: Option<String>, pub span: Span }
  /// The links of the record text `text` at `path`, in file order (front matter first, then body),
  /// with their slots: the same slots the index stores (P03 `index::rows`). A text that does not
  /// parse gives no links.
  pub fn links_with_slots(path: &str, text: &str, registry: &KindRegistry) -> Vec<SlottedLink>
  ```
  It is built as `rows(path, check_record(registry, path, text.as_bytes()), registry).links`
  mapped onto `SlottedLink`. That is one source for slots and no second copy (spec ruling 15).

- [ ] **Step 1: Write the failing tests.** Use `parts::builtin()` and records like the ones in
  `rows.rs`'s tests:
  - `slots_match_the_index_rows`: an npc with `home: "[[f04]]"`, a lens `rejects: "[[B-016]]"`, a
    voice title `> [!voice] [[mother-ilse]] · [[B-016]]`, prose `[[T-012]]`. The slots are
    `Field("home")`, `LensEntry("rejects")`, `VoiceSpeaker`, `VoiceBelief` and `Mention`, in that
    order.
  - `beat_attribute_slot`: a script with `## 1 — Arrival` and `at:: [[f04]]` gives
    `Slot::Beat("at")`.
  - `broken_text_gives_no_links`: text without the closing `---` gives `vec![]`.
- [ ] **Step 2:** `cargo nextest run -p theos-content slotted` fails (no module).
- [ ] **Step 3:** Implement as in Interfaces.
- [ ] **Step 4:** The tests pass. `cargo clippy -p theos-content --all-targets` is clean.
- [ ] **Step 5:** Commit `feat(content): links with their slots (P12)`.

### Task 2: `draft::open`, `draft::patch`, `draft::suggest`

**Files:**
- Create: `crates/theos-studio/src/draft/mod.rs`, `draft/open.rs`, `draft/patch.rs`, `draft/suggest.rs`, `draft/offsets.rs`
- Modify: `crates/theos-studio/src/lib.rs` (`pub mod draft;`), `crates/theos-studio/src/error.rs` (variants below)
- Test: unit tests in each module. Fixture: `crates/theos-studio/tests/fixtures/projects/editor-codex` (P11's), copied with `test_support`.

**Interfaces:**
- Consumes: Task 1 `links_with_slots`; P06 `Workspace::read(path) -> Option<(Vec<u8>, Base)>`;
  P02 `Record::parse`, `Record::patch(ops, &Order)`, `KindSpec::order()`;
  `Slot::targets`; `codex_view::Resolver`.
- Produces:
  ```rust
  // offsets.rs — every wire offset goes through these (UTF-16 code units of the LF text)
  pub struct Range16 { pub from: u32, pub to: u32 }
  pub(crate) fn range16(index: &TextIndex, span: Span) -> Range16
  pub(crate) fn byte_offset(index: &TextIndex, utf16: u32) -> Result<usize, StudioError>
  // open.rs
  pub struct Opened { pub text: String, pub base: Base, pub was_crlf: bool, pub front: Option<Range16> }
  pub fn open(ws: &Workspace, path: &str) -> Result<Opened, StudioError>
  // patch.rs
  pub fn patch(ws: &Workspace, path: &str, text: &str, ops: &[PatchOp]) -> Result<String, StudioError>
  // suggest.rs
  pub struct Suggestions { pub slot: String, pub kinds: Vec<String>, pub hits: Vec<RecordRef> }
  pub fn suggest(ws: &Workspace, path: &str, text: &str, offset16: u32, query: &str, limit: u32)
      -> Result<Suggestions, StudioError>
  ```
- `StudioError` gains `Patch { path, source: PatchError }` and `Offset { offset: u32 }`
  (`thiserror`, with messages that name the path or the offset).

Rules the code must follow:
- `open`: `text` is P02's LF normalisation of the bytes (`decode` + `Record::parse(..).text()`,
  or the decoded text when it does not parse, so Source mode can still show a broken record).
  `was_crlf` is `Record::was_normalized()`; `front` is the range from offset 0 to the end of the closing `---` line, from P02's `front_span` (`None` when the text does not parse). A missing file gives `StudioError::UnknownRecord`.
- `patch`: parse `text`, take the kind from the `kind` field via the registry, and apply
  `Record::patch(ops, &spec.order())`, or `Order::default()` for an unknown kind. Return
  `.text()`.
- `suggest`:
  - Copy `text` and insert `]]` at the UTF-16 offset (the caret, after the typed query), unless
    `]]` follows already. In the front matter, also wrap a bare `[[query` value in quotes when
    the YAML needs it; the probe in Step 1 decides.
  - Take the link whose span contains the offset from `links_with_slots`.
  - `slot` is `Slot`'s `Display` (`` the `at::` link `` and so on). `kinds` are the target kinds
    from `slot.targets(spec)`, or every registered kind for a mention or no slot.
  - `hits` are records of those kinds:
    - an id that starts with the query, ignoring case, comes first;
    - then titles whose words start with the query;
    - each group sorted by id; at most `limit`.

    The records come from `ws.index().records()` and are mapped to `RecordRef` with the
    `Resolver`.

- [ ] **Step 1: Probe:** write the test
  `suggest_closes_the_typed_link_in_front_matter_and_body` before the code:
  - `home: [[f0` at the end of the value gives the kinds `["location", "floor"]` (npc `home`
    targets, `slots.rs` test);
  - `at:: [[f0` in a beat gives `at`'s targets;
  - prose `[[Mot` gives every kind, and `mother-ilse` as the first hit for `Mot`.
- [ ] **Step 2: Write the other failing tests:**
  - `open_normalises_crlf`: a CRLF copy of `f04-choir-hall.md` gives LF text,
    `was_crlf == true`, and `base == Base::of(<the CRLF bytes>)`.
  - `open_keeps_a_broken_record_as_text`.
  - `patch_changes_only_the_field`: `Set { key: "status", value: Text("canon") }` on a record.
    The result differs from the input only within the `status` line (compare prefix and suffix
    byte for byte). `// AC: CE-34.1`
  - `patch_refused_value_is_an_error`: a `Set` whose value the patcher refuses gives
    `StudioError::Patch`.
  - `suggest_lens_entry` (`rejects` gives `["belief"]`). `// AC: CE-35.1`
  - `suggest_voice_speaker` (`VOICE_SPEAKER`'s kinds). `// AC: CE-35.1`
  - `offsets_count_utf16`: text `"ä😀[[x]]"` gives the link range `{from: 3, to: 8}`.
- [ ] **Step 3:** `cargo nextest run -p theos-studio draft` fails.
- [ ] **Step 4:** Implement the four modules.
- [ ] **Step 5:** The tests pass and clippy is clean.
- [ ] **Step 6:** Commit `feat(studio): open, patch and suggest on unsaved text (P12)`.

### Task 3: `draft::check`

**Files:**
- Create: `crates/theos-studio/src/draft/check.rs`, `draft/regions.rs`, `draft/fields.rs`
- Test: unit tests in each, plus `crates/theos-studio/tests/draft_check.rs`

**Interfaces:**
- Consumes: Task 2 `Range16`/`range16`; `Index::preview(&[Change::Content{path, bytes}])`;
  `codex_view::{Resolver, body::nodes, front_matter}`; `theos_content::body::tree::tree`;
  `links_with_slots`.
- Produces:
  ```rust
  pub struct Draft {
      pub links: Vec<DraftLink>,          // file order
      pub findings: Vec<DraftFinding>,    // the record's own findings, errors first
      pub fields: Vec<DraftField>,        // front matter in file order
      pub missing: Vec<FieldSlot>,        // kind fields the record lacks, in the kind's order
      pub blocks: Vec<ViewNode>,          // P11's block tree of the draft (Read over dirty)
      pub callouts: Vec<CalloutRegion>,
      pub beats: Vec<BeatRegion>,
      pub front: Option<Range16>,         // the front matter's lines incl. both `---`
  }
  pub struct DraftLink { pub range: Range16, pub id: String, pub fragment: Option<String>,
                         pub shown: Option<String>, pub slot: String, pub target: Option<RecordRef> }
  pub struct DraftFinding { pub rule: String, pub severity: Severity, pub message: String,
                            pub range: Option<Range16> }
  pub struct DraftField { pub key: String, pub range: Range16, pub value: FieldValue,
                          pub editor: FieldEditor, pub required: bool }
  pub struct FieldSlot { pub key: String, pub editor: FieldEditor }
  pub enum FieldEditor { ReadOnly, Text, Integer { min: i64, max: i64 }, Enum { values: Vec<String> },
                         Link { kinds: Vec<String> }, Links { kinds: Vec<String> }, TextList, Entries }
  pub struct CalloutRegion { pub name: String, pub range: Range16, pub head: Range16,
                             pub voice: Option<VoiceHead>, pub state: Option<String> }
  pub struct VoiceHead { pub speaker: ViewLink, pub beliefs: Vec<ViewLink>, pub tier: Option<String> }
  pub struct BeatRegion { pub heading: Range16, pub lines: Vec<BeatLine> }
  pub struct BeatLine { pub range: Range16, pub key: String, pub value: Vec<ViewInline> }
  pub fn check(ws: &mut Workspace, path: &str, text: &str) -> Result<Draft, StudioError>
  ```
- Mapping `FieldType` to `FieldEditor` (spec §5.6; ruling to record in the ledger):
  - `Id` and `KindName` → `ReadOnly`;
  - `Text`, `Url`, `True`, `Generator` and `FloorRange` → `Text` (raw text);
  - `Integer` → `Integer`;
  - `Enum` → `Enum`;
  - `Link` and `Links` → their kinds;
  - `TextList`, `NoteIds` and `BinaryRefs` → `TextList`;
  - `Lens` and `OpenMap` → `Entries`;
  - an unknown key → `Text`.
- `check` runs two passes (spec ruling 16):
  1. `ws.index_mut().preview(..)`. Keep only the findings whose `path` equals `path`. Ranges come
     from `range16` over the draft's `TextIndex`, so the offsets match the text that was sent.
  2. `Record::parse(text)` and `Resolver::load(ws)`. The links come from `links_with_slots`, and
     `shown` from P02's body `Link`. The blocks come from `body::nodes(&tree(&record), &resolver)`,
     the fields from the front-matter model with the kind's `FieldSpec`s, and the callouts and
     beats from `record.body().callouts()` and `beats()`. Voice heads resolve through the
     `Resolver`, and beat values build `ViewInline`s the way `body.rs` does for `Beat`.

- [ ] **Step 1: Write the failing tests** (fixture `editor-codex`; texts are the floor record with
  one change):
  - `a_dangling_link_in_unsaved_text_is_an_error`: add `[[nowhere]]` to the body. `links` has
    `id == "nowhere"` with `target == None`, and `findings` has a `link/dangling` error whose
    range covers `[[nowhere]]`. `// AC: CE-35.2`
  - `a_developer_word_in_a_voice_block_is_flagged`: the fixture's settings list developer words
    (P04 `[validate.inworld-vocab] words`). Add a listed word inside the voice block. A
    `lore/inworld-vocab` error has the word's exact range. `// AC: CE-35.3`
  - `the_preview_writes_nothing`: after `check`, the file bytes and `ws.index().findings()` are
    unchanged.
  - `regions_of_callouts_and_beats`: a voice region has `voice.speaker.id`; a design callout has
    `name == "design"`; a script's beat region has its `at` line with key `at`. `// AC: CE-35.3`
  - `fields_carry_their_editors`: npc `home` gives `Link { kinds: ["location","floor"] }`, `id`
    gives `ReadOnly`, and `required` follows the spec. `missing` lists an absent optional field.
  - `utf16_ranges_after_non_ascii`: an `ä` before the dangling link shifts its range by 1, not 2.
- [ ] **Step 2:** The tests fail.
- [ ] **Step 3:** Implement `check.rs` (the passes), `regions.rs` (callouts and beats) and
  `fields.rs` (fields, missing and the editor mapping).
- [ ] **Step 4:** The tests pass.
- [ ] **Step 5: Measure.** Add `slow_check_on_a_250_kb_record` (the slow-test segment of
  `docs/gate.md` §1). It builds a synthetic 250 KB script in the test by repeating the fixture
  script's beats with new numbers, then runs twenty checks; p95 must be under 300 ms. It runs
  where slow tests run, in release.
- [ ] **Step 6:** Commit `feat(studio): check unsaved text through the index preview (P12)`.

### Task 4: `draft::save`, `draft::undo`, `draft::redo`

**Files:**
- Create: `crates/theos-studio/src/draft/history.rs`
- Modify: `crates/theos-studio/src/command/journal.rs`: one `pub(crate) fn bytes_of(&self, id: EntryId, path: &str, side: Side) -> Option<Option<Vec<u8>>>`, where `Side` is `Before` or `After`, read from the entry's `applied.changes`
- Test: `history.rs` unit tests with `test_support::Fixture`

**Interfaces:**
- Consumes: P06 `Workspace::run(&Write{..})`, `undo(Scope::Record(path))`, `redo(..)`,
  `Journal::find_done`/`find_undone`, `CommandError::{Stale, Rejected{blocking, findings}, Changed, NothingToUndo, NothingToRedo, NotFound}`.
- Produces:
  ```rust
  pub struct Saved { pub base: Base, pub findings: Vec<Finding>, pub introduced: Vec<Finding> }
  pub struct Undone { pub label: String, pub text: Option<String>, pub base: Option<Base> }
  pub fn save(ws: &mut Workspace, path: &str, base: &Base, text: &str) -> Result<Saved, CommandError>
  pub fn undo(ws: &mut Workspace, path: &str) -> Result<Undone, CommandError>
  pub fn redo(ws: &mut Workspace, path: &str) -> Result<Undone, CommandError>
  ```
- `save` gives `base = Base::of(text_with_lf.as_bytes())`, the bytes `Write` writes, never read
  back (spec ruling 17). An unchanged text gives the current base.
- `undo` and `redo` read the label and the target bytes before running (`find_done` for undo
  takes `Before` of `path`; `find_undone` for redo takes `After`), then call P06. `text` is the
  bytes as UTF-8 (`None` when the file is absent afterwards). `base` is `Base::of` them.

- [ ] **Step 1: Write the failing tests:**
  - `save_then_undo_restores_the_exact_bytes`: a CRLF record, saved with an edit, then undone.
    The file holds the CRLF bytes again, and `Undone.base == Base::of(crlf bytes)`.
    `// AC: CE-34.3` `// AC: CE-34.1`
  - `save_base_is_the_written_bytes`. `// AC: CE-34.1`
  - `save_unchanged_text_writes_nothing`: the file mtime and bytes are unchanged.
    `// AC: CE-34.1`
  - `save_on_a_stale_base_is_stale`.
  - `save_adding_a_guardrail_error_is_rejected` (inworld-vocab): the error carries `blocking`
    with spans, and the file is unchanged.
  - `redo_gives_the_saved_bytes_again`. `// AC: CE-34.3`
  - `undo_with_nothing_is_nothing_to_undo`.
- [ ] **Step 2:** The tests fail.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** The tests pass.
- [ ] **Step 5:** Commit `feat(studio): save, undo and redo of a record with their bases (P12)`.

### Task 5: `theos_vcs::merge_file` and `draft::merge`

**Files:**
- Create: `crates/theos-vcs/src/merge_file.rs`, `crates/theos-studio/src/draft/merge.rs`
- Modify: `crates/theos-vcs/src/lib.rs` (`pub mod merge_file;` and its re-export)
- Test: unit tests in both

**Interfaces:**
- Consumes: `theos_vcs::Git::find()`, `Git::output(..)` (exit code and stdout), `tempfile`.
- Produces:
  ```rust
  // theos-vcs
  pub enum FileMerge { Clean(String), Conflicts { text: String, count: u32 } }
  /// `git merge-file -p --diff3 -L mine -L base -L theirs <mine> <base> <theirs>` on three temp
  /// files; exit 0 is clean, 1..=127 is the number of conflicts, anything else an error.
  pub fn merge_file(git: &Git, base: &str, mine: &str, theirs: &str) -> Result<FileMerge, GitError>
  // theos-studio
  pub enum Merged { Clean(String), Conflicts { text: String, regions: Vec<Range16> } }
  pub fn merge(base: &str, mine: &str, theirs: &str) -> Result<Merged, StudioError>
  ```
- `draft::merge` finds the conflict regions from the `<<<<<<< mine` … `>>>>>>> theirs` markers in
  `text`. It then returns `text` with each region replaced by its `mine` part (spec §5.9: seeded
  from mine), and `regions` as the UTF-16 ranges of those parts in the returned text.
- Temp files go in `tempfile::tempdir()`, never in the project.

- [ ] **Step 1: Write the failing tests:**
  - `non_overlapping_changes_merge_clean`: base three paragraphs, mine edits the first, theirs
    the third. The result is `Clean` with both edits. `// AC: CE-34.2`
  - `overlap_gives_conflicts_seeded_from_mine`: the result is `Conflicts` with one region, and
    its text equals mine's version of that paragraph. `// AC: CE-34.2`
  - `no_final_newline_is_kept`: none of the three has a final newline, and the clean result has
    none either.
  - `merge_file_reports_exit_codes` (theos-vcs).
- [ ] **Step 2:** The tests fail.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** The tests pass.
- [ ] **Step 5:** Commit `feat(vcs): three-way merge of texts with git merge-file (P12)`.

### Task 6: `theos_studio::watch`

**Files:**
- Create: `crates/theos-studio/src/watch.rs`
- Modify: root `Cargo.toml` `[workspace.dependencies]` (`notify`, `notify-debouncer-full`, the newest at least 14 days old), `crates/theos-studio/Cargo.toml`, `crates/theos-studio/src/lib.rs`
- Test: `crates/theos-studio/tests/watch.rs`

**Interfaces:**
- Produces:
  ```rust
  /// Watches a project folder; drop it to stop. `on_change` runs on the watcher's thread, at
  /// most once per debounce window, when a kept path changed.
  pub struct Watcher { /* notify_debouncer_full::Debouncer<..> */ }
  impl Watcher {
      pub fn start(root: &Path, debounce: Duration, on_change: impl Fn() + Send + 'static) -> Result<Watcher, StudioError>
  }
  /// Whether a changed path (relative to the root, `/`) matters: records (`is_record_path`) and
  /// `theos.toml`, `.theos/settings.toml`; never `.git/**` or `.theos/cache/**`.
  pub(crate) fn kept(relative: &str) -> bool
  ```
- `StudioError` gains `Watch { root, message }`. Log `debug` per batch and `warn` on watcher
  errors.

- [ ] **Step 1: Write the failing tests:**
  - `kept_paths` (unit): `world/f04.md` true, `.theos/cache/index.sqlite` false,
    `.git/index` false, `theos.toml` true.
  - `a_write_by_another_process_is_reported`: a temp project with a watcher at 100 ms; another
    thread writes `world/x.md`. A channel receives a call within 3 s. `// AC: CE-34.2`
  - `cache_writes_are_ignored`: writing `.theos/cache/x` gives no call within 1 s.
- [ ] **Step 2:** The tests fail.
- [ ] **Step 3:** Implement. Debounce 200 ms in the app (Task 7). Tests pass their own value.
- [ ] **Step 4:** The tests pass. They run on Linux in CI and on Windows locally.
- [ ] **Step 5:** Commit `feat(studio): watch the project folder (P12)`.

### Task 7: IPC commands, the event and the recordings

**Files:**
- Create: `crates/theos-editor/src/ipc/record.rs`, `crates/theos-editor/src/ipc/record_views.rs`, `crates/theos-editor/src/watching.rs`
- Modify: `crates/theos-editor/src/ipc/mod.rs` (`pub mod record; pub mod record_views;`), `src/ipc/error.rs` (variants and wire kinds), `src/lib.rs` (commands in `collect_commands!`, `collect_events![FilesChanged]`, mount the event), `src/app_state.rs` (`watcher: Mutex<Option<Watcher>>`), `src/ipc/project.rs` (start the watcher in `project_open`, replacing any old one), `editor-ui/src/lib/ipc/bindings.ts` (regenerated)
- Test: `crates/theos-editor/tests/record.rs`, `crates/theos-editor/tests/recordings.rs` (new calls), `tests/bindings.rs` (unchanged; regenerate)

**Interfaces:**
- Consumes: Tasks 2–6.
- Produces the commands, all `#[tauri::command] #[specta::specta] async`, each taking
  `state: State<'_, AppState>`:

  | Command | Args | Returns | Studio |
  |---|---|---|---|
  | `record_open` | `path: String` | `OpenedView { text, base, was_crlf, front }` | `draft::open` |
  | `record_draft` | `path, text` | `Option<DraftView>` (`None` = skipped) | `draft::check` with `try_lock` |
  | `record_suggest` | `path, text, offset: u32, query` | `SuggestView { slot, kinds, hits }` | `draft::suggest`, limit 20 |
  | `record_patch` | `path, text, ops: Vec<PatchOpView>` | `String` | `draft::patch` |
  | `record_save` | `path, base: String, text` | `SavedView { base, findings, introduced }` | `draft::save` |
  | `record_undo` / `record_redo` | `path` | `UndoneView { label, text: Option<String>, base: Option<String> }` | `draft::undo`/`redo` |
  | `record_merge` | `base, mine, theirs` | `MergedView` (`{ kind: "clean", text }` or `{ kind: "conflicts", text, regions }`) | `draft::merge` |

  - `PatchOpView` is a serde-tagged enum mirroring `PatchOp`: `set { key, value }`,
    `remove { key }`, `set_entry { key, entry, value }`, `remove_entry { key, entry }`. Values
    are `RawValueView` = `text(String) | list(Vec<String>)` (no `Map`: entries go through
    `set_entry`).
  - The wire `IpcError` change adds `findings: null` to every recorded error answer; regenerate
    them in Step 5.
  - `IpcError` gains `Stale { path }`, `Rejected { blocking: Vec<FindingView>, findings: Vec<FindingView> }`,
    `Changed { path }`, `NothingToUndo`, `NothingToRedo`, `Patch { message }` and
    `Deleted { path }` (from `CommandError::NotFound` on save). The wire `IpcError` gains an
    optional `findings: Option<Vec<FindingView>>` for `Rejected`; the other kinds send `null`.
  - Event `FilesChanged` (unit payload, `#[derive(Clone, Serialize, specta::Type, tauri_specta::Event)]`,
    named `files-changed`). `watching.rs` starts `theos_studio::watch::Watcher` with 200 ms on
    `project_open` and emits the event through the `AppHandle`.
  - `record_draft` uses `state.workspace.try_lock()`. A busy lock or `IndexError::Contended`
    (or SQLite busy) answers `Ok(None)` (spec ruling 8).

- [ ] **Step 1: Write the failing command tests** (`tests/record.rs`, through
  `get_ipc_response` as in `tests/codex.rs`):
  - `record_save_then_undo_round_trips_bytes`. `// AC: CE-34.1` `// AC: CE-34.3`
  - `record_draft_reports_a_dangling_link`. `// AC: CE-35.2`
  - `record_suggest_by_slot`. `// AC: CE-35.1`
  - `record_save_stale_and_rejected_errors_have_their_kinds`.
  - `record_merge_clean_and_conflicts`. `// AC: CE-34.2`
  - `record_draft_skips_while_the_workspace_is_held`: hold the mutex in the test. The answer is
    `null`.
- [ ] **Step 2: Extend the recordings list** in `tests/recordings.rs`:
  - `record_open` for `f04-choir-hall.md`, `S-004` and the npc;
  - `record_draft` for each opened text unchanged, and for the floor with `[[nowhere]]` appended
    to a paragraph (variant `dangling`);
  - the floor with the fixture's developer word inside the voice block (`devword`);
  - `record_suggest` at `at:: [[f0` in S-004 (`at`) and in prose (`prose`);
  - `record_save` of the floor with one word added (`word`);
  - `record_undo` after it;
  - `record_merge` clean and conflicts.

  Name the variants as listed; the page tests use them.
- [ ] **Step 3:** The tests fail.
- [ ] **Step 4:** Implement `record.rs` (thin maps, `logged`), `record_views.rs`, the error
  variants, the event and the watcher.
- [ ] **Step 5:** `UPDATE_BINDINGS=1 cargo test -p theos-editor bindings recordings`, then the
  same without the variable. Both pass. `cargo clippy -p theos-editor --all-targets --features engine` is clean.
- [ ] **Step 6:** Commit `feat(editor): record commands, the files-changed event and recordings (P12)`.

### Task 8: Spell check and substitutions per webview

**Files:**
- Create: `crates/theos-editor/src/webview/mod.rs`, `webview/macos.rs` (`#[cfg(target_os = "macos")]`), `webview/linux.rs` (`#[cfg(target_os = "linux")]`)
- Modify: `crates/theos-editor/src/lib.rs` (call `webview::prepare()` before the window shows; `webview::configure(&window)` in setup), `crates/theos-editor/Cargo.toml` (target-specific deps only if the probe needs them)
- Test: `#[cfg(target_os = …)] #[test]` in each module

**Interfaces:**
- Produces: `pub fn prepare()` (process-wide defaults, before any webview) and
  `pub fn configure<R: Runtime>(window: &WebviewWindow<R>)`. Both do nothing on Windows.

- [ ] **Step 1: Probe (no unsafe allowed, G3):**
  - **macOS:** can `WebContinuousSpellCheckingEnabled` = true and
    `WebAutomaticQuoteSubstitutionEnabled`, `WebAutomaticDashSubstitutionEnabled` and
    `WebAutomaticTextReplacementEnabled` = false be set through a safe API? Try in this order:
    - `objc2-foundation`'s `NSUserDefaults` methods, if marked safe in the version Tauri already
      locks;
    - otherwise `NSUserDefaults` through `tauri`'s re-exports.

    If only `unsafe` works, do not write it. Record the ruling in the ledger, and add the macOS
    defaults to status.md's Needs Jann (a `defaults write` line in the README of the crate for
    now).
  - **Linux:** `webkit2gtk::WebContextExt::set_spell_checking_enabled(true)` and
    `set_spell_checking_languages(&["en_US"])` through `window.with_webview(|w| w.inner().context())`.
- [ ] **Step 2:** One test per OS that the setup function runs without error on a mock or real
  runtime, as `tests/window.rs` does for P51. These run in the `macos` CI job and on Linux.
- [ ] **Step 3:** Implement per the probe.
- [ ] **Step 4:** Clippy is clean for the host target. The PR gets the `macos` label (Task 18).
- [ ] **Step 5:** Commit `feat(editor): spell check on and substitutions off in the webviews (P12)`.

---

## Part B — the UI

Common to every UI task:
- Page tests use `replay` (P11). Every test file names its ACs with `// AC: <id>` above the test.
- CodeMirror draws only the viewport: scroll the target into view before reading DOM
  (`EditorView.scrollIntoView` effect, or the pattern of `research/…/tests/e2e/checks.ts`).
- Run `pnpm --dir editor-ui check && pnpm --dir editor-ui lint && pnpm --dir editor-ui test && pnpm --dir editor-ui e2e`
  before each commit.

### Task 9: The editor core: view per tab, modes, guard, keymap, spell check

**Files:**
- Modify: `editor-ui/package.json` + `pnpm-lock.yaml` (the CodeMirror packages, exact pins), `editor-ui/e2e/support/replay.ts` (option `tolerate`), `editor-ui/src/shell/Toolbar.svelte`, `editor-ui/src/lib/keymap.ts`, `editor-ui/src/lib/commands.ts`, `editor-ui/src/lib/menus.ts`, `editor-ui/src/parts/codex/RecordWindow.svelte`
- Create: `editor-ui/src/parts/codex/editor/` with:
  - `session.svelte.ts` (per tab: view, base, clean text, mode, dirty);
  - `Editor.svelte` (mounts the tab's view);
  - `modes.ts` (the mode compartment);
  - `guard.ts` (the front-matter `transactionFilter` and its `passGuard` annotation);
  - `appkeys.ts` (the keymap mapped into `keymap.of`);
  - `spell.ts` (`contentAttributes` and the no-spell decorations);
  - `frontwidget.ts` (Write mode's one-line front-matter widget);
  - `theme.ts` (an `EditorView.theme` from CSS variables only).
- Test: `editor-ui/src/parts/codex/editor/guard.test.ts`, `appkeys.test.ts`, `editor-ui/e2e/editor.spec.ts`

**Interfaces:**
- Consumes: Task 7 bindings `commands.recordOpen`.
- Produces:
  ```ts
  export type Mode = 'read' | 'write' | 'source';
  export interface Session { key: string; path: string; view: EditorView | null; base: string;
    clean: string; mode: Mode; dirty: boolean; deleted: boolean; mergeBase: string }
  export function sessionOf(key: string): Session | undefined;              // session.svelte.ts
  export async function openSession(tab: RecordTab): Promise<Session>;      // calls recordOpen
  export function setMode(key: string, mode: Mode): void;
  export function replaceDocument(view: EditorView, text: string, opts: { history: boolean }): void;
  export const passGuard: AnnotationType<boolean>;                           // guard.ts
  export function frontGuard(front: () => { from: number; to: number } | null): Extension;
  export function appKeys(os: Os, run: (id: CommandId) => boolean): Extension; // appkeys.ts
  ```
  `replaceDocument` builds the minimal change set with `@codemirror/merge`'s `diff(old, new)`, so
  selections map. It annotates `passGuard`, and `Transaction.addToHistory` takes
  `opts.history`.
- New `CommandId`s: `mode.write` (`Mod+E`, toggles Read and Write) and `mode.source`
  (`Mod+Shift+E`). The View menu gets both after `palette.open`.
- The front range comes from P02: `OpenedView.front` at open, then `Draft.front` from each
  draft (Task 10), mapped through later changes. The UI never finds `---` itself. A text with no
  front range (a broken record) has no guard, and Source mode shows it raw for repair.
- `replay` option `tolerate?: string[]`: for those commands, a call no recording answers rejects
  with `{ kind: 'index', message: 'not recorded' }` instead of failing the test. The page tests
  pass `['record_draft', 'record_suggest']`.

- [ ] **Step 1: Write the failing unit tests:**
  - `guard.test.ts`, with an `EditorState` holding a front of 0..30:
    - `drops_a_change_inside_the_front`;
    - `moves_a_crossing_change_to_the_body_start` (select-all + insert "x" gives front unchanged
      + body "x");
    - `lets_an_insert_at_0_through_to_the_body_start`;
    - `passes_annotated_transactions`.

    `// AC: CE-34.1`
  - `appkeys.test.ts`: `Mod+S` on `windows` runs `file.save` and returns true; on `macos`,
    `Ctrl+S` does not run it. The test fails if a keymap row that reaches the editor resolves to
    no command.
- [ ] **Step 2: Write the failing page tests** (`editor.spec.ts`):
  - `write_and_source_switch_keeps_text_and_history`: open the floor, Mod+E, type " very" after
    a recorded word, Mod+Shift+E. The source shows the edit; Mod+Z removes it.
  - `select_all_and_type_never_touches_front_matter`: Write mode, Mod+A, type "x", Source mode.
    The front matter lines are as in the recording's text, and the body is "x". Mod+Z gives the
    opened text back exactly, and Mod+Shift+Z the "x" body again. `// AC: CE-34.1`
  - `spellcheck_off_on_links_and_attribute_lines`: S-004 in Write mode. The content has
    `spellcheck="true"`; the elements of an `at::` line, a raw callout title and a link have
    `spellcheck="false"`.
- [ ] **Step 3:** The tests fail.
- [ ] **Step 4:** Implement. The Toolbar's Seg binds to the active session's mode (enabled when a
  record tab is active). Read shows P11's body. Per spec §5.13, keep the shared-file diffs
  additive.
- [ ] **Step 5:** The checks pass.
- [ ] **Step 6:** Commit `feat(ui): the editor core with Write and Source mode (P12)`.

### Task 10: The draft client and inline findings

**Files:**
- Create: `editor-ui/src/parts/codex/editor/draft.svelte.ts` (debounce, sequence, apply), `editor/context.ts` (the `StateField` holding the newest `DraftView` mapped through changes, and the `setDraft` effect), `editor/findings.ts` (mark decorations for findings with ranges)
- Modify: `editor-ui/src/parts/codex/Validation.svelte` (the draft's findings while dirty, marked "unsaved", with a click putting the caret on the range), `editor-ui/src/parts/codex/RecordWindow.svelte` (Read over dirty: draw `draft.blocks`)
- Test: `editor/context.test.ts`, `editor-ui/e2e/draft.spec.ts`

**Interfaces:**
- Produces:
  ```ts
  export const draftField: StateField<DraftView | null>;   // ranges already mapped to the current doc
  export const setDraft: StateEffectType<{ draft: DraftView; at: Text }>;
  export function startDrafts(session: Session): () => void; // returns a stop function
  export function mapRange(r: Range16, changes: ChangeSet): Range16 | null; // null if deleted
  ```
- `startDrafts` calls `record_draft` 300 ms after the last change and once on open. Each call
  keeps a sequence number and the doc's `ChangeSet` since the call. An answer older than the
  newest one applied is dropped. A `null` answer (skipped) keeps the old draft.
- The mark classes are `cm-theos-error` and `cm-theos-warn`, with a wavy underline in
  `var(--sig-reject)` and `var(--sig-warn)`.

- [ ] **Step 1: Write the failing unit tests** (`context.test.ts`):
  - `maps_ranges_through_later_typing`: an insert before the range shifts it; deleting the range
    gives `null`.
  - `drops_an_answer_older_than_the_applied_one`.
- [ ] **Step 2: Write the failing page tests** (`draft.spec.ts`, `tolerate` drafts):
  - `a_dangling_link_shows_as_an_error_before_saving`: type ` [[nowhere]]` at the recorded spot
    (variant `dangling`). The chip off the caret has `is-reject` and ✕, and Validation lists
    `link/dangling` marked "unsaved". No `record_save` appears in `calls`. `// AC: CE-35.2`
  - `read_mode_over_a_dirty_buffer_shows_the_draft`.
- [ ] **Step 3:** The tests fail.
- [ ] **Step 4:** Implement.
- [ ] **Step 5:** The checks pass.
- [ ] **Step 6:** Commit `feat(ui): live findings from unsaved text (P12)`.

### Task 11: Live preview: links raw under the caret and Markdown marks

**Files:**
- Create: `editor-ui/src/parts/codex/editor/links.ts` (chip widgets from `draftField.links`, raw when a selection touches the range, `atomicRanges` only for chips shown), `editor/mount.ts` (`mountSvelte(component, props): WidgetType` helper that mounts and destroys Svelte components in widgets), `editor/marks.ts` (Lezer `HeaderMark`, `EmphasisMark`, `CodeMark`, `QuoteMark`, `LinkMark`, `URL` hidden off the caret; line classes for headings, quotes, lists, code blocks, tables, rules)
- Test: `editor/links.test.ts`, `editor-ui/e2e/links.spec.ts`

**Interfaces:**
- Consumes: `draftField` (Task 10), `LinkChip.svelte` (P11, props `{ id, shown, target, onopen }`), `openRecord` (P11 tabs).
- Produces: `linkChips(open: (t: RecordTarget) => void): Extension` and
  `markdownMarks(): Extension`. `Mod+Enter` and Mod+click open the link at the caret
  (`link.open` in the keymap).

- [ ] **Step 1: Write the failing unit test** `chips_turn_raw_when_the_selection_touches_them`
  (in `links.test.ts`, with an `EditorState`): with the cursor inside the range, no replace
  decoration covers the range. With the cursor elsewhere, one does.
- [ ] **Step 2: Write the failing page tests:**
  - `clicking_a_chip_shows_its_raw_link`: click the chip and the line shows `[[C-031|…]]`. Type
    in the raw id; Source mode shows the change.
  - `mod_click_opens_the_target`: a new tab with C-031.
  - `backspace_after_a_chip_edits_the_raw_link`: the source loses one `]`.
  - `utf16_chip_position_after_umlaut`: a recorded record with `ä` before a link. The chip text
    is the target's title, and the characters around it are intact.
  - `markdown_marks_hide_off_the_caret`: `**x**` shows `x` bold off the caret and raw on it.
- [ ] **Step 3:** The tests fail.
- [ ] **Step 4:** Implement. Port P10's `links.ts`, `rawlines.ts` and `livepreview.ts` patterns,
  changed so chips never hold the caret.
- [ ] **Step 5:** The checks pass.
- [ ] **Step 6:** Commit `feat(ui): link chips that show raw under the caret (P12)`.

### Task 12: Callouts, voice blocks, beats, developer words, Enter

**Files:**
- Create: `editor-ui/src/parts/codex/editor/callouts.ts` (line classes and head widgets from `draftField.callouts`), `editor/beats.ts` (a `StateField` of `BeatRow` block widgets from `draftField.beats`, rebuilt only for regions whose ranges changed), `editor/enter.ts` (Enter in callouts and lists), `editor-ui/src/parts/codex/VoiceHead.svelte`, `CalloutHead.svelte` (extracted from `VoiceBlock.svelte` and `Callout.svelte`, which then use them: no visual change in Read mode)
- Modify: `VoiceBlock.svelte`, `Callout.svelte` (use the extracted heads), `BeatRow.svelte` (its "+ add" in `textDim`, if present)
- Test: `editor-ui/e2e/callouts.spec.ts`, `editor/enter.test.ts`

**Interfaces:**
- Consumes: `draftField.callouts`, `beats` and `findings` (rule `lore/inworld-vocab`), `mountSvelte`.
- Produces: `callouts(): Extension`, `beats(open): Extension`, `continueMarkup: Command`.
- Voice lines get P11's `Spoken` classes (in-world style). Note and design lines get `Note`'s
  look, and the `Design note:` line too. A developer word gets the class `cm-theos-devword`:
  a wavy underline in `var(--sig-reject)`, and its finding message as `title` on hover. Record
  the class as a design addition proposed in status.md (Task 18).
- Enter: first probe `insertNewlineContinueMarkup` with the app's Markdown language. If it
  continues `> ` in a voice callout and `- `/`1. ` in lists, use it. Otherwise write
  `continueMarkup` for callout lines only, and record the ruling.

- [ ] **Step 1: Write the failing page tests** (`callouts.spec.ts`):
  - `voice_block_renders_in_world_and_flags_a_developer_word`: open the floor in Write mode.
    The voice lines carry the in-world class. Type the fixture's developer word inside the voice
    block (variant `devword`). The word has `cm-theos-devword` and its title is the rule's
    message. `// AC: CE-35.3`
  - `note_and_design_callouts_have_their_own_look`: the design callout's lines carry the
    design-note class; a `Design note:` line too; the head widget shows "Design note".
    `// AC: CE-35.3`
  - `beat_row_off_the_caret_raw_on_it`: S-004's `at::` line is a `BeatRow` widget; with the
    caret on it the line is raw.
- [ ] **Step 2: Write the failing unit tests** (`enter.test.ts`): Enter at the end of
  `> text` gives `\n> `; Enter on an empty `> ` line ends the callout; the same for `- ` and
  `1. ` (`2. ` follows).
- [ ] **Step 3:** The tests fail.
- [ ] **Step 4:** Implement.
- [ ] **Step 5:** The checks pass. Read mode's existing page tests (`codex.spec.ts`) still pass
  unchanged.
- [ ] **Step 6:** Commit `feat(ui): callouts, voice blocks, beats and developer words in Write mode (P12)`.

### Task 13: The `[[` popover

**Files:**
- Create: `editor-ui/src/parts/codex/editor/suggest.ts` (`StateField` tracking `[[query`; the open, close and pick effects), `editor-ui/src/parts/codex/LinkPopover.svelte` (`tu-` LinkAutocomplete classes from `design/theos-ui/components/LinkAutocomplete/preview.html`)
- Test: `editor/suggest.test.ts`, `editor-ui/e2e/suggest.spec.ts`

**Interfaces:**
- Consumes: `commands.recordSuggest` (Task 7).
- Produces:
  - `linkSuggest(session): Extension`;
  - `LinkPopover` props
    `{ slot: string; kinds: string[]; hits: RecordRef[]; selected: number; at: { left: number; top: number }; onpick: (id: string) => void }`,
    mounted on `document.body`.
  - `pickInto(view, id)`, which inserts `id]]`, or only `id` when a `]]` or `|` follows.
- 80 ms debounce. Arrow keys move, Enter and Tab pick, Escape closes. No popover inside inline
  code or a code block (Lezer `InlineCode`/`FencedCode` at the caret: display context only).

- [ ] **Step 1: Write the failing unit tests:** `tracks_the_query_after_double_bracket`,
  `closes_on_escape_and_on_leaving`, `pick_inserts_id_and_brackets`.
- [ ] **Step 2: Write the failing page tests:**
  - `at_line_suggests_only_locations_and_floors`: S-004, type `[[f0` after `at:: ` (variant
    `at`). The popover header names the slot and lists exactly the recorded kinds; every hit's
    kind is one of them. Enter inserts `f04]]`. `// AC: CE-35.1`
  - `prose_suggests_every_kind` (variant `prose`). `// AC: CE-35.1`
  - `no_popover_in_inline_code`.
- [ ] **Step 3:** The tests fail.
- [ ] **Step 4:** Implement. Port P10's `popover.ts` pattern.
- [ ] **Step 5:** The checks pass.
- [ ] **Step 6:** Commit `feat(ui): link suggestions by slot (P12)`.

### Task 14: The editable front matter

**Files:**
- Modify: `editor-ui/src/parts/codex/FrontMatter.svelte`, `FieldValue.svelte` (editable variants, behind an `editable` prop; Read-only use stays)
- Create: `editor-ui/src/parts/codex/fields/` with one Svelte component per `FieldEditor`: `TextField`, `IntegerField`, `EnumField`, `LinkField`, `ListField`, `EntriesField`, plus `AddField.svelte`; and `fields/apply.ts` (`patchBuffer(session, ops)`)
- Test: `fields/apply.test.ts`, `editor-ui/e2e/frontmatter.spec.ts`

**Interfaces:**
- Consumes: `draftField.fields` and `missing` (Task 10's context), `commands.recordPatch`, `replaceDocument(view, text, { history: true })`, `LinkPopover` (Task 13) with the field's slot (`` `home` ``, from the editor's kinds).
- Produces: `patchBuffer(session: Session, ops: PatchOpView[]): Promise<string | null>`. It
  applies the patched text in one undoable transaction annotated `passGuard`, and returns the
  error message on `Patch` failure.
- `id` is read-only, with the hint "Renaming arrives with the rename command". Required fields
  have no ✕. Text is in `textDim`, never `textMute`.

- [ ] **Step 1: Write the failing page tests** (`frontmatter.spec.ts`; `record_patch`
  answered through `answer` with the patched text computed by the Rust recording):
  - `editing_a_field_changes_only_its_bytes`: set `status` to `canon`, then save. The `text`
    argument of the `record_save` call differs from the opened text only on the `status` line.
    `// AC: CE-34.1`
  - `field_edit_is_undone_by_mod_z_before_save`: edit a field, Mod+Z in the editor; the row shows
    the old value again. `// AC: CE-34.3`
  - `add_field_lists_missing_fields_in_kind_order`.
  - `id_is_read_only`.
- [ ] **Step 2:** Add recordings of `record_patch` for these ops to Task 7's list (variants
  `status-canon`, `add-<field>`), and regenerate.
- [ ] **Step 3:** The tests fail.
- [ ] **Step 4:** Implement.
- [ ] **Step 5:** The checks pass.
- [ ] **Step 6:** Commit `feat(ui): edit front matter in the side panel (P12)`.

### Task 15: Save, the undo handover, dirty state and the close dialog

**Files:**
- Create: `editor-ui/src/parts/codex/editor/save.ts` (`saveSession`), `editor/handover.ts` (`undoOrCommand`, `redoOrCommand`), `editor-ui/src/shell/Dialog.svelte`, `editor-ui/src/lib/state/dialog.svelte.ts` (`ask(title, text, choices): Promise<string>`)
- Modify: `editor-ui/src/lib/commands.ts` (`file.save`, `edit.undo`, `edit.redo`, `edit.cut/copy/paste` real; `tab.close` asks for a dirty tab), `editor-ui/src/lib/keymap.ts` (`edit.undo` `Mod+Z`; `edit.redo` `Mod+Shift+Z` everywhere and `Mod+Y` on Windows and Linux, with OS-specific keys as the duplicate test allows; cut, copy and paste `Mod+X/C/V`, run only when the editor has focus, else native), `editor-ui/src/shell/TitleBar.svelte` ("•" after a dirty path), `editor-ui/src/shell/Shell.svelte` (one line: `<Dialog />`), `editor-ui/src/lib/ipc/window.ts` (`onCloseRequested` wrapper), `editor-ui/src/components/TabBar.svelte` (a dirty dot, if the tab model needs one more field), `crates/theos-editor/capabilities/main.json` (`core:window:allow-destroy` if the close flow needs it)
- Test: `editor/handover.test.ts`, `editor-ui/e2e/save.spec.ts`

**Interfaces:**
- Consumes: `commands.recordSave`, `recordUndo`, `recordRedo`; `Session`; `replaceDocument`.
- Produces:
  ```ts
  export async function saveSession(s: Session): Promise<'saved' | 'rejected' | 'stale' | 'deleted' | 'unchanged'>;
  export function undoOrCommand(s: Session): Promise<void>; // undoDepth(view.state) > 0 ? undo(view) : recordUndo
  export function redoOrCommand(s: Session): Promise<void>;
  ```
- After a save: `s.base` and `s.clean` are updated, `s.mergeBase = text`, and the history
  compartment is reconfigured to a fresh `history()`.
- After a command undo or redo: `replaceDocument(view, text, { history: false })`, then the same
  history reset. The status bar says "Undid: <label>". `text === null` closes the tab.
- `rejected`: findings go into Validation via the draft field, and the status bar says "Not
  saved: N errors this change adds". `stale` starts Task 16's merge offer. `deleted`: Save stays
  disabled (spec ruling 18).
- macOS: never `preventDefault` a key that the native Edit menu owns (P51 lesson). The native
  items send `undo:` and `redo:`, which CodeMirror takes as `historyUndo` and `historyRedo` input
  events. Probe this in the `macos` job's e2e if possible; otherwise add it to the manual list.

- [ ] **Step 1: Write the failing unit tests** (`handover.test.ts`):
  `uses_editor_undo_while_history_has_entries`, `uses_record_undo_when_history_is_empty`,
  `history_is_empty_after_save`. `// AC: CE-34.3`
- [ ] **Step 2: Write the failing page tests** (`save.spec.ts`):
  - `type_save_undo_hands_over`: type a word (variant `word`), Mod+Z removes it (no
    `record_undo` call); type it again, Mod+S (`record_save` called with the oracle text), Mod+Z
    calls `record_undo`, and the document equals the text before the save. Mod+Shift+Z calls
    `record_redo`. `// AC: CE-34.3`
  - `save_sends_the_document_unchanged`: the `record_save` `text` equals the opened text plus
    exactly the typed word. `// AC: CE-34.1`
  - `rejected_save_keeps_the_buffer_dirty`: `fail.record_save` with a recorded `rejected` error;
    the dot stays and Validation shows the blocking finding.
  - `closing_a_dirty_tab_asks`: Mod+W shows the dialog, and Cancel keeps the tab.
  - `mod_z_in_the_find_field_stays_native`: no `record_undo` call.
- [ ] **Step 3:** The tests fail.
- [ ] **Step 4:** Implement.
- [ ] **Step 5:** The checks pass.
- [ ] **Step 6:** Commit `feat(ui): save and undo handed over to command undo (P12)`.

### Task 16: Watcher reaction, reload and merge

**Files:**
- Create: `editor-ui/src/parts/codex/editor/external.ts` (`onRecordChanged(session)`), `editor-ui/src/parts/codex/MergeBar.svelte`, `editor-ui/src/parts/codex/MergeCompare.svelte` (`MergeView` of `@codemirror/merge`; props `{ mine: string; theirs: string; seed?: string; ondone: (text: string) => void; oncancel: () => void }`)
- Modify: `editor-ui/src/lib/state/project.svelte.ts` (listen to `events.filesChanged`, call the existing sync; keep the focus sync), `editor-ui/src/parts/codex/freshness.ts` (changed open files go to `onRecordChanged`; a removed dirty file marks `deleted`)
- Test: `editor-ui/e2e/external.spec.ts`

**Interfaces:**
- Consumes: `project_sync` (P11), `record_open`, `record_merge`, `replaceDocument`, `Session.mergeBase`.
- Produces:
  ```ts
  export async function onRecordChanged(s: Session): Promise<void>;
  // record_open → if opened.base === s.base: nothing (own write)
  //            → clean: replaceDocument(history:false), reset history, status "… reloaded"
  //            → dirty: show MergeBar (Merge | Compare | Keep mine), theirs = opened
  ```
  - **Merge:** `record_merge(s.mergeBase, doc, theirs.text)`. A clean result gives
    `replaceDocument(history:true)`, `s.base = theirs.base` and `s.mergeBase = theirs.text`, and
    the document stays dirty. A conflicts result opens `MergeCompare` seeded with
    `merged.text`.
  - **Compare:** `MergeCompare` with mine and theirs. Done takes the left side
    (`history:true`) and theirs' base.
  - **Keep mine:** takes theirs' base.
  - Save while the bar is up repeats the bar.

- [ ] **Step 1: Write the failing page tests** (`external.spec.ts`; emit
  `files-changed`; `project_sync-changed` and `record_open` answered through `use` and
  `answer`):
  - `a_clean_tab_reloads_and_keeps_the_caret`. `// AC: CE-34.2`
  - `a_dirty_tab_offers_a_merge`: the bar shows with its three buttons. `// AC: CE-34.2`
  - `merge_applies_a_clean_merge_and_stays_dirty`: no `record_save` in `calls`.
    `// AC: CE-34.2`
  - `conflicts_open_the_compare_view`: Done puts the left side into the document.
    `// AC: CE-34.2`
  - `keep_mine_then_save_writes_the_buffer`: `record_save` gets theirs' base.
  - `mod_z_after_a_merge_undoes_the_merge`: no `record_undo` call; the document is mine again.
  - `own_save_event_does_nothing`: after a save, emit `files-changed` with `record_open`
    answering the saved base. No bar appears and the document is unchanged.
  - `deleted_dirty_tab_stays_with_save_disabled`.
- [ ] **Step 2:** The tests fail.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** The checks pass.
- [ ] **Step 5:** Commit `feat(ui): reload clean records and merge dirty ones (P12)`.

### Task 17: The byte oracle on P10's corpus

**Files:**
- Create: `editor-ui/e2e/bytes/corpus/` (copy of `research/P10-prose-editor/corpus/records/` and `manifest.json`, README naming the source and that it is synthetic per P10), `editor-ui/e2e/bytes/oracle.ts` (applies a manifest edit to the source text, as P10's harness did), `editor-ui/e2e/bytes.spec.ts`
- Test: itself

**Interfaces:**
- Consumes: `replay` with `answer.record_open` (the corpus file's text and a fake base) and `answer.record_draft` (`null`), and `calls` to read the `record_save` text.

- [ ] **Step 1: Write the tests** (one generated test per file and edit):
  - `unedited_file_saves_identical/<path>`: open, Write mode, Mod+S. No `record_save` call
    (unchanged), or its `text` equals the source. `// AC: CE-34.1`
  - `edit_matches_the_oracle/<path>/<edit>/<driver>`: for drivers `typing` (`keyboard.type`,
    `keyboard.press` with the keymap's selection keys) and `paste` (a `paste` event with a
    `DataTransfer` dispatched on the content, as P10's `drivers.ts` did). The saved `text` equals
    `oracle(source, edit)` byte for byte. No test-only hook goes into the app. `// AC: CE-34.1`
  - `typed_quotes_stay_ascii`: typing `"` and `--` saves `"` and `--`.
- [ ] **Step 2:** Run them. Every failure is a real defect: fix it in the owning task's code and
  name the fix in the ledger. Never change the oracle to match.
- [ ] **Step 3:** Commit `test(ui): byte oracle on the P10 corpus (P12)`.

### Task 18: Status, evidence and the AC trace

**Files:**
- Modify: `docs/status.md` (P12 row `in-progress` in the plan commit, `pr-open` at the PR, plus
  the "Needs Jann" items: the manual webview checks of spec §5.12, the macOS defaults if Task 8
  could not set them, the `cm-theos-devword` design addition, and the New-record phase entry
  from the spec PR, which stays), and nothing else under `docs/` (protected)
- Create: PR evidence screenshots (attached to the PR, not committed): Write and Source mode of the
  floor next to `docs/ui/screens/01-main.png`, the popover, a flagged word, the merge bar and
  the compare view

- [ ] **Step 1:** `cargo xtask ac-trace --phase P12`: every AC of CE-34 and CE-35 lists at least
  one passing test, Rust and UI.
- [ ] **Step 2:** Take the screenshots with Playwright against the recorded IPC
  (`e2e/evidence.spec.ts`, skipped unless `THEOS_EVIDENCE=1`, with the reason in the skip).
- [ ] **Step 3:** Update status.md.
- [ ] **Step 4:** Commit `docs(docs): P12 pr-open (P12)`.

---

## Self-review notes

- **Spec coverage:**

  | Spec section | Task |
  |---|---|
  | §5.2 | 9, 10 |
  | §5.3 | 11, 12 |
  | §5.4 | 2, 13 |
  | §5.5 | 3, 10, 12 |
  | §5.6 | 3, 14 |
  | §5.7 | 4, 15 |
  | §5.8 | 6, 7, 16 |
  | §5.9 | 5, 16 |
  | §5.10 | 2–5 |
  | §5.11 | 7 |
  | §5.12 | 8 |
  | §5.13 | 9, 15, 16 |
  | §5.14 | 17 and each task |
  | rulings 1–18 | the tasks that own them |

- **Draft regions over Lezer:** callouts, voice heads and beats come from Rust's draft (Task 3)
  rather than P10's Lezer scan. This follows spec §3's anti-goal and ruling 2 (Rust owns the
  grammar). Lezer stays for display marks only. The cost is that a new callout gets its look
  about 300 ms after typing. Record this as a plan ruling in the ledger.
