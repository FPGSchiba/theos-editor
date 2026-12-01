// Files changed on disk (spec §5.8, §5.9): the watcher's `files-changed` event syncs the project
// (`project_sync` with reason `reload`, recorded as `project_sync-reload`); an open record that
// changed is read again with `record_open`, which the tests answer with "theirs". A clean tab
// reloads in place; a dirty tab offers Merge, Compare and Keep mine; the app's own save changes
// nothing. "Theirs" is the recorded floor with its last line changed (synthetic, not canon), and
// `record_merge` is answered by the test, since its recordings hold three short texts.

import { expect, test, type Locator, type Page } from '@playwright/test';

import { loadRecordings, replay, type Replay, type ReplayOptions } from './support/replay';

/** The value and args of the recording `name`. */
function recording<V, A = unknown>(name: string): { value: V; args: A } {
  const found = loadRecordings().find((r) => r.name === name);
  if (found === undefined) {
    throw new Error(`no recording ${name}`);
  }
  return { value: found.value as V, args: found.args as A };
}

interface Opened {
  text: string;
  base: string;
  was_crlf: boolean;
  front: { from: number; to: number } | null;
}

interface SaveArgs {
  path: string;
  base: string;
  text: string;
}

const PATH = 'world/hearth/f04-choir-hall.md';
const EVENT = 'files-changed';
const opened = (): Opened => recording<Opened>('record_open-f04-choir-hall').value;
const save = (): { value: { base: string }; args: SaveArgs } =>
  recording<{ base: string }, SaveArgs>('record_save-word');
/** The word the recorded save adds. */
const WORD = 'quietly ';
/** Where the word goes in the opened text. */
const at = (): number => save().args.text.indexOf(WORD);
/** The opened text with `WORD` typed: the dirty buffer, "mine". */
const mine = (): string => save().args.text;

/** The last line of the floor and what "theirs" has there instead (synthetic, not canon). */
const LAST = 'Synthetic words under a malformed title.\n';
const CHANGED = 'Synthetic words changed on disk.\n';

/** The floor as another program wrote it: its last line changed. */
function theirs(): Opened {
  const text = opened().text;
  expect(text.endsWith(LAST)).toBe(true);
  return { ...opened(), text: text.slice(0, -LAST.length) + CHANGED, base: 'synthetic-theirs-base' };
}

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

const record = (page: Page): Locator => page.locator('[data-window="codex-record"]');
const editor = (page: Page): Locator => record(page).locator('.cm-editor').first();
const tab = (page: Page): Locator => record(page).getByRole('tab', { name: /f04-choir-hall/ });
const status = (page: Page): Locator => page.locator('.tu-statusbar');
const bar = (page: Page): Locator => record(page).locator('.merge-bar');

/**
 * The document as Source mode draws it. The window scrolls to its top first: CodeMirror draws only
 * the lines near the viewport, and the compare view can leave the window scrolled down.
 */
async function sourceText(page: Page): Promise<string> {
  await expect(editor(page)).toHaveClass(/cm-mode-source/);
  await record(page)
    .locator('.tu-window__body')
    .evaluate((body) => body.scrollTo({ top: 0 }));
  return (await editor(page).locator('.cm-content > .cm-line').allTextContents()).join('\n');
}

/** Switches to Source mode and puts the caret where the word goes. */
async function caretAtWord(page: Page): Promise<void> {
  await page.keyboard.press('Control+Shift+E');
  await expect(editor(page)).toHaveClass(/cm-mode-source/);
  await expect(editor(page)).toHaveClass(/cm-focused/);
  const text = opened().text;
  const bodyStart = text.indexOf('\n---\n') + '\n---\n'.length;
  for (let i = bodyStart; i < at(); i += 1) {
    await page.keyboard.press('ArrowRight');
  }
}

