# P07 · Agent sessions, review, MCP propose — implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (CLAUDE.md) to implement this plan task by task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Claude proposes changes over MCP into its own agent session (worktree, branch, id
blocks), each proposal judged by P06's pipeline and committed on `agent/<session>`; the human
lists, shows, approves (applied three-way onto their branch with `Approved-by:`) and rejects
proposals with `theos review`, and pauses or closes sessions with `theos session`.

**Architecture:** three layers, as in P46/P47.
- `theos-vcs` (git spelling, no records, no lock): `worktree`, `apply` (one commit into a
  temporary index), `commit_tree` (write-tree, trailers, commit-tree, update-ref, checkout of
  paths), `range` (log of a commit range with files and trailers).
- `theos-content`: a beat renderer next to the beat parser.
- `theos-studio` (records, the repo lock, checks): `create` refactored into a drafting command,
  `session::{registry, alive, ids, lifecycle}`, `propose::{route, steps, locks, script}`,
  `review::{entries, significance, approve, reject, show}`, views for review and session.
- Binaries: `theos review …`, `theos session …`; `theos-mcp` tools `session_open`,
  `codex_propose`, `script_propose`, `review_list`, and `from` on `codex_read`.

**Tech stack:** Rust 2024 (toolchain from `rust-toolchain.toml`), git ≥ 2.38 on the PATH (tests
use the real git). No new crate: `thiserror`, `tracing`, `serde`, `serde_json`, `tempfile`,
`schemars`, `rmcp`, `clap`, std (`File::try_lock`).

