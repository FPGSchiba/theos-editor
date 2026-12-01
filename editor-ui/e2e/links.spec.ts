// Write mode's live preview (spec §4.1, §5.3): a link is a chip off the caret and raw while the
// caret or a selection touches it, Mod+click opens its target, and Markdown marks hide off the
// caret. The floor is the synthetic Codex fixture's, through recorded IPC; its draft is recorded
// (`record_draft-f04-choir-hall`), and a draft of typed text is tolerated (the editor keeps the
// last draft, mapped through the typing).

import { expect, test, type Locator, type Page } from '@playwright/test';

import { loadRecordings, replay } from './support/replay';

/** What `record_open` answered for the floor. */
function floorText(): string {
  const recording = loadRecordings().find((r) => r.name === 'record_open-f04-choir-hall');
  if (recording === undefined) {
    throw new Error('no recording record_open-f04-choir-hall');
  }
  return (recording.value as { text: string }).text;
}

/** The record window. */
const record = (page: Page): Locator => page.locator('[data-window="codex-record"]');

/** The editor in the record window. */
const editor = (page: Page): Locator => record(page).locator('.cm-editor');

/** The chip of C-031 in the editor. */
const clueChip = (page: Page): Locator =>
  editor(page).locator('.cm-theos-chip', { hasText: 'A spirit murmurs a word in a dead tongue' });

/** The line of the list item that links C-031. */
const listLine = (page: Page): Locator =>
  editor(page).locator('.cm-line', { hasText: 'Synthetic list item' });

/** Opens the floor in Write mode, with the chips of its recorded draft drawn. */
async function openFloorInWrite(page: Page): Promise<void> {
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
  await page.keyboard.press('Control+E');
  await expect(editor(page)).toHaveClass(/cm-mode-write/);
  await expect(editor(page)).toHaveClass(/cm-focused/);
  await expect(clueChip(page)).toHaveCount(1);
}

/** The document as Source mode draws it. */
async function sourceText(page: Page): Promise<string> {
  await page.keyboard.press('Control+Shift+E');
  await expect(editor(page)).toHaveClass(/cm-mode-source/);
  return (await editor(page).locator('.cm-content > .cm-line').allTextContents()).join('\n');
}

/** Puts the caret at the end of the list item's line, behind its link. */
async function caretBehindTheClue(page: Page): Promise<void> {
  await listLine(page).getByText('Synthetic list item').click();
  await page.keyboard.press('End');
}

// AC: CE-35.2
test('clicking_a_chip_shows_its_raw_link', async ({ page }) => {
  await openFloorInWrite(page);
  await expect(listLine(page)).not.toContainText('[[C-031]]');
  await expect(clueChip(page)).toHaveAttribute('spellcheck', 'false');

  await clueChip(page).click();
  await expect(listLine(page)).toContainText('[[C-031]]');
  await expect(clueChip(page)).toHaveCount(0);
  // The caret stays in the raw link: two steps back from the line's end is inside the id.
  await page.keyboard.press('End');
  await page.keyboard.press('ArrowLeft');
  await page.keyboard.press('ArrowLeft');
  await page.keyboard.type('x');
  await expect(listLine(page)).toContainText('[[C-031x]]');
  expect(await sourceText(page)).toBe(floorText().replace('[[C-031]]', '[[C-031x]]'));
});

test('mod_click_opens_the_target', async ({ page }) => {
  await openFloorInWrite(page);
  await clueChip(page).click({ modifiers: ['Control'] });
  await expect(record(page).locator('.tu-rechead__id')).toHaveText('C-031');
  await expect(record(page).getByRole('tab')).toHaveText(['f04-choir-hall', 'C-031']);
});

