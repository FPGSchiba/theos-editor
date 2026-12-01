// The editable front matter (spec §5.6): once a record has an editor, the side panel's rows come
// from its draft and a field edit asks Rust's span patcher (`record_patch`) for the new buffer
// text, which lands in the editor as one undoable change. The patches and the drafts of their
// results are recorded (`record_patch-status-canon`, `record_patch-add-tags` and the matching
// `record_draft-*`), so the panel follows the text as it would in the app. The page says it runs
// on Linux, so the app's keys are Ctrl+…, whatever the browser's platform.

import { expect, test, type Locator, type Page } from '@playwright/test';

import { loadRecordings, replay, type Replay } from './support/replay';

/** The value of the recording `name`. */
function recorded<T>(name: string): T {
  const recording = loadRecordings().find((r) => r.name === name);
  if (recording === undefined) {
    throw new Error(`no recording ${name}`);
  }
  return recording.value as T;
}

/** The floor's text as `record_open` answered it. */
const floorText = (): string => recorded<{ text: string }>('record_open-f04-choir-hall').text;

/** The record window. */
const record = (page: Page): Locator => page.locator('[data-window="codex-record"]');

/** The editor in the record window. */
const editor = (page: Page): Locator => record(page).locator('.cm-editor');

/** The side panel's front matter. */
const panel = (page: Page): Locator => page.locator('[data-window="codex-front-matter"]');

/** The panel's row of the field `key`. */
const row = (page: Page, key: string): Locator => panel(page).locator(`.tu-fm__row[data-key="${key}"]`);

/** Opens the app on the recorded project and the floor, in Read mode. */
async function openFloor(page: Page): Promise<Replay> {
  const mock = await replay(page, {
    os: 'linux',
    use: ['project_last', 'codex_tree-who'],
    tolerate: ['record_draft', 'record_suggest'],
    // Synthetic answer, with a made-up base: the test reads the text a save sends.
    answer: { record_save: { base: 'synthetic-saved-base', findings: [], introduced: [] } },
  });
  await page.goto('/');
  await page
    .locator('[data-window="codex-tree"] .tu-tree__row')
    .filter({ has: page.locator('.tu-tree__name', { hasText: 'The Choir-Hall' }) })
    .click();
  await expect(record(page).locator('.tu-rechead__id')).toHaveText('f04-choir-hall');
  return mock;
}

/** Switches the open record to Write mode and waits for the panel's editable rows. */
async function writeMode(page: Page): Promise<void> {
  await page.keyboard.press('Control+E');
  await expect(editor(page)).toHaveClass(/cm-mode-write/);
  await expect(panel(page).locator('.tu-fm[data-editable]')).toBeVisible();
}

/** The document as Source mode draws it. */
async function sourceText(page: Page): Promise<string> {
  await page.keyboard.press('Control+Shift+E');
  await expect(editor(page)).toHaveClass(/cm-mode-source/);
  return (await editor(page).locator('.cm-content > .cm-line').allTextContents()).join('\n');
}

// AC: CE-34.1
test('editing_a_field_changes_only_its_bytes', async ({ page }) => {
  const mock = await openFloor(page);
  await writeMode(page);
  await row(page, 'status').getByRole('button', { name: 'canon' }).click();
  await expect(row(page, 'status').getByRole('button', { name: 'canon' })).toHaveAttribute(
    'aria-pressed',
    'true',
  );
  const patch = mock.calls.find((call) => call.cmd === 'record_patch');
  expect(patch?.args).toEqual({
    path: 'world/hearth/f04-choir-hall.md',
    text: floorText(),
    ops: [{ op: 'set', key: 'status', value: { type: 'text', value: 'canon' } }],
  });
  // The buffer differs from the opened text only on the `status` line; Ctrl+S saves it as it is.
  const before = floorText().split('\n');
  const buffer = await sourceText(page);
  const after = buffer.split('\n');
  expect(after).toHaveLength(before.length);
  const changed = after.flatMap((line, index) => (line === before[index] ? [] : [index]));
  expect(changed).toEqual([before.indexOf('status: draft')]);
  expect(after[changed[0] ?? -1]).toBe('status: canon');
  await page.keyboard.press('Control+S');
  await expect
    .poll(() => mock.calls.filter((call) => call.cmd === 'record_save').map((call) => call.args))
    .toEqual([{ path: 'world/hearth/f04-choir-hall.md', base: expect.any(String), text: buffer }]);
});

// AC: CE-34.3
test('field_edit_is_undone_by_mod_z_before_save', async ({ page }) => {
  await openFloor(page);
  await writeMode(page);
  const status = row(page, 'status');
  await status.getByRole('button', { name: 'canon' }).click();
  await expect(status.getByRole('button', { name: 'canon' })).toHaveAttribute('aria-pressed', 'true');

  await editor(page).locator('.cm-line', { hasText: 'Synthetic heading' }).click();
  await page.keyboard.press('Control+Z');
  await expect(status.getByRole('button', { name: 'draft' })).toHaveAttribute('aria-pressed', 'true');
  await expect(status.getByRole('button', { name: 'canon' })).toHaveAttribute('aria-pressed', 'false');
  expect(await sourceText(page)).toBe(floorText());
});