/** Types the word: the tab becomes dirty. */
async function typeWord(page: Page): Promise<void> {
  await caretAtWord(page);
  await page.keyboard.type(WORD);
  await expect(tab(page)).toHaveAttribute('data-dirty', 'true');
}

/** The calls of `cmd` so far. */
const callsOf = (mock: Replay, cmd: string): unknown[] =>
  mock.calls.filter((call) => call.cmd === cmd).map((call) => call.args);

/** Sends the watcher's event with `record_open` answering `disk`, and waits for its read. */
async function changeOnDisk(page: Page, mock: Replay, disk: Opened): Promise<void> {
  const reads = callsOf(mock, 'record_open').length;
  mock.answer('record_open', disk);
  await mock.emit(EVENT);
  await expect.poll(() => callsOf(mock, 'record_open').length).toBeGreaterThan(reads);
  expect(callsOf(mock, 'project_sync').at(-1)).toEqual({ reason: 'reload' });
}

// AC: CE-34.2
test('a_clean_tab_reloads_and_keeps_the_caret', async ({ page }) => {
  const mock = await openFloor(page);
  await caretAtWord(page);
  await changeOnDisk(page, mock, theirs());

  await expect.poll(() => sourceText(page)).toBe(theirs().text);
  await expect(status(page)).toContainText('f04-choir-hall changed on disk and was reloaded.');
  await expect(tab(page)).not.toHaveAttribute('data-dirty');
  await expect(bar(page)).toHaveCount(0);
  // The caret stayed where the text did not change.
  await page.keyboard.type(WORD);
  const text = theirs().text;
  expect(await sourceText(page)).toBe(text.slice(0, at()) + WORD + text.slice(at()));
});

// AC: CE-34.2
test('a_dirty_tab_offers_a_merge', async ({ page }) => {
  const mock = await openFloor(page);
  await typeWord(page);
  await changeOnDisk(page, mock, theirs());

  await expect(bar(page)).toContainText('f04-choir-hall changed on disk while you edited it.');
  await expect(bar(page).getByRole('button')).toHaveText(['Merge', 'Compare', 'Keep mine']);
  expect(await sourceText(page)).toBe(mine());
  await expect(tab(page)).toHaveAttribute('data-dirty', 'true');
});

/** The text both changes make, which the test's `record_merge` answers. */
function merged(): string {
  const text = theirs().text;
  return text.slice(0, at()) + WORD + text.slice(at());
}

// AC: CE-34.2
test('merge_applies_a_clean_merge_and_stays_dirty', async ({ page }) => {
  const mock = await openFloor(page, { answer: { record_merge: { kind: 'clean', text: merged() } } });
  await typeWord(page);
  await changeOnDisk(page, mock, theirs());
  await bar(page).getByRole('button', { name: 'Merge' }).click();

  await expect.poll(() => sourceText(page)).toBe(merged());
  expect(callsOf(mock, 'record_merge')).toEqual([
    { base: opened().text, mine: mine(), theirs: theirs().text },
  ]);
  await expect(bar(page)).toHaveCount(0);
  await expect(status(page)).toContainText('Merged the change on disk; save to keep it.');
  await expect(tab(page)).toHaveAttribute('data-dirty', 'true');
  expect(callsOf(mock, 'record_save')).toEqual([]);
});

