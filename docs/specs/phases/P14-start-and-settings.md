# P14 · Start and Settings — phase spec

Status: approved (#82) · built in #89 (1 Dec 2026), amended as built · repo of the build: `theos-editor`
Source: `docs/specs/00-umbrella.md` §3 P14. CE-39.5 is added by umbrella version 10 in this same
PR (Jann, 29 Nov 2026). Scope and acceptance criteria come from there; this spec decides how.

## 1. Goal

After P14 the editor has the two screens that frame every session:

- **Start** (`docs/ui/screens/09-start.html`) shows when no project is open. It lists pinned and
  recent projects, flags the ones whose folder is gone, creates a new content project, and turns
  an existing folder into one. The game kind is visible but cannot be chosen.
- **Settings** (`docs/ui/screens/10-settings.html`) shows every setting with the layer its value
  comes from: part default, user (this machine) or project (`.theos/settings.toml`, in git).
  Guardrails have no Off. Secrets go to the OS credential store, never into a file. The binaries
  folder is set per machine, and the generators are listed with their status. The theme (Grid
  Noir, Grid Light or the system's choice) is a user setting.

The settings are **declared, not drawn**: each page is a list of setting definitions in
`theos-studio`, and the UI generates the form from them. A later phase adds a setting with one
definition and gets the layer badge, reset, validation and storage for free (Jann, 29 Nov 2026:
"for later sessions to easily add more settings").

## 2. Acceptance criteria (verbatim from the umbrella)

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

## 3. Scope

**In:**
- the Start screen: pinned and recent projects, search and the kind filter, open, pin and unpin,
  remove from the list, clear the recent list, "Open folder…", dropping a folder on the screen,
  the New project panel (content kind, from an existing folder, game kind shown and disabled), the
  "This machine" panel;
- the settings layers (G14): definitions, the resolver, format-preserving reads and writes of the
  user and the project file, the credential store for secrets;
- the Settings screen: page tree, the generated form, layer badges, "changed · reset", search and
  `@modified`, the "Showing: User | Project" scope, the raw file panel, "How settings stack";
- the pages whose settings exist today (§5.5): Appearance (theme), Validation rules, Storage
  (binaries folder), Generators, LLM endpoint (the first secret), About;
- the theme switch (CE-39.5) and the `Stage` wrapper that keeps stages Grid Noir;
- `theos-vcs`: `init` and `remote_add`, for the new project's "init repo + first commit".
- `theos-editor` IPC view types for settings and Start, mirroring `theos-studio`'s types as P11
  does (`theos-studio` has no specta).

**Out:**
- Settings of features other phases build (commit on save, pull on open, push after commit,
  agent branch prefix, keymap editing, concept storage, ComfyUI, map tools, engine pages). Each
  owning phase adds its definitions to the registry (§6.2). The pages of the mockup without a
  definition are not shown.
- `git.validate` as one switch (§5.5, ruling 6).
- Clone from git, the Extensions page, Learn, "Get engine extension": shown disabled with
  "later", as P11 shows unbuilt parts.
- The game and tool kinds opening anything (engine part).
- A live generator status from `describe` (P09; §5.6).
- Editing generator entries in a form: they are tables, edited in the project file.

**Shared shell files.** P12 changes `editor-ui` at the same time. P14 keeps its changes to the
shell's shared files small and additive, so both branches merge without rework:
- `App.svelte` / `Shell.svelte`: one branch, "no project → Start", where `EmptyWork` is today;
- `menus.ts`: new items appended to File (New project…, Close project, Settings…), nothing moved;
- `commands.ts`, `keymap.ts`: new entries only;
- `parts/presets.ts`: the Settings preset replaces its placeholder, as P11 §6.3 foresees;
- `crates/theos-studio/src/parts/settings.rs`: `phase` becomes `None`;
- `crates/theos-editor/src/menu/mac.rs`: "Settings…" (⌘,) in the app menu.

Everything else P14 adds lives in new files: `editor-ui/src/start/`, `editor-ui/src/settings/`,
`crates/theos-studio/src/settings/`, `crates/theos-studio/src/new_project.rs`,
`crates/theos-editor/src/ipc/{start,settings}.rs`.

## 4. Decisions

### 4.1 Decided by Jann (29 Nov 2026)

- **P14 builds the theme switch**, as the new CE-39.5 (umbrella version 10, in this PR). It
  settles the Grid Light item under "Needs Jann".
- **Settings are declared per page in Rust and the form is generated** (approach A below).

### 4.2 Approaches considered

| | Approach | Trade-off |
|---|---|---|
| **A (chosen)** | Setting definitions in Rust (`theos-studio`), a resolver over three `toml_edit` documents, the form generated in Svelte from the definitions through specta | One definition per new setting; layers, secrets and guardrails are first-class; matches the mockup's "the form is generated from its schema" |
| B | A JSON Schema per part (`schemars`) and a generic JSON-Schema form | Layers, secrets and guardrails are not JSON Schema ideas: custom keywords anyway, plus a form library |
| C | Hand-built Svelte pages | Fast for five ACs; every later phase writes its own page, layer logic and storage |

`figment` merges layers and tracks provenance, but cannot write; writes need `toml_edit` anyway,
and two models of the same files would sit side by side. The merge is a key lookup over three
documents, so it is ours (§5.1).

## 5. Design

### 5.1 Parts, and the tool or crate each one uses

| Part | Where | Crate or tool | Our code, and why |
|---|---|---|---|
| Setting definitions and pages | `theos-studio/src/settings/{def,pages/*}.rs` | – | the definitions are the product |
| Layer files, read and write | `theos-studio/src/settings/layers.rs` | `toml_edit` (format-preserving), `tempfile` (atomic write of the user file) | dotted-key get, set, remove |
| Resolver | `theos-studio/src/settings/resolve.rs` | – | a lookup per key, newest layer wins |
| Project writes | via P06 `Write` of `.theos/settings.toml` | P06 command layer, P04 `settings/*` rules | none: the verdict, undo and the journal come with it |
| Secrets | `theos-studio/src/settings/os_store.rs` (a permission rule denies source paths under `secrets/` and `credentials/`; Jann chose the name) | `keyring-core` with the per-OS stores of the `keyring` 4 family: `windows-native-keyring-store`, `apple-native-keyring-store` (keychain), `dbus-secret-service-keyring-store` (`crypto-rust`) on Linux; `keyring-core`'s mock store in tests | a thin wrapper; the store is chosen once in `theos-editor/src/os_store.rs`, which also holds the existence check of §5.4 |
| Command lookup for generator status | `theos-studio/src/settings/generators.rs` | `which` (already in the workspace); `url` for the ComfyUI address | the status per adapter |
| Recent and pinned projects | `theos-editor/src/state.rs` (the state file of P11) | `serde_json` | two more fields |
| New project and adopt folder | `theos-studio/src/new_project.rs` | `toml_edit` for `theos.toml`; `theos-vcs` for git | the tree list (P01 §4.1) |
| `git init`, `git remote add` | `theos-vcs/src/init.rs` | the git command line (G6) | two calls, like the other `theos-vcs` commands |
| Folder dialog, drop | `editor-ui` | `tauri-plugin-dialog` (P11), Tauri's `onDragDropEvent` | none |
| "Open settings.toml" | `theos-editor/src/ipc/settings.rs` | the `open` crate, called from Rust | none |
| Theme | `editor-ui/src/lib/state/theme.svelte.ts` | the design system's `data-theme` (`grid-noir`, `grid-light`), `matchMedia('(prefers-color-scheme: light)')` | which token set the root uses |
| Forms | `editor-ui/src/settings/` | the components of `src/components/` (`Seg`, `PropRow`, `Button`, `Note`) | one control per value type |

New crates: `toml_edit`, `keyring-core` and the three store crates, each store as a
`[target.'cfg(…)'.dependencies]` entry of `theos-editor` only, plus `url` and `open`. The Linux
store and the opener avoid zbus: zbus 5 carries the unmaintained advisories RUSTSEC-2026-0370,
-0371 and -0372, which `deny` refuses, and both the zbus Secret Service store and
`tauri-plugin-opener` pull it in. `dbus`, which the D-Bus store uses, is already linked on Linux
through `tao`.

### 5.2 The layers (G14, CE-39.1)

| # | Layer | File | Who writes it |
|---|---|---|---|
| 1 | part default | the definition | nobody |
| 2 | user · this machine | `<config dir>/theos/settings.toml` (`%APPDATA%\theos` on Windows; `THEOS_CONFIG_DIR` overrides, as in P05) | `settings_set` directly |
| 3 | project · shared | `.theos/settings.toml`, in git | P06 `Write` (verdict, undo, journal) |

- A value's **effective layer** is the highest layer that holds its key. The view returns, per
  key: the effective value, its layer, and the value of every layer that holds it.
- **Allowed layers.** Each definition names the layers it may live in: user only (the binaries
  folder, the theme, secrets), project only (validation severities), or both. A key in a layer it
  is not allowed in is ignored and reported once in the view as a problem ("`binaries_root` in
  the project file has no effect: it is set per machine"). Writing it there is refused.
- **Keys are dotted paths** into the TOML (`appearance.theme` is `[appearance] theme`).
  `binaries_root` stays a top-level key, as P05 reads it.
- **Format-preserving.** Both files are read and written with `toml_edit`. A write changes only
  the one key; comments, order and unknown keys stay as they were. The project file is written
  with LF, as every P06 write is (a CRLF file becomes LF on its first write from the screen); the
  user file keeps its line ends and a leading BOM (`toml_edit` writes LF and drops a BOM, so the
  writer restores both). A reset removes the key and its table if the table is left empty.
- **A blank value is no value.** An empty or whitespace-only text or folder value counts as not
  set everywhere: in the view, in the typed getters (so the CLI never reads `binaries_root = ""`
  as a folder) and in the writer, where setting a blank value removes the key.
- **The user file** is written atomically (a temp file in the same folder, then rename). A user
  file that does not parse is never overwritten. The Settings screen shows it as a problem, its
  keys count as absent there, and every control of the user scope is disabled until the file is
  fixed. The typed getters used by the CLI stay strict: `binaries_root()` keeps returning
  `StudioError::UserSettings` for a broken file or a value of the wrong type, as P05 does.
- **The project file** is written through P06 `Write` with the base of the bytes read, so a
  stale view fails with `Stale` and the screen reloads; through P06 `Create` when the project has
  no `.theos/settings.toml` yet. A project that is not open has no
  project layer; Settings then shows the user scope only.
- **Unknown keys** (no definition) stay in the files untouched and are not shown in the form;
  the raw file panel shows them.

### 5.3 Setting definitions

```rust
pub struct Page {
    pub id: &'static str,            // "appearance"
    pub group: &'static str,         // "Editor"
    pub title: &'static str,         // "Appearance"
    pub part: Option<&'static str>,  // shown only when the part is enabled; None = always
    pub source: Source,              // Static(&[Setting]) | Rules | Generators
}

pub struct Setting {
    pub key: &'static str,
    pub label: &'static str,
    pub help: &'static str,
    pub value: ValueType,            // Bool | Text | Folder | Choice(&[Choice]) | Secret
    pub default: Default,            // the part default, layer 1
    pub layers: Layers,              // UserOnly | ProjectOnly | Both
}
```

- `pages/mod.rs` holds `PAGES: &[&Page]`; a new page is one file and one line there; a new
  setting is one `Setting` in its page. A test checks that keys are unique, that defaults match
  their type, and that secrets are user-only.
- `Source::Rules` and `Source::Generators` are the two generated pages; their entries come from
  `theos_content::rules::all(&parts::builtin())` (P04's rules with their classes; the built-in
  registry, so the page works with no project open) and from the merged `[generators.*]` tables
  (§5.6).
- The view sent to the UI (`SettingsView`, a specta type in `theos-editor/src/ipc/settings.rs`
  that mirrors `theos-studio`'s plain type) holds: pages, and per setting its definition, its
  values per layer, its effective layer, whether it differs from the default, and its problems. The UI never reads TOML.
- **Changed and reset.** "Changed" means the effective value differs from the default; it drives
  the change counts, the status bar and `@modified`. Reset shows for any value set in a writable
  layer, also when it equals the default, so the line can still be removed.
- **Write scope.** A setting allowed in one layer is always written there; only a setting allowed
  in both follows "Showing: User | Project". Rules are always written to the project file.
- A folder setting's row carries `folder`: `exists`, `missing` or `not_set`. A relative folder is
  `missing` with the problem "use an absolute folder", because the app's working directory is not
  a base the user chose.

### 5.4 Secrets (CE-39.3)

- A `Secret` setting is user-only and is never written to a file. Its value lives in the OS
  credential store under service `theos-editor` and the setting key as the account.
- The view returns only whether a secret is set; the value never crosses IPC back to the UI.
  `secret_set(key, value)` stores it, `secret_clear(key)` deletes it.
- **Whether a secret is set is asked without reading it.** The editor's `Presence` asks the store:
  `get_attributes` on the Windows and Secret Service stores, and a search that loads attributes
  only on the macOS keychain store, whose `get_attributes` falls back to keyring-core's default,
  which reads the secret. The check runs only when the Settings view is built.
- A settings file that does not parse is reported with its line, column and description only;
  the message never quotes the file, so a broken secret line cannot reach the view.
- A secret key found in either settings file is a problem ("API keys live in the OS credential
  store; remove this line"); its value is not read, not logged, not shown in the raw file panel
  (the line shows `= «hidden»`). The masking works on a `toml_edit` copy of the file, so inline
  tables and multi-line strings are masked too; if a value cannot be masked, the panel shows no
  text for that file.
- `theos-editor` chooses the store at start per OS. Without a usable store (a Linux session with
  no Secret Service), the field is disabled with that reason; nothing falls back to a file.
- The first secret is `llm.api_key` on the "LLM endpoint" page, next to `llm.endpoint` (user,
  text). The LLM client (architecture §12) reads both through the settings API when it is built.

### 5.5 The pages P14 fills

| Group · page | Settings | Layers |
|---|---|---|
| Editor · Appearance | `appearance.theme`: Grid Noir · Grid Light · System (default System) | user |
| Content · Validation rules | generated from `rules::all`: every configurable rule with Error · Warning (its allowed severities), every fixed rule and every guardrail listed with its severity and no control | project (`[validate.severity]`) |
| Versioning · Storage | `binaries_root`: folder, with "exists / missing / not set" | user |
| Integrations · Generators | generated (§5.6), read-only | project, part default |
| AI Authoring · LLM endpoint | `llm.endpoint` (text, URL); `llm.api_key` (secret) | user |
| About | version, the three layer paths of this machine | – |

- **Guardrails (CE-39.2).** On the Validation rules page a guardrail (`RuleClass::Guardrail`) is a
  row with its id, "always blocks", and no control at all, so there is no Off and no Warning. The
  write path checks the same thing: `settings_set` refuses any severity for a guardrail or fixed
  rule before it builds a plan, and P06's verdict rejects a project file that lowers one
  (`settings/guardrail`) if a hand edit tries.
- **Rule reset.** A configurable rule set in the project file shows "changed · reset"; reset
  removes its `[validate.severity]` entry through P06 (`settings_rule_reset`), with the same
  refusals as setting it.
- **`git.validate`.** P04 left the mockup's one switch to P14 (P04 ruling, "maps the switch onto
  the three entries or aligns the key"). P14 aligns: the severities are set per rule on the
  Validation rules page, and the Git page's switch is not built (ruling 6).

### 5.6 Generators (CE-39.4)

The Generators page lists the merged `[generators.<id>]` tables: the part defaults under any
project entry with the same id. (Amended by P09, J5: the tables merge key by key over the part
default, the user file and `.theos/settings.toml`, so a project can override only `recipes` as
`docs/generators.md` §2 says; `settings::generators::merged` does it for the page and the
generator registry alike.) The part defaults are a const in `settings/generators.rs`, keyed
by part: `maps` brings `[generators.maps]` exactly as `generators.md` §2 writes it, and only when
the Maps part is enabled. "Linked into this build" is a const list of built-in generator names in
the same file (`theos-maps` today; `theos-studio` gains the dependency with P09, which takes the
list over with its generator registry). Each row shows id, adapter,
`produces`, the layer, and a status worked out without running anything:

| Adapter | Status |
|---|---|
| `builtin` | "built in" when the generator name is linked into this build, else "unknown builtin" |
| `process` | "ready" when `command[0]` is found: a bare name through `which`, a name with a path separator as a file under the project root, an absolute path as that file; else "command not found: …". An empty program is "invalid: empty command" |
| `comfyui` | "configured · checked when used" when `url` parses; no request is sent (G12) |
| anything else, or a missing required key | "invalid: …" |

P09 replaces the status with the result of `describe` when it builds the generator layer; the
row type has a `detail` field for that.

The binaries folder (`binaries_root`) is user-only (§5.2). P05's `user_settings::binaries_root`
becomes a call into the resolver, with the same result and errors, so `theos gen` and the CLI
read the same value.

### 5.7 The theme (CE-39.5)

- `appearance.theme` is user-only. `system` follows `prefers-color-scheme` and changes live when
  the OS changes.
- At start, Rust reads the user layer before the window is shown and passes the theme to the
  page in a plugin's initialization script (`window.__THEOS_THEME__`), so there is no flash of
  the wrong theme. After mount the page asks once more through `settings_theme`, which reads only
  the user layer, so a reload or a later window gets the current theme without building the
  settings view or touching the credential store.
- A change is saved, then broadcast as the Tauri event `settings-changed` to every window; each
  window sets `data-theme` on its root. There is one window today; the event is app-wide, so
  windows that later phases open follow without code of their own.
- **Stages stay Grid Noir.** `src/components/Stage.svelte` wraps a 3D viewport or a map stage and
  sets `data-theme="grid-noir"` on its own element, so the tokens inside resolve to Grid Noir
  whatever the root says. P16, P21 and later phases put their stages in it.

### 5.8 Recent and pinned projects (CE-38.1)

- The state file `editor-state.json` (P11) gains `recent: [{path, name, kind, records,
  opened_at}]` and `pinned: [path]`. P11's `last_project` stays and is the first recent entry. The
  file stays app state, not a setting (P11 ruling 8).
- Opening a project moves it to the top of `recent` with the name, kind and record count it has
  now. At most 20 recent entries; pinned ones are not counted, never dropped and listed only
  under Pinned. Paths are compared in their canonical form (8.3 names and the `\\?\` prefix
  on Windows, `/private/var` on macOS).
- A `game` or `tool` project that is refused on open is still listed under Recent with its tag,
  but never becomes `last_project`, so the next start does not hit the refusal. Removing the
  project `last_project` names, or clearing the list, clears `last_project`.
- One lock serialises every read-modify-write of the state file.
- **Missing.** When Start shows, every listed path is checked: a folder that does not exist, or
  has no `theos.toml`, is a row with "FOLDER MISSING", its path, and Remove instead of Open. It is
  never removed on its own (a drive may come back).
- A row shows the name, kind tag, path, the record count and the time of the last open. Git state
  per row (`main ↑2 · 5 changed` in the mockup) is not shown: it would run git for every row on
  each start (ruling 3).
- Search matches name and path; the filter is All · Content · Game · Tools (by `kind`).
- **Kinds.** A `content` project (or one with no `kind`) opens. A `game` or `tool` project shows
  its tag and "needs the engine extension to open", with no Open button (CE-38.4 for the list;
  P03 left "what a game project does" to P14).

### 5.9 New project and adopt a folder (CE-38.2, CE-38.3, CE-38.4)

The New project panel follows the mockup:

- **Kind:** Content project (selected), Game project (shown, disabled, "later", "needs the engine
  extension"; CE-38.4), From an existing folder.
- **Name, Location** (folder dialog), **Start with** Empty · Tower skeleton (default skeleton),
  **Git** "init repo + first commit" (default on), **Remote** (optional URL), **Parts**: one box
  per part of the registry that a project can enable; parts with `always` are checked and
  disabled. The list comes from the part registry through `start_view`, so a new part needs no
  UI change. The preview "Writes theos.toml" updates as the form changes and is the exact text
  that will be written.
- **Names** are refused when empty, `.` or `..`, holding a path separator, `<>:"|?*` or a control
  character, starting with whitespace, ending in a dot or whitespace, or naming a Windows device
  (`CON`, `NUL`, `COM1`…, with or without an extension), on every OS.
- **What Create writes** into `<location>/<name>/`, which must not exist or be empty. Git is
  looked for before anything is written. Create writes into a sibling temporary folder and
  renames it into place, so a failure leaves nothing; git runs after the rename, and a git
  failure keeps the files and names the folder:
  - always: `theos.toml` in the form of data model §13 (`[project] name, kind = "content",
    schema_version`, `[parts] enabled`), `.theos/settings.toml` (a comment only, as P01 §4.2),
    `.theos/.gitignore` (`cache/`), `.gitattributes` (P01 §4.3);
  - **Tower skeleton** adds the content folders of P01 §4.1 as P20 §4.1 extends them: `world`,
    `people`, `things`, `enemies`, `lore/{topics,truths,beliefs,clues}`, `story/{scripts,quests}`,
    `concepts`, `maps`, `art`, `dialogue`, `canon/formalism`, `tools/comfy/{workflows,pipelines}`,
    every one with an empty `.gitkeep`. `templates/`, `tools/repo_checks/`, folder READMEs,
    `.obsidian`, `.vscode` and CI are not created: they are `tower-of-theos` content, and
    `theos new` works without templates (P05). The test compares the tree with this list;
  - with Git: `git init -b main`, `git remote add origin <url>` when a remote is given, then
    `theos_vcs::stage` of every written file and one raw `theos_vcs` commit ("chore: new theos
    project"). P47's checked commit is not used: it needs an open workspace and the repo lock,
    and a new project has no record to check. Then P05's pre-commit hook is installed, so the
    new repo is guarded like `tower-of-theos`, when the `theos` CLI is found (next to the editor,
    else on `PATH`); otherwise the project is created and a notice says how to install the hook.
    Nothing is pushed.
  - All files are written with LF. Then the project opens.
- **From an existing folder** (CE-38.3): pick a folder. If it has a `theos.toml`, it just opens.
  Otherwise the panel shows Name (the folder's name) and Parts, and Adopt writes only
  `.theos/settings.toml`, `.theos/.gitignore` and, last, `theos.toml`, so a failure halfway
  leaves a folder that can be adopted again. It never changes, moves or
  deletes an existing file; the test hashes every file before and after. No commit is made: the
  user commits from Changes.
- A folder on a synced or streamed drive is not detected (architecture §2 asks for a local disk);
  the panel shows that sentence under Location.
- `[parts] enabled` follows the data model, not the mockup's `[extensions]` (precedence; ruling 1).

### 5.10 The shell

- **No project open → Start** fills the window under the title bar (no rail), as the mockup.
  P11's empty work area ("Open a content project: Ctrl+O") goes.
- **New commands:** `project.new` (New project…, `Mod+Shift+N`), `project.close` (Close project →
  Start), `settings.open` (Settings…, `Mod+,`). They join File and the palette; on macOS
  `settings.open` sits in the app menu instead, as macOS apps do. `project.open` (P11) stays.
- **Settings** opens as the Settings preset of the rail (P11 §6.3). Without a project, Start's
  side nav opens it in the user scope, as a state of the Start screen.
- With unsaved records, Close project and New project first ask to save (P12 §5.7, added when
  P12 merged after P14).
- The Settings screen follows the mockup: the page tree with change counts, the form, the top bar
  (search, `@modified`, "Showing: User | Project", "Open settings.toml" opens the file of the
  shown scope in the OS), the right column (raw file of each layer, "How settings stack", the two
  notes), and the status bar "N changed from default · saved on change".
- **Saving:** every control saves when it changes (text fields on blur or Enter). A refused write
  shows its reason under the control and keeps the old value.

### 5.11 Tests, fixtures and evidence

- **Rust units** next to the code: resolver precedence and allowed layers; `toml_edit` writes
  keep every other byte (proptest over comment and order variants); reset removes empty tables;
  user-file atomic write and a broken user file never overwritten; secrets through the mock store
  never reach a file or a view; generator status per adapter; the state file's recent, pinned
  and missing rules; new project and adopt (tempdir, tree list, hashes before and after, git with
  the `theos-vcs` sandbox).
- **P06 integration:** a project write through `Write` that lowers a guardrail is rejected; one
  that raises a rule is applied (P06's CE-20.1(d) case, reused through the settings API).
- **OS credential store:** a test that stores, reads and deletes a secret in the real store,
  compiled for Windows and macOS only (`#[cfg(any(windows, target_os = "macos"))]`) and run there
  through the `windows` and `macos` labels and the weekly `platforms` run. Linux CI has no Secret
  Service; the Linux store is covered by the mock-store tests and a manual start, listed under
  "Needs Jann".
- **UI** (Vitest and Playwright replay, P11's pattern with recordings): Start with pinned, recent,
  missing, game and tool rows; the New project panel with the game kind disabled and the live
  preview; Settings with a value from each layer and its badge; a guardrail row without a
  control; a secret field that shows "set" and no value; the theme switch flipping
  `data-theme` on the root and leaving a `Stage` on Grid Noir; the no-scroll test (P51) gets the
  Start and Settings layouts.
- **Fixtures:** `crates/theos-studio/tests/fixtures/settings/` (user and project files with
  comments and unknown keys); projects are synthetic and marked so.

### 5.12 How each AC is proven

| AC | Proof |
|---|---|
| CE-38.1 | state-file tests (order, pin, cap, missing); Playwright: pinned, recent and a missing row with Remove |
| CE-38.2 | new-project test: tree equals the list of §5.9 (P01 and P20), `Project::open` and `Workspace::open` succeed with no error finding, git has one commit |
| CE-38.3 | adopt test: `theos.toml` added, every existing file's hash unchanged; a folder that has one opens unchanged |
| CE-38.4 | Playwright: the game kind is visible and disabled; a game row has no Open; the view refuses to create or open a game project |
| CE-39.1 | resolver tests for each layer; Playwright: three values with the badges default, user, project |
| CE-39.2 | view test: no guardrail has a control or an Off; `settings_set` refuses a guardrail; P06 rejects a lowering write |
| CE-39.3 | mock-store tests (no file, no view holds the value); real-store tests per OS |
| CE-39.4 | `binaries_root` refused in the project layer and read from the user layer by the CLI; generator status per adapter; Playwright: the Generators page |
| CE-39.5 | theme tests: user-only, `system` follows the media query, the event updates the root, `Stage` stays Grid Noir |

## 6. Interfaces

### 6.1 From earlier phases

| Phase | What P14 relies on |
|---|---|
| P01, P20 | The trees of P01 §4.1 and P20 §4.1 as the new project's reference |
| P03 | `Project::open`, `kind`, `name`, `[parts] enabled`; `kind` is read, not judged |
| P04 | `rules::all` with classes; the `[validate]` table and the `settings/*` rules; `preview` of a settings change |
| P05 | `user_settings::binaries_root` and `THEOS_CONFIG_DIR`, grown into the layers; `hook install` |
| P06 | `Write` of `.theos/settings.toml` with base, verdict, undo |
| P11 | The shell, the state file, the IPC pattern, the Settings rail entry and placeholder preset, the theme tokens |
| P46, P47 | `theos_vcs::stage` and `commit` for the new project's first commit |
| P51 | The menus from one source, the macOS app menu, the no-scroll test |

### 6.2 For other phases

| Phase | Uses |
|---|---|
| Every phase with a setting | One `Setting` in a page under `theos-studio/src/settings/pages/` (or a new page file plus one line in `PAGES`); reads with `settings::get(key)` (typed) in Rust; the form, badge, reset and storage need no UI code |
| P07, the LLM client | `llm.endpoint` and the secret `llm.api_key` |
| P09 | The Generators page's `detail` field for `describe`; the merged `[generators.*]` tables |
| P13, P47 | The Git page's settings (commit on save, pull on open, push after commit, agent branch prefix) as definitions |
| P16, P21, any stage | `Stage.svelte` keeps Grid Noir |
| P18 | First run starts on Start; the "This machine" panel |

## 7. Risks

- **The Linux CI has no credential store.** Unit tests use the mock store; real-store tests run
  per OS (§5.11).
- **`toml_edit` and a hand-edited file.** A key set as an inline table or a dotted key in
  another table must still be found and changed in place. The proptest covers the three TOML
  spellings of a nested key.
- **P12 in parallel** touches the shell. The shared files get additive changes only (§3).
- **The project file changes on disk** while Settings is open (a pull, an editor). Every
  project write carries a base; a stale write reloads the screen.
- **`keyring` 4 is young** (a split into `keyring-core` and store crates). The plan probes it on
  the pinned toolchain on Windows first; if a store crate fails there, the fallback is
  `keyring` 3's single crate behind the same wrapper.

## 8. Review Focus — inputs most likely to break it

- A user file with CRLF, a BOM, comments between keys, the key as `a.b = 1` vs `[a] b = 1` vs
  `a = { b = 1 }`.
- A project file that lowers a guardrail by hand; a secret pasted into either file.
- `binaries_root` in the project file; a relative `binaries_root`.
- Recent entries for a folder on a removed drive, a folder whose `theos.toml` was deleted, a
  folder renamed while the editor runs, the same project reached through two paths (a junction or
  different case on Windows: paths are compared after `std::fs::canonicalize`, raw if that fails).
- New project into a folder that exists with files, a name with spaces or non-ASCII, a location
  without write access; Adopt on a folder that is already a git repo with uncommitted changes.
- Theme `system` while the OS switches; a second window opened later.
- A generator entry with no `adapter`, an empty `command`, a command that is a relative path.

## 9. Rulings (Claude's calls)

1. Ruling: `theos.toml` uses `[parts] enabled`, as data model §13 and P03 read it; the mockup's
   `[extensions]` and part ids such as `comfy-bridge` are not used — the data model ranks above
   `docs/ui/` — cost if wrong: one table name in the writer. The erratum for the mockup goes to
   "Needs Jann".
2. Ruling: setting definitions live in `theos-studio/src/settings/pages/`, not on the `Part`
   struct — the parts' files stay untouched (P12 in parallel) and a page can serve no part
   (About, Validation rules) — cost if wrong: a field moves.
3. Ruling: recent rows show the record count from the last open, not live git state — git per
   row on every start is slow on a large list — cost if wrong: P46's status call per pinned row.
4. Ruling: "Tower skeleton" is the content folders of P01 and P20 with `.gitkeep` files, without
   READMEs, templates or tool folders;
   "Empty" is the manifest and `.theos/` only — those files are `tower-of-theos` content and
   `theos new` needs no templates — cost if wrong: an embedded copy of the READMEs.
5. Ruling: Adopt writes `.theos/.gitignore` instead of editing the folder's `.gitignore` — CE-38.3
   adds files and changes none — cost if wrong: one line moves to the root file.
6. Ruling: no `git.validate` switch; severities per rule on the Validation rules page — P04's
   ruling left the choice to P14, and one switch over three rules hides which rule blocks — cost
   if wrong: one composite setting.
7. Ruling: the game and tool kinds open nothing without the engine part; both show their tag and
   why — the mockup's tool row opens a sandbox the engine provides — cost if wrong: tool projects
   open as content ones.
8. Ruling: the ComfyUI generator's status sends no request — G12 keeps network opt-in, and the
   ComfyUI adapter is P16's — cost if wrong: a "Check" button later.
9. Ruling: the first secret is `llm.api_key`, user-only — CE-39.3 needs one real secret, and the
   LLM endpoint is the only configured service with a key — cost if wrong: the key moves page.
10. Ruling: Clone from git, Extensions, Learn and Get engine extension are shown disabled with
    "later" — G18 follows the screen, and P11 shows unbuilt parts that way — cost if wrong: none.
11. Ruling: `Mod+,` opens Settings, `Mod+Shift+N` creates a project — the common conventions; the
    P51 test that no keymap entry owns Alt+ an access letter still holds — cost if wrong: two keys.
12. Ruling: a broken user file makes the Settings screen lenient (problem shown, user scope
    disabled) and the CLI's typed getters strict (the P05 error stays) — the screen must stay
    usable to show the fault, and the CLI must not run on a guess — cost if wrong: one branch.
13. Ruling: the new project's first commit is a raw `theos-vcs` commit, then P05's hook is
    installed — P47's checked commit needs an open workspace and lock, and an empty project has
    nothing to check — cost if wrong: the commit opens the workspace first.
14. Ruling: generator part defaults and the built-in generator names are consts in
    `settings/generators.rs` until P09's registry takes them over — `Part` has no field for
    defaults and ruling 2 keeps it so — cost if wrong: P09 moves two consts.

## 10. Left to the builder

- The exact wording of help texts and problems.
- Where the `.gitkeep` list lives (a const list in `new_project.rs`, checked against P01's tree
  by a test).
- The order of pages inside a group.

## 11. Builder check (29 Nov 2026)

A fresh reader planned from this spec and asked five questions; each is answered above:
the skeleton's folder list (§5.9, P01 and P20), where the generator part defaults and the
built-in list live (§5.6), a broken user file (§5.2: the screen is lenient, the CLI getters stay
strict), LF and Create for the project file (§5.2), and the new project's first commit and hook
(§5.9). `rules()` carries no classes; the page uses `rules::all` (§5.3).
