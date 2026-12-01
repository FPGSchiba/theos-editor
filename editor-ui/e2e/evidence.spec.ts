// Evidence screenshots for the P12 pull request (spec §5.14): Write and Source mode of the floor,
// the `[[` popover, a flagged developer word, the merge bar and the compare view, drawn from the
// recorded IPC. They go to `test-results/evidence/` (git-ignored) and are attached to the PR by
// hand; nothing here asserts a behaviour, the other specs do.

import { expect, test, type Locator, type Page } from '@playwright/test';

import { loadRecordings, replay, type Replay } from './support/replay';

test.skip(
  !process.env.THEOS_EVIDENCE,
  'evidence screenshots for the PR only: set THEOS_EVIDENCE=1',
);

/** Where the PNGs go. */
const OUT = 'test-results/evidence';

const record = (page: Page): Locator => page.locator('[data-window="codex-record"]');
const editor = (page: Page): Locator => record(page).locator('.cm-editor').first();

/** The recording `name`. */
function recorded(name: string): { args: { text: string }; value: unknown } {
  const found = loadRecordings().find((r) => r.name === name);
  if (found === undefined) {
    throw new Error(`no recording ${name}`);
  }
  return found as unknown as { args: { text: string }; value: unknown };
}

/** Opens the app on the recorded project and the floor, in Read mode. */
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
  await expect(record(page).locator('.tu-rechead__id')).toHaveText('f04-choir-hall');
  return mock;
}

/** Saves a shot of the whole page as `name`. */
async function shot(page: Page, name: string): Promise<void> {
  await page.screenshot({ path: `${OUT}/${name}.png` });
}

test('write_and_source_mode_of_the_floor', async ({ page }) => {
  await openFloor(page);
  await page.keyboard.press('Control+E');
  await expect(editor(page)).toHaveClass(/cm-mode-write/);
  await page.keyboard.press('Control+End');
  await shot(page, '01-floor-write');
  await page.keyboard.press('Control+Shift+E');
  await expect(editor(page)).toHaveClass(/cm-mode-source/);
  await shot(page, '02-floor-source');
});

test('the_link_popover_on_an_at_line', async ({ page }) => {
  await openFloor(page);
  await page
    .locator('[data-window="codex-used-by"] .tu-prop')
    .filter({ hasText: 'The shrine hums' })
    .click();
  await expect(record(page).locator('.tu-rechead__id')).toHaveText('S-004');
  await page.keyboard.press('Control+E');
  await expect(editor(page)).toHaveClass(/cm-mode-write/);
  await editor(page).locator('.cm-theos-beat').first().click();
  await page.keyboard.press('End');
  for (let step = 0; step < '[[f04-choir-hall]]'.length; step += 1) {
    await page.keyboard.press('Shift+ArrowLeft');
  }
  await page.keyboard.type('[[f0');
  await expect(page.locator('body > .tu-pop')).toHaveCount(1);
  await shot(page, '03-popover');
});

test('a_flagged_developer_word', async ({ page }) => {
  await openFloor(page);
  await page.keyboard.press('Control+E');
  await expect(editor(page)).toHaveClass(/cm-mode-write/);
  await page.keyboard.press('Control+End');
  const speech = editor(page).locator('.cm-line', { hasText: 'climb. Hum with me' });
  await speech.getByText('The Fates spin').click();
  const box = await speech.evaluate((element) => {
    const walker = document.createTreeWalker(element, NodeFilter.SHOW_TEXT);
    for (let node = walker.nextNode(); node !== null; node = walker.nextNode()) {
      const at = node.textContent?.indexOf('Hum') ?? -1;
      if (at >= 0) {
        const range = document.createRange();
        range.setStart(node, at);
        range.setEnd(node, at + 3);
        const rect = range.getBoundingClientRect();
        return { x: rect.x + rect.width / 2, y: rect.y + rect.height / 2 };
      }
    }
    return null;
  });
  expect(box).not.toBeNull();
  await page.mouse.dblclick(box?.x ?? 0, box?.y ?? 0);
  await page.keyboard.type('Do a playtest');
  await expect(editor(page).locator('.cm-theos-devword')).toHaveText('playtest');
  expect(recorded('record_draft-devword').args.text).toContain('Do a playtest');
  await shot(page, '04-devword');
});

test('the_merge_bar_and_the_compare_view', async ({ page }) => {
  const mock = await openFloor(page);
  const opened = recorded('record_open-f04-choir-hall').value as {
    text: string;
    base: string;
  };
  const last = 'Synthetic words under a malformed title.\n';
  await page.keyboard.press('Control+Shift+E');
  await expect(editor(page)).toHaveClass(/cm-focused/);
  await page.keyboard.press('Control+End');
  await page.keyboard.type('Synthetic words typed here.');
  await expect(record(page).getByRole('tab', { name: /f04-choir-hall/ })).toHaveAttribute(
    'data-dirty',
    'true',
  );
  mock.answer('record_open', {
    ...opened,
    text: opened.text.slice(0, -last.length) + 'Synthetic words changed on disk.\n',
    base: 'synthetic-theirs-base',
  });
  await mock.emit('files-changed');
  const bar = record(page).locator('.merge-bar');
  await expect(bar).toBeVisible();
  await shot(page, '05-merge-bar');
  await bar.getByRole('button', { name: 'Compare' }).click();
  await expect(record(page).locator('.merge-compare .cm-mergeView')).toBeVisible();
  await shot(page, '06-compare');
});
