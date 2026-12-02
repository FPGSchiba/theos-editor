// Saving and the undo handover (spec §5.7): Mod+S hands the document as it is to `record_save`;
// Mod+Z is the editor's undo while its history has entries and P06's command undo (`record_undo`)
// once a save emptied it; a dirty tab shows a dot and asks before it closes. The save of the floor
// with one word typed is recorded (`record_save-word`), and so is the command undo right after it
// (`record_undo`); `record_redo` is answered by the test.

import { expect, test, type Locator, type Page } from '@playwright/test';

import { HOST_OS, loadRecordings, replay, type Replay, type ReplayOptions } from './support/replay';

/** The value and args of the recording `name`. */
function recording<V, A = unknown>(name: string): { value: V; args: A } {
  const found = loadRecordings().find((r) => r.name === name);
  if (found === undefined) {
    throw new Error(`no recording ${name}`);
  }
  return { value: found.value as V, args: found.args as A };
}

interface SaveArgs {
  path: string;
  base: string;
  text: string;
}

const PATH = 'world/hearth/f04-choir-hall.md';
const opened = (): string => recording<{ text: string }>('record_open-f04-choir-hall').value.text;
const save = (): { value: { base: string }; args: SaveArgs } =>
  recording<{ base: string }, SaveArgs>('record_save-word');
/** The word the recorded save adds, and where. */
const WORD = 'quietly ';

/** Opens the app on the recorded project and the floor, in Read mode. */
async function openFloor(page: Page, options: Partial<ReplayOptions> = {}): Promise<Replay> {
  const mock = await replay(page, {
    os: 'linux',
    use: ['project_last', 'codex_tree-who'],
    tolerate: ['record_draft', 'record_suggest'],
    ...options,
  });
  await page.goto('/');
  await page
    .locator('[data-window="codex-tree"] .tu-tree__row')
    .filter({ has: page.locator('.tu-tree__name', { hasText: 'The Choir-Hall' }) })
    .click();
  await expect(record(page).locator('.tu-rechead__id')).toHaveText('f04-choir-hall');
  return mock;
}

/** The record window. */
const record = (page: Page): Locator => page.locator('[data-window="codex-record"]');

/** The editor in the record window. */
const editor = (page: Page): Locator => record(page).locator('.cm-editor');

/** The floor's tab. */
const tab = (page: Page): Locator => record(page).getByRole('tab', { name: /f04-choir-hall/ });

/** The status bar. */
const status = (page: Page): Locator => page.locator('.tu-statusbar');

/** The document as Source mode draws it. */
async function sourceText(page: Page): Promise<string> {
  await expect(editor(page)).toHaveClass(/cm-mode-source/);
  return (await editor(page).locator('.cm-content > .cm-line').allTextContents()).join('\n');
}

/**
 * Switches to Source mode, whose lines are the document; puts the caret where the word goes. The
 * switch is Ctrl+Shift+E unless `toSource` makes it (on macOS the native menu owns Cmd+Shift+E).
 */
async function caretAtWord(
  page: Page,
  toSource = (): Promise<void> => page.keyboard.press('Control+Shift+E'),
): Promise<void> {
  const text = opened();
  const at = save().args.text.indexOf(WORD);
  // The recorded save is the opened text with the word added there, and nothing else.
  expect(text.slice(0, at) + WORD + text.slice(at)).toBe(save().args.text);
  await toSource();
  await expect(editor(page)).toHaveClass(/cm-mode-source/);
  await expect(editor(page)).toHaveClass(/cm-focused/);
  // The caret starts at the body's start, the line after the front matter's closing fence.
  const bodyStart = text.indexOf('\n---\n') + '\n---\n'.length;
  for (let i = bodyStart; i < at; i += 1) {
    await page.keyboard.press('ArrowRight');
  }
}

/** The calls of `cmd` so far. */
const callsOf = (mock: Replay, cmd: string): unknown[] =>
  mock.calls.filter((call) => call.cmd === cmd).map((call) => call.args);