// AC: CE-34.2
test('conflicts_open_the_compare_view', async ({ page }) => {
  // Synthetic: the merged text with its conflict taken from mine, as `record_merge` gives it.
  const seed = merged();
  const regions = [{ from: seed.length - CHANGED.length, to: seed.length }];
  const mock = await openFloor(page, {
    answer: { record_merge: { kind: 'conflicts', text: seed, regions } },
  });
  await typeWord(page);
  await changeOnDisk(page, mock, theirs());
  await bar(page).getByRole('button', { name: 'Merge' }).click();

  const compare = record(page).locator('.merge-compare');
  await expect(compare.locator('.cm-mergeView')).toBeVisible();
  // Mine (the seed) on the left, editable; the disk on the right, read-only.
  const sides = compare.locator('.cm-mergeView .cm-editor');
  await expect(sides).toHaveCount(2);
  await expect(sides.nth(0).locator('.cm-content')).toHaveAttribute('contenteditable', 'true');
  await expect(sides.nth(1).locator('.cm-content')).toHaveAttribute('contenteditable', 'false');
  await compare.getByRole('button', { name: 'Done' }).click();

  await expect(compare).toHaveCount(0);
  await expect(bar(page)).toHaveCount(0);
  await expect.poll(() => sourceText(page)).toBe(seed);
  await expect(tab(page)).toHaveAttribute('data-dirty', 'true');
});

test('compare_cancel_goes_back_to_the_bar', async ({ page }) => {
  const mock = await openFloor(page);
  await typeWord(page);
  await changeOnDisk(page, mock, theirs());
  await bar(page).getByRole('button', { name: 'Compare' }).click();
  const compare = record(page).locator('.merge-compare');
  await expect(compare.locator('.cm-mergeView')).toBeVisible();
  await compare.getByRole('button', { name: 'Cancel' }).click();
  await expect(compare).toHaveCount(0);
  await expect(bar(page)).toBeVisible();
  await expect.poll(() => sourceText(page)).toBe(mine());
});

test('keep_mine_then_save_writes_the_buffer', async ({ page }) => {
  const mock = await openFloor(page, {
    answer: { record_save: { base: 'synthetic-saved-base', findings: [], introduced: [] } },
  });
  await typeWord(page);
  await changeOnDisk(page, mock, theirs());

  // Save while the bar shows only repeats the bar.
  await page.keyboard.press('Control+S');
  await expect(status(page)).toContainText('f04-choir-hall changed on disk while you edited it.');
  expect(callsOf(mock, 'record_save')).toEqual([]);

  await bar(page).getByRole('button', { name: 'Keep mine' }).click();
  await expect(bar(page)).toHaveCount(0);
  await editor(page).locator('.cm-content').focus();
  await page.keyboard.press('Control+S');
  await expect
    .poll(() => callsOf(mock, 'record_save'))
    .toEqual([{ path: PATH, base: theirs().base, text: mine() }]);
  await expect(tab(page)).not.toHaveAttribute('data-dirty');
});

test('mod_z_after_a_merge_undoes_the_merge', async ({ page }) => {
  const mock = await openFloor(page, { answer: { record_merge: { kind: 'clean', text: merged() } } });
  await typeWord(page);
  await changeOnDisk(page, mock, theirs());
  await bar(page).getByRole('button', { name: 'Merge' }).click();
  await expect.poll(() => sourceText(page)).toBe(merged());

  await editor(page).locator('.cm-content').focus();
  await page.keyboard.press('Control+Z');
  await expect.poll(() => sourceText(page)).toBe(mine());
  expect(callsOf(mock, 'record_undo')).toEqual([]);
});

test('own_save_event_does_nothing', async ({ page }) => {
  const saved = save();
  const mock = await openFloor(page);
  await typeWord(page);
  await page.keyboard.press('Control+S');
  await expect.poll(() => callsOf(mock, 'record_save')).toEqual([saved.args]);
  await expect(tab(page)).not.toHaveAttribute('data-dirty');

  await changeOnDisk(page, mock, { ...opened(), text: saved.args.text, base: saved.value.base });
  // The page of Read mode loads again; the editor and its buffer stay as they are.
  await expect
    .poll(() => mock.calls.filter((c) => c.cmd === 'record_view').length)
    .toBeGreaterThan(1);
  await expect(bar(page)).toHaveCount(0);
  await expect(status(page)).not.toContainText('reloaded');
  expect(await sourceText(page)).toBe(saved.args.text);
  await expect(tab(page)).not.toHaveAttribute('data-dirty');
});

