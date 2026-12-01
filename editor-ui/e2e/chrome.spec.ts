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

/** The computed `user-select` values of an element: the standard and the WebKit-prefixed one. */
function selectable(locator: Locator): Promise<{ standard: string; webkit: string }> {
  return locator.evaluate((el) => {
    const css = getComputedStyle(el);
    return {
      standard: css.userSelect,
      webkit: css.getPropertyValue('-webkit-user-select') || css.userSelect,
    };
  });
}

for (const os of ['windows', 'macos'] as const) {
  // AC: CE-84.1
  test(`${os}_window_chrome_text_cannot_be_selected`, async ({ page }) => {
    await open(page, os);
    const bar = page.locator('header.tu-titlebar');
    expect(await selectable(bar)).toEqual({ standard: 'none', webkit: 'none' });

    if (os === 'windows') {
      await menubar(page).getByRole('menuitem', { name: 'File' }).click();
      const menu = page.locator('.tu-menu').first();
      await expect(menu).toBeVisible();
      expect(await selectable(menu)).toEqual({ standard: 'none', webkit: 'none' });
      await page.keyboard.press('Escape');
    }

    const from = await bar.locator('.tu-titlebar__brand').boundingBox();
    const to = await bar.locator('.tu-titlebar__drag').boundingBox();
    if (from === null || to === null) throw new Error('title bar parts have no box');
    await page.mouse.move(from.x + 2, from.y + from.height / 2);
    await page.mouse.down();
    await page.mouse.move(to.x + to.width / 2, to.y + to.height / 2, { steps: 8 });
    await page.mouse.up();
    expect(await page.evaluate(() => window.getSelection()?.toString() ?? '')).toBe('');
  });
}

/** The menu bar of the open page. */
function menubar(page: Page): Locator {
  return page.getByRole('menubar', { name: 'Main menu' });
}

/** The menu labels of the bar. */
const MENUS = ['File', 'Edit', 'View', 'Go', 'Help'];

