# P12 · Manuscript editor — phase spec

Status: approved (#81) · built in #91 · as built (this erratum, 1 Dec 2026) · repo of the build:
`theos-editor`
Source: `docs/specs/00-umbrella.md` §3 P12, as of umbrella version 9. Scope and acceptance
criteria come from there; this spec decides how. The component is fixed by decision 0001
(CodeMirror 6, live preview).

## 1. Goal

After P12, Jann edits records in the Codex. The record window gets Write and Source mode beside
P11's Read mode. Write mode is a live preview: the Markdown under the caret shows raw, and
everything else looks like screen 01, with link chips, voice blocks, note and design callouts and
beat rows. Source mode shows the whole file raw. Typing `[[` suggests the ids that fit at that
place. A dangling link and a developer word in a voice block show as errors while he types. The
side panel's front matter becomes editable. Ctrl+S (Cmd+S) saves through P06's command layer.
After a save, undo carries on with P06's command undo. A file changed outside the editor reloads
a clean tab and offers a merge for a dirty one.

P12 builds on P11's shell and Codex (#67) and P51's window chrome (#77). P14 changes `editor-ui/`
in parallel. P12 therefore keeps its changes to shared shell files (the keymap, the command
table, the menus, the toolbar, the shell's layout) small and additive (§5.13).

## 2. Acceptance criteria (verbatim from the umbrella)

**CE-34 Manuscript editor core** (on the component chosen in P10)
- CE-34.1 Saving leaves untouched bytes identical.
- CE-34.2 An external change reloads a clean record and offers a merge for a dirty one.
- CE-34.3 Field undo hands over to command undo on save.

**CE-35 Link chips, autocomplete, callouts**
- CE-35.1 `[[` suggests ids of the kinds allowed at that place.
- CE-35.2 A dangling link shows as an error.
- CE-35.3 Voice blocks render in the in-world style and flag developer words inline; note and
  design callouts render with their own look.

## 3. Scope

**Goals**
- `editor-ui/src/parts/codex/editor/`: the CodeMirror 6 editor of Write and Source mode, with
  its decorations, widgets, the `[[` popover, inline findings, the history handover and the merge
  view (§5.2–§5.9).
- `editor-ui/src/parts/codex/`: an editable side panel for the front matter (§5.6), and the
  record window's mode switch and dirty state.
- `theos-content`: one public function that gives the links of a parsed record with their slots
  (`links_with_slots`), lifted from P03's `pub(crate)` row builder (`index::rows`) without a
  second copy (§5.4).
- `theos-studio`: a `draft` module (checking unsaved text, link suggestions, front-matter patches
  on text, the three-way merge; §5.10) and a file watcher (§5.8).
- `crates/theos-editor`: the IPC commands of §5.11, the watcher's event, and the macOS and Linux
  webview settings for spell check and text substitution (§5.12).
- Byte tests that port P10's method to `editor-ui/` (§5.14).

**Non-goals**
- New record (P06 `Create`). The toolbar button stays disabled. Its phase is still open, and
  status.md lists it under "Needs Jann" (§9, ruling 14).
- Renaming a record from the editor (P06 `Rename`): an `id` edit in the side panel is refused
  with a hint, because a rename moves files and rewrites links (§5.6).
- Comments on text (P19, decision 0002). P12 keeps positions as file offsets, so P19 can add
  them.
- Scripts' own screen and the beat editor of screen 04 (P15). P12 edits beats in Write mode with
  P11's beat row.
- Changes, diffs of commits and pull conflicts (P13). P13 may reuse P12's merge view (§6.3).
- Settings, a spell-check language setting and the theme switch (P14).
- Find and replace inside a record. CodeMirror's search panel is not wired.

**Anti-goals** (P12 fails if any of these holds, even with every test green)
- The editor writes a byte it did not mean to: a save changes a byte outside the edited ranges,
  or touches the front matter when only the body changed (G5).
- A copy of a P03 or P04 rule, or of P02's grammar, in TypeScript. Links, slots, findings and
  front-matter rows come from Rust. CodeMirror's Lezer parser is used for display only (decision
  0001).
- A save that bypasses P06 (`run`), or an undo that writes anything but P06's exact bytes.
- A merge that overwrites the disk version, or the user's unsaved text, without the user choosing
  it.
- A key combination outside the one keymap, a colour or size outside the Theos UI tokens, or an
  `invoke` outside `src/lib/ipc/` (P11's anti-goals still hold).
- `textMute` for text that carries meaning: front matter, raw source lines, the beat row's
  "+ add" (status.md, P11 entry: 2.68 contrast on `panel`, where `textDim` gives 5.56).

## 4. Decisions

### 4.1 Decided by Jann (29 Nov 2026)

- **Body and front matter.** P12 edits the body (Write and Source mode) and the front matter in
  the side panel. New record stays for later.
- **Live checking from Rust.** Unsaved text is checked while Jann types: a debounced IPC call runs
  P03's and P04's real rules on the text through the index's preview, which rolls back and writes
  nothing. Its findings show inline with their spans (§5.5).
- **A three-way merge with a compare view** for a dirty record changed on disk. The base is the
  text at the last load or save, mine is the buffer and theirs is the disk. Changes that do not
  overlap merge on one click. Overlaps open a side-by-side view in which each chunk is picked
  (§5.9).
- **A link shows raw under the caret.** Like Obsidian's live preview: a chip shows its raw
  `[[id|text]]` while the caret or a selection touches it, and Mod+click opens the target. This
  replaces P10's atomic chips (decision 0001, "Editing an existing link"); CE-35 does not ask for
  atomic chips.

### 4.2 From earlier phases (not reopened)

- CodeMirror 6, the Markdown source text as the document, decorations and widgets over it
  (decision 0001). The versions researched were `@codemirror/view` 6.43.15, `state` 6.7.6,
  `commands` 6.11.1, `language` 6.13.1 and `@lezer/markdown` 1.8.1. The plan pins the newest
  release that is at least two weeks old and re-runs the byte tests on it (§5.14).
- P11's Read mode stays. It is drawn from Rust's block tree (P11 ruling 4). Write mode's widgets
  mount P11's components: `LinkChip`, `VoiceBlock`, `Callout`, `BeatRow`, `Spoken` and `Note`
  (P11 §6.3).
- Saves are P06's `Write` with the base that was read. Undo is `Scope::Record` (P06 §6.2). A file
  that changed on disk fails with `Stale`. A save that introduces an error is `Rejected`, and
  guardrails always reject (G8, P06 §5.5).
- A CRLF record is saved with LF (P02 CE-09.4, P06 §5.3: the one exception to G5 Jann has made).

### 4.3 Approaches considered

| Question | Chosen | Not chosen, and why |
|---|---|---|
| Errors in unsaved text | live, from Rust's preview (Jann) | on save only: the marks would lag behind the text, and CE-35.2 reads as "while editing" |
| Merge for a dirty record | three-way via `git merge-file`, plus `@codemirror/merge` for overlaps (Jann) | pick a side and compare: no automatic merge, so every outside change to an open record costs a manual pass |
| Editing a link | raw under the caret (Jann) | atomic chips: a link could only be changed in Source mode or by typing it again |
| Front-matter edits | patched into the buffer by Rust's span patcher, saved with the body by Ctrl+S, undone by the editor's history | one P06 `Patch` per field edit: two dirty states (written fields, unsaved body), a base that moves under the open buffer, and field undo that is already command undo. One buffer keeps "Ctrl+S writes files" (architecture §7). |
| Slot at the caret for `[[` | Rust parses the draft and names the slot (`Slot::targets`) | the prefix of the line in TypeScript (P10's prototype): a second grammar of attribute lines, voice titles and front matter in the UI |
| Front matter in Source mode | shown, protected (read-only); edited in the side panel | editable in Source: undo and redo would need a filter, a risk decision 0001 names, and the span patcher would no longer own the front matter |
| Three-way merge | `git merge-file` through `theos-vcs` (G6) | `diffy::merge`: a second merge algorithm beside git's, whose conflicts P13 will show; a TypeScript diff3: merge logic in the UI |
| File watcher | `notify` with `notify-debouncer-full` in Rust | the focus sync of P11: it misses changes while the window has the focus, which is when an agent or a terminal writes |

## 5. Design

### 5.1 Parts, and the tool or crate each one uses

| Part | Where | Crate or tool | Our code, and why |
|---|---|---|---|
| Editor | `editor-ui/src/parts/codex/editor/` | `@codemirror/view`, `state`, `commands`, `language`, `@lezer/markdown`, `@codemirror/lang-markdown` | Extensions ported from P10's prototype (§5.2); no import from `research/` |
| Compare view | same | `@codemirror/merge` (its `MergeView`) | The merge flow (§5.9) |
| Enter in callouts and lists | same | `insertNewlineContinueMarkup` of `@codemirror/lang-markdown` | A probe with our Markdown setup (§7) |
| Draft check | `theos_studio::draft::check` | P03's `Index::preview`, P02's body and front-matter model, P04's rules | Mapping the preview to a `Draft` view (§5.5) |
| Link suggestions | `theos_studio::draft::suggest` | P02's parser, `theos_content::links_with_slots` (P03's slot logic, made public), `Slot::targets`, P03's records | Closing the typed link, the hits (§5.4) |
| Front-matter patch on text | `theos_studio::draft::patch` | P02's `Record::patch`, `PatchOp`, `KindSpec::order` | none beyond the call |
| Three-way merge | `theos_studio::draft::merge`, a new `theos_vcs::merge_file` | `git merge-file -p --diff3` through `theos-vcs`'s `Git` runner, `tempfile` | Temp files, exit code to result (§5.9) |
| Offsets | `theos_studio::draft` | `theos_content::text::utf16` (P02) | Byte spans to UTF-16 offsets for CodeMirror |
| Watcher | `theos_studio::watch` | `notify`, `notify-debouncer-full` | Path filter and the event (§5.8) |
| Save, undo, redo | `theos-studio` `command` (P06) | – | IPC maps only |
| IPC | `crates/theos-editor/src/ipc/record.rs` (new) | `tauri-specta` (P11) | Thin maps (§5.11) |
| Webview settings | `crates/theos-editor/src/webview/` (new, per OS) | Tauri `with_webview`, `objc2` crates where Tauri already pulls them (macOS), `webkit2gtk` (Linux) | Spell check on, substitutions off (§5.12) |
| Byte tests | `editor-ui/e2e/bytes/` | Playwright 1.65.1, P10's corpus copied as fixtures | The oracle method (§5.14) |

New dependencies, pinned to the newest release that is at least two weeks old: `notify`,
`notify-debouncer-full` (Rust); `@codemirror/view`, `state`, `commands`, `language`,
`lang-markdown`, `merge` and `@lezer/markdown` (UI). The licence report of `deny` and P11's UI
licence check cover them. `@codemirror/merge` was researched (6.12.3) but not used in P10, so
the plan checks its licence (MIT) and size.

### 5.2 The editor

One CodeMirror `EditorView` per open record tab. It is created when the tab first leaves Read
mode and kept while the tab is open, so text, selection, scroll and history survive switching
tabs and modes.

- **The document** is the record's whole file as LF text, from `record_open` (§5.11), with its
  base. CodeMirror's line separator stays `\n`, and the document is never trimmed or normalised.
- **Modes** are a `Compartment` swap in the same view, so text, history and selection carry over
  (decision 0001):
  - **Write**: the live-preview extensions of §5.3. The front matter is hidden behind a one-line
    widget ("front matter · 7 fields · edit in the panel"), which is also an atomic range.
  - **Source**: no preview decorations. The whole file shows raw in the manuscript font, and the
    front matter shows dimmed (`textDim`) and protected.
  - **Read**: P11's Svelte view. Over a dirty buffer it draws the buffer's block tree from the last
    draft check (§5.5), so Read shows what Write shows.
- **Front-matter guard**: a `transactionFilter` drops a change inside the front matter and moves
  a change that crosses into it to the body's start. This covers select-all and type, paste,
  delete at the body start and an insertion at offset 0, which `changeFilter` lets through
  (decision 0001). The panel's patches (§5.6) and reloads (§5.8) carry an annotation that lets
  them through.
- **Keymap**: the app's keymap (`keymap.ts`) is mapped into a CodeMirror `keymap.of` inside a
  compartment. CodeMirror's defaults stay for text editing (arrows, selection, indentation). Where
  a default and the app's table share keys, the app's table wins. A Vitest test checks that every
  app key that reaches the editor resolves to the app's command.
- **Spell check**: `spellcheck="true"` and `lang="en"` on the content through
  `contentAttributes`. Every widget host, raw attribute line, raw callout title, link (raw or chip)
  and the front matter in Source mode carry `spellcheck="false"`, through line and mark
  decorations. P10's test missed the raw lines (decision 0001), so P12's test reads them too.
- **Viewport**: CodeMirror draws only what is visible, so the page tests scroll before reading or
  acting off the caret (P10's scroll-aware pattern).

### 5.3 Live preview (Write mode)

Ported from P10's CodeMirror adapter (`research/P10-prose-editor/app/src/adapters/codemirror/`),
with the changes below. A view plugin hides markers on lines no selection touches, and shows them
raw on lines it does.

- **Links** (`[[id]]`, `[[id|shown]]`, `[[id#fragment|shown]]`): off the caret, a
  `Decoration.replace` widget mounts `LinkChip` with the target from the last draft check (§5.5).
  On a line whose link range a selection touches, the raw text shows and the chip's atomic range
  is left out (Jann, §4.1).
  - Mod+click on a chip opens the target. A plain click puts the caret into the link, which then
    shows raw.
  - Backspace right after a chip deletes one character into the raw link, as on any raw text: the
    chip turns raw because the caret now touches it.
  - A link inside inline code or a code block is no link (P02) and gets no chip.
- **Voice blocks** (`> [!voice] …`): the callout's lines get the in-world style, a line
  decoration with P11's `Spoken` classes. Off the caret, the head line is a widget mounting the
  voice head of `VoiceBlock` (speaker chip, lens, "by"). Under the caret the head line shows raw,
  with its links as chips when the caret is not on them (§5.3 Links).
- **Note and design callouts** (`> [!note]`, `> [!design]`, and the `Design note:` line the data
  model allows): line decorations with `Note`'s look and a widget head. Decision 0001 found that
  `Design note:` got no style in the prototype; P12 styles it.
- **Beats** (script bodies): a beat heading's attribute lines draw as P11's `BeatRow` block widget
  from a state field, off the caret. Under the caret the lines show raw. As built, the row is
  display-only: P11's `BeatRow` has no editor, so a beat line is edited raw under the caret until
  P15's beat editor. The state field rescans only the changed lines' beats, not the whole body
  (decision 0001: the full rescan cost).
- **Other Markdown**: headings and emphasis as in P10. P12 adds block quotes, Markdown links and
  autolinks (shown as text with the URL, never fetched: G12), inline code, lists, code blocks,
  tables and thematic breaks, by hiding Lezer's `QuoteMark`, `LinkMark`, `URL`, `CodeMark`,
  `HeaderMark` and similar marks off the caret, with line and mark classes. The look is the
  manuscript register of P11's Read mode.
- **Enter** in a callout and a list continues the markup (`> `, `- `, `1. `) through
  `insertNewlineContinueMarkup`. On an empty continued line it ends the block. P12 probes this with
  our Markdown setup first (§7).

### 5.4 `[[` suggestions (CE-35.1)

- A state field follows a typed `[[query` up to `]]`, `|`, `#` or a line end. Escape, or the caret
  leaving the range, closes it.
- On each query change (debounced ~80 ms) the UI calls
  `record_suggest(path, text, offset, query)`. Rust closes the typed link in a copy of the text
  (`[[query` becomes `[[query]]`, since a half-typed link is no link to the parser), parses it with
  P02's parser, takes the link at the offset from `theos_content::links_with_slots` (the slot logic
  P03's index already uses, made public, not copied) and returns the slot's label, its allowed
  kinds and up to 20 hits:
  - a front-matter field, a lens entry, a beat attribute, a voice speaker or belief, a note's
    `version` or `resolved-by`: `Slot::targets` names the kinds;
  - prose (a mention) allows every kind;
  - the hits are records of those kinds whose id or title matches the query, by P03's records
    (id prefix first, then title words), with glyph, id, title and status.
- **The popover** is the design system's `LinkAutocomplete` (`tu-` classes), mounted on
  `document.body` and placed with `coordsAtPos`, not `@codemirror/autocomplete`, whose list DOM
  belongs to the library (decision 0001). Its header names the slot and the kinds ("`at::` ·
  location, floor"). Arrows move, Enter or Tab inserts `id]]` (keeping a typed `|shown`), and
  Escape closes.
- An empty result says "No location or floor matches `xyz`."
- The same call serves the side panel's link fields (§5.6).

### 5.5 Draft check: inline findings (CE-35.2, CE-35.3)

- After each change, debounced ~300 ms, and on open, the UI calls `record_draft(path, text)`.
  Rust runs two passes:
  - `Index::preview` with `Change::Content { path, bytes }`, which applies P02's parse, P03's links
    and findings and P04's rules, the neighbours' included, and rolls back. It gives the findings;
  - a parse of the draft (P02) whose links are resolved against the committed index by P11's
    `codex_view` resolver, and whose block tree and front rows come from P11's `codex_view`. A
    link to a record that exists only in another unsaved buffer resolves by the disk.

  Together they give a `Draft`:
  - `links`: each link's UTF-16 range, id, slot and resolved target (kind, title, status, P48's
    marks) or `null` when dangling;
  - `findings`: every finding of the record, with severity, rule, message and UTF-16 range (P04's
    spans);
  - `front`: the front-matter rows of P11's view, built from the draft (§5.6);
  - `blocks`: P11's block tree of the draft, for Read mode over a dirty buffer.
- An answer for an older text is dropped: each call carries a sequence number, and only the
  newest answer applies. The answer's ranges are mapped through the changes made since the call
  (`ChangeSet.mapPos`), so marks stay on their words while Jann types on.
- **Context field**: the draft goes into a state field set by an effect, so new findings redraw
  the decorations without re-creating the editor (decision 0001).
- **Dangling link** (CE-35.2): its chip is red (`is-reject`, ✕) as in Read mode. In raw text the
  link gets an error mark, and its `link/dangling` finding shows in Validation.
- **Developer words** (CE-35.3): each `lore/inworld-vocab` finding marks its range inside the
  voice block with an error underline from the `sig-reject` token. Hovering the mark shows the
  finding's message. Theos UI has no class for an inline word flag, so P12 adds one built only
  from tokens and proposes it for the design system in status.md (§9, ruling 9).
- **Validation panel**: shows the draft's findings while the buffer is dirty, marked "unsaved",
  and the saved file's findings otherwise. Clicking a finding puts the caret on its range.
- A draft check never writes and never takes the repo lock. It takes the app's `Workspace` mutex
  with `try_lock`: when a save, sync or undo holds it, or SQLite answers busy (the CLI or the hook
  holds the cache), the check is skipped and the next pause or the save's outcome brings fresh
  findings.

### 5.6 Front matter in the side panel

The side panel's "Front matter" rows (P11 §5.8) become editable. They are drawn from the draft's
`front` rows, so they follow the buffer. As built, every activated record tab opens its editing
session (the view stays unmounted in Read mode), so the panel is editable in every mode.

- **One buffer.** A field edit does not write the file. The UI calls
  `record_patch(path, text, ops)`, and Rust applies P02's span patcher (`Record::patch` with the
  kind's `Order`) to the buffer text and returns the new text. The UI applies the difference as one
  transaction, annotated to pass the guard (§5.2). So:
  - the field edit is in the editor's history: Mod+Z undoes it like typing;
  - Ctrl+S saves body and front matter together, as one `Write`;
  - the span patcher keeps every byte it does not change (G5).
- **Rows by type** (the kind's `FieldType`):
  - text and number: an inline input, committed on Enter or blur, cancelled on Escape;
  - link and links: chips with "+" and ✕, and the `[[` popover with the field's slot (§5.4). As
    built, a field's hits come from `codex_search` with one `#<query> :<kind>` query per allowed
    kind, merged (front-matter link values are plain ids, so there is no `[[` to suggest from);
  - list of text: items with "+" and ✕;
  - enum (`status`, `tier`): the existing selector (`tu-tier`, the status chip) made active;
  - lens map: one row per entry, edited with `SetEntry` and `RemoveEntry`;
  - a field the kind does not know: an inline raw text input, written as text.
- **"+ field"** lists the kind's fields that the record does not have, in the kind's order. The
  new field is inserted by the kind's `Order`.
- **Removing** a field is ✕ on its row (`Remove`). Required fields have no ✕.
- **`id`** is read-only, with the hint "Renaming arrives with the rename command" (P06 `Rename`;
  §3 non-goals).
- A value P02 cannot write (for example a text needing a quote style the patcher refuses) comes
  back as an `IpcError` and shows under the row. The buffer stays as it was.

### 5.7 Saving and undo (CE-34.1, CE-34.3)

- **Dirty state**: a tab is dirty when its document differs from the text of its base. The tab
  shows a dot, the title bar's path gets "•", and Save is enabled.
- **Save** (Mod+S, the toolbar's Save, File ▸ Save) calls `record_save(path, base, text)`, which
  runs P06's `Write`:
  - **Saved**: the tab takes the new base and the text as its clean text. The base is
    `Base::of` the bytes P06 wrote (the LF text), computed by the studio, never read back from
    disk, so a later outside write still shows as a change (§5.8). The history compartment
    is replaced with a fresh `history()`, so the editor's undo stack is empty. Validation shows the
    `Outcome`'s findings, and `introduced` warnings flash in the status bar.
  - **Rejected**: nothing is written. The blocking findings show in Validation and inline, the
    status bar says "Not saved: 1 error this change adds", and the buffer stays dirty with its
    history.
  - **Stale**: the file changed on disk since it was read. The merge flow starts (§5.9).
  - An unchanged buffer saves nothing (P06 gives an empty plan).
- **Undo handover** (CE-34.3). Mod+Z in the editor, Edit ▸ Undo and the palette:
  - while the editor's history has entries (`undoDepth > 0`): the editor's undo;
  - when it is empty (right after a save or an open): `record_undo(path)`, which runs P06's
    `undo(Scope::Record(path))`. The answer's text and base replace the document in one
    transaction kept out of the history. The studio takes the text from the bytes the journal
    entry restored and the base from `Base::of` them, never from a re-read, and the label from the
    entry's summary. The status bar names the undone command ("Undid: save F-04"). An undo that
    leaves the file absent (`None`) closes the tab and says so.
  - Redo is the same with `redoDepth` and `record_redo`. Mod+Shift+Z, and Mod+Y on Windows and
    Linux.
  - A command undo that P06 refuses (`Changed`, or `NothingToUndo`) says so in the status bar and
    changes nothing.
- **Closing a dirty tab** asks "Save F-04 before closing?" with Save, Don't save and Cancel, in
  the app's own dialog (no browser `confirm`). The same applies when the window closes, through
  Tauri's close-requested event, listing every dirty record, and, as built, when another project
  opens, the project closes or a new one is created (P14's Start screen). Cancel or a save that
  fails keeps everything open. A command undo or redo never runs over unsaved changes: with a
  dirty buffer and an empty editor history it asks for a save first.
- **Other inputs**: in the find field, the palette and the side panel's inputs, Mod+Z and the
  clipboard keys stay native. The edit commands run on the editor only when it has the focus. On
  macOS the native Edit menu's items send their selectors to the focused webview content, and
  CodeMirror handles `historyUndo` and `historyRedo` input events. The plan probes this (§7), and
  the page must not `preventDefault` a key the native menu owns (P51's lesson).
- The edit commands of P51's menus (`edit.undo`, `edit.redo`, `edit.cut`, `edit.copy`,
  `edit.paste`) get their keys and are enabled (§5.13).

### 5.8 Watching the project (CE-34.2)

- **Watcher** (`theos_studio::watch`): `notify-debouncer-full` on the project root, recursive,
  with a 200 ms debounce. It ignores `.git/` and `.theos/cache/` and keeps record files
  (`*.md` under the content folders) and the project's input files (`theos.toml`,
  `.theos/settings.toml`). The app crate starts it when a project opens and stops it when another
  opens or the app quits. It emits one Tauri event, `files-changed`, with no payload: the UI then
  calls `project_sync`, the same path as P11's Reload.
- **P11's focus sync stays as a backstop** (a watcher can drop events on network drives and after
  sleep), still at most once a second. Reload stays.
- **Own writes**: a save also produces watcher events. As built, P06's `run` reindexes the file it
  writes, so the sync after a save does not list the saved file at all (pinned by
  `a_sync_after_record_save_does_not_list_the_saved_file`). The tab reloads its own page after a
  save or a command undo or redo; the other open tabs reload theirs without blocking the save. A
  changed file whose disk base equals the tab's base changes nothing.
- **A changed open record**: the UI calls `record_open` for the new text and base, then:
  - **clean tab**: the document is replaced with the new text in one transaction kept out of the
    history. The transaction is built from a line diff (`@codemirror/merge`'s `diff`), so the caret,
    selection and scroll stay where the text did not change. The history is reset, as after a save,
    since its entries refer to text that no longer exists. The status bar says "F-04 changed on
    disk and was reloaded."
  - **dirty tab**: the merge offer (§5.9).
- **A removed or moved record**: as in P11 (`freshness.ts`), except that a dirty tab of a removed
  file stays open, marked "deleted on disk", with Save disabled: P06's `Write` needs an existing
  file, and `Create` is out of scope (§3). The text can still be copied; the bar says so, and that
  the file comes back by restoring it (for example from git), after which the tab is dirty
  against it and saves as usual.

### 5.9 Merge (CE-34.2)

- **The offer**: a bar over the dirty record, "F-04 changed on disk while you edited it.", with
  **Merge**, **Compare** and **Keep mine**.
- **Merge** calls `record_merge(path, base_text, mine, theirs)`. Rust writes the three texts to
  temp files (`tempfile`, outside the project) and runs `git merge-file -p --diff3` through
  `theos-vcs`:
  - **clean**: the merged text replaces the document as one undoable transaction, and the tab's
    base becomes the disk's base. The buffer stays dirty, so nothing is written until Jann saves.
    The status bar says "Merged the change on disk; save to keep it."
  - **conflicts**: the compare view opens (below), seeded with the merged text whose conflict
    regions are taken from mine.
- **Compare** opens `@codemirror/merge`'s `MergeView` in the record window: mine (editable) on the
  left and the disk on the right (read-only), with the changed chunks marked and a "take this
  chunk" control on each one. **Done** puts the left side into the buffer as one undoable
  transaction and takes the disk's base. **Cancel** goes back with nothing changed. The front
  matter shows raw in both sides, so a field conflict is visible. Within the view the left side's
  front matter is editable, and the guard returns after Done.
- **Keep mine** takes the disk's base and keeps the buffer as it is. The next save overwrites the
  disk version, which Jann chose. The bar names that.
- Until one of these is chosen, Save does nothing but repeat the bar (P06 would answer `Stale`).
- The three-way base is the text at the last open, save or merge, which the tab keeps.
- A record changed again while the bar shows updates "theirs". The bar stays.
- The merge view is a component of its own (`MergeCompare.svelte`) that takes three texts and
  gives one back, so P13's pull conflicts (CE-36.3) can use it.

### 5.10 The studio's `draft` module

`theos_studio::draft` holds the editor's queries on unsaved text, all on `&Workspace` or
`&mut Workspace`, with no IPC types (specta stays out of the libraries, P11 ruling 5):

| Function | Does | Built on |
|---|---|---|
| `open(path) -> Opened { text, base, was_crlf }` | the file as LF text and the base of its bytes | P06 `read`, P02's normalisation |
| `check(path, text) -> Draft` | §5.5 | `Index::preview`, `codex_view` (P11) |
| `suggest(path, text, offset, query, limit) -> Suggestions` | §5.4 | P02 parse, `Slot::targets`, records |
| `patch(path, text, ops) -> String` | §5.6 | `Record::patch`, `Order` |
| `merge(base, mine, theirs) -> Merged` | `Clean(text)` or `Conflicts { text, regions }` | `git merge-file` via `theos-vcs` |

Offsets in and out are UTF-16 code units of the LF text (P02's `text::utf16`). Each function is
its own module under `draft/`, so a new query is one module and one line.

### 5.11 IPC commands

Thin maps in `crates/theos-editor/src/ipc/record.rs`, with view types in `views.rs`, recorded for
the page tests as in P11 §5.12:

| Command | Returns | Studio call |
|---|---|---|
| `record_open(path)` | `OpenedView { text, base, wasCrlf }` | `draft::open` |
| `record_draft(path, text)` | `DraftView` (§5.5) | `draft::check` |
| `record_suggest(path, text, offset, query)` | `SuggestView` | `draft::suggest` |
| `record_patch(path, text, ops)` | the new text | `draft::patch` |
| `record_save(path, base, text)` | `SavedView { base, findings, introduced }` | `Workspace::run(Write)` |
| `record_undo(path)` / `record_redo(path)` | `UndoneView { label, text, base }` | `undo` / `redo` with `Scope::Record` |
| `record_merge(path, base, mine, theirs)` | `MergedView` | `draft::merge` |

- `IpcError` gains `Stale { path }`, `Rejected { blocking, findings }` (P06's `Rejected` carries
  both, with spans), `Changed { path }`,
  `NothingToUndo`, `NothingToRedo` and `Patch { message }`. These are additive variants in
  P11's `error.rs`.
- Event `files-changed` (§5.8), registered through tauri-specta's events, so its name is
  generated too.
- `wasCrlf` lets the tab say "saved with LF line ends" on the first save of a CRLF record
  (§4.2).

### 5.12 Spell check, input and the webviews

OS-specific code, in `crates/theos-editor/src/webview/` with one module per OS. Each gets a test
on its OS and the PR gets the labels `windows` and `macos` (CLAUDE.md):

- **macOS (WKWebView)**: spell check is off by default. The app sets
  `WebContinuousSpellCheckingEnabled` before the webview exists (Tauri #7705), and turns off
  automatic quote, dash and text substitution, which would rewrite typed characters (G5).
- **Linux (WebKitGTK)**: spell check is turned on through `with_webview` with the `en_US`
  language.
- **Windows (WebView2)**: nothing to set. The spelling language follows the Windows UI language
  (WebView2Feedback #5294). The manual check notes this, and a setting belongs to P14.
- **Manual checks** (Jann, in the built app, listed in the PR and status.md): decision 0001's
  checklist in the Tauri shell: spelling marks and suggestions, Swiss German dead keys, the
  Japanese IME, also right after a chip and inside a typed `[[query`.

### 5.13 Shell changes, kept small for P14

P14 changes `editor-ui/` at the same time. P12's changes to shared files are additive, so a
rebase on either side is mechanical:

| File | P12's change |
|---|---|
| `lib/keymap.ts` | new rows: `edit.undo` Mod+Z, `edit.redo` Mod+Shift+Z and Mod+Y (not on macOS; a row may name its OSes), `edit.cut`/`copy`/`paste` (editor only; native in text fields), `mode.write` Mod+E (toggles Read and Write), `mode.source` Mod+Shift+E, `link.open` Mod+Enter |
| `lib/commands.ts` | the `file.save` and `edit.*` entries become real; new `mode.*` entries |
| `lib/menus.ts` | View gets the two mode commands (Write toggles Read and Write; Source), at the end of View, where P51's tests do not count rows by position; no other menu changes |
| `shell/Toolbar.svelte` | Read / Write / Source enabled and bound to the active tab; Save enabled while dirty. New record stays disabled; its title says "New record is not built yet" instead of naming P12 |
| `shell/TitleBar.svelte` | "•" after the path of a dirty record |
| `lib/state/project.svelte.ts` | listens to `files-changed` and calls the existing sync |
| `shell/Shell.svelte` | one line that mounts the app's dialog host (§5.7) |

Everything else lives under `parts/codex/` (P12-owned) and `parts/codex/editor/` (new). P12
renames no shared file, reorders no table and restyles no shell component.

### 5.14 Tests, fixtures and how each AC is proven

- **Fixtures**: P11's synthetic Codex fixture (`crates/theos-editor/tests/fixtures/codex/`) gains
  records for the edits below, marked synthetic and with no new lore. P10's corpus
  (`research/P10-prose-editor/corpus/`) is copied into `editor-ui/e2e/bytes/corpus/` (no import
  from `research/`, decision 0001), with its manifest of edits and oracles.
- **Rust tests**: `draft::*` per function; IPC commands through `get_ipc_response` (P11);
  recordings for the page tests (P11 §5.12), including drafts after typed text and the merge
  answers.
- **Vitest**: the history handover's decision (editor or command), the keymap's editor mapping,
  the sequence and mapping of draft answers.
- **Playwright** page tests against recorded IPC, with real typing (`keyboard.type`), not only
  dispatched transactions.

| AC | Proven by |
|---|---|
| CE-34.1 | (a) P10's oracle method on the copied corpus: every unedited file opens and saves (through the recorded `record_save` text) identical; each manifest edit, made through commands and through real input, gives the oracle's bytes. (b) A front-matter edit changes only the field's bytes, and a body edit changes no front-matter byte. (c) Rust: `record_save` of the unchanged text writes nothing, a CRLF record is saved with LF and nothing else changes. |
| CE-34.2 | Rust: the watcher reports a file written by another process within the debounce, and ignores `.theos/cache/`. Page: a clean tab reloads with the caret kept; a dirty tab shows the bar; Merge applies a clean merge; conflicts open the compare view; Keep mine then Save writes the buffer. Rust: `draft::merge` clean and with conflicts. |
| CE-34.3 | Page: type, Mod+Z undoes the typing; save, Mod+Z calls `record_undo` and the document becomes the bytes before the save; Mod+Shift+Z redoes it; a field edit is undone by Mod+Z before the save. Rust: `record_undo` restores the exact earlier bytes. |
| CE-35.1 | Rust: `suggest` names the kinds of a front-matter link field, a lens entry, `at::` in a beat, a voice speaker, and all kinds in prose. Page: `[[` in an `at::` line lists only locations and floors; Enter inserts `id]]`. |
| CE-35.2 | Page: typing `[[nowhere]]` shows a red chip off the caret and an error mark under it, and Validation lists `link/dangling` as unsaved, before any save. |
| CE-35.3 | Page: a voice block draws in the in-world style; typing a developer word in it marks the word, with the rule's message on hover; a note and a design callout draw with their own look; the `Design note:` line too. |

- **Evidence for Jann**: screenshots of Write and Source mode of the fixture's floor next to
  `docs/ui/screens/01-main.png`, the `[[` popover, a flagged word, and the merge bar and compare
  view.

## 6. Interfaces

### 6.1 From earlier phases

| Phase | What P12 relies on |
|---|---|
| P02 | Body grammar and links with spans; front-matter model, `Record::patch`, `PatchOp`, `Order`; `text::utf16`; CRLF normalisation |
| P03 | `Index::preview`, records, `Slot::targets`, findings with spans |
| P04 | The rules, `lore/inworld-vocab` with its spans |
| P06 | `read`, `Base`, `run(Write)`, `undo`/`redo` with `Scope::Record`, `Stale`, `Rejected`, `Changed` |
| P10 | Decision 0001 and the prototype's patterns and corpus |
| P11 | The record window, Read mode, the body components, the IPC pattern and recordings, the keymap, the command table, the side panel, `freshness.ts`, the focus sync |
| P46/P47 | `theos-vcs`'s git runner, for `git merge-file` |
| P51 | The menus (Edit's commands), the title bar, the native macOS menu |

### 6.2 Changes to P11's work

- P11's `FrontMatter.svelte` rows become editable (§5.6), and the disabled "+ field" becomes
  active.
- P11's Read mode draws the draft's block tree over a dirty buffer (§5.2).
- Decision 0001 says P12 builds Read mode. P11 built it instead (P11 §4.1), and P12 keeps it.

### 6.3 For other phases

| Phase | Uses |
|---|---|
| P13 | `MergeCompare.svelte` and `draft::merge` for pull conflicts (CE-36.3); the dirty state, so Changes can say a record has unsaved edits |
| P15 | The editor and its beat rows for scripts; the `[[` popover |
| P19 | Positions as file offsets and the editor's decorations, for comment ranges (decision 0002's CodeMirror probe) |
| P14 | The keymap rows and commands P12 adds; a spell-check language setting may follow |
| A New-record phase | The editor opens a created record like any other |

## 7. Risks

| Risk | Effect | Mitigation |
|---|---|---|
| A draft check per pause on a large project | Lag between typing and marks | Debounce; drop stale answers; the preview touches the record and its neighbours only (P03); the plan measures it on the long corpus file (P10's 250 KB) and requires p95 under 300 ms. As built: 173 ms in a release build on 256 KB; the test (`check_on_a_250_kb_record_is_fast`, an ordinary test) allows 5 s in debug builds, which CI runs |
| `Index::preview` takes `&mut` while a save or sync waits | A save waits behind a check | Checks are short and never take the repo lock; a check that would wait for a save is skipped |
| Enter in callouts with our own `Language` | `insertNewlineContinueMarkup` misreads the voice header | A probe in the plan's first task; if it fails, a small Enter command for callouts only |
| CodeMirror and macOS's native Edit menu | Cmd+Z goes to the webview's undo, not CodeMirror's | A probe on macOS; CodeMirror handles `historyUndo`; otherwise the native item sends our command |
| Smart quotes on macOS | A typed `"` becomes `“` (G5) | Substitution turned off (§5.12); a byte test types quotes |
| WebView2 drops the first CJK character; dead keys can panic tao (#1408) | Lost or wrong text | Manual checks (§5.12); upstream issues named in status.md |
| A watcher misses events (network drive, sleep) | A stale clean tab | The focus sync stays as a backstop; the base check (`Stale`) catches every save on a stale buffer |
| `git merge-file` and CRLF or no final newline | A merge changes bytes outside the conflict | The texts are LF (P02); tests with a record lacking a final newline |
| `@codemirror/merge` is new to the project | Licence or size surprise | Checked in the plan before use |
| One maintainer for CodeMirror 6 (decision 0001) | Upgrades stall | Pinned versions; the byte tests run on every upgrade |

## 8. Review Focus — inputs most likely to break it

- Select-all and type, paste over the front matter boundary, Backspace at the body's first
  character, an insertion at offset 0, and undo after each, in Write and Source mode.
- A link under the caret: clicking into a chip, Backspace after a chip, a selection that starts in
  one link and ends in another, `[[id#frag|shown]]`, two links on one line, a link in inline code.
- `[[` in: a front-matter link field, a lens entry, an `at::` line, a voice head, prose, a code
  block (no popover), and right after another link; a composition (IME) inside `[[query`.
- A developer word that spans a soft line break inside a voice block; a word typed and then
  deleted before the draft answer arrives; a voice block inside a list.
- A save rejected by a guardrail, then a fix and a save; a save while a draft check runs.
- Mod+Z right after a save, after a reload, after a merge, after a field edit; redo after a command
  undo; undo when P06 answers `Changed`.
- An outside change to a clean tab, to a dirty tab, to a dirty tab twice in a row, a deletion of a
  dirty record, a rename on disk, and a change that `git merge-file` cannot merge.
- A CRLF record, a record without a final newline, a record with non-ASCII text (UTF-16 offsets),
  the 250 KB corpus file, an empty body.
- Front matter: a flow list, a quoted scalar, a comment, a lens map, an unknown field, removing a
  required field (no ✕), a value the patcher refuses.
- Keys: Mod+Z in the find field and in a panel input (native), Mod+S with nothing dirty, Cmd keys
  with the native macOS menu, Mod+Y on macOS (not bound).
- Closing a dirty tab and the window with two dirty records.

## 9. Rulings (Claude's calls)

1. Ruling: front-matter edits patch the buffer through Rust and save with the body — one dirty
   state and one save, field undo in the editor's history, the span patcher owns the YAML — cost
   if wrong: a `Patch` command per field, with the base moved under the buffer.
2. Ruling: the slot at the caret comes from Rust (`draft::suggest`) — the UI must not parse the
   grammar (P11's anti-goal, decision 0001) — cost if wrong: one IPC call per query, ~1 ms.
3. Ruling: Source mode shows the front matter protected — decision 0001 names the undo filter as
   the risk of an editable front matter in Source mode — cost if wrong: lifting the guard and
   adding the filter.
4. Ruling: the three-way merge runs `git merge-file` through `theos-vcs` — git's algorithm, as in
   P13's pulls; G6 already requires git — cost if wrong: one module swapped for `diffy`.
5. Ruling: one `EditorView` per open tab, kept until the tab closes — text, history and scroll
   survive tab switches — cost if wrong: memory for many open tabs; a cap with history kept in a
   `StateField` JSON.
6. Ruling: P11's focus sync stays beside the watcher — watchers drop events on some file systems —
   cost if wrong: one extra sync per focus, which compares sizes and times only.
7. Ruling: a command undo replaces the document outside the editor's history — the bytes come from
   P06, and an editor entry for them would undo P06's undo behind its back — cost if wrong: none.
8. Ruling: the draft check takes the workspace with `try_lock` and skips when a save, sync or undo
   holds it, or SQLite is busy — a save's own outcome replaces it — cost if wrong: marks a moment
   late.
9. Ruling: the inline developer-word mark is a P12 class built from tokens, proposed for Theos UI
   in status.md — the design system has no inline word flag, and P51 set this precedent — cost if
   wrong: one class renamed.
10. Ruling: mode keys Mod+E (Read and Write) and Mod+Shift+E (Source), as Obsidian toggles its
    preview — Mod+1…9 are the rail and Mod+Shift+1…4 the tree tabs (P11), and Ctrl+Alt is AltGr on
    Windows, so Ctrl+Alt+2 would steal the `@` of a Swiss German keyboard — cost if wrong: one
    keymap line.
11. Ruling: closing a dirty tab or the window asks in the app's own dialog — browser dialogs block
    the webview, and Tauri's close-requested event lets the app ask — cost if wrong: none.
12. Ruling: a dirty tab of a file deleted on disk stays open — losing unsaved text is worse than a
    stale tab — cost if wrong: one more click to close it.
13. Ruling: `id` is read-only in the side panel — an id change is P06's `Rename`, which moves files
    and rewrites links, beyond a field edit — cost if wrong: one button that runs `Rename`.
14. Ruling: New record stays disabled, and its phase goes to status.md's "Needs Jann" — Jann put it
    out of P12 (§4.1), and the umbrella names no phase for it — cost if wrong: none.
15. Ruling: the slot at the caret comes from a public `theos_content::links_with_slots`, lifted
    from P03's `pub(crate)` rows — directive 1: no second copy of the slot rule in the studio —
    cost if wrong: one function made public that a later phase may reshape.
16. Ruling: `record_draft` runs the preview for findings and a second parse for links, blocks and
    front rows, resolved by the disk — `Index::preview` returns findings only and rolls back its
    rows — cost if wrong: a link to a record that exists only in another unsaved tab shows as
    dangling until that tab is saved.
17. Ruling: the bases after a save and an undo are computed from the bytes P06 wrote, not read
    back — a re-read could take in another program's write and hide it from the watcher —
    cost if wrong: none.
18. Ruling: Save is disabled on a dirty tab whose file was deleted on disk — `Write` needs the
    file and `Create` is out of scope — cost if wrong: the text is copied out by hand once.

## 10. Left to the builder

- Module and file names under `parts/codex/editor/`, `theos_studio::draft` and `watch`.
- Debounces within the ranges given (suggestions 50–150 ms, draft 200–500 ms, watcher
  100–500 ms) and the number of suggestions (10–30).
- The exact texts of the bars, dialogs and status messages, within Theos UI's "Writing in the UI".
- Whether the front matter's one-line widget in Write mode lists the field count or the first
  fields.
- How the beat state field finds the changed beats, as long as a long script stays within
  P10's typing numbers (p95 under 50 ms on the 250 KB file).