test('deleted_dirty_tab_stays_with_save_disabled', async ({ page }) => {
  const sync = recording<Record<string, unknown>>('project_sync-reload').value;
  const removed = { ...sync, changed: [], removed: [{ id: 'f04-choir-hall', path: PATH }] };
  const mock = await openFloor(page);
  await typeWord(page);
  mock.answer('project_sync', removed);
  await mock.emit(EVENT);

  await expect(bar(page)).toContainText('f04-choir-hall was deleted on disk.');
  await expect(tab(page)).toHaveCount(1);
  await expect(tab(page)).toHaveAttribute('data-dirty', 'true');
  const saveButton = page.locator('.tu-toolbar').getByRole('button', { name: 'Save' });
  await expect(saveButton).toBeDisabled();
  await expect(saveButton).toHaveAttribute('title', 'The file was deleted on disk; restore it to save');
  await page.keyboard.press('Control+S');
  expect(callsOf(mock, 'record_save')).toEqual([]);
  expect(await sourceText(page)).toBe(mine());
});

test('a_moved_dirty_tab_keeps_its_buffer_and_saves_to_the_new_file', async ({ page }) => {
  // Synthetic move of the floor's file, not canon.
  const MOVED = 'world/hearth/f04-choir-hall-moved.md';
  const sync = recording<Record<string, unknown>>('project_sync-reload').value;
  const moved = { ...sync, changed: [], moved: [{ id: 'f04-choir-hall', from: PATH, to: MOVED }] };
  const view = recording<{ header: { record: Record<string, unknown> } }>('record_view-f04-choir-hall').value;
  const mock = await openFloor(page, {
    answer: { record_save: { base: 'synthetic-saved-base', findings: [], introduced: [] } },
  });
  await typeWord(page);
  // The save loads the tab's page again, from the new file.
  mock.answer('record_view', { ...view, header: { ...view.header, record: { ...view.header.record, path: MOVED } } });
  mock.answer('project_sync', moved);
  await mock.emit(EVENT);
  await expect.poll(() => callsOf(mock, 'project_sync').length).toBeGreaterThan(0);

  await expect(tab(page)).toHaveAttribute('data-dirty', 'true');
  await page.keyboard.press('Control+S');
  await expect
    .poll(() => callsOf(mock, 'record_save'))
    .toEqual([{ path: MOVED, base: opened().base, text: mine() }]);
});

// AC: CE-35.1
test('link_suggestions_after_a_move_ask_about_the_new_file', async ({ page }) => {
  // Synthetic move of the floor's file, not canon.
  const MOVED = 'world/hearth/f04-choir-hall-moved.md';
  const sync = recording<Record<string, unknown>>('project_sync-reload').value;
  // As P03 reports a move: the file at its new path is also read again (`changed`).
  const moved = {
    ...sync,
    changed: [{ id: 'f04-choir-hall', path: MOVED }],
    moved: [{ id: 'f04-choir-hall', from: PATH, to: MOVED }],
  };
  const view = recording<{ header: { record: Record<string, unknown> } }>('record_view-f04-choir-hall').value;
  const mock = await openFloor(page);
  await caretAtWord(page);
  mock.answer('project_sync', moved);
  mock.answer('record_view', { ...view, header: { ...view.header, record: { ...view.header.record, path: MOVED } } });
  mock.answer('record_open', opened());
  await mock.emit(EVENT);
  await expect.poll(() => callsOf(mock, 'record_view').at(-1)).toEqual({ id: 'f04-choir-hall', path: MOVED });
  await expect(editor(page)).toHaveClass(/cm-mode-source/);
  await editor(page).locator('.cm-content').focus();

  await page.keyboard.type('[[f0');
  await expect.poll(() => callsOf(mock, 'record_suggest').length).toBeGreaterThan(0);
  expect(callsOf(mock, 'record_suggest').at(-1)).toMatchObject({ path: MOVED });
});
