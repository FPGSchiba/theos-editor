# P14 · Start and Settings — implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development
> (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use
> checkbox (`- [ ]`) syntax for tracking.

**Goal:** The Start screen (recent, pinned, missing, new project, adopt a folder, game kind
disabled) and the Settings screen (declared settings in three layers with a generated form,
guardrails without Off, secrets in the OS credential store, binaries folder and generator status,
the theme switch).

**Architecture:** `theos-studio/src/settings/` declares pages of settings, reads and writes the
user and project files with `toml_edit`, resolves each key over default → user → project, and
stores secrets through `keyring-core`. Project writes go through P06 `Write`/`Create`.
`theos-studio/src/new_project.rs` creates and adopts projects. `theos-editor` adds IPC modules
`start` and `settings`, recent and pinned projects in the state file, the credential store choice
per OS and the theme's init script. `editor-ui` adds `src/start/`, `src/settings/`, the theme
state and `Stage.svelte`; the shared shell files change additively only (P12 in parallel).

**Tech stack:** Rust 1.99.1 (edition 2024), `toml_edit` 0.25.18 (already in `Cargo.lock`
through `toml`), `keyring-core` 1.1 with `windows-native-keyring-store` 1.1,
`apple-native-keyring-store` 1.0.3 (feature `keychain`), `zbus-secret-service-keyring-store`
1.0.1 (all MIT OR Apache-2.0), `which` 8, Tauri 2.12.5, specta rc.28, Svelte 5, Vitest,
Playwright with the IPC replay of P11.

**Spec:** `docs/specs/phases/P14-start-and-settings.md` (read it with this plan; § numbers below
refer to it).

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

Phase ACs, verbatim:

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

Engineering directives (`CLAUDE.md`), binding for every subagent: maintainability first (small
modules with one job; a new setting is one definition, a new page one file plus one line in
`PAGES`); use what exists (`toml_edit`, `keyring-core`, `which`, P06 commands, P05 `install_hook`,
`theos-vcs`) — no hand-written TOML handling; when fixes leak, change the approach; the gate is not
a fortress. No `unwrap`/`expect` outside tests; library errors with `thiserror`; logging with
`tracing`; LF in files we write (except §5.2's user file, which keeps its own line ends); tests
carry `// AC: <id>`.

**Probes done for this plan (29 Nov 2026, Windows 11, toolchain 1.99.1):**
- `keyring-core` 1.1: `set_default_store(mock::Store::new()?)`, `Entry::new(service, user)?`,
  `set_password`, `get_password`, `delete_credential`; a missing entry is `Error::NoEntry`. The
  same calls work with `windows_native_keyring_store::Store::new()?` against the real Windows
  Credential Manager.
- `toml_edit` 0.25.18: `DocumentMut` keeps comments and order, **but writes LF for a CRLF input
  and drops a BOM.** The user-file writer restores both (Task 2, ruling P-1).

## Review Focus

1. A user file with CRLF line ends or a BOM, and a key spelled `a.b = 1`, `[a] b = 1` or
   `a = { b = 1 }`: a write changes only that key and keeps CRLF and the BOM (Task 2).
2. A project file in which a guardrail was lowered by hand: the view shows the problem, the form
   still offers no control, and a write through the screen is refused (Task 5).
3. A secret pasted into either file: the view reports it and the raw file panel shows
   `«hidden»`, never the value (Task 6).
4. The same project reached through two spellings of its path (case on Windows, a trailing
   separator): one recent entry, not two (Task 9).
5. New project into a folder that exists and holds files, or with a name with spaces and
   non-ASCII: refused, respectively created, with nothing half-written on failure (Task 8).

## Rulings made by this plan

- Ruling P-1: the user-file writer restores CRLF and a leading BOM after `toml_edit` — the spec
  promises the user file keeps its line ends, and the probe shows `toml_edit` normalises both —
  cost if wrong: a few lines in `layers.rs`.
- Ruling P-2: the theme reaches the page through a plugin `js_init_script` that sets
  `window.__THEOS_THEME__`; `main.ts` applies it to `<html>` before mounting — the main window
  is declared in `tauri.conf.json`, and a plugin init script runs in every webview before page
  scripts, so later windows get it too — cost if wrong: a flash of Grid Noir before mount.
- Ruling P-3: `theos-studio` gets `keyring-core` only; the per-OS stores are dependencies of
  `theos-editor`, which calls `keyring_core::set_default_store` at start — the CLI and MCP need
  no secret yet — cost if wrong: the CLI adds the same three lines when it needs one.

---

### Task 1: setting definitions and pages

**Files:**
- Modify: `Cargo.toml` (`[workspace.dependencies]`: `toml_edit = "0.25.18"`,
  `keyring-core = "1.1"`), `crates/theos-studio/Cargo.toml` (`toml_edit`, `keyring-core`
  workspace deps), `crates/theos-studio/src/lib.rs` (`pub mod settings;`)
- Create: `crates/theos-studio/src/settings/{mod,def}.rs`,
  `crates/theos-studio/src/settings/pages/{mod,appearance,validation,storage,generators,llm,about}.rs`

**Interfaces — Produces:**
```rust
pub enum Layer { Default, User, Project }                 // Ord: Default < User < Project
pub enum Layers { UserOnly, ProjectOnly, Both }           // fn allows(self, Layer) -> bool
pub struct Choice { pub value: &'static str, pub label: &'static str }
pub enum ValueType { Bool, Text, Folder, Choice(&'static [Choice]), Secret }
pub enum DefaultValue { None, Bool(bool), Text(&'static str) }
pub struct Setting { pub key, pub label, pub help: &'static str, pub value: ValueType,
                     pub default: DefaultValue, pub layers: Layers }
pub enum Source { Static(&'static [Setting]), Rules, Generators, About }
pub struct Page { pub id, pub group, pub title: &'static str, pub part: Option<&'static str>,
                  pub source: Source }
pub static PAGES: &[&Page];                                // settings/pages/mod.rs
pub fn setting(key: &str) -> Option<&'static Setting>;     // looks through every Static page
```
Pages and keys exactly as spec §5.5: `appearance` (Editor · Appearance, `appearance.theme`
Choice `grid-noir` "Grid Noir" · `grid-light` "Grid Light" · `system` "System", default
`system`, UserOnly), `validation` (Content · Validation rules, `Source::Rules`), `storage`
(Versioning · Storage, `binaries_root` Folder, UserOnly), `generators` (Integrations ·
Generators, `Source::Generators`), `llm` (AI Authoring · LLM endpoint, `llm.endpoint` Text
UserOnly, `llm.api_key` Secret UserOnly), `about` (About, `Source::About`). `part: None` for all
six.

- [ ] **Step 1: Failing tests** in `pages/mod.rs` `#[cfg(test)]`:
  `keys_are_unique`, `defaults_match_their_type` (a Choice default is one of its values; a Bool
  default only on Bool), `secrets_are_user_only`, `binaries_root_is_user_only`
  (`// AC: CE-39.4`), `theme_is_a_user_choice_of_three` (`// AC: CE-39.5`: values exactly
  `["grid-noir","grid-light","system"]`, `Layers::UserOnly`).
- [ ] **Step 2:** `cargo nextest run -p theos-studio settings::` → fails to compile.
- [ ] **Step 3:** Implement the types and the six page files.
- [ ] **Step 4:** Run again → PASS. `cargo xtask deny` → PASS (new crates' licences).
- [ ] **Step 5:** Commit `feat(studio): setting definitions and pages`, `Refs: CE-39.4, CE-39.5`.

### Task 2: the layer files

**Files:** Create `crates/theos-studio/src/settings/layers.rs`; fixtures
`crates/theos-studio/tests/fixtures/settings/{user-crlf-bom.toml,project-comments.toml}`
(synthetic, a first-line comment says so).

**Interfaces — Produces:**
```rust
pub struct LayerFile { /* parsed toml_edit::DocumentMut, crlf: bool, bom: bool */ }
impl LayerFile {
    pub fn parse(text: &str) -> Result<LayerFile, SettingsError>;     // BOM and CRLF noted
    pub fn get(&self, key: &str) -> Option<toml_edit::Value>;         // dotted key, all 3 spellings
    pub fn set(&mut self, key: &str, value: toml_edit::Value);        // edits in place if present
    pub fn remove(&mut self, key: &str) -> bool;                      // drops emptied tables
    pub fn keys(&self) -> Vec<String>;                                // every leaf key, dotted
    pub fn render(&self) -> String;                                   // CRLF and BOM restored
}
pub fn write_user(path: &Path, text: &str) -> Result<(), SettingsError>; // tempfile in the same
                                                                         // folder, then persist
```
`SettingsError` (thiserror, in `settings/mod.rs`): `Toml { path: PathBuf, message: String }`,
`Io { path: PathBuf, source: io::Error }`, `NotAllowed { key, layer }`, `Type { key, expected }`,
`Unknown { key }`, `Rule { key, reason }`, `Store { message }`, `Command(#[from] CommandError)`.

- [ ] **Step 1: Failing tests** (`// AC: CE-39.1` on the get tests):
  `get_finds_all_three_spellings` (`a.b = 1`, `[a]\nb = 1`, `a = { b = 1 }` → `1`);
  `set_changes_only_that_key` (fixture `project-comments.toml`: render after `set` differs from
  the input only on that key's line); `set_keeps_crlf_and_bom` (`user-crlf-bom.toml`: the render
  starts with `\u{feff}` and has no lone `\n`) — Review Focus 1;
  `remove_drops_an_emptied_table`; `set_inside_inline_table_stays_inline`;
  proptest `untouched_lines_stay` (random comments and key order; after one `set`, every line not
  naming the key is unchanged); `write_user_is_atomic` (no `.tmp` file left; a failing rename
  leaves the old file).
- [ ] **Step 2:** Run → FAIL.
- [ ] **Step 3:** Implement with `toml_edit::DocumentMut`; dotted get/set walk tables, inline
  tables and dotted-key tables via `toml_edit`'s `Item`/`TableLike` API, never text.
- [ ] **Step 4:** Run → PASS.
- [ ] **Step 5:** Commit `feat(studio): read and write the settings layers`, `Refs: CE-39.1`.

### Task 3: the resolver and the view

**Files:** Create `crates/theos-studio/src/settings/{resolve,view,rules_page}.rs`

**Interfaces — Consumes:** Task 1 types; `LayerFile`. `theos_content::rules::all(&parts::builtin()?)`,
`RuleInfo { id, severity, class }`, `RuleClass::{Guardrail, Configurable, Fixed}`,
`theos_content::settings::parse(Some(text), &rules) -> Parsed { settings, problems }`.

**Produces:**
```rust
pub struct Layered { pub user: Option<LayerFile>, pub user_problem: Option<String>,
                     pub project: Option<LayerFile> }                  // None = no project open
pub fn load(user_dir: Option<&Path>, project_root: Option<&Path>) -> Result<Layered, SettingsError>;
pub struct Resolved { pub value: Option<toml_edit::Value>, pub layer: Layer,
                      pub per_layer: Vec<(Layer, toml_edit::Value)>, pub problems: Vec<String> }
pub fn resolve(layered: &Layered, setting: &Setting) -> Resolved;
pub fn get_text(layered: &Layered, key: &str) -> Option<String>;      // typed getters
pub fn get_bool(layered: &Layered, key: &str) -> Option<bool>;
// view.rs — plain serde types, mirrored by theos-editor (Task 10)
pub struct SettingsView { pub pages: Vec<PageView>, pub user_path: Option<String>,
    pub project_path: Option<String>, pub user_problem: Option<String>,
    pub raw_user: Option<String>, pub raw_project: Option<String>, pub changed: u32 }
pub struct PageView { pub id, pub group, pub title: String, pub rows: Vec<RowView>, pub changed: u32 }
pub enum RowView { Setting(SettingRow), Rule(RuleRow), Generator(GeneratorRow), About(AboutRow) }
pub struct SettingRow { pub key, pub label, pub help: String, pub value_type: ValueTypeView,
    pub value: Option<serde_json::Value>, pub layer: Layer, pub per_layer: Vec<(Layer, serde_json::Value)>,
    pub layers: Layers, pub changed: bool, pub problems: Vec<String>, pub secret_set: Option<bool> }
pub struct RuleRow { pub id: String, pub group: String, pub class: String,
    pub severity: String, pub layer: Layer, pub choices: Vec<String>, pub problems: Vec<String> }
pub fn view(layered: &Layered, enabled_parts: &[String], secrets: &dyn SecretState) -> SettingsView;
```
- `resolve`: highest allowed layer holding the key wins; a key in a disallowed layer is skipped
  and adds the problem "`<key>` in the <layer> file has no effect: it is set <per machine|per
  project>". With `user_problem` set, the user layer counts as absent (spec §5.2, ruling 12).
- `RuleRow.choices`: Configurable → `["error","warning"]`; Guardrail and Fixed → `[]`, `class`
  `"guardrail"` shows "always blocks" in the UI. Its value comes from
  `[validate.severity].<id>` in the project layer, else the default.
- `SecretState` (trait, Task 6 implements it): `fn is_set(&self, key: &str) -> Option<bool>`
  (`None` = no store). Task 3 tests use a fake.
- The raw texts mask every line whose key is a Secret setting as `<key> = «hidden»`.

- [ ] **Step 1: Failing tests:**
  `value_from_default_user_and_project_shows_its_layer` (`// AC: CE-39.1`: three keys, one per
  layer, `Resolved.layer` is Default, User, Project); `project_beats_user_for_both`;
  `user_only_key_in_project_file_is_a_problem_and_has_no_effect` (`// AC: CE-39.4`, key
  `binaries_root`); `broken_user_file_counts_as_absent_with_a_problem`;
  `guardrails_have_no_choices` (`// AC: CE-39.2`: every `RuleRow` whose id is in
  `theos_content::rules::GUARDRAILS` has `choices == []`, and none has `"off"` anywhere);
  `hand_lowered_guardrail_shows_its_problem` (project file `[validate.severity]
  never-confirm = "warning"` → the row keeps severity `error`, problem from
  `settings::parse`) — Review Focus 2; `changed_counts_per_page`.
- [ ] **Step 2:** Run → FAIL. **Step 3:** Implement. **Step 4:** Run → PASS.
- [ ] **Step 5:** Commit `feat(studio): resolve settings over three layers`,
  `Refs: CE-39.1, CE-39.2, CE-39.4`.

### Task 4: generators and the binaries folder

**Files:** Create `crates/theos-studio/src/settings/generators.rs`; modify
`crates/theos-studio/src/user_settings.rs` (body of `binaries_root` only),
`crates/theos-studio/Cargo.toml` (`which`).

**Produces:**
```rust
pub const PART_DEFAULTS: &[(&str /*part*/, &str /*TOML of [generators.<id>]*/)];  // ("maps", …)
pub const BUILTIN: &[&str] = &["theos-maps"];
pub enum GeneratorStatus { BuiltIn, UnknownBuiltin, Ready, CommandNotFound(String),
                           Configured, Invalid(String) }
pub struct GeneratorRow { pub id: String, pub adapter: String, pub produces: Vec<String>,
    pub layer: Layer, pub status: GeneratorStatus, pub detail: Option<String> }
pub fn rows(layered: &Layered, enabled_parts: &[String], project_root: Option<&Path>) -> Vec<GeneratorRow>;
```
The `maps` default is the `[generators.maps]` block of `docs/generators.md` §2 verbatim, used
only when `maps` is in `enabled_parts`; a project entry with the same id replaces it whole.
Status table: spec §5.6. `which::which(command[0])`, or a relative path that exists under the
project root.

`user_settings::binaries_root()` keeps its signature and errors: it now parses with
`LayerFile` and reads `binaries_root` through `get_text`; a broken file or a non-text value still
returns `StudioError::UserSettings` (ruling 12). Its existing tests stay unchanged and pass.

- [ ] **Step 1: Failing tests** (`// AC: CE-39.4`): `maps_default_listed_when_maps_enabled`,
  `project_entry_replaces_default`, `builtin_known_and_unknown`, `process_command_found`
  (command `["cargo"]`) and `process_command_not_found`, `relative_command_under_root`,
  `comfyui_is_configured_without_a_request`, `missing_adapter_or_empty_command_is_invalid`.
- [ ] **Step 2:** Run → FAIL. **Step 3:** Implement. **Step 4:** Run, plus
  `cargo nextest run -p theos-studio user_settings` and `-p theos check` → PASS.
- [ ] **Step 5:** Commit `feat(studio): generator status and the binaries folder`,
  `Refs: CE-39.4`.

### Task 5: writing a setting

**Files:** Create `crates/theos-studio/src/settings/write.rs`; test
`crates/theos-studio/tests/studio/settings.rs` (register in the test crate's `main.rs`).

**Produces:**
```rust
pub enum Target<'a> { User(&'a Path /*config dir*/), Project(&'a mut Workspace) }
pub fn set(target: Target<'_>, key: &str, value: serde_json::Value) -> Result<(), SettingsError>;
pub fn reset(target: Target<'_>, key: &str) -> Result<(), SettingsError>;
pub fn set_rule(ws: &mut Workspace, rule: &str, severity: &str) -> Result<(), SettingsError>;
```
- Checks before any write: key known (`Unknown`), layer allowed (`NotAllowed`), value matches the
  type (`Type`; a Choice must be one of its values; Secret is never accepted here → `Type`), the
  user file not broken (`Toml`, never overwritten).
- `set_rule`: only Configurable rules, only `error`/`warning`; a guardrail or fixed rule →
  `Rule { reason: "always blocks" | "fixed" }` before a plan is built.
- Project writes: `ws.read(".theos/settings.toml")` → `Write { path, base, text }`, or
  `Create { path, text }` when `None`; `CommandError::Stale` passes through as
  `SettingsError::Command`.

- [ ] **Step 1: Failing tests:** `set_user_then_reset_restores_bytes`;
  `set_project_goes_through_write_and_is_undoable` (`ws.undo` brings the old bytes back);
  `first_project_setting_creates_the_file`; `binaries_root_refused_in_project` (`// AC:
  CE-39.4`); `secret_refused_by_set` (`// AC: CE-39.3`); `guardrail_refused_before_a_plan`
  (`// AC: CE-39.2`: no journal entry, file bytes unchanged);
  `hand_written_lowering_rejected_by_the_verdict` (`// AC: CE-39.2`: a raw `Write` of a file
  that lowers `no-overshoot` → `CommandError::Rejected` naming `settings/guardrail`) — Review
  Focus 2; `raising_a_rule_is_applied`; `stale_base_is_reported`; `broken_user_file_not_overwritten`.
- [ ] **Step 2:** Run → FAIL. **Step 3:** Implement. **Step 4:** Run → PASS.
- [ ] **Step 5:** Commit `feat(studio): write settings to the user and project layers`,
  `Refs: CE-39.2, CE-39.3, CE-39.4`.

### Task 6: secrets

**Files:** Create `crates/theos-studio/src/settings/secrets.rs`; modify
`crates/theos-editor/Cargo.toml` (target deps: `cfg(windows)` → `windows-native-keyring-store`;
`cfg(target_os = "macos")` → `apple-native-keyring-store` with `keychain`;
`cfg(target_os = "linux")` → `zbus-secret-service-keyring-store`), create
`crates/theos-editor/src/secret_store.rs`.

**Produces:**
```rust
pub const SERVICE: &str = "theos-editor";
pub struct Secrets;                                          // uses keyring_core's default store
impl Secrets {
    pub fn available() -> bool;                              // a default store is set
    pub fn set(key: &str, value: &str) -> Result<(), SettingsError>;   // key must be a Secret setting
    pub fn clear(key: &str) -> Result<(), SettingsError>;              // NoEntry is Ok
}
impl SecretState for Secrets { /* is_set: get_password → Ok=Some(true), NoEntry=Some(false),
                                   no store=None */ }
pub fn secret_lines(layered: &Layered) -> Vec<(Layer, String)>;  // a secret key found in a file
// theos-editor/src/secret_store.rs
pub fn install() -> bool;   // per-OS Store::new() → set_default_store; false with a warn! on failure
```
Problem text for a secret in a file: "API keys live in the OS credential store; remove this
line". Never log or return a value.

- [ ] **Step 1: Failing tests** (`// AC: CE-39.3`; studio tests call
  `keyring_core::set_default_store(keyring_core::mock::Store::new()?)`):
  `set_stores_in_the_store_not_in_a_file` (both layer files' bytes unchanged; the view's row has
  `secret_set == Some(true)` and `value == None`); `clear_removes`; `non_secret_key_refused`;
  `secret_in_a_file_is_a_problem_and_masked` (raw text shows `llm.api_key = «hidden»`, the value
  appears nowhere in the serialised view) — Review Focus 3; in `secret_store.rs`:
  `#[cfg(any(windows, target_os = "macos"))] real_store_round_trip` (install, set, get, clear on
  service `theos-editor-test`).
- [ ] **Step 2:** Run → FAIL. **Step 3:** Implement. **Step 4:** Run → PASS on Windows.
- [ ] **Step 5:** Commit `feat(studio): secrets in the os credential store`, `Refs: CE-39.3`.
  The PR gets the labels `windows` and `macos` (OS-specific code).

### Task 7: `git init` and `remote add` in theos-vcs

**Files:** Create `crates/theos-vcs/src/init.rs`; modify `crates/theos-vcs/src/lib.rs`; test in
`crates/theos-vcs/tests/vcs/init.rs`.

**Produces:** `pub fn init(git: &Git, folder: &Path) -> Result<(), GitError>` (`git init -q -b
main` in `folder`); `pub fn remote_add(git: &Git, top: &Path, name: &str, url: &str) ->
Result<(), GitError>` (`git remote add <name> <url>`; the URL is passed as one argument, never
through a shell, and is never logged with credentials — use `git.rs`'s argument redaction).

- [ ] **Step 1: Failing tests** (`// AC: CE-38.2`): `init_makes_a_repo_on_main`
  (`repo::top` finds it; `symbolic-ref HEAD` is `refs/heads/main`), `remote_add_sets_origin`,
  `remote_add_with_spaces_in_url_is_one_argument`.
- [ ] **Step 2–4:** Run → FAIL; implement; run → PASS.
- [ ] **Step 5:** Commit `feat(vcs): init and remote add`, `Refs: CE-38.2`.

### Task 8: new project and adopt a folder

**Files:** Create `crates/theos-studio/src/new_project.rs` (+ `lib.rs` line); test
`crates/theos-studio/tests/studio/new_project.rs`.

**Produces:**
```rust
pub enum Start { Empty, Skeleton }
pub struct NewProject { pub name: String, pub kind: String, pub parts: Vec<String>,
    pub start: Start, pub git: bool, pub remote: Option<String> }
pub const SKELETON: &[&str];   // the folders of spec §5.9, each gets `.gitkeep`
pub fn manifest(spec: &NewProject) -> Result<String, NewProjectError>;   // the theos.toml text
pub fn create(location: &Path, spec: &NewProject, theos: &Path) -> Result<PathBuf, NewProjectError>;
pub fn adopt(folder: &Path, name: &str, parts: &[String]) -> Result<Adopted, NewProjectError>;
pub enum Adopted { AlreadyAProject, Adopted }
```
- `NewProjectError` (thiserror): `GameKind` (any kind but `content`), `NotEmpty { path }`,
  `BadName { name }` (empty, `/`, `\`, `..`, or a Windows reserved name), `Io`, `Git`, `Commit`,
  `Hook`.
- `manifest`: the data model §13 shape, `schema_version = theos_content::SCHEMA_VERSION`,
  `[parts] enabled` with `spec.parts` in `parts::content()` order, built with `toml_edit`.
- `create`: target `location/name`; missing or empty, else `NotEmpty`. Writes into a sibling temp
  folder (`tempfile::Builder::tempdir_in(location)`) and renames it into place, so a failure leaves
  nothing. Files: `theos.toml`, `.theos/settings.toml` (one comment line, P01 §4.2),
  `.theos/.gitignore` (`cache/\n`), `.gitattributes` (P01 §4.3 text); Skeleton adds `SKELETON`
  with `.gitkeep`. With `git`: `init`, `remote_add` when `remote` is set, `stage` of every written
  path, `commit::commit(…, "chore: new theos project", &[])`, then
  `hook::install_hook(root, &git, theos, false)`.
- `adopt`: `theos.toml` present → `AlreadyAProject` with nothing written; otherwise writes
  `theos.toml`, `.theos/settings.toml`, `.theos/.gitignore` with `Create`-like "must not exist"
  semantics (an existing `.theos/settings.toml` is kept as it is).

- [ ] **Step 1: Failing tests:**
  `skeleton_tree_matches_p01_and_p20` (`// AC: CE-38.2`: the set of folders equals `SKELETON`
  plus `.theos`, every leaf has `.gitkeep`); `new_project_opens_without_errors` (`// AC:
  CE-38.2`: `Workspace::open` succeeds, `findings()` has no error); `git_has_one_commit_and_the_hook`
  (`// AC: CE-38.2`); `empty_start_writes_only_the_manifest_files`;
  `game_kind_is_refused` (`// AC: CE-38.4`); `manifest_uses_parts_enabled`;
  `adopt_adds_theos_toml_and_changes_nothing` (`// AC: CE-38.3`: SHA-256 of every pre-existing
  file before and after, a git repo with uncommitted changes included);
  `adopt_of_a_project_writes_nothing` (`// AC: CE-38.3`); `not_empty_target_refused` and
  `name_with_spaces_and_non_ascii_created` and `failure_leaves_nothing` (a read-only location)
  — Review Focus 5.
- [ ] **Step 2–4:** Run → FAIL; implement; run → PASS.
- [ ] **Step 5:** Commit `feat(studio): new project and adopt a folder`,
  `Refs: CE-38.2, CE-38.3, CE-38.4`.

### Task 9: recent and pinned projects, Start IPC

**Files:** Modify `crates/theos-editor/src/state.rs`, `crates/theos-editor/src/ipc/project.rs`
(record the open in `recent`), `crates/theos-editor/src/ipc/{mod,error}.rs` (new module, new
`IpcError` variants mirrored in `wire`), `crates/theos-editor/src/lib.rs` (register commands);
create `crates/theos-editor/src/ipc/start.rs`; tests in `tests/recordings.rs` (new group
`start`) and unit tests in `state.rs`.

**Produces:**
```rust
pub struct Recent { pub path: PathBuf, pub name: String, pub kind: Option<String>,
                    pub records: u32, pub opened_at: u64 /* unix seconds */ }
// EditorState gains (serde default, skip if empty):
pub recent: Vec<Recent>, pub pinned: Vec<PathBuf>,
impl EditorState { pub fn opened(&mut self, entry: Recent); pub fn pin(&mut self, p: &Path);
    pub fn unpin(&mut self, p: &Path); pub fn remove(&mut self, p: &Path); pub fn clear_recent(&mut self); }
pub const RECENT_MAX: usize = 20;
// ipc/start.rs (specta types + commands)
pub struct StartView { pub pinned: Vec<ProjectRow>, pub recent: Vec<ProjectRow>, pub machine: MachineView }
pub struct ProjectRow { pub path, pub name: String, pub kind: Option<String>, pub records: u32,
    pub opened_at: u64, pub state: RowState }           // RowState: Openable | Missing | NeedsEngine
pub struct MachineView { pub git: Option<String> /* version */, pub comfyui: Option<String>,
    pub llm: bool, pub engine: bool /* always false */ }
#[tauri::command] start_view, project_pin(path), project_unpin(path), recent_remove(path),
    recent_clear(), project_create(location, spec: NewProjectSpec) -> ProjectView,
    project_adopt(folder, name, parts) -> ProjectView, project_manifest(spec) -> String,
    project_close()                                     // drops the workspace; Start shows
```
- Paths compare after `std::fs::canonicalize`, the raw path when that fails (Review Focus 4).
  `last_project` stays and equals `recent[0].path` after every open.
- `Missing`: no folder or no `theos.toml`. `NeedsEngine`: `kind` is `game` or `tool`.
  `project_open` on a `NeedsEngine` folder returns the new `IpcError::NeedsEngine { kind }`.
- `project_create` and `project_adopt` open the project afterwards through the same `open` as
  `project_open`.

- [ ] **Step 1: Failing tests:** `state.rs`: `open_moves_to_top_and_caps_at_20_unpinned`,
  `pinned_never_dropped`, `same_project_two_spellings_one_entry` (Review Focus 4),
  `old_state_file_still_loads` (only `last_project`); `start.rs`:
  `missing_folder_is_a_missing_row` (`// AC: CE-38.1`), `game_and_tool_need_the_engine`
  (`// AC: CE-38.4`); recordings: `start_view`, `start_view-missing`, `project_create`,
  `project_adopt`, `project_manifest`, `project_open-needs-engine`, `project_close`.
- [ ] **Step 2:** Run → FAIL. **Step 3:** Implement. **Step 4:** `UPDATE_BINDINGS=1 cargo test
  -p theos-editor` once, then `cargo nextest run -p theos-editor` → PASS.
- [ ] **Step 5:** Commit `feat(editor): recent and pinned projects and the start commands`,
  `Refs: CE-38.1, CE-38.2, CE-38.3, CE-38.4`.

### Task 10: Settings IPC and the theme's init script

**Files:** Create `crates/theos-editor/src/ipc/settings.rs`, `crates/theos-editor/src/theme.rs`;
modify `lib.rs` (register commands, `secret_store::install()` at start, `theme::plugin(theme)`
in `builder_with`), `ipc/{mod,error}.rs`.

**Produces:**
- specta mirrors of Task 3's view types; commands `settings_view() -> SettingsView`,
  `settings_set(scope: Scope, key, value)`, `settings_reset(scope, key)`,
  `settings_rule(rule, severity)`, `secret_set(key, value)`, `secret_clear(key)`,
  `settings_open_file(scope)` (opens the user or project file with the OS's default app through
  `tauri-plugin-opener` =2.7.3, Apache-2.0 OR MIT, pinned like the other Tauri plugins; creates an
  empty user file first if none exists); every
  successful write emits the app event `settings-changed` with the new `SettingsView`.
- Modify also: root `Cargo.toml` (`tauri-plugin-opener = "=2.7.3"`), `crates/theos-editor/Cargo.toml`,
  the capability file (`opener:allow-open-path` scoped to the two settings files).
- `theme.rs`: `pub fn current() -> String` (the resolved `appearance.theme` of the user layer,
  default `system`); `pub fn plugin<R: Runtime>(theme: &str) -> TauriPlugin<R>` with
  `js_init_script(format!("window.__THEOS_THEME__ = {json};"))` (ruling P-2).
- New `IpcError` variants: `Setting { key, message }`, `Secret { message }`, `Stale { path }`.

- [ ] **Step 1: Failing tests:** recordings `settings_view` (fixture project with one value
  from each layer — `// AC: CE-39.1`), `settings_view-no-project`, `settings_set`,
  `settings_set-not-allowed`, `settings_rule-guardrail` (error), `secret_set` (mock store);
  unit `theme_script_names_the_user_theme` (`// AC: CE-39.5`).
- [ ] **Step 2–4:** Run → FAIL; implement; `UPDATE_BINDINGS=1`, run → PASS.
- [ ] **Step 5:** Commit `feat(editor): settings commands and the theme script`,
  `Refs: CE-39.1, CE-39.2, CE-39.3, CE-39.5`.

### Task 11: the Start screen

**Files:** Create `editor-ui/src/start/{Start,ProjectList,ProjectRow,NewProject,MachinePanel}.svelte`,
`editor-ui/src/lib/state/start.svelte.ts`, `editor-ui/e2e/start.spec.ts`; modify (additive only)
`src/shell/Shell.svelte` (the `EmptyWork` branch renders `<Start />`; `EmptyWork.svelte` is
deleted), `src/lib/keymap.ts` (`CommandId` + `project.new` `Mod+Shift+N`, `settings.open`
`Mod+,`), `src/lib/commands.ts` (`project.new`, `project.close`, `settings.open`),
`src/lib/menus.ts` (File: after `project.open` add `project.new`; after `project.reload` add
`project.close`; before the last separator add `settings.open`), `crates/theos-editor/src/menu/plan.rs`
(app menu: `settings.open` after About's separator; `left_out` drops it from File on macOS).

- Layout and copy follow `docs/ui/screens/09-start.html`: side nav (New project, Open folder…,
  Clone from git… disabled "later"; Projects, Extensions and Learn disabled "later", Settings);
  This machine; the list with search and All · Content · Game · Tools; Pinned; Recent with clear;
  the drop zone (`getCurrentWebview().onDragDropEvent`, first path only); the New project panel
  with the live `project_manifest` preview (debounced 150 ms).
- `project.close` calls `project_close` (Task 9) and returns to Start.

- [ ] **Step 1: Failing Playwright tests:** `pinned_recent_and_missing_rows` (`// AC: CE-38.1`:
  a missing row shows "FOLDER MISSING", has Remove, no Open); `pin_and_unpin`;
  `new_content_project_creates_and_opens` (`// AC: CE-38.2`: the call is `project_create` with the
  form's values, then the Codex shows); `adopt_existing_folder` (`// AC: CE-38.3`);
  `game_kind_shown_and_disabled` (`// AC: CE-38.4`: the radio is visible and `aria-disabled`, a
  game row has no Open); `ctrl_shift_n_opens_the_panel`; `file_menu_lists_the_new_items`.
  Vitest: `menus.test.ts` gains the three commands, each in one menu.
- [ ] **Step 2:** `cargo xtask ui` → FAIL. **Step 3:** Implement. **Step 4:** `cargo xtask ui` →
  PASS; `cargo nextest run -p theos-editor menu` → PASS.
- [ ] **Step 5:** Commit `feat(ui): the start screen`, `Refs: CE-38.1, CE-38.2, CE-38.3, CE-38.4`.

### Task 12: the Settings screen

**Files:** Create `editor-ui/src/settings/{Settings,PageTree,Page,SettingRow,RuleRow,GeneratorRow,AboutPage,FilePanel,StackPanel}.svelte`,
`editor-ui/src/settings/controls/{BoolControl,TextControl,FolderControl,ChoiceControl,SecretControl}.svelte`,
`editor-ui/src/lib/state/settings.svelte.ts`, `editor-ui/e2e/settings.spec.ts`; modify
`src/parts/placeholder/settings.ts` → move to `src/parts/settings/preset.ts` and update
`presets.ts`'s import only; `crates/theos-studio/src/parts/settings.rs` (`phase: None`).

- One control per `ValueType`, chosen by a map `{bool, text, folder, choice, secret}` → component
  (a new type is one component plus one entry). The layer badge text: `default`, `user`,
  `project`; "changed · reset" when `changed`. Search filters by label, key and help;
  `@modified` keeps changed rows. "Showing: User | Project" picks the scope for writes and the
  raw file panel; Project is disabled without a project. Save on change (text on blur or Enter);
  a refused write shows the error message under the control and restores the value.
- Status bar text: "`N` changed from default · saved on change" (the status bar component gets
  one optional slot prop; additive).

- [ ] **Step 1: Failing Playwright tests:** `each_value_shows_its_layer` (`// AC: CE-39.1`:
  badges default, user, project on the replayed view); `guardrail_rows_have_no_control`
  (`// AC: CE-39.2`: no button, select or switch in a guardrail row; text "always blocks");
  `secret_field_shows_set_and_no_value` (`// AC: CE-39.3`); `binaries_folder_on_storage_page`
  and `generators_listed_with_status` (`// AC: CE-39.4`); `refused_write_shows_reason`;
  `modified_filter`. The no-scroll test picks up the Settings preset through `PRESET_IDS`.
- [ ] **Step 2:** `cargo xtask ui` → FAIL. **Step 3:** Implement. **Step 4:** `cargo xtask ui`
  → PASS.
- [ ] **Step 5:** Commit `feat(ui): the settings screen`,
  `Refs: CE-39.1, CE-39.2, CE-39.3, CE-39.4`.

### Task 13: the theme switch and `Stage`

**Files:** Create `editor-ui/src/lib/state/theme.svelte.ts`,
`editor-ui/src/components/Stage.svelte`, `editor-ui/src/lib/state/theme.test.ts`,
`editor-ui/e2e/theme.spec.ts`; modify `editor-ui/src/main.ts` (apply before mount; additive).

**Produces:** `export type ThemeChoice = 'grid-noir' | 'grid-light' | 'system'`;
`export function applyTheme(choice: ThemeChoice, root = document.documentElement): void`
(resolves `system` via `matchMedia('(prefers-color-scheme: light)')` and listens for its change
while `system` is chosen); `listenForSettings()` (Tauri event `settings-changed` → `applyTheme`).
`Stage.svelte`: `<div class="stage" data-theme="grid-noir">{@render children()}</div>`.

- [ ] **Step 1: Failing tests** (`// AC: CE-39.5`): Vitest `system_follows_the_media_query`,
  `explicit_choice_ignores_the_media_query`; Playwright `switch_to_grid_light_updates_the_root`
  (the Appearance page's choice → `html[data-theme="grid-light"]`),
  `settings_changed_event_updates_every_window` (emit the event through the replay → root
  changes without a reload), `stage_stays_grid_noir` (a `Stage` inside the light root computes
  the Grid Noir `--bg` token), `init_script_theme_applied_before_mount`
  (`window.__THEOS_THEME__ = 'grid-light'` set by `addInitScript` → no frame with `grid-noir`).
- [ ] **Step 2–4:** `cargo xtask ui` → FAIL; implement; → PASS.
- [ ] **Step 5:** Commit `feat(ui): the theme switch and the stage wrapper`, `Refs: CE-39.5`.

### Task 14: verification and status

- [ ] **Step 1:** `cargo xtask ac-trace --phase P14` → every AC CE-38.1…CE-39.5 has a counting
  test. `cargo xtask commit-msg` → PASS. Per the 29 Nov 2026 direction, the full gate runs in CI
  on the PR, not locally; run `cargo xtask ui`, `cargo xtask clippy` and
  `cargo nextest run -p theos-studio -p theos-editor -p theos-vcs` before the push.
- [ ] **Step 2:** `docs/status.md`: P14 → `pr-open` with the PR number; "Needs Jann": the Linux
  credential store manual check (from the spec PR) stays; add anything new.
- [ ] **Step 3:** Commit `docs(status): p14 pr open`, `Refs: CE-38.1`.
