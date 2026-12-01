// The page never scrolls (P51 §5.5): at every size from the minimum up, the shell fills the window
// exactly, and no element's box ends outside it. Only window bodies and the menus' own lists
// scroll. Each size is measured in each state: the Codex with a long record, every layout the
// rail offers, the palette, the File menu, and the View menu with its Layout submenu.

import { expect, test, type Page } from '@playwright/test';

import { PRESET_IDS } from '../src/parts/preset-ids';
import { loadRecordings, replay, type Os, type Replay } from './support/replay';

/** The window sizes: the minimum (also what a half-snapped window is clamped to), common sizes, a tall one. */
const MINIMUM = { width: 1024, height: 640 };
const SIZES = [
  MINIMUM,
  { width: 1280, height: 720 },
  { width: 1440, height: 900 },
  { width: 1920, height: 1080 },
  { width: 1024, height: 1200 },
];

/** The scroll and client extents of one element. */
interface Extent {
  scrollH: number;
  clientH: number;
  scrollW: number;
  clientW: number;
}

/** What the page measures about itself. */
interface Measure {
  page: Extent;
  body: Extent;
  /** Elements whose visible box ends outside the viewport. */
  outside: string[];
}

/**
 * Measures the page (runs in the browser). An element is outside when its box, clipped by every
 * ancestor that clips and contains it (overflow other than `visible`, per axis; an absolutely
 * placed box is contained by its nearest positioned ancestor, a fixed box by none), still crosses the viewport edge.
 * A row scrolled out of view inside a window body is clipped by that body and so is not outside;
 * a popover that hangs past the window is. Elements without a box (`display: none`) are skipped.
 */
function measure(): Measure {
  const doc = document.documentElement;
  const body = document.body;
  const extent = (e: Element): Extent => ({
    scrollH: e.scrollHeight,
    clientH: e.clientHeight,
    scrollW: e.scrollWidth,
    clientW: e.clientWidth,
  });
  const vw = doc.clientWidth;
  const vh = doc.clientHeight;
  const EPS = 0.5;
  const outside: string[] = [];
  for (const el of body.querySelectorAll('*')) {
    const rect = el.getBoundingClientRect();
    if (rect.width === 0 && rect.height === 0) {
      continue;
    }
    let { left, right, top, bottom } = rect;
    // Walk up the containing-block chain: a box is clipped by the ancestors that contain it. An
    // absolutely placed box skips to its nearest positioned ancestor, a fixed box has none.
    for (let n: Element = el; ; ) {
      const position = getComputedStyle(n).position;
      if (position === 'fixed' || n === doc) {
        break;
      }
      let a = n.parentElement;
      while (position === 'absolute' && a !== null && a !== doc && getComputedStyle(a).position === 'static') {
        a = a.parentElement;
      }
      if (a === null) {
        break;
      }
      const style = getComputedStyle(a);
      const r = a.getBoundingClientRect();
      if (style.overflowX !== 'visible') {
        left = Math.max(left, r.left);
        right = Math.min(right, r.right);
      }
      if (style.overflowY !== 'visible') {
        top = Math.max(top, r.top);
        bottom = Math.min(bottom, r.bottom);
      }
      n = a;
    }
    if (right <= left || bottom <= top) {
      continue;
    }
    if (left < -EPS || top < -EPS || right > vw + EPS || bottom > vh + EPS) {
      const cls = typeof el.className === 'string' ? el.className.trim().replace(/\s+/g, '.') : '';
      const name = el.tagName.toLowerCase() + (cls === '' ? '' : '.' + cls);
      outside.push(
        `${name} [${Math.round(left)},${Math.round(top)} to ${Math.round(right)},${Math.round(bottom)}] in ${vw}x${vh}`,
      );
    }
  }
  return { page: extent(doc), body: extent(body), outside };
}

/** The extent of an element that does not scroll. */
const fits = (e: Extent): Extent => ({
  scrollH: e.clientH,
  clientH: e.clientH,
  scrollW: e.clientW,
  clientW: e.clientW,
});

/** Expects the page not to scroll and nothing to end outside the viewport. */
async function expectFits(page: Page, what: string): Promise<void> {
  const m = await page.evaluate(measure);
  expect(m.outside, `${what}: elements outside the viewport`).toEqual([]);
  expect(m.page, `${what}: documentElement`).toEqual(fits(m.page));
  expect(m.body, `${what}: body`).toEqual(fits(m.body));
}

/** A rail entry as the recorded project names it. */
interface Entry {
  id: string;
  label: string;
  glyph: string;
  order: number;
  phase: string | null;
}

