# P51 · Window chrome — implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to
> implement this plan task by task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** the editor's own title bar and menu bar instead of the OS bar (Windows and Linux; inset
traffic lights and the system menu bar on macOS), menus from the one command table and keymap, a
page that never scrolls, window state and a minimum size.

**Architecture:** first a design PR puts the chrome into Theos UI and the reference screens, and
fixes the 1px overflow that makes the page scroll. Then the build:
- Tauri's platform config files make the window frameless on Windows and Linux, and inset on
  macOS;
- Svelte components draw the title bar, the menu bar and the window controls from Theos UI
  classes;
- a menu model in TypeScript is built from the command table, and drives the in-window menu bar
  and, through one IPC command, the native macOS menu;
- two Tauri plugins add the snap-layout flyout and window state.

**Tech stack:** Tauri =2.12.5, `tauri-plugin-snap-layout` =1.0.9 (Windows only),
`tauri-plugin-window-state` =2.5.0, tauri-specta, Svelte 5, Vitest, Playwright.

**Spec:** `docs/specs/phases/P51-window-chrome.md` (merged #72). Its proposal:
`docs/ui/proposals/P51-window-chrome.html` and `README.md`.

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

From the spec, binding on every task:
- **One source:** menu labels and keys only from `commands.ts` and `keymap.ts`; no key combination
  outside `keymap.ts`.
- **Tokens only;** no class or token the design system does not define (CE-84.5).
- **No unsafe code** in our crates; no `#[allow]`; no unwrap/expect outside tests.
- **Window behaviour per OS lives in the Tauri platform config files,** not in `cfg` code where
  config can do it.
- **Protected paths** (`design/**`, `docs/**` except plans and status) change only in Part A's
  design PR.

## Review Focus

1. **Alt held with a letter that the keymap owns** runs the keymap's command. Alt pressed and
   released alone focuses the menu bar, and Alt+ an access letter opens that menu. Test in
   Task B4.
2. **A window at exactly 1024 × 640, maximized, then half-snapped** never makes the page scroll.
   Test in Task B6 (the sizes list).
3. **A double-click on a menu label or a window control** does not maximize; one on the
   breadcrumb does. Test in Task B3.
4. **A window-state file from before P51 (`decorated: true`) or a corrupt one** never brings the
   OS bar back and never fails the start. Test in Task B2.
5. **macOS Cmd+W** closes a tab, not the window, and a key shown in the native menu never runs
   its command twice. Test in Task B5.

---

## Part A — the design PR (`docs/p51-window-chrome-design`, worktree `.worktrees/P51-design`)

Title `docs(design): the window chrome of Theos UI (docs)`. It touches `design/**` and `docs/ui/**`,
waits for Jann and merges before Part B's PR.

### Task A1: Theos UI gains the chrome

**Files:**
- Modify: `design/theos-ui/tokens.css`, `design/theos-ui/tokens.json`,
  `design/theos-ui/components/bundle.css`, `design/theos-ui/README.md`
- Create: `design/theos-ui/components/TitleBar/` (README, preview HTML), `MenuBar/`,
  `WindowControls/` (each README plus preview), as the other component folders are laid out
- Test: a Playwright check in a scratch script, not committed: render each preview in both
  themes and measure contrast and the row heights

**Interfaces:**
- **Produces** (the names the build uses):
  - tokens: `--w-winctl` 46px, `--w-macos-inset`, `--h-resize-edge` 4px, the menu sizes the
    proposal README lists, `--w-scrollbar`, `--scrollbar-track`, `--scrollbar-thumb`,
    `--scrollbar-thumb-hover`, `--scrollbar-thumb-active`;
  - classes: `tu-titlebar--frameless`, `tu-titlebar--mac`, `tu-titlebar__drag`, `tu-menubar`,
    `tu-menubar__item`, `tu-menu`, `tu-menu__item`, `tu-menu__keys`, `tu-menu__sep`,
    `tu-menu__sub`, `tu-winctl`, `tu-winctl__btn` with `is-close`, and the states `is-open`,
    `is-focused`, `is-disabled`.

- [ ] **Step 1:** Carry the proposal's tokens and classes
  (`docs/ui/proposals/P51-window-chrome.html` and `README.md`) into `bundle.css` and the token
  files, for both themes.
- [ ] **Step 2:** Fix the 1px overflow with `box-sizing: border-box` on `.tu-statusbar` and
  `.tu-titlebar`.
- [ ] **Step 3:** Style the scrollbars inside `tu-shell` with `::-webkit-scrollbar` and the
  tokens, and reset `scrollbar-color` and `scrollbar-width` there (Chromium ignores
  `::-webkit-scrollbar` while they are set).
- [ ] **Step 4:** Replace ▢ with □ (U+25A1) everywhere in the design system; restore is ▫
  (U+25AB).
- [ ] **Step 5:** Add the README sections:
  - the title bar per OS;
  - the menu bar and its keyboard model;
  - the window controls, including the 4px resize edge and the snap-layout child window;
  - the scrollbars;
  - "the page never scrolls", with the box-sizing rule for every component that has a border
    and a fixed height.
- [ ] **Step 6:** Render each component preview in both themes. Check that text is 4.5:1 and
  icons and borders 3:1, except disabled items and redundant `textMute` text.
- [ ] **Step 7:** Commit `docs(design): theos ui window chrome, menus and scrollbars`.

### Task A2: the reference screens

**Files:**
- Create: `docs/ui/screens/00-chrome.html` (the proposal, promoted, without the review captions),
  with `00-chrome.png` and `00-chrome-light.png`
- Modify: every `docs/ui/screens/NN-*.html` that has a `tu-titlebar`, and their PNGs (both
  themes); `docs/ui/README.md` (the table row for 00, and a note that every screen shows the
  Windows and Linux chrome)
- Delete: `docs/ui/proposals/` (it is promoted)

- [ ] **Step 1:** Promote the proposal to `00-chrome.html`, following the spec's settled points:
  - Help holds only About;
  - Alt+ an access letter opens its menu;
  - Edit's items are disabled.
- [ ] **Step 2:** Give every reference screen the new frameless title bar row: the mark, the
  menus, the breadcrumb and the controls. Remove the separate OS-like title. Keep the toolbar
  row.
- [ ] **Step 3:** Re-render every PNG in both themes with the screens' own render script (see
  `docs/ui/README.md`). Check that no screen scrolls at 1440 × 900 (`scrollHeight` equals the
  viewport).