// AC: CE-34.3
test('type_save_undo_hands_over', async ({ page }) => {
  const saved = save();
  const mock = await openFloor(page, {
    answer: {
      record_redo: { label: `write ${PATH}`, text: saved.args.text, base: saved.value.base },
    },
  });
  await caretAtWord(page);
  await page.keyboard.type(WORD);
  await expect(tab(page)).toHaveAttribute('data-dirty', 'true');
  await expect(page.locator('.tu-titlebar')).toContainText('world/hearth/f04-choir-hall •');

  // The editor's history has the typing: Mod+Z is the editor's undo.
  await page.keyboard.press('Control+Z');
  expect(await sourceText(page)).toBe(opened());
  await expect(tab(page)).not.toHaveAttribute('data-dirty');
  expect(callsOf(mock, 'record_undo')).toEqual([]);

  await page.keyboard.type(WORD);
  await page.keyboard.press('Control+S');
  await expect.poll(() => callsOf(mock, 'record_save')).toEqual([saved.args]);
  await expect(tab(page)).not.toHaveAttribute('data-dirty');
  await expect(page.locator('.tu-titlebar')).not.toContainText('•');

  // The save emptied the history: Mod+Z is P06's command undo.
  await page.keyboard.press('Control+Z');
  await expect.poll(() => callsOf(mock, 'record_undo')).toEqual([{ path: PATH }]);
  await expect.poll(() => sourceText(page)).toBe(opened());
  await expect(status(page)).toContainText(`Undid: write ${PATH}`);
  await expect(tab(page)).not.toHaveAttribute('data-dirty');

  await page.keyboard.press('Control+Shift+Z');
  await expect.poll(() => callsOf(mock, 'record_redo')).toEqual([{ path: PATH }]);
  await expect.poll(() => sourceText(page)).toBe(saved.args.text);
  await expect(tab(page)).not.toHaveAttribute('data-dirty');
});

// AC: CE-34.1
test('save_sends_the_document_unchanged', async ({ page }) => {
  const mock = await openFloor(page);
  await caretAtWord(page);
  await page.keyboard.type(WORD);
  await page.keyboard.press('Control+S');
  await expect.poll(() => callsOf(mock, 'record_save').length).toBe(1);
  const [args] = callsOf(mock, 'record_save') as SaveArgs[];
  const text = opened();
  const at = text.indexOf('have turned') + 'have '.length;
  expect(args?.text).toBe(text.slice(0, at) + WORD + text.slice(at));
  expect(args?.base).toBe(recording<{ base: string }>('record_open-f04-choir-hall').value.base);
});

test('rejected_save_keeps_the_buffer_dirty', async ({ page }) => {
  // Synthetic finding, not canon: the shape of P06's blocking finding on the wire.
  const blocking = {
    rule: 'lore/never-confirm',
    severity: 'error',
    path: PATH,
    id: 'f04-choir-hall',
    line: 10,
    column: 1,
    span: null,
    message: 'synthetic: this change confirms a truth that must never be confirmed',
  };
  await openFloor(page, {
    fail: { record_save: { kind: 'rejected', message: 'Not saved.', findings: [blocking] } },
  });
  await caretAtWord(page);
  await page.keyboard.type(WORD);
  await page.keyboard.press('Control+S');
  await expect(status(page)).toContainText('Not saved: 1 error this change adds');
  await expect(tab(page)).toHaveAttribute('data-dirty', 'true');
  await expect(page.locator('[data-window="codex-validation"]')).toContainText(blocking.message);
  expect(await sourceText(page)).toBe(save().args.text);
});

test('closing_a_dirty_tab_asks', async ({ page }) => {
  await openFloor(page);
  await caretAtWord(page);
  await page.keyboard.type(WORD);
  await page.keyboard.press('Control+W');
  const dialog = page.getByRole('dialog', { name: 'Save f04-choir-hall before closing?' });
  await expect(dialog).toBeVisible();
  await expect(dialog.getByRole('button')).toHaveText(['Save', "Don't save", 'Cancel']);
  await dialog.getByRole('button', { name: 'Cancel' }).click();
  await expect(dialog).toHaveCount(0);
  await expect(tab(page)).toHaveAttribute('data-dirty', 'true');
  expect(await sourceText(page)).toBe(save().args.text);

  // Escape is Cancel too; Don't save closes the tab without a save.
  await page.keyboard.press('Control+W');
  await expect(dialog).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(dialog).toHaveCount(0);
  await expect(tab(page)).toHaveCount(1);
  await page.keyboard.press('Control+W');
  await dialog.getByRole('button', { name: "Don't save" }).click();
  await expect(tab(page)).toHaveCount(0);
});

test('mod_z_in_the_find_field_stays_native', async ({ page }) => {
  // The field searches 120 ms after the last key (`codex_search`), which a slow run reaches before
  // Mod+Z empties it; no recording holds the query, and the hits do not matter here. The field's
  // own undo is the browser's, whose key is the host's (Cmd+Z on a Mac), so the app runs as on the
  // host and Mod is that key.
  const mock = await openFloor(page, {
    os: HOST_OS,
    answer: { codex_search: { hits: [], truncated: false, note: null } },
  });
  await caretAtWord(page, () =>
    HOST_OS === 'macos'
      ? mock.emit('menu://command', { id: 'mode.source' })
      : page.keyboard.press('Control+Shift+E'),
  );
  await page.keyboard.type(WORD);
  const find = page.getByRole('combobox', { name: 'Find record' });
  await find.click();
  await page.keyboard.type('hall');
  await expect(find).toHaveValue('hall');
  await page.keyboard.press(HOST_OS === 'macos' ? 'Meta+Z' : 'Control+Z');
  await expect(find).toHaveValue('');
  expect(callsOf(mock, 'record_undo')).toEqual([]);
  expect(await sourceText(page)).toBe(save().args.text);
});