for (const os of ['windows', 'linux'] as const) {
  // AC: CE-84.2
  test(`${os}_menu_bar_lists_the_menus_with_keys_from_the_keymap`, async ({ page }) => {
    await open(page, os);
    const bar = menubar(page);
    await expect(bar.getByRole('menuitem')).toHaveText(MENUS);
    await expect(bar).not.toHaveClass(/is-keys/);
    await bar.getByRole('menuitem', { name: 'File' }).click();
    const file = page.getByRole('menu', { name: 'File' });
    await expect(file.getByRole('menuitem')).toHaveText([
      'Open project…Ctrl+O',
      'New project…Ctrl+Shift+N',
      'Reload projectCtrl+R',
      'Close project',
      'SaveCtrl+S',
      'Close tabCtrl+W',
      'Settings…Ctrl+,',
      'QuitCtrl+Q',
    ]);
    const save = file.getByRole('menuitem', { name: /^Save/ });
    await expect(save).toHaveAttribute('aria-disabled', 'true');
    await expect(save).toHaveClass(/is-disabled/);
    // Save is built (P12) and disabled while no record has unsaved changes: no phase to name.
    await expect(save.locator('.tu-menu__phase')).toHaveCount(0);
    // A disabled row does nothing, and the menu stays open (Playwright treats aria-disabled as
    // not actionable, so the click is forced).
    await save.click({ force: true });
    await expect(file).toBeVisible();
  });

  // AC: CE-84.2
  test(`${os}_click_on_quit_closes_the_window`, async ({ page }) => {
    const run = await open(page, os);
    const bar = menubar(page);
    await bar.getByRole('menuitem', { name: 'File' }).click();
    await expect(bar.getByRole('menuitem', { name: 'File' })).toHaveAttribute(
      'aria-expanded',
      'true',
    );
    // A second click on the label closes the menu.
    await bar.getByRole('menuitem', { name: 'File' }).click();
    await expect(page.getByRole('menu', { name: 'File' })).toHaveCount(0);
    await bar.getByRole('menuitem', { name: 'File' }).click();
    await page.getByRole('menuitem', { name: /^Quit/ }).click();
    expect(run.calls.map((c) => c.cmd)).toContain('plugin:window|close');
    await expect(page.getByRole('menu')).toHaveCount(0);
  });

  // AC: CE-84.2
  test(`${os}_alt_right_right_down_enter_runs_a_view_command`, async ({ page }) => {
    await open(page, os);
    const bar = menubar(page);
    await page.keyboard.press('Alt');
    await expect(bar).toHaveClass(/is-keys/);
    await expect(bar.getByRole('menuitem', { name: 'File' })).toBeFocused();
    await expect(page.getByRole('menu')).toHaveCount(0);
    await page.keyboard.press('ArrowRight');
    await page.keyboard.press('ArrowRight');
    await expect(bar.getByRole('menuitem', { name: 'View' })).toBeFocused();
    await page.keyboard.press('ArrowDown');
    await expect(page.getByRole('menu', { name: 'View' })).toBeVisible();
    await page.keyboard.press('Enter');
    await expect(page.getByRole('dialog', { name: 'Command palette' })).toBeVisible();
    await expect(page.getByRole('menu')).toHaveCount(0);
  });

  // AC: CE-84.2
  test(`${os}_a_go_command_and_help_about_run_by_keyboard`, async ({ page }) => {
    await open(page, os);
    const records = page.locator('[data-window="codex-record"]');
    const tabs = records.getByRole('tab');
    const tree = page.locator('[data-window="codex-tree"]');
    const row = (name: string): Locator =>
      tree.locator('.tu-tree__row').filter({ has: page.locator('.tu-tree__name', { hasText: name }) });
    await row('The Choir-Hall').click();
    await row('Hearth').click();
    await expect(tabs).toHaveText(['f04-choir-hall', 'hearth']);
    await expect(tabs.nth(1)).toHaveAttribute('aria-selected', 'true');

    // Alt, to Go (File, Edit, View, Go), open it, down to Next tab, Enter.
    await page.keyboard.press('Alt');
    for (let i = 0; i < 3; i += 1) {
      await page.keyboard.press('ArrowRight');
    }
    await expect(menubar(page).getByRole('menuitem', { name: 'Go' })).toBeFocused();
    await page.keyboard.press('ArrowDown');
    await expect(page.getByRole('menu', { name: 'Go' })).toBeVisible();
    await page.keyboard.press('ArrowDown');
    await expect(page.getByRole('menuitem', { name: /^Next tab/ })).toHaveClass(/is-active/);
    await page.keyboard.press('Enter');
    await expect(page.getByRole('menu')).toHaveCount(0);
    // Two tabs: the next one after the last is the first.
    await expect(tabs.nth(0)).toHaveAttribute('aria-selected', 'true');

    // Alt, left from File to Help, open it, Enter on About.
    await page.keyboard.press('Alt');
    await page.keyboard.press('ArrowLeft');
    await expect(menubar(page).getByRole('menuitem', { name: 'Help' })).toBeFocused();
    await page.keyboard.press('ArrowDown');
    await page.keyboard.press('Enter');
    await expect(page.getByRole('dialog', { name: 'About Theos Editor' })).toBeVisible();
  });

  // AC: CE-84.2
  test(`${os}_f10_focuses_the_bar_and_escape_gives_the_focus_back`, async ({ page }) => {
    await open(page, os);
    const rail = page.locator('.tu-rail__item').first();
    await rail.focus();
    await page.keyboard.press('F10');
    await expect(menubar(page).getByRole('menuitem', { name: 'File' })).toBeFocused();
    await page.keyboard.press('ArrowLeft');
    await expect(menubar(page).getByRole('menuitem', { name: 'Help' })).toBeFocused();
    await page.keyboard.press('Escape');
    await expect(rail).toBeFocused();
    await expect(menubar(page)).not.toHaveClass(/is-keys/);
    // An open menu: Esc closes it and gives the focus back, too.
    await page.keyboard.press('Alt');
    await page.keyboard.press('ArrowDown');
    await expect(page.getByRole('menu', { name: 'File' })).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(page.getByRole('menu')).toHaveCount(0);
    await expect(rail).toBeFocused();
    // Alt alone again, while the bar has the focus, gives it back.
    await page.keyboard.press('Alt');
    await expect(menubar(page).getByRole('menuitem', { name: 'File' })).toBeFocused();
    await page.keyboard.press('Alt');
    await expect(rail).toBeFocused();
  });

  // AC: CE-84.2
  test(`${os}_alt_with_an_access_letter_opens_that_menu`, async ({ page }) => {
    await open(page, os);
    await page.keyboard.press('Alt+v');
    await expect(page.getByRole('menu', { name: 'View' })).toBeVisible();
    await expect(menubar(page).getByRole('menuitem', { name: 'View' })).toHaveClass(/is-open/);
    await expect(menubar(page)).toHaveClass(/is-keys/);
    // Hovering another label switches the menu; only one is open.
    await menubar(page).getByRole('menuitem', { name: 'Go' }).hover();
    await expect(page.getByRole('menu')).toHaveCount(1);
    await expect(page.getByRole('menu', { name: 'Go' })).toBeVisible();
    // A letter jumps to the row.
    await page.keyboard.press('n');
    await expect(page.getByRole('menuitem', { name: /^Next tab/ })).toHaveClass(/is-active/);
  });

  // AC: CE-84.2
  test(`${os}_view_menu_has_the_layout_submenu_and_the_tree_tabs`, async ({ page }) => {
    await open(page, os);
    await menubar(page).getByRole('menuitem', { name: 'View' }).click();
    const view = page.getByRole('menu', { name: 'View' });
    const layout = view.getByRole('menuitem', { name: 'Layout' });
    await expect(layout).toHaveAttribute('aria-haspopup', 'menu');
    await expect(layout).toHaveAttribute('aria-expanded', 'false');
    const tabs = view.getByRole('menuitemradio');
    await expect(tabs).toHaveText([
      '▸WhereCtrl+Shift+1',
      'WhoCtrl+Shift+2',
      'LoreCtrl+Shift+3',
      'ThingsCtrl+Shift+4',
    ]);
    await expect(tabs.first()).toHaveAttribute('aria-checked', 'true');
    await expect(tabs.first()).toHaveClass(/is-current/);

    await layout.hover();
    await expect(layout).toHaveAttribute('aria-expanded', 'true');
    const sub = page.getByRole('menu', { name: 'Layout' });
    await expect(sub).toBeVisible();
    // The submenu is a sibling of the View list, not inside it, and sits beside its row.
    await expect(view.locator('[role="menu"]')).toHaveCount(0);
    await expect(page.locator('.tu-menu__sub')).toHaveAttribute('style', /--sub-top: 32px/);
    const rows = sub.getByRole('menuitemradio');
    await expect(rows.first()).toHaveText('◈CodexCtrl+1');
    await expect(rows.first()).toHaveAttribute('aria-checked', 'true');
    await expect(rows.first()).toHaveClass(/is-current/);
    // A preset that is not built names its phase, and still opens, as the rail does.
    const graph = sub.getByRole('menuitemradio', { name: /Graph/ });
    await expect(graph).not.toHaveAttribute('aria-disabled', 'true');
    await expect(graph).not.toHaveClass(/is-disabled/);
    await expect(graph.locator('.tu-menu__phase')).toContainText('arrives with P');
    await expect(graph).toHaveAttribute('aria-checked', 'false');

    // Its row switches the layout, and the menu closes.
    await graph.click();
    await expect(page.getByRole('menu')).toHaveCount(0);
    await expect(page.locator('.tu-titlebar__preset')).toContainText('Graph');
    await menubar(page).getByRole('menuitem', { name: 'View' }).click();
    await page.getByRole('menuitem', { name: 'Layout' }).hover();
    await expect(sub).toBeVisible();

    // Left closes the submenu.
    await page.keyboard.press('ArrowLeft');
    await expect(sub).toHaveCount(0);
  });

  // AC: CE-84.2
  test(`${os}_a_submenu_that_would_cross_the_right_edge_is_shifted_left`, async ({ page }) => {
    // Narrower than the window's minimum, so the geometry rule is tested at all: View starts at
    // about 220px and its submenu then ends at about 740px.
    await page.setViewportSize({ width: 600, height: 640 });
    await open(page, os);
    // By keys: the shifted submenu covers its own row, so the pointer could not stay on it.
    await page.keyboard.press('Alt+v');
    await page.keyboard.press('ArrowDown');
    await page.keyboard.press('ArrowRight');
    const sub = page.locator('.tu-menu__sub');
    await expect(sub).toBeVisible();
    const shift = await sub.evaluate((el) => parseFloat(el.style.getPropertyValue('--sub-shift')));
    expect(shift).toBeGreaterThan(0);
    const right = await sub.evaluate((el) => el.getBoundingClientRect().right);
    expect(right).toBeLessThanOrEqual(600);
    expect(right).toBeGreaterThan(599);
    // And the page did not scroll sideways to show it.
    expect(await page.evaluate(() => document.documentElement.scrollLeft)).toBe(0);
  });

  // AC: CE-84.2
  test(`${os}_a_press_outside_closes_the_menu`, async ({ page }) => {
    await open(page, os);
    await menubar(page).getByRole('menuitem', { name: 'File' }).click();
    await expect(page.getByRole('menu', { name: 'File' })).toBeVisible();
    // The breadcrumb is a drag region; a press on it still closes the menu.
    await page.locator('.tu-titlebar__drag').click();
    await expect(page.getByRole('menu')).toHaveCount(0);
    await menubar(page).getByRole('menuitem', { name: 'File' }).click();
    await page.locator('.tu-shell__work').click({ position: { x: 20, y: 20 } });
    await expect(page.getByRole('menu')).toHaveCount(0);
  });

  // AC: CE-84.2
  test(`${os}_about_opens_from_help_with_version_and_licence`, async ({ page }) => {
    await open(page, os);
    await menubar(page).getByRole('menuitem', { name: 'Help' }).click();
    await page.getByRole('menuitem', { name: 'About Theos Editor' }).click();
    const about = page.getByRole('dialog', { name: 'About Theos Editor' });
    await expect(about).toBeVisible();
    await expect(about).toContainText('<version>');
    await expect(about).toContainText('MIT');
    await expect(page.getByRole('menu')).toHaveCount(0);
    await page.keyboard.press('Escape');
    await expect(about).toHaveCount(0);
  });

  // AC: CE-84.2
  test(`${os}_the_palette_still_lists_every_command`, async ({ page }) => {
    await open(page, os);
    await page.keyboard.press('Control+k');
    const rows = page.getByRole('option');
    await expect(rows).toHaveCount(34);
    for (const name of ['Quit', 'About Theos Editor', 'Undo', 'Redo', 'Cut', 'Copy', 'Paste', 'Write mode', 'Source mode', 'Open link at caret', 'New project', 'Close project', 'Settings']) {
      await expect(rows.filter({ hasText: new RegExp(`^${name}`) })).toHaveCount(1);
    }
    await expect(rows.filter({ hasText: /^Quit/ })).toContainText('Ctrl+Q');
    await expect(rows.filter({ hasText: /^Undo/ })).toContainText('Ctrl+Z');
    await expect(rows.filter({ hasText: /^Undo/ })).not.toContainText('arrives with');
  });
}

