// The `[[` popover (spec §5.4, CE-35.1): typing `[[` after `at:: ` lists the records of the kinds
// that place allows, in a popover mounted on the body; Enter picks the highlighted one and Escape
// closes. The answers are recorded (`record_suggest-at`, `record_suggest-prose`): the final call
// must match its recording, so each query is typed in one go and the 80 ms debounce fires once.

import { expect, test, type Locator, type Page } from '@playwright/test';

import { loadRecordings, replay } from './support/replay';

/** The text `record_open` answered for the recording `name`. */
function openedText(name: string): string {
  const recording = loadRecordings().find((r) => r.name === name);
  if (recording === undefined) {
    throw new Error(`no recording ${name}`);
  }
  return (recording.value as { text: string }).text;
}

/** The record window. */
const record = (page: Page): Locator => page.locator('[data-window="codex-record"]');

/** The editor in the record window. */
const editor = (page: Page): Locator => record(page).locator('.cm-editor');

/** The popover, which lives on the body, outside the editor. */
const popover = (page: Page): Locator => page.locator('body > .tu-pop');

/** Opens the app on the recorded project and the floor, in Read mode. */
async function openFloor(page: Page): Promise<void> {
  await page.addInitScript(() => {
    Object.defineProperty(navigator, 'platform', { get: () => 'Linux x86_64' });
  });
  await replay(page, {
    os: 'linux',
    use: ['project_last', 'codex_tree-who'],
    tolerate: ['record_draft', 'record_suggest'],
  });
  await page.goto('/');
  await page
    .locator('[data-window="codex-tree"] .tu-tree__row')
    .filter({ has: page.locator('.tu-tree__name', { hasText: 'The Choir-Hall' }) })
    .click();
  await expect(record(page).locator('.tu-rechead__id')).toHaveText('f04-choir-hall');
}

/** Opens the floor in Write mode. */
async function openFloorInWrite(page: Page): Promise<void> {
  await openFloor(page);
  await page.keyboard.press('Control+E');
  await expect(editor(page)).toHaveClass(/cm-mode-write/);
  await expect(editor(page)).toHaveClass(/cm-focused/);
}

/** The document as Source mode draws it. */
async function sourceText(page: Page): Promise<string> {
  await page.keyboard.press('Control+Shift+E');
  await expect(editor(page)).toHaveClass(/cm-mode-source/);
  return (await editor(page).locator('.cm-content > .cm-line').allTextContents()).join('\n');
}

/** Opens the script S-004 (from the floor's "used by") in Write mode. */
async function openScriptInWrite(page: Page): Promise<void> {
  await openFloor(page);
  await page
    .locator('[data-window="codex-used-by"] .tu-prop')
    .filter({ hasText: 'The shrine hums' })
    .click();
  await expect(record(page).locator('.tu-rechead__id')).toHaveText('S-004');
  await page.keyboard.press('Control+E');
  await expect(editor(page)).toHaveClass(/cm-mode-write/);
  await expect(editor(page)).toHaveClass(/cm-focused/);
}

// AC: CE-35.1
test('at_line_suggests_only_locations_and_floors', async ({ page }) => {
  await openScriptInWrite(page);
  // The first `at::` row turns raw under the caret; its link goes, and `[[f0` takes its place.
  await editor(page).locator('.cm-theos-beat').first().click();
  const atLine = editor(page).locator('.cm-line', { hasText: 'at::' });
  await expect(atLine).toHaveCount(1);
  await page.keyboard.press('End');
  for (let step = 0; step < '[[f04-choir-hall]]'.length; step += 1) {
    await page.keyboard.press('Shift+ArrowLeft');
  }
  await page.keyboard.type('[[f0');

  await expect(popover(page)).toHaveCount(1);
  const head = popover(page).locator('.tu-pop__head');
  await expect(head).toContainText('the `at::` link');
  await expect(head).toContainText('location, floor');
  const rows = popover(page).locator('.tu-pop__row');
  await expect(rows).toHaveCount(1);
  for (const kind of await rows.locator('.tu-pop__kind').allTextContents()) {
    expect(['location', 'floor']).toContain(kind);
  }
  await expect(rows.first().locator('.tu-pop__id')).toHaveText('f04-choir-hall');

  await page.keyboard.press('Enter');
  await expect(popover(page)).toHaveCount(0);
  await expect(atLine).toContainText('[[f04-choir-hall]]');
  expect(await sourceText(page)).toBe(openedText('record_open-S-004'));
});