- [ ] **Step 4:** Commit `docs(ui): the window chrome on every reference screen`.
- [ ] **Step 5:** Run the gate (docs only: `commit-msg`), push once, and open the PR with the
  template, listing the protected paths. Leave it for Jann.

---

## Part B — the build (`phase/P51-window-chrome`, worktree `.worktrees/P51-window-chrome`)

Starts after Part A merged (`git merge origin/main`), so the build uses only what the design
describes.

### Task B1: snap-layout feasibility (the go/no-go of CE-84.1)

**Files:**
- Modify: root `Cargo.toml` (`tauri-plugin-snap-layout = "=1.0.9"` in workspace deps),
  `crates/theos-editor/Cargo.toml` (`[target.'cfg(windows)'.dependencies]`),
  `crates/theos-editor/src/lib.rs` (register on Windows)
- Create: `crates/theos-editor/src/snap.rs` (cfg windows: the plugin setup and the button rect)
- Test: `crates/theos-editor/tests/snap.rs` (cfg windows: the plugin is registered and the
  button rect is the second 46px slot from the right, full row height)

- [ ] **Step 1:** Read the plugin's source and README in the cargo registry: how to give it the
  button's rect, DPI handling, and its licence. Check it builds with Tauri 2.12.5 under
  `cargo deny` (MIT; record any new advisory).
- [ ] **Step 2:** Write the failing test of the registration and the rect. Implement `snap.rs`.
- [ ] **Step 3:** Manual check on Windows with a minimal HTML button in the real app (`pnpm --dir
  editor-ui app` on a fixture copy) at 100 %, 125 % and 150 % scaling:
  - hovering maximize shows the flyout;
  - a click maximizes;
  - a click on minimize and close still works.

  Take screenshots into the scratchpad.
- [ ] **Step 4:** If the flyout cannot be made to work, STOP. Record it in the ledger and report
  to the controller: CE-84.1 is then an AC that cannot be met, which goes to Jann.