test('mod_click_beside_a_line_end_link_opens_nothing', async ({ page }) => {
  await openFloorInWrite(page);
  const box = await listLine(page).boundingBox();
  const chip = await clueChip(page).boundingBox();
  if (box === null || chip === null) {
    throw new Error('the list line or its chip is not drawn');
  }
  // Right of the chip, in the line's empty space: the pointer's position is the line's end.
  const x = box.x + box.width - 4;
  expect(x).toBeGreaterThan(chip.x + chip.width);
  await page.mouse.move(x, box.y + box.height / 2);
  await page.keyboard.down('Control');
  await page.mouse.down();
  await page.mouse.up();
  await page.keyboard.up('Control');
  // A plain press: the caret lands at the line's end, behind the link, which shows raw.
  await expect(listLine(page)).toContainText('[[C-031]]');
  await expect(record(page).getByRole('tab')).toHaveText(['f04-choir-hall']);
});

test('mod_enter_off_a_link_is_left_to_a_text_field', async ({ page }) => {
  await openFloorInWrite(page);
  const field = page.getByRole('combobox', { name: 'Find record' });
  await field.click();
  const prevented = await page.evaluate(
    () =>
      new Promise<boolean>((resolve) => {
        window.addEventListener('keydown', (event) => resolve(event.defaultPrevented), { once: true });
        document.activeElement?.dispatchEvent(
          new KeyboardEvent('keydown', { key: 'Enter', code: 'Enter', ctrlKey: true, bubbles: true, cancelable: true }),
        );
      }),
  );
  expect(prevented).toBe(false);
});

test('mod_enter_opens_the_link_at_the_caret', async ({ page }) => {
  await openFloorInWrite(page);
  await caretBehindTheClue(page);
  await page.keyboard.press('Control+Enter');
  await expect(record(page).locator('.tu-rechead__id')).toHaveText('C-031');
});

test('backspace_after_a_chip_edits_the_raw_link', async ({ page }) => {
  await openFloorInWrite(page);
  await caretBehindTheClue(page);
  await expect(listLine(page)).toContainText('[[C-031]]');
  await page.keyboard.press('Backspace');
  await expect(listLine(page)).toContainText('[[C-031]');
  expect(await sourceText(page)).toBe(floorText().replace('[[C-031]]', '[[C-031]'));
});

// The recorded fixture has no `ä` before a link, so the test types one; the draft of the new text
// is not recorded, and the chip stays on the link through the mapped last draft.
test('utf16_chip_position_after_umlaut', async ({ page }) => {
  await openFloorInWrite(page);
  await caretBehindTheClue(page);
  for (let step = 0; step < '[[C-031]]'.length; step += 1) {
    await page.keyboard.press('ArrowLeft');
  }
  await page.keyboard.type('ä');
  await page.keyboard.press('Home');
  await expect(clueChip(page)).toHaveCount(1);
  const before = await listLine(page).evaluate((line) => {
    const chip = line.querySelector('.cm-theos-chip');
    return (line.textContent ?? '').replace(chip?.textContent ?? '', '');
  });
  expect(before).toBe('- Synthetic list item: ä');
  expect(await sourceText(page)).toBe(floorText().replace('[[C-031]]', 'ä[[C-031]]'));
});

test('markdown_marks_hide_off_the_caret', async ({ page }) => {
  await openFloorInWrite(page);
  const heading = editor(page).locator('.cm-line', { hasText: 'Synthetic heading' });
  await heading.click();
  await page.keyboard.press('End');
  await page.keyboard.press('Enter');
  await page.keyboard.type('**x**');
  // On the caret's line the marks show raw; the heading's hashes hide off it.
  const typed = editor(page).locator('.cm-line').filter({ has: page.locator('.cm-theos-strong') });
  await expect(typed).toHaveText('**x**');
  await expect(heading).toHaveText('Synthetic heading');

  await page.keyboard.press('ArrowUp');
  await expect(typed).toHaveText('x');
  await expect(typed.locator('.cm-theos-strong')).toHaveCSS('font-weight', '600');
  await expect(heading).toHaveText('## Synthetic heading');
});
