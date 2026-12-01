// The theme switch (P14 §5.7): the Appearance page's choice and the `settings-changed` event set
// `<html data-theme>`, a saved choice is applied before the app mounts, and a stage stays on
// Grid Noir inside a light root.

import { expect, test, type Page } from '@playwright/test';

import { loadRecordings, replay, type Replay } from './support/replay';

const root = (page: Page) => page.locator('html');

/** The recorded view, as a copy the test may change; the theme is `value`. */
function viewWith(value: string): unknown {
  const found = loadRecordings().find((r) => r.name === 'settings_view');
  if (found === undefined) {
    throw new Error('no recording settings_view');
  }
  const view = structuredClone(found.value) as { pages: Array<{ rows: Array<Record<string, unknown>> }> };
  for (const row of view.pages.flatMap((p) => p.rows)) {
    if (row['key'] === 'appearance.theme') {
      row['value'] = value;
    }
  }
  return view;
}

async function open(page: Page, saved = 'grid-noir'): Promise<Replay> {
  const ipc = await replay(page, {
    os: 'windows',
    use: ['project_last', 'codex_tree-where', 'settings_view'],
    // The saved choice the app reads at start, as the init script left it.
    answer: { settings_theme: saved, settings_view: viewWith(saved), settings_set: null },
  });
  await page.goto('/');
  await expect(page.locator('.tu-titlebar')).toContainText('synthetic-codex');
  return ipc;
}

// AC: CE-39.5
test('switch_to_grid_light_updates_the_root', async ({ page }) => {
  const ipc = await open(page);
  await expect(root(page)).toHaveAttribute('data-theme', 'grid-noir');
  await page
    .getByRole('navigation', { name: 'Layout presets' })
    .getByRole('button', { name: 'Settings', exact: true })
    .click();
  await page
    .getByRole('navigation', { name: 'Settings pages' })
    .getByRole('button', { name: 'Appearance', exact: true })
    .click();
  // The backend writes the choice and sends the event; the replay stands in for both.
  await page.locator('[data-row="appearance.theme"]').getByRole('button', { name: 'Grid Light' }).click();
  await ipc.emit('settings-changed', viewWith('grid-light'));
  await expect(root(page)).toHaveAttribute('data-theme', 'grid-light');
});

// AC: CE-39.5
test('settings_changed_event_updates_every_window', async ({ page }) => {
  const ipc = await open(page);
  await ipc.emit('settings-changed', viewWith('grid-light'));
  await expect(root(page)).toHaveAttribute('data-theme', 'grid-light');
  await ipc.emit('settings-changed', viewWith('grid-noir'));
  await expect(root(page)).toHaveAttribute('data-theme', 'grid-noir');
});

// AC: CE-39.5
test('stage_stays_grid_noir', async ({ page }) => {
  await open(page);
  await page.evaluate(() => {
    document.documentElement.setAttribute('data-theme', 'grid-light');
    // The markup of Stage.svelte (its server render is checked in theme.test.ts).
    document.body.insertAdjacentHTML(
      'beforeend',
      '<div class="stage" data-theme="grid-noir"><div id="stage-inner"></div></div>',
    );
  });
  const bg = (selector: string) =>
    page.evaluate((s) => getComputedStyle(document.querySelector(s)!).getPropertyValue('--bg').trim(), selector);
  expect(await bg('#stage-inner')).toBe('#060810');
  expect(await bg('html')).not.toBe('#060810');
});

// AC: CE-39.5
test('theme_reread_after_start', async ({ page }) => {
  await page.addInitScript(() => {
    (window as unknown as { __THEOS_THEME__: string }).__THEOS_THEME__ = 'grid-noir';
  });
  const ipc = await replay(page, {
    os: 'windows',
    use: ['project_last', 'codex_tree-where'],
    answer: { settings_theme: 'grid-light' },
  });
  await page.goto('/');
  await expect(page.locator('.tu-titlebar')).toContainText('synthetic-codex');
  // The init script's theme is from the start of the app; the saved choice is read again.
  await expect(root(page)).toHaveAttribute('data-theme', 'grid-light');
  expect(ipc.calls.filter((c) => c.cmd === 'settings_theme')).toHaveLength(1);
});

// AC: CE-39.3
test('start_reads_the_theme_without_the_settings_view', async ({ page }) => {
  // The full view reads the credential store; the theme read at start must not.
  const ipc = await replay(page, { os: 'windows', use: ['project_last', 'codex_tree-where'] });
  await page.goto('/');
  await expect(page.locator('.tu-titlebar')).toContainText('synthetic-codex');
  await expect.poll(() => ipc.calls.filter((c) => c.cmd === 'settings_theme').length).toBe(1);
  expect(ipc.calls.filter((c) => c.cmd === 'settings_view')).toHaveLength(0);
});

// AC: CE-39.5
test('init_script_theme_applied_before_mount', async ({ page }) => {
  await page.addInitScript(() => {
    const w = window as unknown as { __THEOS_THEME__: string; __atDcl: string | null };
    w.__THEOS_THEME__ = 'grid-light';
    document.addEventListener('DOMContentLoaded', () => {
      w.__atDcl = document.documentElement.getAttribute('data-theme');
    });
  });
  await open(page, 'grid-light');
  // Module scripts run before DOMContentLoaded, so the value there is the one before first paint.
  expect(await page.evaluate(() => (window as unknown as { __atDcl: string }).__atDcl)).toBe('grid-light');
  await expect(root(page)).toHaveAttribute('data-theme', 'grid-light');
});