// AC: CE-84.2
test('macos_alt_and_f10_do_not_focus_a_menu_bar', async ({ page }) => {
  await open(page, 'macos');
  await page.keyboard.press('Alt');
  await page.keyboard.press('F10');
  await expect(page.getByRole('menubar')).toHaveCount(0);
  await expect(page.getByRole('menu')).toHaveCount(0);
});

// AC: CE-84.2
test('macos_sends_the_native_menu_model', async ({ page }) => {
  const mac = await open(page, 'macos');
  await expect.poll(() => mac.calls.filter((c) => c.cmd === 'menu_set').length).toBeGreaterThan(0);
  const sent = mac.calls.find((c) => c.cmd === 'menu_set')?.args as { model: { menus: { id: string }[] } };
  expect(sent.model.menus.map((menu) => menu.id)).toEqual(['file', 'edit', 'view', 'go', 'help']);
});

// AC: CE-84.2
test('windows_sends_no_native_menu_model', async ({ page }) => {
  const run = await open(page, 'windows');
  await expect(page.getByRole('menubar')).toBeVisible();
  expect(run.calls.filter((c) => c.cmd === 'menu_set')).toEqual([]);
});

// AC: CE-84.2
test('macos_native_keys_are_left_to_the_menu_and_the_others_run_once', async ({ page }) => {
  await open(page, 'macos');
  await page.evaluate(() => {
    const seen: { key: string; prevented: boolean }[] = [];
    (window as unknown as { seen: typeof seen }).seen = seen;
    // Registered after the shell's listener, so it reads what the shell did to the event.
    window.addEventListener('keydown', (e) => seen.push({ key: e.key, prevented: e.defaultPrevented }));
  });
  const seen = () =>
    page.evaluate(() => (window as unknown as { seen: unknown[] }).seen.splice(0));
  const palette = page.getByRole('dialog', { name: 'Command palette' });
  // Cmd+K is the native menu's key: no command in the page, and the event is not prevented.
  await page.keyboard.press('Meta+K');
  await expect(palette).toBeHidden();
  expect(await seen()).toContainEqual({ key: 'K', prevented: false });
  // Cmd+Shift+P is a second key of the palette, not shown natively: the page runs it, once.
  await page.keyboard.press('Meta+Shift+P');
  await expect(palette).toBeVisible();
  expect(await seen()).toContainEqual({ key: 'P', prevented: true });
  await page.keyboard.press('Escape');
  // Cmd+W is not native either: the page handles it (Close tab).
  await page.keyboard.press('Meta+W');
  expect(await seen()).toContainEqual({ key: 'W', prevented: true });
});