/**
 * The recorded project with a rail entry for every preset: a part's entry appears only when the
 * project has its data (the Atlas), and the test must visit every layout there is.
 */
function projectWithEveryLayout(): unknown {
  const recorded = loadRecordings().find((r) => r.name === 'project_open');
  const view = recorded?.value as { rail: Entry[] } | undefined;
  if (view === undefined) {
    throw new Error('no recording project_open');
  }
  const missing = PRESET_IDS.filter((id) => !view.rail.some((entry) => entry.id === id));
  const added = missing.map((id, i): Entry => ({ id, label: id, glyph: '+', order: 5 + i, phase: null }));
  return { ...view, rail: [...view.rail, ...added] };
}

/** A `start_view` with a long list of projects, so the list has to scroll inside its window. */
function longStart(): unknown {
  const recorded = loadRecordings().find((r) => r.name === 'start_view')?.value as { machine: unknown };
  const row = (i: number): unknown => ({
    path: `D:\\dev\\project-${i}`,
    name: `project-${i}`,
    kind: 'content',
    records: i,
    opened_at: 1700000000,
    state: 'openable',
  });
  const rows = Array.from({ length: 30 }, (_, i) => row(i));
  return { pinned: rows.slice(0, 5), recent: rows.slice(5), machine: recorded.machine };
}

/** Opens the app on `os` at `size`, on the Codex. */
async function open(page: Page, os: Os, size: { width: number; height: number }): Promise<Replay> {
  await page.setViewportSize(size);
  const ipc = await replay(page, {
    os,
    use: ['project_last', 'codex_tree-where', 'settings_view'],
    answer: { project_open: projectWithEveryLayout() },
  });
  await page.goto('/');
  await expect(page.locator('.tu-titlebar')).toContainText('synthetic-codex');
  return ipc;
}

/** Opens the long record: the Choir-Hall floor, with prose, a voice block, a table and pictures. */
async function openLongRecord(page: Page): Promise<void> {
  await page
    .locator('[data-window="codex-tree"] .tu-tree__row')
    .filter({ has: page.locator('.tu-tree__name', { hasText: 'The Choir-Hall' }) })
    .click();
  await expect(page.locator('[data-window="codex-record"] .tu-rechead__id')).toHaveText('f04-choir-hall');
}

for (const size of SIZES) {
  const at = `${size.width}x${size.height}`;

  // AC: CE-84.3
  test(`${at}_codex_with_a_long_record_fills_the_window`, async ({ page }) => {
    await open(page, 'windows', size);
    await expectFits(page, 'the empty Codex');
    await openLongRecord(page);
    await expectFits(page, 'the Codex with the long record');
  });

  // AC: CE-84.3
  test(`${at}_every_layout_fills_the_window`, async ({ page }) => {
    await open(page, 'windows', size);
    const rail = page.getByRole('navigation', { name: 'Layout presets' });
    // One rail button per preset: the count is the number of presets, whatever it is.
    await expect(rail.locator('[data-entry]')).toHaveCount(PRESET_IDS.length);
    for (const id of PRESET_IDS) {
      const button = rail.locator(`[data-entry="${id}"]`);
      await button.click();
      await expect(button).toHaveAttribute('aria-current', 'true');
      await expectFits(page, `the layout ${id}`);
    }
  });

  // AC: CE-84.3
  test(`${at}_start_fills_the_window`, async ({ page }) => {
    await page.setViewportSize(size);
    await replay(page, { os: 'windows', use: ['project_last-none'], answer: { start_view: longStart() } });
    await page.goto('/');
    await expect(page.getByRole('button', { name: /^Open folder…/ })).toBeVisible();
    await expect(page.locator('[data-project-row]')).toHaveCount(30);
    await expectFits(page, 'Start with a long list');
    await page.keyboard.press('Control+Shift+N');
    await expect(page.getByRole('region', { name: 'New project' })).toBeVisible();
    await expectFits(page, 'Start with the New project panel');
  });

  // AC: CE-84.3
  test(`${at}_palette_and_menus_fit_the_window`, async ({ page }) => {
    await open(page, 'windows', size);
    await openLongRecord(page);
    const bar = page.getByRole('menubar', { name: 'Main menu' });

    await page.keyboard.press('Control+K');
    await expect(page.getByRole('dialog', { name: 'Command palette' })).toBeVisible();
    await expectFits(page, 'the palette');
    await page.keyboard.press('Escape');
    await expect(page.getByRole('dialog', { name: 'Command palette' })).toBeHidden();

    await bar.getByRole('menuitem', { name: 'File' }).click();
    await expect(page.getByRole('menu', { name: 'File' })).toBeVisible();
    await expectFits(page, 'the File menu');
    await page.keyboard.press('Escape');

    await bar.getByRole('menuitem', { name: 'View' }).click();
    await page.getByRole('menu', { name: 'View' }).getByRole('menuitem', { name: 'Layout' }).hover();
    await expect(page.getByRole('menu', { name: 'Layout' })).toBeVisible();
    await expectFits(page, 'the View menu with the Layout submenu');
  });
}

