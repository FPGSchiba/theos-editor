// The Theos title bar and window controls (P51 §5.3): per OS, its parts, its drag regions and the
// calls its controls make.

import { expect, test, type Locator, type Page } from '@playwright/test';

import { replay, type Os, type Replay } from './support/replay';

/** Opens the app with the recorded last project on `os`. */
async function open(page: Page, os: Os): Promise<Replay> {
  const run = await replay(page, { os, use: ['project_last'] });
  await page.goto('/');
  await expect(page.locator('.tu-titlebar')).toContainText('synthetic-codex');
  return run;
}

/** The value of the attribute, or `null` when the element has none. */
function drag(locator: Locator): Promise<string | null> {
  return locator.getAttribute('data-tauri-drag-region');
}

for (const os of ['windows', 'linux'] as const) {
  // AC: CE-84.1
  test(`${os}_title_bar_has_the_theos_parts_and_drag_regions`, async ({ page }) => {
    await open(page, os);
    const bar = page.locator('header.tu-titlebar');
    await expect(bar).toHaveClass(/tu-titlebar--frameless/);
    await expect(bar).not.toHaveClass(/tu-titlebar--mac/);
    expect(await drag(bar)).toBe('');
    await expect(page.locator('.tu-shell')).toHaveAttribute('data-os', os);

    const brand = bar.locator('.tu-titlebar__brand');
    await expect(brand).toContainText('THEOS//EDITOR');
    await expect(brand.getByRole('img', { name: 'Theos' })).toBeVisible();
    expect(await drag(brand)).toBe('false');

    const menubar = bar.getByRole('menubar', { name: 'Main menu' });
    await expect(menubar).toHaveClass(/tu-menubar/);
    expect(await drag(menubar)).toBeNull();

    const crumb = bar.locator('.tu-titlebar__drag');
    expect(await drag(crumb)).toBe('deep');
    await expect(crumb).toContainText('synthetic-codex');
    await expect(crumb).toContainText('layout · Codex');

    const pip = bar.locator('.tu-statuspip');
    expect(await drag(pip)).toBe('false');

    const buttons = bar.locator('.tu-winctl__btn');
    await expect(buttons).toHaveText(['−', '□', '✕']);
    for (const button of await buttons.all()) {
      expect(await drag(button)).toBeNull();
    }
    expect(await drag(bar.locator('.tu-winctl'))).toBeNull();
    await expect(bar.locator('.tu-titlebar--mac, .tu-titlebar__inset')).toHaveCount(0);
  });

  // AC: CE-84.1
  test(`${os}_window_controls_call_the_window`, async ({ page }) => {
    const run = await open(page, os);
    const bar = page.locator('header.tu-titlebar');
    await bar.getByRole('button', { name: 'Minimize' }).click();
    await bar.getByRole('button', { name: 'Maximize' }).click();
    await bar.getByRole('button', { name: 'Close' }).click();
    const window = run.calls.map((c) => c.cmd).filter((cmd) => cmd.startsWith('plugin:window|'));
    expect(window).toEqual(
      expect.arrayContaining([
        'plugin:window|minimize',
        'plugin:window|toggle_maximize',
        'plugin:window|close',
      ]),
    );
  });

  // AC: CE-84.1
  test(`${os}_maximized_window_shows_restore`, async ({ page }) => {
    const run = await open(page, os);
    const bar = page.locator('header.tu-titlebar');
    await expect(bar).not.toHaveClass(/is-maximized/);
    run.answer('plugin:window|is_maximized', true);
    await run.emit('tauri://resize');
    await expect(bar).toHaveClass(/is-maximized/);
    const restore = bar.getByRole('button', { name: 'Restore' });
    await expect(restore).toHaveText('▫');
    await expect(restore).toHaveId('window-maximize');
    run.answer('plugin:window|is_maximized', false);
    await run.emit('tauri://resize');
    await expect(bar.getByRole('button', { name: 'Maximize' })).toHaveText('□');
    await expect(bar).not.toHaveClass(/is-maximized/);
  });

  // AC: CE-84.1
  test(`${os}_snap_hover_marks_the_maximize_button`, async ({ page }) => {
    const run = await open(page, os);
    const maximize = page.locator('#window-maximize');
    await expect(maximize).not.toHaveClass(/is-hovered/);
    await run.emit('tauri-snap://snap/mouseenter');
    await expect(maximize).toHaveClass(/is-hovered/);
    await run.emit('tauri-snap://snap/mouseleave');
    await expect(maximize).not.toHaveClass(/is-hovered/);
  });
}

// AC: CE-84.1
test('macos_title_bar_is_inset_without_menu_or_controls', async ({ page }) => {
  await open(page, 'macos');
  const bar = page.locator('header.tu-titlebar');
  await expect(bar).toHaveClass(/tu-titlebar--mac/);
  await expect(bar).not.toHaveClass(/tu-titlebar--frameless/);
  expect(await drag(bar)).toBe('');
  await expect(bar.locator('.tu-menubar')).toHaveCount(0);
  await expect(bar.locator('.tu-winctl')).toHaveCount(0);
  await expect(bar.locator('.tu-titlebar__inset')).toHaveCount(1);
  expect(await drag(bar.locator('.tu-titlebar__left'))).toBe('deep');
  expect(await drag(bar.locator('.tu-titlebar__drag'))).toBe('deep');
  expect(await drag(bar.locator('.tu-titlebar__right'))).toBe('deep');
  expect(await drag(bar.locator('.tu-titlebar__brand'))).toBe('false');
  expect(await drag(bar.locator('.tu-statuspip'))).toBe('false');
  await expect(bar.getByRole('img', { name: 'Theos' })).toBeVisible();
});