- [ ] **Step 5:** Commit `feat(editor): the windows snap-layout flyout`, with `Refs: CE-84.1`.

### Task B2: the window per OS, capabilities, window state, minimum size

**Files:**
- Modify: `crates/theos-editor/tauri.conf.json` (`minWidth` 1024, `minHeight` 640),
  `capabilities/main.json`, `src/lib.rs`, root and crate `Cargo.toml`
  (`tauri-plugin-window-state = "=2.5.0"`)
- Create: `crates/theos-editor/tauri.windows.conf.json`, `tauri.linux.conf.json`,
  `tauri.macos.conf.json`; `src/window_state.rs`
- Test: `crates/theos-editor/tests/window.rs`

**Interfaces:**
- Produces: `window_state::flags() -> tauri_plugin_window_state::StateFlags`, which is
  `StateFlags::all() - StateFlags::DECORATIONS`.

- [ ] **Step 1: Failing tests** (`// AC: CE-84.1` or `CE-84.4` as marked):
  - `platform_configs_hold_the_chrome` (CE-84.1):
    - parse each platform file with `serde_json`;
    - Windows and Linux: `decorations == false` and `shadow == true`;
    - macOS: `decorations == true`, `titleBarStyle == "Overlay"`, `hiddenTitle == true`, and a
      `trafficLightPosition` is set;
  - `minimum_size_is_1024_by_640` (CE-84.4);
  - `capabilities_are_exactly_the_listed_ones` (CE-84.1): the permission list equals
    `dialog:allow-open`, `core:event:allow-listen`, `core:event:allow-unlisten`,
    `core:window:allow-start-dragging`, `core:window:allow-minimize`,
    `core:window:allow-toggle-maximize`, `core:window:allow-close`,
    `core:window:allow-is-maximized` and `core:window:allow-internal-toggle-maximize`, plus the
    resize and maximize events the restore glyph needs (name them exactly in the test);
  - `window_state_never_restores_decorations` (CE-84.4): `flags()` lacks DECORATIONS and holds
    SIZE, POSITION and MAXIMIZED;
  - `a_corrupt_or_old_state_file_starts_cleanly` (Review Focus 4): with the mock runtime and a
    state file holding `decorated: true` or garbage in the plugin's folder, the app builds and
    the window stays undecorated.
- [ ] **Step 2:** Run them and see them fail. Then implement the files, and register the plugin
  with `flags()` in `builder_with`.
- [ ] **Step 3:** Run clippy and nextest for theos-editor in both feature states. Expected:
  PASS.
- [ ] **Step 4:** Commit `feat(editor): a frameless window with state and a minimum size`, with
  `Refs: CE-84.1, CE-84.4`.

### Task B3: the title bar and window controls

**Files:**
- Modify: `editor-ui/src/shell/TitleBar.svelte`, `Shell.svelte`,
  `editor-ui/src/lib/ipc/` (window calls)
- Create: `editor-ui/src/shell/WindowControls.svelte`, `editor-ui/src/lib/ipc/window.ts`
  (`minimize()`, `toggleMaximize()`, `close()`, `onMaximizedChange(cb)`, `isMaximized()`),
  `e2e/chrome.spec.ts`