// AC: CE-84.3
test('a_very_long_record_path_is_cut_in_the_breadcrumb_and_the_page_does_not_scroll', async ({ page }) => {
  await page.setViewportSize(MINIMUM);
  const recorded = loadRecordings().find((r) => r.name === 'record_view-f04-choir-hall');
  const view = recorded?.value as { header: { record: { path: string; title: string } } } | undefined;
  if (view === undefined) {
    throw new Error('no recording record_view-f04-choir-hall');
  }
  const longName = `${'a-very-long-record-name-'.repeat(12)}end`;
  view.header.record.path = `world/hearth/${longName}.md`;
  view.header.record.title = `${'A very long record title '.repeat(12)}end`;
  await replay(page, {
    os: 'windows',
    use: ['project_last', 'codex_tree-where'],
    answer: { project_open: projectWithEveryLayout(), record_view: view },
    // The tab opens its editing session (P12 ruling R34); the made-up file has no recording.
    tolerate: ['record_open', 'record_draft'],
  });
  await page.goto('/');
  await expect(page.locator('.tu-titlebar')).toContainText('synthetic-codex');
  await page
    .locator('[data-window="codex-tree"] .tu-tree__row')
    .filter({ has: page.locator('.tu-tree__name', { hasText: 'The Choir-Hall' }) })
    .click();
  const crumb = page.locator('.tu-titlebar__drag');
  await expect(crumb).toContainText('a-very-long-record-name');
  // The path's span is cut with an ellipsis: its text is wider than its box.
  const path = crumb.locator('span', { hasText: 'a-very-long-record-name' });
  const cut = await path.evaluate((el) => ({
    ellipsis: getComputedStyle(el).textOverflow,
    clipped: el.scrollWidth > el.clientWidth,
  }));
  expect(cut.ellipsis).toBe('ellipsis');
  expect(cut.clipped).toBe(true);
  await expectFits(page, 'the Codex with a very long record path');
});

// The macOS bar has no in-window menu and a traffic-light inset; Linux has the Windows bar.
for (const os of ['macos', 'linux'] as const) {
  // AC: CE-84.3
  test(`${os}_minimum_size_fills_the_window`, async ({ page }) => {
    const ipc = await open(page, os, MINIMUM);
    await openLongRecord(page);
    await expectFits(page, `${os} at the minimum size`);
    if (os === 'macos') {
      // The native menu owns Cmd+K; its command arrives as an event.
      await ipc.emit('menu://command', { id: 'palette.open' });
    } else {
      await page.keyboard.press('Control+K');
    }
    await expect(page.getByRole('dialog', { name: 'Command palette' })).toBeVisible();
    await expectFits(page, `${os} palette at the minimum size`);
  });
}

// AC: CE-84.3
test('the measure follows the containing block', async ({ page }) => {
  await page.setViewportSize({ width: 400, height: 300 });
  const scene = (scrollerPosition: string, childPosition: string): string => `<body style="margin:0">
    <div style="height:300px;overflow:auto;position:${scrollerPosition}">
      <div style="height:800px"><span style="position:${childPosition};top:500px;left:0;width:10px;height:10px">x</span></div>
    </div>`;
  const outside = async (html: string): Promise<number> => {
    await page.setContent(html);
    return (await page.evaluate(measure)).outside.length;
  };
  // In flow, a box scrolled out of view inside a scroller is clipped by it.
  expect(await outside(scene('static', 'static'))).toBe(0);
  // An absolute box whose containing block is outside the scroller escapes its clip: outside.
  expect(await outside(scene('static', 'absolute'))).toBeGreaterThan(0);
  // With the scroller positioned it is the containing block, and clips.
  expect(await outside(scene('relative', 'absolute'))).toBe(0);
  // A fixed box is clipped by nothing.
  expect(await outside(scene('static', 'fixed'))).toBeGreaterThan(0);
});
