// The editor core (spec §5.2): one CodeMirror view per record tab, Write and Source mode in the
// same view (text and history carry over), the front-matter guard, and spell check off where the
// text is no prose. The records are the synthetic Codex fixture's, through recorded IPC.
//
// The page says it runs on Linux, and the browser's platform is pinned to Linux too, because
// CodeMirror reads its own default keys (Ctrl+Shift+Z for redo) from the browser's platform; the
// app's keymap gives redo its keys everywhere later in P12 (spec §5.13).

import { expect, test, type Locator, type Page } from '@playwright/test';

import { loadRecordings, replay } from './support/replay';

/** What `record_open` answered for the record `name`. */
function opened(name: string): { text: string; front: { from: number; to: number } } {
  const recording = loadRecordings().find((r) => r.name === `record_open-${name}`);
  if (recording === undefined) {
    throw new Error(`no recording record_open-${name}`);
  }
  return recording.value as ReturnType<typeof opened>;
}

/** Opens the app on the recorded last project, with the Codex. */
async function openProject(page: Page): Promise<void> {
  await page.addInitScript(() => {
    Object.defineProperty(navigator, 'platform', { get: () => 'Linux x86_64' });
  });
  await replay(page, {
    os: 'linux',
    use: ['project_last', 'codex_tree-who'],
    tolerate: ['record_draft', 'record_suggest'],
  });
  await page.goto('/');
  await expect(page.locator('.tu-titlebar')).toContainText('synthetic-codex');
}

/** The record window. */
const record = (page: Page): Locator => page.locator('[data-window="codex-record"]');

/** The editor in the record window. */
const editor = (page: Page): Locator => record(page).locator('.cm-editor');

/** Opens the floor from the Where tab, in Read mode. */
async function openFloor(page: Page): Promise<void> {
  await openProject(page);
  await page
    .locator('[data-window="codex-tree"] .tu-tree__row')
    .filter({ has: page.locator('.tu-tree__name', { hasText: 'The Choir-Hall' }) })
    .click();
  await expect(record(page).locator('.tu-rechead__id')).toHaveText('f04-choir-hall');
}

/** The document as the editor draws it: every line, in Source mode (no widgets). */
async function sourceText(page: Page): Promise<string> {
  await expect(editor(page)).toHaveClass(/cm-mode-source/);
  return (await editor(page).locator('.cm-content > .cm-line').allTextContents()).join('\n');
}

/** Switches to Write mode with Mod+E and waits for the focused editor. */
async function writeMode(page: Page): Promise<void> {
  await page.keyboard.press('Control+E');
  await expect(editor(page)).toHaveClass(/cm-mode-write/);
  await expect(editor(page)).toHaveClass(/cm-focused/);
}

test('write_and_source_switch_keeps_text_and_history', async ({ page }) => {
  await openFloor(page);
  const recorded = opened('f04-choir-hall').text;
  const toolbar = page.locator('.tu-toolbar');
  await writeMode(page);
  await expect(toolbar.getByRole('button', { name: /^Write$/ })).toHaveAttribute('aria-pressed', 'true');
  await expect(editor(page).locator('.cm-theos-front-widget')).toHaveText(
    /^front matter( · \d+ fields?)? · edit in the panel$/,
  );

  // Off the caret Write mode hides the heading's `## `.
  await editor(page).locator('.cm-line', { hasText: 'Synthetic heading' }).click();
  await page.keyboard.press('End');
  await page.keyboard.type(' very');
  await page.keyboard.press('Control+Shift+E');
  await expect(toolbar.getByRole('button', { name: /^Source$/ })).toHaveAttribute('aria-pressed', 'true');
  expect(await sourceText(page)).toBe(recorded.replace('## Synthetic heading', '## Synthetic heading very'));
  await expect(editor(page).locator('.cm-line.cm-theos-front').first()).toHaveText('---');

  await page.keyboard.press('Control+Z');
  expect(await sourceText(page)).toBe(recorded);

  // Mod+E from Source goes to Write, and again to Read: P11's page.
  await page.keyboard.press('Control+E');
  await expect(editor(page)).toHaveClass(/cm-mode-write/);
  await page.keyboard.press('Control+E');
  await expect(editor(page)).toHaveCount(0);
  await expect(record(page).locator('.tu-prose')).toBeVisible();
  await expect(toolbar.getByRole('button', { name: /^Read$/ })).toHaveAttribute('aria-pressed', 'true');
});