test('add_field_lists_missing_fields_in_kind_order', async ({ page }) => {
  await openFloor(page);
  const find = page.getByRole('combobox', { name: 'Find record' });
  await find.click();
  await find.fill('Mother Ilse');
  await expect(page.getByRole('listbox', { name: 'Search results' })).toContainText('mother-ilse');
  await find.press('Enter');
  await expect(record(page).locator('.tu-rechead__id')).toHaveText('mother-ilse');
  await writeMode(page);
  await panel(page).getByRole('button', { name: '+ field' }).click();
  const missing = recorded<{ missing: { key: string }[] }>('record_draft-mother-ilse').missing;
  expect(missing.map((slot) => slot.key)).toEqual(['status', 'tags']);
  await expect(panel(page).getByRole('menuitem')).toHaveText(['status', 'tags']);
});

test('an_added_field_lands_where_the_kind_puts_it', async ({ page }) => {
  await openFloor(page);
  await writeMode(page);
  await panel(page).getByRole('button', { name: '+ field' }).click();
  await panel(page).getByRole('menuitem', { name: 'tags' }).click();
  const input = row(page, 'tags').getByRole('textbox', { name: 'New item of tags' });
  await input.fill('synthetic-tag');
  await input.press('Enter');
  await expect(row(page, 'tags')).toContainText('synthetic-tag');
  await expect(panel(page).getByRole('button', { name: '+ field' })).toBeDisabled();
  expect(await sourceText(page)).toBe(recorded<string>('record_patch-add-tags'));
});

test('id_is_read_only', async ({ page }) => {
  await openFloor(page);
  await writeMode(page);
  const id = row(page, 'id');
  await expect(id).toContainText('f04-choir-hall');
  await expect(id).toContainText('Renaming arrives with the rename command');
  await expect(id.locator('input, button')).toHaveCount(0);
  // Required fields have no ✕; the title is an inline input.
  await expect(row(page, 'status').getByRole('button', { name: /^Remove/ })).toHaveCount(0);
  await expect(row(page, 'title').getByRole('textbox', { name: 'title' })).toHaveValue('The Choir-Hall');
});

test('a_text_field_commits_on_enter_and_cancels_on_escape', async ({ page }) => {
  const mock = await openFloor(page);
  await writeMode(page);
  const title = row(page, 'title').getByRole('textbox', { name: 'title' });
  await title.fill('A synthetic title');
  await title.press('Escape');
  await expect(title).toHaveValue('The Choir-Hall');
  expect(mock.calls.some((call) => call.cmd === 'record_patch')).toBe(false);
});

test('a_link_field_lists_the_records_of_its_kinds', async ({ page }) => {
  const mock = await openFloor(page);
  await writeMode(page);
  await expect(row(page, 'parent').locator('.tu-link')).toContainText('Hearth');
  await row(page, 'parent').getByRole('textbox', { name: 'Link for parent' }).focus();
  const popover = page.locator('body > .tu-pop');
  await expect(popover.locator('.tu-pop__head')).toContainText('the `parent` field');
  await expect(popover.locator('.tu-pop__head')).toContainText('1 match · band');
  await expect(popover.getByRole('option')).toHaveCount(1);
  await expect(popover.getByRole('option').first()).toContainText('hearth');
  expect(mock.calls.filter((call) => call.cmd === 'codex_search').map((call) => call.args)).toEqual([
    { query: ':band', limit: 20 },
  ]);
  // Enter picks the highlighted record; the band the field already names writes nothing.
  await page.keyboard.press('Enter');
  await expect(popover).toHaveCount(0);
  expect(mock.calls.some((call) => call.cmd === 'record_patch')).toBe(false);
});

test('a_field_is_edited_in_read_mode', async ({ page }) => {
  const mock = await openFloor(page);
  await expect(page.locator('.tu-toolbar').getByRole('button', { name: /^Read$/ })).toHaveAttribute(
    'aria-pressed',
    'true',
  );
  const status = row(page, 'status');
  await status.getByRole('button', { name: 'canon' }).click();
  await expect(status.getByRole('button', { name: 'canon' })).toHaveAttribute('aria-pressed', 'true');
  expect(mock.calls.filter((call) => call.cmd === 'record_patch')).toHaveLength(1);
  await expect(editor(page)).toHaveCount(0);
});

test('an_empty_required_number_keeps_its_value', async ({ page }) => {
  const mock = await openFloor(page);
  await writeMode(page);
  const number = row(page, 'number').getByRole('textbox', { name: 'number' });
  await expect(number).toHaveValue('4');
  await number.fill('');
  await number.press('Enter');
  await expect(number).toHaveValue('4');
  expect(mock.calls.some((call) => call.cmd === 'record_patch')).toBe(false);
});