// AC: CE-34.2
test('opening_another_project_asks_about_unsaved_changes', async ({ page }) => {
  const mock = await openFloor(page, { answer: { 'plugin:dialog|open': '<project>' } });
  const opens = (): number => callsOf(mock, 'project_open').length;
  const before = opens();
  await caretAtWord(page);
  await page.keyboard.type(WORD);
  await page.keyboard.press('Control+O');
  const dialog = page.getByRole('dialog', {
    name: 'Save f04-choir-hall before opening another project?',
  });
  await expect(dialog).toBeVisible();
  await expect(dialog.getByRole('button')).toHaveText(['Save', "Don't save", 'Cancel']);
  // Cancel keeps the project and the unsaved text.
  await dialog.getByRole('button', { name: 'Cancel' }).click();
  await expect(dialog).toHaveCount(0);
  expect(opens()).toBe(before);
  await expect(tab(page)).toHaveAttribute('data-dirty', 'true');
  expect(await sourceText(page)).toBe(save().args.text);

  // Don't save opens the other project, and the record's tab goes with the old one.
  await page.keyboard.press('Control+O');
  await dialog.getByRole('button', { name: "Don't save" }).click();
  await expect.poll(opens).toBe(before + 1);
  await expect(tab(page)).toHaveCount(0);
  expect(callsOf(mock, 'record_save')).toEqual([]);
});

/** Clicks `item` in the File menu. */
async function fileMenu(page: Page, item: string | RegExp): Promise<void> {
  await page.getByRole('menubar', { name: 'Main menu' }).getByRole('menuitem', { name: 'File' }).click();
  await page.getByRole('menu', { name: 'File' }).getByRole('menuitem', { name: item }).click();
}

// AC: CE-34.3
test('closing_the_project_asks_about_unsaved_changes', async ({ page }) => {
  const mock = await openFloor(page, {
    use: ['project_last', 'codex_tree-who', 'start_view', 'project_close'],
  });
  const closes = (): number => callsOf(mock, 'project_close').length;
  await caretAtWord(page);
  await page.keyboard.type(WORD);
  const dialog = page.getByRole('dialog', {
    name: 'Save f04-choir-hall before closing the project?',
  });
  // Close project and New project (which closes the project first) both ask; Cancel keeps the
  // project and the unsaved text.
  for (const item of ['Close project', /^New project/]) {
    await fileMenu(page, item);
    await expect(dialog).toBeVisible();
    await expect(dialog.getByRole('button')).toHaveText(['Save', "Don't save", 'Cancel']);
    await dialog.getByRole('button', { name: 'Cancel' }).click();
    await expect(dialog).toHaveCount(0);
    expect(closes()).toBe(0);
    await expect(tab(page)).toHaveAttribute('data-dirty', 'true');
    expect(await sourceText(page)).toBe(save().args.text);
  }

  // Don't save closes the project without a save, and Start shows.
  await fileMenu(page, 'Close project');
  await dialog.getByRole('button', { name: "Don't save" }).click();
  await expect.poll(closes).toBe(1);
  await expect(page.getByRole('button', { name: /^Open folder…/ })).toBeVisible();
  await expect(tab(page)).toHaveCount(0);
  expect(callsOf(mock, 'record_save')).toEqual([]);
});

// AC: CE-34.1
test('the_first_save_of_a_crlf_record_says_lf', async ({ page }) => {
  const opening = recording<Record<string, unknown>>('record_open-f04-choir-hall').value;
  const mock = await openFloor(page, {
    answer: {
      record_open: { ...opening, was_crlf: true },
      record_save: { base: 'synthetic-base-after-save', findings: [], introduced: [] },
    },
  });
  await caretAtWord(page);
  await page.keyboard.type(WORD);
  await page.keyboard.press('Control+S');
  await expect(status(page)).toContainText('Saved f04-choir-hall · saved with LF line ends');
  // Only the first save says so: the file has LF line ends from then on.
  await page.keyboard.type(WORD);
  await page.keyboard.press('Control+S');
  await expect.poll(() => callsOf(mock, 'record_save').length).toBe(2);
  await expect(status(page)).toContainText('Saved f04-choir-hall.');
  await expect(status(page)).not.toContainText('LF line ends');
});