// AC: CE-34.1
test('select_all_and_type_never_touches_front_matter', async ({ page }) => {
  await openFloor(page);
  const { text: recorded, front } = opened('f04-choir-hall');
  // The front matter's lines, the line break behind the closing fence included.
  const frontLines = recorded.slice(0, front.to + 1);
  await writeMode(page);
  await page.keyboard.press('Control+A');
  await page.keyboard.type('x');
  await page.keyboard.press('Control+Shift+E');
  expect(await sourceText(page)).toBe(`${frontLines}x`);

  await page.keyboard.press('Control+Z');
  expect(await sourceText(page)).toBe(recorded);
  await page.keyboard.press('Control+Shift+Z');
  expect(await sourceText(page)).toBe(`${frontLines}x`);
});

test('the_seg_switches_modes_and_tabs_keep_theirs', async ({ page }) => {
  await openFloor(page);
  const toolbar = page.locator('.tu-toolbar');
  await toolbar.getByRole('button', { name: /^Source$/ }).click();
  await expect(editor(page)).toHaveClass(/cm-mode-source/);
  await page
    .locator('[data-window="codex-used-by"] .tu-prop')
    .filter({ hasText: 'The shrine hums' })
    .click();
  await expect(record(page).locator('.tu-rechead__id')).toHaveText('S-004');
  await expect(editor(page)).toHaveCount(0);
  await expect(toolbar.getByRole('button', { name: /^Read$/ })).toHaveAttribute('aria-pressed', 'true');
  await record(page).getByRole('tab', { name: 'f04-choir-hall' }).click();
  await expect(editor(page)).toHaveClass(/cm-mode-source/);
  await toolbar.getByRole('button', { name: /^Read$/ }).click();
  await expect(editor(page)).toHaveCount(0);
});

test('spellcheck_off_on_links_and_attribute_lines', async ({ page }) => {
  await openFloor(page);
  await page
    .locator('[data-window="codex-used-by"] .tu-prop')
    .filter({ hasText: 'The shrine hums' })
    .click();
  await expect(record(page).locator('.tu-rechead__id')).toHaveText('S-004');
  await writeMode(page);
  const content = editor(page).locator('.cm-content');
  await expect(content).toHaveAttribute('spellcheck', 'true');
  await expect(content).toHaveAttribute('lang', 'en');
  // Off the caret an attribute line is a beat row and a voice title the voice head, whose widget
  // hosts are out of spell check; their raw lines are read in Source mode below.
  await expect(content.locator('.cm-theos-beat').first()).toHaveAttribute('spellcheck', 'false');
  await expect(content.locator('.cm-theos-callout-head').first()).toHaveAttribute(
    'spellcheck',
    'false',
  );
  // Off the caret a link is a chip, whose host is out of spell check: a click on the voice head
  // shows the title raw, its links as chips.
  await content.locator('.cm-theos-callout-head').first().click();
  await expect(content.locator('.cm-line', { hasText: '[!voice]' })).toHaveCount(1);
  await expect(
    content.locator('.cm-theos-chip', { hasText: 'The Fates spin for those who climb' }).first(),
  ).toHaveAttribute('spellcheck', 'false');
  await expect(content.locator('.cm-line', { hasText: "The player's first night" })).not.toHaveAttribute(
    'spellcheck',
    'false',
  );
  await expect(editor(page).locator('.cm-theos-front-widget')).toHaveAttribute('spellcheck', 'false');
  // A raw link (Source mode draws every link raw) is out of spell check too.
  await page.keyboard.press('Control+Shift+E');
  await expect(editor(page)).toHaveClass(/cm-mode-source/);
  await expect(content.locator('.cm-theos-nospell', { hasText: '[[B-016]]' }).first()).toHaveAttribute(
    'spellcheck',
    'false',
  );
  // So are the raw attribute lines and the raw voice title.
  await expect(content.locator('.cm-line', { hasText: /^at:: / }).first()).toHaveAttribute(
    'spellcheck',
    'false',
  );
  await expect(content.locator('.cm-line', { hasText: '[!voice]' })).toHaveAttribute(
    'spellcheck',
    'false',
  );
});