**Spec:** `docs/specs/phases/P07-agent-sessions-review-mcp-propose.md` (approved in #84). Read it
with this plan; section numbers (§5.x) are the spec's. Interfaces it builds on: P05 spec §5.4,
§5.9, §5.11; P06 spec §5.3–5.10; P46 spec §5.3–5.8; P47 spec §5.2–5.5; P48 spec §5.2, §5.5,
§5.11; `crates/theos-vcs/README.md`.

**Order:** Tasks 1–4 in any order (leaves). Task 5 before 7. Task 6 before 7 and 8. Task 8 before
10. Task 9 before 10. Task 10 before 11, 12. Task 12 before 13. Tasks 14–16 after 13. Task 17 last.

## Global Constraints

The umbrella's global constraints G1–G16, verbatim (`docs/specs/00-umbrella.md` §2):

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

The phase's acceptance criteria, verbatim (umbrella §3 P07):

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

Also binding (CLAUDE.md): engineering directives 1–4 (small modules with one job; existing tools
before custom code; change the approach when fixes leak; the gate catches shortcuts), no
`unwrap`/`expect` outside tests, public items documented, LF in files we write, no `#[allow]`,
tests tagged `// AC: <id>` directly above `#[test]`, never `--no-verify` (theos never passes it to
git). Git in tests: the real `git`, `GIT_CONFIG_GLOBAL` on an empty file, `GIT_CONFIG_NOSYSTEM=1`,
identity through `GIT_AUTHOR_*`/`GIT_COMMITTER_*` (as `tests/studio/commit.rs::git_of`); no test
uses the network. Every git write passes P47's write options (`write_args`). Fixtures are
synthetic and marked so; no new lore beyond the data model's examples.

Checks per task: the task's tests plus `cargo clippy -p <crate> --all-targets -- -D warnings`.
The full `cargo xtask gate` runs in CI on the PR (Jann, 29 Nov 2026), not per task.

Commits: Conventional Commits with `Refs: <AC ids>` when the task proves an AC (at most 100
characters per line; use a second `Refs:` line for more ids), `Phase: P07` and
`Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Subagents never push.

## Review Focus

1. A project folder whose path has spaces and non-ASCII letters (a Windows user folder such as
   one with an umlaut and a space), and files with such names, survive worktree creation, apply,
   checkout and the review list — Task 2 tests `notes/a b é.txt` through apply; Task 13 runs a
   whole approval in a sandbox project at `proj é x/`.
2. A CRLF record under `core.autocrlf=true` approved onto the human's branch lands with git's
   checkout bytes, and the human's other files keep theirs — Task 13 test.
3. The human's `HEAD` moves between the status check and `update-ref` (another commit in a
   terminal) — Task 13 test: `update-ref` refuses, nothing is written, the entry stays pending.
4. A crash between `git worktree add` and the registry write leaves a worktree with no registry
   file — Task 8 test: the next cleanup removes worktrees under `.theos/cache/worktrees/` that no
   registry file names and that no live lock holds.
5. A registry file that is half-written, missing a key (older format) or not JSON — Task 6 test:
   a missing optional key reads as its default; unreadable JSON is `SessionError::Registry` naming
   the file, and other sessions still list.

---

### Task 1: `theos_vcs::worktree`

**Files:**
- Create: `crates/theos-vcs/src/worktree.rs`, `crates/theos-vcs/tests/vcs/worktree.rs` (or the
  crate's existing test layout)
- Modify: `crates/theos-vcs/src/lib.rs` (`pub mod worktree;`), `crates/theos-vcs/README.md`

**Interfaces:**
- Produces:
  ```rust
  pub struct Worktree { pub path: PathBuf, pub head: Option<CommitId>, pub branch: Option<String> }
  pub fn add(git: &Git, top: &Path, path: &Path, branch: &str, start: &str) -> Result<(), GitError>;
  pub fn remove(git: &Git, top: &Path, path: &Path) -> Result<(), GitError>;   // remove --force, then prune
  pub fn list(git: &Git, top: &Path) -> Result<Vec<Worktree>, GitError>;       // --porcelain -z
  pub fn delete_branch(git: &Git, top: &Path, branch: &str) -> Result<(), GitError>; // branch -D
  ```

- [ ] **Step 1: Write failing tests:** `add_creates_branch_and_folder` (after `add(top, top/.theos/cache/worktrees/s-0001, "agent/s-0001", "HEAD")` the folder holds the tracked files, `git rev-parse agent/s-0001` equals `HEAD`, the human's `git status --porcelain` is empty); `list_names_both` (two entries, the second with `branch == Some("agent/s-0001")`); `remove_drops_folder_and_entry_keeps_branch` (folder gone, `list` has one entry, the branch still resolves); `remove_with_untracked_files` (an untracked file in the worktree does not stop removal).
- [ ] **Step 2: Run** `cargo nextest run -p theos-vcs worktree` — FAIL (no module).
- [ ] **Step 3: Implement** with `git worktree add -b <branch> <path> <start>`, `git worktree remove --force <path>` + `git worktree prune`, `git worktree list --porcelain -z`, `git branch -D -- <branch>`, all through `Git::output`/`run` with the write options; paths passed as `OsStr` (no lossy conversion).
- [ ] **Step 4: Run** the tests — PASS; clippy clean.
- [ ] **Step 5: Commit** `feat(vcs): worktrees (P07)`.

### Task 2: `theos_vcs::apply` and `theos_vcs::commit_tree`

**Files:**
- Create: `crates/theos-vcs/src/apply.rs`, `crates/theos-vcs/src/commit_tree.rs`, tests beside
  the crate's other behaviour tests
- Modify: `crates/theos-vcs/src/lib.rs`, `crates/theos-vcs/README.md`

**Interfaces:**
- Consumes: P47's `commit::Trailer` and its comment-character choice (make the chooser
  `pub(crate)` if it is private).
- Produces:
  ```rust
  // apply.rs — every command runs with GIT_INDEX_FILE=<index_file>; the real index is never read or written
  pub enum Applied { Clean, Conflict(Vec<Vec<u8>>), Empty }
  pub fn apply_commit(git: &Git, top: &Path, index_file: &Path, onto: &CommitId, commit: &str)
      -> Result<Applied, GitError>;
  // commit_tree.rs
  pub struct Ident { pub name: String, pub email: String }
  pub fn committer(git: &Git, top: &Path) -> Result<Ident, GitError>;            // git var GIT_COMMITTER_IDENT
  pub fn write_tree(git: &Git, top: &Path, index_file: &Path) -> Result<String, GitError>;
  pub fn with_trailers(git: &Git, top: &Path, message: &str, trailers: &[Trailer]) -> Result<String, GitError>;
  pub fn commit_tree(git: &Git, top: &Path, tree: &str, parent: &CommitId, message: &str) -> Result<CommitId, GitError>;
  pub fn update_ref(git: &Git, top: &Path, name: &str, new: &CommitId, old: &CommitId, reason: &str) -> Result<(), GitError>;
  pub fn checkout_paths(git: &Git, top: &Path, commit: &CommitId, paths: &[&[u8]]) -> Result<(), GitError>;
  pub fn remove_paths(git: &Git, top: &Path, paths: &[&[u8]]) -> Result<(), GitError>; // rm --cached -q, then delete the files
  ```

- [ ] **Step 1: Write failing tests** reproducing the spec's probe (§4.2): `applies_one_proposal_alone` (proposal 2 of `agent/s1` onto a `main` that moved: `Clean`, `write_tree` = tree with `g.md` changed and `main`'s `f.md`; real index hash and `git status` unchanged); `conflict_lists_paths` (proposal 1: `Conflict(vec![b"f.md"])`, real index unchanged); `already_applied_is_empty` (applying a commit whose change `main` already holds: `Empty`); `path_with_space_and_accent` (`notes/a b é.txt` added by the commit applies `Clean`) — Review Focus 1; `trailers_go_last_with_hash_lines` (`with_trailers("Subject\n\n# T-012 heading\n", [Approved-by])` ends with the trailer and keeps the `#` line); `update_ref_refuses_moved_head` (old ≠ current: `Err(GitError::Failed{..})`, ref unchanged) — Review Focus 3; `checkout_paths_touches_only_given` (an unstaged edit to another file and a staged edit to a third stay byte for byte); `committer_reads_env` (with `GIT_COMMITTER_NAME/EMAIL` set, `Ident` matches).
- [ ] **Step 2: Run** — FAIL.
- [ ] **Step 3: Implement.** `apply_commit`: `read-tree <onto>`; `diff --binary --full-index <commit>~1 <commit>` piped as stdin to `apply --3way --cached` (exit 1 → read `ls-files -u -z` for the conflicted paths, deduplicated); then `write-tree` and compare with `<onto>^{tree}` for `Empty`. `with_trailers`: `git -c core.commentChar=<c> interpret-trailers --trailer "<k>: <v>"…` with the message on stdin (same key/value checks as `commit`). `commit_tree`: `commit-tree <tree> -p <parent> -F -` (signing follows `commit.gpgSign`). `update_ref`: `update-ref -m <reason> <name> <new> <old>`. `checkout_paths`: `checkout <commit> --pathspec-from-file=- --pathspec-file-nul`.
- [ ] **Step 4: Run** — PASS; clippy clean.
- [ ] **Step 5: Commit** `feat(vcs): apply one commit, commit a tree (P07)`.

### Task 3: `theos_vcs::range`

**Files:**
- Create: `crates/theos-vcs/src/range.rs`; reuse/extend `crates/theos-vcs/src/history/parse.rs`
  (shared format and trailer parsing; no second parser of the same format)
- Modify: `crates/theos-vcs/src/lib.rs`, README

**Interfaces:**
- Produces:
  ```rust
  pub struct RangeFile { pub change: status::Change, pub path: Vec<u8>, pub from: Option<Vec<u8>> }
  pub struct RangeCommit { pub id: String, pub subject: String, pub message: String,
                           pub trailers: Vec<history::Trailer>, pub files: Vec<RangeFile> }
  /// Non-merge commits of `<base>..<tip>` on the first-parent line, newest first.
  pub fn log(git: &Git, top: &Path, base: &str, tip: &str) -> Result<Vec<RangeCommit>, GitError>;
  ```

- [ ] **Step 1: Write failing tests:** `lists_non_merge_first_parent_newest_first` (a branch with two commits, a merge of `main` and a third commit: three entries, newest first, the merge absent); `files_and_renames` (a commit that renames `a.md` → `b.md` and adds `c d.md`: `Renamed` with `from`, `Added`); `trailers_and_message` (`Proposal: s-0001.2` read; `message` is the whole message); `empty_range` (base == tip: empty).
- [ ] **Step 2: Run** — FAIL.
- [ ] **Step 3: Implement** with `git log --first-parent --no-merges -z --name-status --find-renames` and P46's `FORMAT` extended by the raw body (`%B`), parsed by the shared parser, which now collects every file of a commit.
- [ ] **Step 4: Run** the new tests and P46's history tests — PASS.
- [ ] **Step 5: Commit** `feat(vcs): log of a commit range (P07)`.

### Task 4: Beat renderer in `theos-content`

**Files:**
- Create: `crates/theos-content/src/body/beat/render.rs` (or `beat_render.rs` beside `beat.rs`)
- Modify: `crates/theos-content/src/body/mod.rs` exports

**Interfaces:**
- Produces:
  ```rust
  pub struct BeatDraft { pub name: String, pub at: Option<String>, pub with: Vec<String>,
                         pub says: Vec<String>, pub reveals: Vec<String>, pub when: Option<String>,
                         pub text: String }
  pub enum RenderError { LineBreak { field: &'static str, beat: usize }, BadId { id: String, beat: usize } }
  pub fn render_beats(beats: &[BeatDraft]) -> Result<String, RenderError>;
  ```

- [ ] **Step 1: Write failing tests:** `renders_data_model_example` (two drafts from data model §14's `S-004` give exactly its beat text from `## Beat 1 — Arrival` to the end, attributes in the order `at, with, says, reveals, when`, an attribute line only when set); `round_trips_through_parser` (for the rendered text, `Body::parse(...).beats()` gives numbers 1..n, the names, and each attribute's ids); `refuses_line_break_in_name`; `refuses_id_that_is_not_an_id` (`"[[x]]"` or `"a b"`).
- [ ] **Step 2: Run** — FAIL.
- [ ] **Step 3: Implement** by formatting lines as data model §9.4 writes them (links as `[[id]]`, several separated as the parser reads them — follow `AttributeValue`'s spelling); ids checked against the slug/number patterns of data model §3 that P02 already exposes.
- [ ] **Step 4: Run** — PASS.
- [ ] **Step 5: Commit** `feat(content): render script beats (P07)`.

### Task 5: The drafting command (P05's `create.rs` refactored)

**Files:**
- Modify: `crates/theos-studio/src/create.rs` (split into `create/mod.rs`, `create/draft.rs`,
  `create/next_id.rs` if it grows), `crates/theos-studio/src/command/error.rs`
- Test: existing `tests/studio/new.rs` and `crates/theos/tests/cli/new.rs` stay green unchanged

**Interfaces:**
- Produces:
  ```rust
  pub struct RecordRequest { pub kind: String, pub id: Option<String>, pub title: Option<String>,
                             pub fields: Vec<(String, RawValue)>, pub body: Option<String> }
  pub enum IdSource { Given, NextFree }      // NextFree: next number, skipping reserved blocks (Task 7 fills the skip)
  pub struct NewRecord { pub request: RecordRequest, pub ids: IdSource }   // impl Command
  pub fn draft(root: &Path, registry: &KindRegistry, index: &Index, request: &RecordRequest, id: &str)
      -> Result<Drafted, CreateError>;
  pub struct Drafted { pub path: String, pub id: String, pub text: String }
  pub fn raw_value(json: &serde_json::Value) -> Result<RawValue, String>;  // string/number/bool → Text, array of scalars → List, object → Map
  // CommandError gains: Create(CreateError)
  ```
- `create()` (theos new) builds a `RecordRequest` from `NewRequest` (`--set` values through the
  existing `read_value`) and runs `NewRecord` with `IdSource::NextFree` or `Given`; its results and
  messages are unchanged. The id is chosen inside `NewRecord::plan`, so under the repo lock on the
  human route (spec §5.4). `body` replaces the template's body when given.

- [ ] **Step 1: Write failing tests:** `draft_with_json_fields_and_body` (a truth with `fields` `{title: "…", status: "draft", target: "T3"}` and a body gives a record whose text parses, fields in the kind's order, the body after the front matter); `raw_value_shapes` (string, number, bool, list of strings, map; nested lists in lists refused with a message); `next_id_is_chosen_in_plan` (a `NewRecord { ids: NextFree }` planned twice on one index gives the same id; after the first is applied the second is the next number).
- [ ] **Step 2: Run** — FAIL.
- [ ] **Step 3: Implement** by moving `choose_id`, `fill`, `base`, `place` into `draft`/`NewRecord`; `NewRecord::plan` = choose id, `draft`, then the `Create` plan for that path and text.
- [ ] **Step 4: Run** the new tests, `tests/studio/new.rs` and `crates/theos/tests/cli/new.rs` — PASS.
- [ ] **Step 5: Commit** `refactor(studio): one record drafter for theos new and proposals (P07)`.

### Task 6: Session registry and liveness

**Files:**
- Create: `crates/theos-studio/src/session/mod.rs`, `session/registry.rs`, `session/alive.rs`,
  `session/error.rs`
- Modify: `crates/theos-studio/src/lib.rs` (`pub mod session;`)

**Interfaces:**
- Produces:
  ```rust
  #[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)] #[serde(default)]
  pub struct SessionFile { pub id: String, pub branch: String, pub worktree: String, pub client: String,
      pub brief: String, pub scope: Vec<String>, pub base: String, pub opened_at: String,
      pub closed_at: Option<String>, pub paused: bool, pub closing: bool,
      pub ids: BTreeMap<String, Vec<[u64; 2]>>, pub proposals: u32, pub next_numbers: BTreeMap<String, u64>,
      pub rejected: BTreeMap<String, Rejection>, pub log: Vec<LogLine> }
  pub struct Rejection { pub note: String, pub by: String, pub at: String, pub reverted: bool }
  pub struct LogLine { pub tool: String, pub at: String, pub result: String }
  pub struct Registry { /* root */ }
  impl Registry {
      pub fn at(project_root: &Path) -> Registry;
      pub fn read(&self, id: &str) -> Result<SessionFile, SessionError>;   // one retry on a parse error
      pub fn write(&self, file: &SessionFile) -> Result<(), SessionError>; // temp file + persist; writes .gitignore "*" first
      pub fn remove(&self, id: &str) -> Result<(), SessionError>;
      pub fn all(&self) -> Result<Vec<Result<SessionFile, SessionError>>, SessionError>;
      pub fn high_water(&self) -> Result<BTreeMap<String, u64>, SessionError>;        // ids.json
      pub fn raise_high_water(&self, prefix: &str, to: u64) -> Result<(), SessionError>; // never lowers
  }
  pub struct Alive(File);                                    // holds .theos/sessions/<id>.lock
  pub fn hold(project_root: &Path, id: &str) -> Result<Alive, SessionError>;
  pub fn is_alive(project_root: &Path, id: &str) -> Result<bool, SessionError>; // try_lock fails → alive
  #[non_exhaustive] pub enum SessionError { Registry { path: PathBuf, message: String }, Io { path: PathBuf, source: std::io::Error },
      NoBranch, NotFound { id: String }, Live { id: String }, Pending { id: String, entries: Vec<String> },
      Git(GitError), Lock(LockError) }
  ```
  Time strings are RFC 3339 UTC written from `SystemTime` (no new crate: a small formatter, or
  seconds since the epoch if the builder prefers — keep one helper).

- [ ] **Step 1: Write failing tests:** `round_trip` (write, read equal); `gitignore_is_written_and_ignores_itself` (after the first write, `git status --porcelain --ignored` of a repo lists `.theos/sessions/` as ignored and nothing untracked); `older_file_reads_defaults` (a file without `rejected`, `log`, `closing` reads with defaults) — Review Focus 5; `unreadable_file_names_its_path` (`Registry { path }`, and `all()` returns the other sessions next to that error) — Review Focus 5; `high_water_never_lowers`; `alive_while_held_dead_after_drop` (`is_alive` true while `Alive` lives in a helper process, false after it exits or is killed — use the studio's `spawn_helper` pattern).
- [ ] **Step 2: Run** — FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** — PASS.
- [ ] **Step 5: Commit** `feat(studio): session registry and liveness (P07)`.

### Task 7: Id blocks (CE-23.2, library part)

**Files:**
- Create: `crates/theos-studio/src/session/ids.rs`
- Modify: `crates/theos-studio/src/create.rs` (`IdSource::NextFree` skips reserved blocks)

**Interfaces:**
- Consumes: Task 6 `Registry`, Task 5 `NewRecord`, Task 3 not needed (`git ls-tree`).
- Produces:
  ```rust
  pub const BLOCK: u64 = 100;
  pub fn numbered_prefixes(registry: &KindRegistry) -> Vec<String>;            // from KindSpec::id.number_prefix()
  pub fn reserve(project_root: &Path, git: &Git, workspace: &Workspace, prefix: &str, held: &LockGuard)
      -> Result<[u64; 2], SessionError>;                                      // caller holds the repo lock
  pub fn next_in_block(file: &mut SessionFile, prefix: &str) -> Option<String>; // formatted with next_id's width rule
  pub fn reserved(project_root: &Path) -> Result<Vec<(String, [u64; 2])>, SessionError>; // for NextFree
  ```
  The block starts one above the highest of: the workspace index's ids, every registry block, the
  ids of every `agent/*` branch (`git for-each-ref --format=%(refname) refs/heads/agent/`, then
  `git ls-tree -r --name-only <branch>`, ids from file stems), the high-water mark; `reserve` raises
  the high-water mark to the block's end.

- [ ] **Step 1: Write failing tests:** `blocks_are_disjoint_and_above_everything` (index holds `T-012`; a registry block `T 100..199`; a branch `agent/s-0009` holding `T-250`; high-water `T: 260` → block `[261, 360]`); `next_in_block_never_repeats` (after a number was used and its proposal rejected, the next call gives the following number); `new_skips_reserved` (with a block `T 13..112` in a registry file, `theos new truth` through `create()` gives `T-113`); `removed_session_frees_nothing` (after the registry file and branch are deleted, a new block starts above the old one).
- [ ] **Step 2: Run** — FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** — PASS.
- [ ] **Step 5: Commit** `feat(studio): reserved id blocks (P07)` with `Refs: CE-23.2`.

### Task 8: Session lifecycle (CE-23.4, CE-23.3 library part)

**Files:**
- Create: `crates/theos-studio/src/session/lifecycle.rs`

**Interfaces:**
- Consumes: Tasks 1, 6, 7.
- Produces:
  ```rust
  pub struct Session { pub file: SessionFile, project_root: PathBuf, alive: Alive, workspace: Option<Workspace> }
  impl Session {
      pub fn open(project_root: &Path, git: &Git, client: &str, brief: &str, scope: &[String]) -> Result<Session, SessionError>;
      pub fn id(&self) -> &str;
      pub fn workspace(&mut self) -> Result<&mut Workspace, SessionError>;   // opens on the worktree when needed
      pub fn refresh(&mut self) -> Result<(), SessionError>;               // re-read the registry file
      pub fn close(self, git: &Git) -> Result<(), SessionError>;           // drops the workspace first (Windows)
  }
  pub fn cleanup_dead(project_root: &Path, git: &Git) -> Result<Vec<String>, SessionError>;
  pub fn pause(project_root: &Path, id: &str, paused: bool) -> Result<(), SessionError>;
  pub fn close_from_outside(project_root: &Path, git: &Git, id: &str) -> Result<Closed, SessionError>; // Closed::{Now, WhenIdle}
  pub fn remove(project_root: &Path, git: &Git, id: &str, all_reviewed: bool) -> Result<(), SessionError>;
  ```
  Ids `s-` + at least four digits, next after the highest of registry files and `agent/s-*`
  branches, chosen under the repo lock (`lock::acquire(project_root, "open session", COMMAND_WAIT)`).
  `open` follows spec §5.2 steps 1–6; `base` is `repo::head`. A failed step after `worktree::add`
  removes the worktree and branch again.

- [ ] **Step 1: Write failing tests:** `open_creates_worktree_branch_registry` (folder, `agent/s-0001` at `HEAD`, registry file with `base`, blocks for `T`, `B`, `C`, `S`, `Q` present); `open_refuses_detached_head` (`NoBranch`); `close_removes_worktree_keeps_branch` — `// AC: CE-23.4` (folder and `worktree list` entry gone, branch still at its tip, registry `closed_at` set); `dead_session_is_closed_by_next_open` — `// AC: CE-23.4` (helper process opens a session and is killed; `cleanup_dead` closes it: worktree gone, branch kept); `orphan_worktree_is_removed` (a folder under `.theos/cache/worktrees/` with no registry file, created by `worktree::add` directly, is removed by `cleanup_dead`) — Review Focus 4; `pause_sets_flag_and_refresh_sees_it`; `close_from_outside_live_is_when_idle` (live helper: `WhenIdle` and `closing: true`); `remove_refuses_pending`.
- [ ] **Step 2: Run** — FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** — PASS.
- [ ] **Step 5: Commit** `feat(studio): agent session lifecycle (P07)` with `Refs: CE-23.4`.

### Task 9: Locks for agents and significance (CE-26.2 rule, CE-24.2 rule)

**Files:**
- Create: `crates/theos-studio/src/propose/mod.rs`, `propose/locks.rs`,
  `crates/theos-studio/src/review/mod.rs`, `review/significance.rs`
- Fixture: `crates/theos-studio/tests/fixtures/review/` (synthetic, README line "synthetic
  fixture"): `theos.toml`; `lore/truths/T-001.md` draft, `T-002.md` canon, `T-003.md` target
  `never`; `lore/clues/C-001.md` and `C-002.md` revealing `T-001` and `T-002` (a clue that
  reveals the `never` truth would be a standing error); `story/scripts/S-001.md`
  with two beats; `world/locations/` with one location; `canon/formalism/E7.md` (mirror,
  `generated: true`, as P04's fixture); all from the data model's examples.

**Interfaces:**
- Produces:
  ```rust
  pub struct Touch { pub path: String, pub before: Option<String>, pub after: Option<String> } // texts
  pub struct LockedRecord { pub id: String, pub path: String, pub reasons: Vec<LockReason> }
  pub fn locked_touches(marks: &Marks, touches: &[Touch]) -> Vec<LockedRecord>; // before-state locks; mirror creates; style state flips
  #[derive(Serialize, JsonSchema, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)] #[serde(rename_all = "snake_case")]
  pub enum Significance { Low, Medium, High }
  pub fn significance(registry: &KindRegistry, touches: &[Touch], renamed: bool) -> Significance;
  ```
  `LockReason` gains a `"lock"` reason or `locked_touches` reports a style flip with reason
  `Style` — builder's choice; the message must say "locking or unlocking a style is never done
  over MCP".

- [ ] **Step 1: Write failing tests** (unit, on in-memory texts): `canon_never_formalism_locked`; `style_flip_locked` (registry with a style kind added as `marks.rs`'s test does); `draft_to_canon_allowed_but_high`; significance table rows of spec §5.10, one test each, tagged `// AC: CE-24.2` on `canon_truth_before_is_high` and `never_truth_after_is_high`.
- [ ] **Step 2: Run** — FAIL.
- [ ] **Step 3: Implement** over P02's front matter (`status`, `target`, `state`, `kind`, path prefix `canon/formalism/`); reveal fields = the fields P04's ledger reads (`reveals` on clues, `target` on truths, belief fields P04 names) — take them from P04's code, not a new list.
- [ ] **Step 4: Run** — PASS.
- [ ] **Step 5: Commit** `feat(studio): agent locks and significance (P07)` with `Refs: CE-24.2`.

### Task 10: The agent route and proposals (CE-26.3, CE-26.2, CE-23.3)

**Files:**
- Create: `propose/route.rs`, `propose/steps.rs`, `propose/edit_text.rs`, `propose/run.rs`,
  `propose/error.rs`; behaviour tests `crates/theos-studio/tests/studio/propose.rs`

**Interfaces:**
- Consumes: P06 `Route`, `Applied`, `Workspace::run_with`, commands; P47 `stage_records` (or
  `theos_vcs::stage::stage` with the plan's paths), `theos_vcs::commit`; Tasks 5–9.
- Produces:
  ```rust
  #[derive(Deserialize, JsonSchema)] #[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
  pub enum Step { Create { kind: String, id: Option<String>, fields: serde_json::Map<String, Value>, body: Option<String> },
                  Edit { id: String, edits: Vec<TextChange> }, Set { id: String, fields: serde_json::Map<String, Value> },
                  Write { id: String, text: String }, Delete { id: String }, Rename { id: String, to: String } }
  pub struct TextChange { pub old: String, pub new: String }
  pub struct ProposalRequest { pub summary: String, pub steps: Vec<Step> }
  pub struct Proposed { pub entry: String, pub commit: String, pub findings: Vec<Finding>, pub significance: Significance }
  pub struct AgentRoute { pub applied: Vec<Applied> }              // holds_lock = false, finish collects, returns Ok(None)
  pub fn propose(session: &mut Session, git: &Git, request: &ProposalRequest) -> Result<Proposed, ProposeError>;
  #[non_exhaustive] pub enum ProposeError { Paused, Closed, Summary, OutOfScope { path: String },
      Locked(Vec<LockedRecord>), Rejected { step: usize, blocking: Vec<Finding>, findings: Vec<Finding> },
      EditNotFound { id: String, old: String }, EditAmbiguous { id: String, old: String },
      IdNotReserved { id: String }, UnknownRecord { id: String },
      Behind { records: Vec<String> }, DependsOnRejected { entry: String, records: Vec<String> },
      Blocked(StagedCheck), Command { step: usize, source: CommandError }, Session(SessionError), Git(GitError) }
  ```
  `propose` follows spec §5.5 steps 1–8 and §5.6: registry refresh (`Paused`/`Closed`); under the
  repo lock revert rejected entries (`git revert --no-commit <commit>` in the worktree, then
  `theos_vcs::commit` with the message `Revert "<summary>"` and the trailer `Reverts: <entry>`)
  and merge the human `HEAD` (P47's `merge`, concluded with `conclude`); scope;
  locks on the named records (`Marks::load` on the session workspace index); steps with
  `run_with(&mut AgentRoute)`; locks again on every `Applied` change; on any stop `git reset --hard
  -q` + `git clean -fdq` in the worktree and `Index::sync`; commit with trailers `Session`,
  `Proposal`, `Significance`; registry `proposals += 1`, `next_numbers`, `log`.
  `Edit` steps: each `old` must occur exactly once in the record's LF text → P06 `Edit` spans.
  `Create` for a numbered kind without `id` takes `next_in_block`; with `id`, it must lie in the
  session's block.

- [ ] **Step 1: Write failing tests:** `three_steps_one_commit` (create truth from block, edit a draft location by old/new, set a field: one commit on `agent/<id>` with the three trailers; human tree untouched); `blocking_step_commits_nothing` — `// AC: CE-26.3` (step 2 adds a clue revealing `T-003` (`never`): `Rejected { step: 1, blocking }` holding `lore/never-confirm`; branch tip unchanged; `git status` of the worktree empty; a following valid proposal commits); `locked_records_refused` — `// AC: CE-26.2` (edit `T-002` canon, set a field of `T-003`, delete `canon/formalism/E7.md`, rename a draft that `T-002` links to: each `Locked` naming id and reason; nothing committed); `locked_style_refused` — `// AC: CE-26.2` (library workspace with a style kind: edit a locked style, lock a draft style); `paused_session_fails` — `// AC: CE-23.3` (`pause(..., true)`: `Paused`, message contains "paused", nothing committed; after `pause(..., false)` it commits); `edit_not_found_and_ambiguous`; `out_of_scope`; `id_not_reserved`; `behind_then_cleared_by_approval_or_rejection` (human commits a change to the same line as a pending proposal: `Behind`; after the entry is rejected the next call reverts it and succeeds); `depends_on_rejected`; `blocked_by_standing_error_on_branch` (commit a broken record with `--no-verify` in the human repo — test setup only — then a proposal: `Blocked`, worktree clean).
- [ ] **Step 2: Run** — FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** — PASS; clippy clean.
- [ ] **Step 5: Commit** `feat(studio): proposals on the agent route (P07)` with `Refs: CE-26.2, CE-26.3, CE-23.3`.

### Task 11: `script_propose` in the studio

**Files:**
- Create: `crates/theos-studio/src/propose/script.rs`

**Interfaces:**
- Consumes: Task 4 `render_beats`, Task 10 `propose`.
- Produces:
  ```rust
  #[derive(Deserialize, JsonSchema)] #[serde(deny_unknown_fields)]
  pub struct ScriptRequest { pub summary: String, pub id: Option<String>, pub title: String,
      pub r#where: Vec<String>, pub fields: serde_json::Map<String, Value>, pub intro: Option<String>,
      pub beats: Vec<BeatInput> }
  #[derive(Deserialize, JsonSchema)] #[serde(deny_unknown_fields)]
  pub struct BeatInput { pub name: String, pub at: Option<String>, #[serde(default)] pub with: Vec<String>,
      #[serde(default)] pub says: Vec<String>, #[serde(default)] pub reveals: Vec<String>,
      pub when: Option<String>, #[serde(default)] pub text: String }
  pub fn script_steps(session: &mut Session, request: &ScriptRequest) -> Result<ProposalRequest, ProposeError>;
  ```
  A new script (`id` absent or not in the index) is a `Create` step with body `intro + beats`; an
  existing one a `Write` of the whole record with its front matter updated (`title`, `where`,
  `fields`) through the drafter and the body replaced.

- [ ] **Step 1: Write failing tests:** `new_script_two_beats` (entry committed; the file parses; `beats()` numbered 1 and 2; `at` inside `where`); `existing_script_replaced` (beats replaced, other front-matter fields kept).
- [ ] **Step 2–4:** run (FAIL), implement, run (PASS).
- [ ] **Step 5: Commit** `feat(studio): script proposals (P07)`.

### Task 12: Review entries, list, reject (CE-24.4)

**Files:**
- Create: `review/entries.rs`, `review/reject.rs`; `crates/theos-studio/src/views/review.rs`,
  `views/session.rs`

**Interfaces:**
- Consumes: Task 3 `range::log`, Tasks 6, 9.
- Produces:
  ```rust
  #[non_exhaustive] pub enum ReviewPayload { Content(ContentEntry) }
  pub struct ContentEntry { pub id: String, pub session: String, pub commit: String, pub summary: String,
      pub significance: Significance, pub records: Vec<EntryRecord>, pub state: EntryState }
  pub struct EntryRecord { pub id: Option<String>, pub path: String, pub change: String }
  pub enum EntryState { Pending, Approved, Rejected { note: String, by: String, at: String } }
  pub fn list(workspace: &Workspace, git: &Git) -> Result<Vec<ReviewPayload>, ReviewError>; // newest first; cleanup_dead first
  pub fn find(workspace: &Workspace, git: &Git, entry: &str) -> Result<ContentEntry, ReviewError>;
  pub fn reject(workspace: &Workspace, git: &Git, entry: &str, note: &str) -> Result<(), ReviewError>;
  // views: ReviewListView { entries: [EntryView{ id, session, commit, summary, significance, state, note, records:[RecordRef + change] }] },
  //        SessionListView { sessions: [{ id, branch, client, brief, scope, opened_at, closed_at, alive, paused, closing, pending, rejected }] }
  #[non_exhaustive] pub enum ReviewError { UnknownEntry { entry: String }, NotPending { entry: String, state: String },
      Waiting { records: Vec<String> }, Conflict { records: Vec<String> }, AlreadyApplied,
      Errors(Box<ErrorsView>), NoBranch, Session(SessionError), Git(GitError), Lock(LockError), Studio(StudioError) }
  ```
  State per spec §5.8 (approved = a commit in `<base>..HEAD` with `Proposal: <entry>` and an
  `Approved-by` trailer). Significance recomputed against the human `HEAD` (before) and the entry
  commit (after). Records named with `changes::named`.

- [ ] **Step 1: Write failing tests:** `lists_entries_with_records_and_state` (two proposals → two pending entries, newest first, records by id); `reject_marks_and_keeps_branch` — `// AC: CE-24.4` (after `reject(…, "contradicts T-001")` the branch tip is unchanged, the entry is `Rejected` with the note, `by` = committer name); `reject_twice_is_not_pending`; `significance_follows_branch` — `// AC: CE-24.2` (a proposal edits draft `T-001`; the human then commits `status: canon` on `T-001`; `list` shows the entry `High`; second case with `target: never`).
- [ ] **Step 2–4:** run (FAIL), implement, run (PASS).
- [ ] **Step 5: Commit** `feat(studio): review entries and rejection (P07)` with `Refs: CE-24.4, CE-24.2`.

### Task 13: Approval and `show` (CE-24.1, CE-24.3)

**Files:**
- Create: `review/approve.rs`, `review/show.rs`; behaviour tests `tests/studio/review.rs`

**Interfaces:**
- Consumes: Task 2, Task 12, P05 `check_staged` (on `git.clone().with_env(&[("GIT_INDEX_FILE", tmp)])`),
  P05 `introduced`, P46 `status`, `diff` with `Side::Commit`.
- Produces:
  ```rust
  pub struct Approved { pub commit: CommitId, pub entry: String, pub check: StagedCheck }
  pub fn approve(workspace: &mut Workspace, git: &Git, entry: &str) -> Result<Approved, ReviewError>;
  pub struct Shown { pub entry: ContentEntry, pub files: Vec<(String, FileDiff)>, pub merged: MergedResult }
  pub enum MergedResult { Findings(StagedCheck), Waiting(Vec<String>), Conflict(Vec<String>), AlreadyApplied }
  pub fn show(workspace: &mut Workspace, git: &Git, entry: &str) -> Result<Shown, ReviewError>;
  ```
  `approve` = spec §5.9 steps 1–8, holding `lock::acquire(root, "approve <entry>", COMMAND_WAIT)`;
  temp index under `.theos/cache/approve-<entry>.index`, removed on every path out. `show` runs
  steps 3–5 without the lock and writes nothing but the temp index. `Errors` carries the whole
  check plus `introduced` against the findings of `HEAD`'s snapshot (computed the same way on a
  temp index of `HEAD`).

- [ ] **Step 1: Write failing tests:** `approve_applies_one_proposal` (two proposals; approve the second: human `HEAD` is a new commit whose parent is the old `HEAD`, with trailers `Session`, `Proposal`, `Approved-by: Synthetic <synthetic@example.invalid>`; working tree holds the new bytes; the first entry still pending); `approve_aborts_on_errors` — `// AC: CE-24.1` (proposal sets `T-001`'s target to `never`; the human then commits a clue revealing `T-001`; approve → `Errors`; human `HEAD`, index file and every working-tree file hashed before and after are equal; entry pending); `approve_waits_on_unstaged_edit` and `approve_waits_on_staged_edit` — `// AC: CE-24.3` (`Waiting { records: ["T-001"] }`, nothing written); `approve_ignores_edits_to_other_records` — `// AC: CE-24.3` (an unstaged edit to `C-001` and a staged one to `S-001` survive byte for byte, staged state kept); `conflict_names_records`; `already_applied`; `head_moved_during_approval` (a test hook — a `#[cfg(test)]` callback or a helper process that commits between status and update-ref — makes `update_ref` refuse: nothing written) — Review Focus 3; `crlf_autocrlf_checkout` (`core.autocrlf=true`, a CRLF-checked-out record approved: its working-tree bytes equal `git cat-file --filters` of the new blob) — Review Focus 2; `project_path_with_space_and_accent` (session open, proposal, approval in a sandbox project at `proj é x/`: the entry lists with its record id, and the approval lands) — Review Focus 1; `last_approval_of_closed_session_removes_branch` — `// AC: CE-23.4` (a closed session with one entry: after `approve`, `agent/<id>` and its registry file are gone; with a rejected second entry they stay); `show_has_diff_and_findings` (word diff of an edited sentence, a field's old/new value, the merged result's warning).
- [ ] **Step 2–4:** run (FAIL), implement, run (PASS).
- [ ] **Step 5: Commit** `feat(studio): approve one proposal, show it (P07)` with `Refs: CE-24.1, CE-24.3`.

### Task 14: Two parallel sessions (CE-23.1, CE-23.2)

**Files:**
- Modify: `crates/theos-studio/tests/studio/helper.rs` (new helper tasks), new test file
  `tests/studio/sessions.rs`

**Interfaces:**
- Consumes: Tasks 8, 10.
- Produces: helper tasks `OpenAndPropose { project, barrier, tag, creates: usize }` that open a
  session, wait for the barrier file, create `creates` truths and clues without ids and propose
  edits to `world/locations/<shared>.md` and to a record of their own, then write a done file
  with the ids they got.

- [ ] **Step 1: Write failing tests:** `two_sessions_never_touch_human_or_each_other` — `// AC: CE-23.1` (two helpers in parallel; before/after: hashes of every human working-tree file, the human index file's hash and `git status --porcelain` equal; each branch's commits carry only its own `Session:` trailer; neither worktree holds a file named with the other's tag); `ids_never_collide` — `// AC: CE-23.2` (the 40 ids are distinct, the two blocks disjoint; a third session after one closed reserves above both; `create()` (theos new) while both are open picks outside both blocks).
- [ ] **Step 2–4:** run (FAIL), implement the helper tasks, run (PASS).
- [ ] **Step 5: Commit** `test(studio): two parallel sessions (P07)` with `Refs: CE-23.1, CE-23.2`.

### Task 15: `theos review` and `theos session` (CE-25.2, CE-24.3 exit code)

**Files:**
- Create: `crates/theos/src/review.rs`, `crates/theos/src/session.rs`; tests
  `crates/theos/tests/cli/review.rs`, `cli/session.rs`
- Modify: `crates/theos/src/main.rs` (subcommands, `Exit::Waiting` → code 3),
  `crates/theos/src/output.rs` if a new printer is needed, `crates/theos/README.md`

**Interfaces:**
- Consumes: Tasks 8, 12, 13; P05's project resolution and output helpers.
- Produces: the command lines of spec §5.12; `--json` prints `ReviewListView`, a `ShowView`
  (`{ entry, files: [{ path, id, diff }], merged: { state, findings, errors, warnings, records } }`),
  `ApprovedView { commit, entry, warnings }`, `SessionListView`.
  Text `show`: per file a header `path (id)`, P46's field diff lines and word diff in P46's text
  form, then each finding in P05's line format; a wait or conflict as a note on stderr.

- [ ] **Step 1: Write failing tests** (built binary, `Sandbox`): `show_prints_word_diff_and_findings` — `// AC: CE-25.2` (stdout has the old and new sentence parts marked as P46's text form marks them, the field's old and new values, and the finding line `path:line:col: warning rule: message`; `--json` has the same keys); `approve_waits_exit_3` — `// AC: CE-24.3` (exit 3, stderr names `T-001`); `list_reject_approve_session_cmds` (`list` and `list --all` lines; `reject` without `--note` is a clap error exit 2; `session list` shows the session; `pause`/`resume` flip the flag; `close --remove` refuses with a pending entry).
- [ ] **Step 2–4:** run (FAIL), implement, run (PASS).
- [ ] **Step 5: Commit** `feat(cli): theos review and theos session (P07)` with `Refs: CE-25.2, CE-24.3`.

### Task 16: MCP propose tools (CE-26.1, CE-23.3, CE-23.4 over MCP)

**Files:**
- Create: `crates/theos-mcp/src/tools/{session_open, codex_propose, script_propose, review_list}.rs`;
  tests `crates/theos-mcp/tests/mcp/propose.rs`, `mcp/review_list.rs`
- Modify: `tools/mod.rs` (four `+` lines; `read_only_note!` becomes "This tool only reads; changes
  go through the propose tools, which land in review."), `tools/codex_read.rs` (`from`),
  `state.rs` (`session: Option<Session>`, `client` name from `initialize`), `server.rs`
  (instructions paragraph), `main.rs` (close the session after the service ends, before exit)

**Interfaces:**
- Consumes: Tasks 8, 10, 11, 12.
- Produces: tool results `Json<SessionView>`, `Json<ProposedView>` (entry, commit, significance,
  findings), `Json<ReviewListView>`; error results starting with `paused`, `closed`, `rejected`,
  `locked`, `out of scope`, `behind`, `invalid` (spec §5.13). Read tools keep `readOnlyHint: true`;
  propose tools have none.

- [ ] **Step 1: Write failing tests** (rmcp client against the built server, P48's `common.rs`): `tools_exist_and_proposals_list` — `// AC: CE-26.1` (`tools/list` holds the three names; a three-step `codex_propose` and a two-beat `script_propose` each return an entry; `theos review list --json` run on the project lists both; `review_list` returns both with marks on records); `paused_over_mcp` — `// AC: CE-23.3` (`theos session pause` between two calls; the second `codex_propose` error text starts with `paused`; `review_list` still answers); `closing_stdin_closes_session` — `// AC: CE-23.4` (after the client drops, the worktree folder is gone and `agent/<id>` resolves); `no_review_verbs_over_mcp` (no tool name contains `approve`, `reject`, `pause`, `resume`, `close`); `codex_read_from_session` (after a create, `from: "session"` reads it, default `project` does not find it); `locked_over_mcp` (error starts with `locked` and names `T-002` and `canon`).
- [ ] **Step 2–4:** run (FAIL), implement, run (PASS).
- [ ] **Step 5: Commit** `feat(mcp): propose tools and review list (P07)` with `Refs: CE-26.1, CE-23.3, CE-23.4`.

### Task 17: End to end, docs, phase checks (controller does the last step)

**Files:**
- Create: `crates/theos/tests/cli/review_e2e.rs`
- Modify: `crates/theos-studio/README.md` (sessions, propose, review), `crates/theos-mcp/README.md`
  (the new tools), `docs/status.md` (state `pr-open` at the PR step, by the controller)

- [ ] **Step 1: Write the failing test** `review_end_to_end` — `// AC: CE-25.1`: start the built `theos-mcp` with the rmcp client in a sandbox project repo; `codex_propose` one edit; drop the client; `theos review list` shows the entry; `theos review show <entry>` exits 0; `theos review approve <entry>` exits 0; `git log -1 --format=%B` holds `Approved-by:` and `Proposal: <entry>`; the working-tree file has the new bytes; `list` no longer shows it, `list --all` shows it `approved`; a second proposal is rejected with `--note` and listed `rejected`. (The theos CLI test crate gains `rmcp` client as a dev-dependency like `theos-mcp`'s tests, or the test lives in `theos-mcp/tests` and runs the `theos` binary — builder's choice; one place.)
- [ ] **Step 2–4:** run (FAIL), fix anything missing, run (PASS).
- [ ] **Step 5:** READMEs; commit `docs(studio): sessions, proposals and review (P07)` / `test(cli): review end to end (P07)` with `Refs: CE-25.1`.
- [ ] **Step 6 (controller):** `cargo xtask ac-trace --phase P07` lists a passing test for each of the 13 ACs; the PR gets the labels `windows` and `macos` (worktree removal, file locks and process kills differ per OS).