// AC: CE-35.1
test('prose_suggests_every_kind', async ({ page }) => {
  await openFloorInWrite(page);
  // The caret goes behind "have"; the typed space and `[[f0` make the recorded text.
  const lead = 'A half-buried resonating chamber the Hearth folk have';
  await page.keyboard.press('Control+Home');
  for (let step = 0; step < lead.length; step += 1) {
    await page.keyboard.press('ArrowRight');
  }
  await page.keyboard.type(' [[f0');

  await expect(popover(page)).toHaveCount(1);
  const head = popover(page).locator('.tu-pop__head');
  await expect(head).toContainText('a mention');
  await expect(head).toContainText('tower, band, floor, location');
  await expect(head).toContainText('map-version');
  await expect(popover(page).locator('.tu-pop__row')).toHaveCount(2);
  await page.keyboard.press('ArrowDown');
  await expect(popover(page).locator('.tu-pop__row.is-active .tu-pop__id')).toHaveText(
    'f04-choir-hall-art',
  );
  await page.keyboard.press('Tab');
  await expect(popover(page)).toHaveCount(0);
  expect(await sourceText(page)).toContain('have [[f04-choir-hall-art]] turned');
});

test('escape_closes_the_popover_and_nothing_else', async ({ page }) => {
  await openFloorInWrite(page);
  await page.keyboard.press('Control+Home');
  for (let step = 0; step < 'A half-buried resonating chamber the Hearth folk have'.length; step += 1) {
    await page.keyboard.press('ArrowRight');
  }
  await page.keyboard.type(' [[f0');
  await expect(popover(page)).toHaveCount(1);
  await page.keyboard.press('Escape');
  await expect(popover(page)).toHaveCount(0);
  await expect(editor(page)).toHaveClass(/cm-focused/);
  await expect(editor(page)).toHaveClass(/cm-mode-write/);
  // With no popover, Enter is the editor's again.
  await page.keyboard.press('Enter');
  await expect(editor(page).locator('.cm-line', { hasText: /^\s*turned into/ })).toHaveCount(1);
});

test('no_popover_in_inline_code', async ({ page }) => {
  await openFloorInWrite(page);
  await page.keyboard.press('Control+End');
  await page.keyboard.press('Enter');
  await page.keyboard.type('`a b`');
  for (let step = 0; step < 3; step += 1) {
    await page.keyboard.press('ArrowLeft');
  }
  await page.keyboard.type('[[f0');
  await expect(editor(page).locator('.cm-line', { hasText: '`a[[f0 b`' })).toHaveCount(1);
  // Long enough for the 80 ms debounce and an answer.
  await page.waitForTimeout(400);
  await expect(popover(page)).toHaveCount(0);
});

/** Opens the floor in Write mode with the popover showing the prose answer. */
async function openPopover(page: Page): Promise<void> {
  await openFloorInWrite(page);
  await page.keyboard.press('Control+Home');
  for (let step = 0; step < 'A half-buried resonating chamber the Hearth folk have'.length; step += 1) {
    await page.keyboard.press('ArrowRight');
  }
  await page.keyboard.type(' [[f0');
  await expect(popover(page)).toHaveCount(1);
}

test('source_mode_closes_the_popover', async ({ page }) => {
  await openPopover(page);
  await page.keyboard.press('Control+Shift+E');
  await expect(editor(page)).toHaveClass(/cm-mode-source/);
  await expect(popover(page)).toHaveCount(0);
});

test('read_mode_closes_the_popover', async ({ page }) => {
  await openPopover(page);
  await page.keyboard.press('Control+E');
  await expect(editor(page)).toHaveCount(0);
  await expect(popover(page)).toHaveCount(0);
});

test('arrow_keys_move_the_highlight_in_the_same_popover', async ({ page }) => {
  await openPopover(page);
  const handle = await popover(page).elementHandle();
  await page.keyboard.press('ArrowDown');
  await expect(popover(page).locator('.tu-pop__row.is-active .tu-pop__id')).toHaveText('f04-choir-hall-art');
  expect(await handle?.evaluate((node) => node.isConnected)).toBe(true);
});