- Modify: `e2e/support/replay.ts` (answer the window plugin's commands, record calls)

**Interfaces:**
- Consumes: `app.os` (P11), the Part A classes.
- Produces: `TitleBar` with props `{ os, menus }`. It sets `data-os` on the shell root.

- [ ] **Step 1: Failing page tests** (`// AC: CE-84.1`):
  - `os = windows`:
    - the title bar has the `tu-titlebar--frameless` class, the mark, `.tu-menubar`, the
      breadcrumb inside `[data-tauri-drag-region]`, the pip, and three `.tu-winctl__btn`
      (− □ ✕);
    - clicking them calls minimize, toggle-maximize and close, in the replay log;
    - after a "maximized" event the middle glyph is ▫;
    - the mark, the menu labels and the controls carry no drag attribute (Review Focus 3);
  - `os = macos`: `tu-titlebar--mac`, no `.tu-menubar`, no `.tu-winctl`, the inset spacer
    present;
  - `os = linux`: the same as Windows.
- [ ] **Step 2:** Run them and see them fail. Implement the components with the Part A classes
  only.
- [ ] **Step 3:** Run all ui commands (`cargo xtask ui`). Expected: PASS.
- [ ] **Step 4:** Commit `feat(ui): the theos title bar and window controls`, with
  `Refs: CE-84.1`.

### Task B4: the menu model and the in-window menu bar

**Files:**
- Modify: `editor-ui/src/lib/commands.ts` (new `app.quit`, `help.about`, `edit.undo`,
  `edit.redo`, `edit.cut`, `edit.copy`, `edit.paste`), `editor-ui/src/lib/keymap.ts` (`Mod+Q`
  for `app.quit`)
- Create: `editor-ui/src/lib/menus.ts`, `editor-ui/src/shell/MenuBar.svelte`, `Menu.svelte`,
  `About.svelte`, `tests/menus.test.ts`, `tests/menubar.test.ts`

**Interfaces:**
- Produces:
  - `type MenuEntry = { kind: 'command'; id: CommandId } | { kind: 'separator' } | { kind: 'submenu'; label: string; items: MenuEntry[] }`;
  - `menus: ReadonlyArray<{ id: string; label: string; accessKey: string; items: MenuEntry[] }>`,
    the table of spec §5.4;
  - `resolve(menus, os, project): ResolvedMenu[]` (labels, keys as display text and as Tauri
    accelerators, `enabled`, `phase`);
  - `MenuBar` with props `{ menus: ResolvedMenu[] }`.

- [ ] **Step 1: Failing Vitest tests** (`// AC: CE-84.2`):
  - every command entry is a key of `commands`;
  - every key comes from `keysOf`;
  - no command appears twice across menus;
  - every disabled entry has a `phase`;
  - Edit's five commands are disabled with phase P12 and have no keys;
  - Help is only `help.about`;
  - no keymap entry is Alt+ an access letter;
  - `resolve` gives `Ctrl+Q` on windows and `⌘Q` on macos, and the accelerator `CmdOrCtrl+Q`.
- [ ] **Step 2: Failing keyboard-model tests** (`menubar.test.ts`, `// AC: CE-84.2`):
  - Alt pressed and released focuses File, and F10 does too;
  - Left and Right move;
  - Down, Enter and Space open;
  - Up and Down move inside a menu;
  - Right opens a submenu and Left closes it;
  - a letter jumps to its item;
  - Esc closes and restores the focus;
  - Alt+F opens File;
  - Alt+ a key the keymap owns runs that command and does not focus the menu bar (Review
    Focus 1);
  - a disabled item does nothing.
- [ ] **Step 3:** Run them and see them fail. Implement:
  - `menus.ts`;
  - the menu components, with roles `menubar`, `menu` and `menuitem` and `aria-disabled`;
  - `About.svelte`, a popover with version and licence from `app_info`;
  - the commands;
  - the Shell's key listener for Alt and F10.
- [ ] **Step 4: Page tests** (`e2e/chrome.spec.ts`, `// AC: CE-84.2`):
  - a click on File opens it and a click on Quit calls close;
  - the keyboard path Alt, Right, Down, Enter runs a View command;
  - keys show as Ctrl on windows;
  - the palette still lists every command.
- [ ] **Step 5:** Run `cargo xtask ui`. Expected: PASS.
- [ ] **Step 6:** Commit `feat(ui): menus from the command table and the in-window menu bar`,
  with `Refs: CE-84.2`.

### Task B5: the native macOS menu from the model

**Files:**
- Modify: `crates/theos-editor/src/menu.rs` (replace the hard-coded `MENU` with a menu built
  from a `MenuModel`), `src/ipc/` (new command `menu_set`), `src/lib.rs`; bindings and
  recordings regenerated
- Modify: `editor-ui/src/lib/state/` (send the model at start and on project open, and on macOS
  run commands from the `menu` event), `Shell.svelte` (on macOS skip the keys the native menu
  owns)
- Test: `crates/theos-editor/tests/menu.rs`, `editor-ui/tests/native-menu.test.ts`

**Interfaces:**
- Produces:
  - `MenuModel { menus: Vec<MenuView> }` and `MenuView { id, label, items: Vec<MenuItemView> }`,
    where `MenuItemView` is `Command { id, label, accelerator: Option<String>, enabled }`,
    `Separator` or `Submenu { label, items }`, all specta-typed;
  - `menu_set(model: MenuModel) -> Result<(), IpcError>`;
  - the event `menu://command` with payload `{ id: String }`.

- [ ] **Step 1: Failing Rust tests** (`// AC: CE-84.2`), on every OS through the model type:
  - `plan(model)` returns the menu tree Rust would build:
    - the app menu (About→`help.about`, Hide, Hide Others, Show All, Quit→`app.quit`);
    - Tauri's built-in Edit;
    - File, View, Go and Help from the model, without `app.quit`, `help.about` and `edit.*`;
  - Close tab has no accelerator (Review Focus 5);
  - ids equal command ids;
  - `menu_set` on a non-macOS OS returns Ok and builds nothing.
- [ ] **Step 2: Failing Vitest tests:**
  - the model sent equals `resolve(menus, 'macos', project)`;
  - it is sent again on project open;
  - on macOS a key the native menu shows is skipped by the Shell listener, so its command runs
    once (Review Focus 5);
  - Cmd+W still closes a tab.
- [ ] **Step 3:** Implement. Build the native menu only under `cfg(target_os = "macos")` in
  `install` and `menu_set`; the pure `plan` is tested everywhere.
- [ ] **Step 4:** Regenerate the bindings and recordings. Run nextest, clippy (both feature
  states) and `cargo xtask ui`.
- [ ] **Step 5:** Commit `feat(editor): the native macos menu from the menu model`, with
  `Refs: CE-84.2`.

### Task B6: the page never scrolls

**Files:**
- Modify: `editor-ui/src/app.css` or `main.ts` (`html, body { height: 100%; margin: 0 }`, the
  shell fills the window), any component the tests find overflowing
- Create: `e2e/no-scroll.spec.ts`; `tests/design-coverage.test.ts`

- [ ] **Step 1: Failing page tests** (`// AC: CE-84.3`):
  - at 1024 × 640, 1280 × 720, 1440 × 900, 1920 × 1080 and 1024 × 1200, and in each state:
    - states: the Codex with the long fixture record open, every placeholder layout, the
      palette open, the File menu open, and the View menu with its Layout submenu open;
    - `document.documentElement.scrollHeight === clientHeight`, and the same for widths and for
      `body`;
    - no element's bounding box ends outside the viewport, popovers included;
  - the list of layouts is read from `presets`, so a new preset is tested without an edit
    (Review Focus 2).
- [ ] **Step 2:** Run them and see them fail if anything overflows. Fix the overflow at its
  cause; never with `overflow: hidden` on the page.
- [ ] **Step 3: CE-84.5 test** (`tests/design-coverage.test.ts`, `// AC: CE-84.5`):
  - collect every `tu-*` class and every `var(--…)` that the Svelte components and CSS of
    `editor-ui/src` use;
  - assert each is defined in `design/theos-ui/tokens.css` or `components/bundle.css`.
- [ ] **Step 4:** Run `cargo xtask ui`. Expected: PASS.
- [ ] **Step 5:** Commit `feat(ui): the page never scrolls, and only design system classes`,
  with `Refs: CE-84.3, CE-84.5`.

### Task B7: evidence and the whole gate

- [ ] **Step 1: Manual run on Windows 11** (`pnpm --dir editor-ui app` on a fixture copy). Take
  screenshots into the scratchpad, in both themes (the theme set in `index.html` for the shot
  and reverted):
  - frameless window;
  - drag, double-click;
  - resize from each edge;
  - Aero Snap;
  - the snap-layout flyout;
  - each menu open;
  - Alt and F10;
  - minimum size;
  - window state after a restart (size, place, maximized).
- [ ] **Step 2:** Set P51 to `pr-open` in `docs/status.md` (scope `docs`). Under "Needs Jann":
  the manual starts on macOS and Linux.
- [ ] **Step 3:** Run the final review loop (CLAUDE.md), then `cargo xtask gate` on Windows and
  `cargo xtask ac-trace --phase P51`. Expected: every check passes, and every CE-84 AC has a
  passing test.
- [ ] **Step 4:** Push once and open `feat(ui): window chrome (P51)` with the labels `windows`
  and `macos`, the screenshots and every ruling. Enable auto-merge (no protected path).
