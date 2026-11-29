// The draft client (spec §5.5): text typed in the editor is checked by Rust before it is saved.
// Findings show as marks in the text and as unsaved rows in Validation, and Read mode draws the
// draft over a dirty buffer. The answers are recorded (`record_draft-dangling` is the floor with
// ` [[nowhere]]` typed behind "have").

import { expect, test, type Page } from '@playwright/test';

import { replay, type Replay } from './support/replay';

/** Opens the app on the recorded project and the floor, in Read mode; returns the replay. */
async function openFloor(page: Page): Promise<Replay> {
  await page.addInitScript(() => {
    Object.defineProperty(navigator, 'platform', { get: () => 'Linux x86_64' });
  });
  const mock = await replay(page, {
    os: 'linux',
    use: ['project_last', 'codex_tree-who'],
    tolerate: ['record_draft', 'record_suggest'],
  });
  await page.goto('/');
  await page
    .locator('[data-window="codex-tree"] .tu-tree__row')
    .filter({ has: page.locator('.tu-tree__name', { hasText: 'The Choir-Hall' }) })
    .click();
  await expect(page.locator('[data-window="codex-record"] .tu-rechead__id')).toHaveText(
    'f04-choir-hall',
  );
  return mock;
}

/** Switches to Write mode and types ` [[nowhere]]` behind "have" in the first paragraph. */
async function typeDangling(page: Page): Promise<void> {
  await page.keyboard.press('Control+E');
  const editor = page.locator('[data-window="codex-record"] .cm-editor');
  await expect(editor).toHaveClass(/cm-focused/);
  // The caret starts at the body; the paragraph begins there, and "have" ends 53 units in.
  for (let step = 0; step < 53; step += 1) {
    await page.keyboard.press('ArrowRight');
  }
  await page.keyboard.type(' [[nowhere]]');
}

// AC: CE-35.2
test('a_dangling_link_shows_as_an_error_before_saving', async ({ page }) => {
  const mock = await openFloor(page);
  await typeDangling(page);

  const editor = page.locator('[data-window="codex-record"] .cm-editor');
  // Under the caret the link is raw and marked as an error.
  await expect(editor.locator('.cm-theos-error', { hasText: '[[nowhere]]' })).toHaveCount(1);
  // Off the caret it is a red chip with ✕.
  await page.keyboard.press('Control+Home');
  const chip = editor.locator('.cm-theos-chip .tu-link.is-reject', { hasText: 'nowhere' });
  await expect(chip).toHaveCount(1);
  await expect(chip.locator('.tu-link__id')).toHaveText('✕');
  await expect(editor.locator('.cm-line', { hasText: '[[nowhere]]' })).toHaveCount(0);

  const row = page
    .locator('[data-window="codex-validation"] .tu-val[data-unsaved]')
    .filter({ hasText: 'link/dangling' })
    .filter({ hasText: '`nowhere` names no record' });
  await expect(row).toHaveCount(1);
  await expect(row).toContainText('unsaved');
  expect(mock.calls.some((call) => call.cmd === 'record_save')).toBe(false);

  // A click on the row puts the caret on the range.
  await row.click();
  await expect(editor).toHaveClass(/cm-focused/);
  await page.keyboard.type('Z');
  await expect(editor.locator('.cm-line', { hasText: 'Z[[nowhere]]' })).toHaveCount(1);
});

test('read_mode_over_a_dirty_buffer_shows_the_draft', async ({ page }) => {
  await openFloor(page);
  await typeDangling(page);
  await page.locator('.tu-toolbar').getByRole('button', { name: /^Read$/ }).click();
  const body = page.locator('[data-window="codex-record"] .tu-prose');
  await expect(body.locator('.tu-link.is-reject', { hasText: 'nowhere' })).toHaveCount(1);
  // The saved page's own dangling link is still there beside it.
  await expect(body.locator('.tu-link.is-reject')).toHaveCount(2);
});
