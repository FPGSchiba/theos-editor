// The Settings screen (P14 §5.10, screen 10): the form generated from the backend's view, the
// layer of each value, rules without a control for guardrails, secrets that never show a value,
// the generators page, refused writes and the search. The views are the recorded `settings_view`
// answers (one value from each layer: the theme in the user file, a rule severity in the project
// file); a call without a recording (a write the test makes) answers through `answer`.

import { expect, test, type Locator, type Page } from '@playwright/test';

import { loadRecordings, replay, type Replay } from './support/replay';

/** The folder dialog's command. */
const DIALOG = 'plugin:dialog|open';

/** The event the backend sends after each write. */
const CHANGED = 'settings-changed';

/** A page of the recorded view, as far as these tests read it. */
interface ViewPage {
  id: string;
  rows: Array<Record<string, unknown>>;
}

/** The recorded view named `name`, as a copy a test may change. */
function recorded(name: string): { pages: ViewPage[]; changed: number } & Record<string, unknown> {
  const found = loadRecordings().find((r) => r.name === name);
  if (found === undefined) {
    throw new Error(`no recording ${name}`);
  }
  return structuredClone(found.value) as { pages: ViewPage[]; changed: number } & Record<string, unknown>;
}

/** The row of `view` with this key or id. */
function rowOf(view: { pages: ViewPage[] }, key: string): Record<string, unknown> {
  const found = view.pages.flatMap((p) => p.rows).find((r) => r['key'] === key || r['id'] === key);
  if (found === undefined) {
    throw new Error(`no row ${key} in the view`);
  }
  return found;
}

interface Options {
  /** Recordings that answer instead of others with the same call. */
  use?: string[];
  answer?: Record<string, unknown>;
  /** Commands that reject with the error given. */
  fail?: Record<string, unknown>;
}

/** Opens the recorded project and its Settings preset. */
async function openSettings(page: Page, options: Options = {}): Promise<Replay> {
  const ipc = await replay(page, {
    os: 'windows',
    use: ['project_last', 'codex_tree-where', 'settings_view', ...(options.use ?? [])],
    answer: options.answer ?? {},
    fail: options.fail ?? {},
  });
  await page.goto('/');
  await expect(page.locator('.tu-titlebar')).toContainText('synthetic-codex');
  await page
    .getByRole('navigation', { name: 'Layout presets' })
    .getByRole('button', { name: 'Settings', exact: true })
    .click();
  await expect(tree(page)).toBeVisible();
  return ipc;
}

const tree = (page: Page): Locator => page.getByRole('navigation', { name: 'Settings pages' });

/** Shows the settings page titled `title`. */
async function showPage(page: Page, title: string): Promise<void> {
  await tree(page).getByRole('button', { name: title, exact: true }).click();
  await expect(page.locator('[data-window="settings-page"] .inst-heading')).toHaveText(title);
}

const row = (page: Page, key: string): Locator => page.locator(`[data-row="${key}"]`);

/** The calls of `cmd`, in order. */
const callsOf = (ipc: Replay, cmd: string): Replay['calls'] => ipc.calls.filter((c) => c.cmd === cmd);

// AC: CE-39.1
test('each_value_shows_its_layer', async ({ page }) => {
  await openSettings(page);
  await showPage(page, 'Appearance');
  const theme = row(page, 'appearance.theme');
  await expect(theme.locator('[data-layer]')).toHaveText('user');
  await expect(theme).toContainText('changed ·');
  await expect(theme.getByRole('button', { name: 'Grid Light' })).toHaveAttribute('aria-pressed', 'true');

  await showPage(page, 'Validation rules');
  await expect(row(page, 'lore/requires').locator('[data-layer]')).toHaveText('project');
  await expect(row(page, 'lore/reveal-order').locator('[data-layer]')).toHaveText('default');
  await expect(row(page, 'lore/reveal-order')).not.toContainText('changed ·');

  await showPage(page, 'Storage');
  await expect(row(page, 'binaries_root').locator('[data-layer]')).toHaveText('default');
});

// AC: CE-39.1
test('the_page_tree_counts_what_changed_and_the_status_bar_says_it', async ({ page }) => {
  await openSettings(page);
  await expect(tree(page).locator('[data-changed]')).toHaveText(['1', '1']);
  await expect(page.locator('.tu-statusbar')).toContainText('2 changed from default · saved on change');
});

// AC: CE-39.1
test('a_settings_changed_event_replaces_the_view', async ({ page }) => {
  const ipc = await openSettings(page);
  await showPage(page, 'Appearance');
  const view = recorded('settings_view');
  rowOf(view, 'appearance.theme')['value'] = 'grid-noir';
  await ipc.emit(CHANGED, view);
  await expect(
    row(page, 'appearance.theme').getByRole('button', { name: 'Grid Noir' }),
  ).toHaveAttribute('aria-pressed', 'true');
});

// AC: CE-39.1
test('a_choice_saves_when_picked_and_the_view_is_read_again', async ({ page }) => {
  const ipc = await openSettings(page, { use: ['settings_set'] });
  await showPage(page, 'Appearance');
  const view = recorded('settings_view');
  rowOf(view, 'appearance.theme')['value'] = 'grid-noir';
  ipc.answer('settings_view', view);
  await row(page, 'appearance.theme').getByRole('button', { name: 'Grid Noir' }).click();
  await expect(
    row(page, 'appearance.theme').getByRole('button', { name: 'Grid Noir' }),
  ).toHaveAttribute('aria-pressed', 'true');
  expect(callsOf(ipc, 'settings_set').map((c) => c.args)).toEqual([
    { scope: 'user', key: 'appearance.theme', value: 'grid-noir' },
  ]);
});

// AC: CE-39.1
test('text_saves_on_enter_and_reset_removes_the_value', async ({ page }) => {
  const ipc = await openSettings(page, { answer: { settings_set: null, settings_reset: null } });
  await showPage(page, 'LLM endpoint');
  const field = page.getByRole('textbox', { name: 'Endpoint URL' });
  await field.fill('http://localhost:1234/v1');
  await field.press('Enter');
  await expect.poll(() => callsOf(ipc, 'settings_set').length).toBe(1);
  expect(callsOf(ipc, 'settings_set')[0]?.args).toEqual({
    scope: 'user',
    key: 'llm.endpoint',
    value: 'http://localhost:1234/v1',
  });
  await showPage(page, 'Appearance');
  await row(page, 'appearance.theme').getByRole('button', { name: 'reset' }).click();
  await expect.poll(() => callsOf(ipc, 'settings_reset').length).toBe(1);
  expect(callsOf(ipc, 'settings_reset')[0]?.args).toEqual({ scope: 'user', key: 'appearance.theme' });
});

// AC: CE-39.2
test('guardrail_rows_have_no_control', async ({ page }) => {
  await openSettings(page);
  await showPage(page, 'Validation rules');
  const guardrail = row(page, 'lore/never-confirm');
  await expect(guardrail).toContainText('always blocks');
  await expect(guardrail.getByRole('button')).toHaveCount(0);
  await expect(guardrail.getByRole('switch')).toHaveCount(0);
  await expect(guardrail.getByRole('combobox')).toHaveCount(0);
  await expect(guardrail.getByRole('textbox')).toHaveCount(0);
  const fixed = row(page, 'record/path');
  await expect(fixed).toContainText('fixed');
  await expect(fixed.getByRole('button')).toHaveCount(0);
  // A configurable rule has Error and Warning, and nothing that turns it off.
  const configurable = row(page, 'lore/reveal-order');
  await expect(configurable.getByRole('button')).toHaveText(['Error', 'Warning']);
});

// AC: CE-39.2
test('a_rule_severity_is_saved_in_the_project_file', async ({ page }) => {
  const ipc = await openSettings(page, { answer: { settings_rule: null } });
  await showPage(page, 'Validation rules');
  await row(page, 'lore/reveal-order').getByRole('button', { name: 'Warning' }).click();
  await expect.poll(() => callsOf(ipc, 'settings_rule').length).toBe(1);
  expect(callsOf(ipc, 'settings_rule')[0]?.args).toEqual({ rule: 'lore/reveal-order', severity: 'warning' });
});

// AC: CE-39.3
test('secret_field_shows_set_and_no_value', async ({ page }) => {
  const ipc = await openSettings(page, { use: ['secret_set'] });
  await showPage(page, 'LLM endpoint');
  const secret = row(page, 'llm.api_key');
  await expect(secret.locator('[data-secret-state]')).toHaveText('not set');
  await expect(secret.getByRole('button', { name: 'Clear' })).toBeDisabled();

  const stored = recorded('settings_view');
  rowOf(stored, 'llm.api_key')['secret_set'] = true;
  ipc.answer('settings_view', stored);
  await secret.getByRole('button', { name: 'Set…' }).click();
  const input = secret.getByLabel('API key');
  await input.fill('sk-synthetic');
  await input.press('Enter');

  await expect(secret.locator('[data-secret-state]')).toHaveText('set');
  expect(callsOf(ipc, 'secret_set').map((c) => c.args)).toEqual([
    { key: 'llm.api_key', value: 'sk-synthetic' },
  ]);
  // No value anywhere on the page, and no field that holds one.
  await expect(page.locator('body')).not.toContainText('sk-synthetic');
  await expect(secret.locator('input')).toHaveCount(0);
});

// AC: CE-39.3
test('a_secret_without_a_credential_store_is_disabled_with_the_reason', async ({ page }) => {
  const view = recorded('settings_view');
  rowOf(view, 'llm.api_key')['secret_set'] = null;
  await openSettings(page, { answer: { settings_view: view } });
  await showPage(page, 'LLM endpoint');
  const secret = row(page, 'llm.api_key');
  await expect(secret.getByLabel('API key')).toBeDisabled();
  await expect(secret).toContainText('credential store is not available');
  await expect(secret.getByRole('button', { name: 'Set…' })).toHaveCount(0);
});

// AC: CE-39.3
test('a_secret_line_in_a_file_is_a_problem_and_the_raw_panel_hides_it', async ({ page }) => {
  const view = recorded('settings_view');
  view['raw_user'] = '[llm]\napi_key = «hidden»\n';
  rowOf(view, 'llm.api_key')['problems'] = ['API keys live in the OS credential store; remove this line'];
  await openSettings(page, { answer: { settings_view: view } });
  await showPage(page, 'LLM endpoint');
  await expect(row(page, 'llm.api_key')).toContainText('remove this line');
  await expect(page.locator('[data-file-text]')).toContainText('«hidden»');
});

// AC: CE-39.4
test('binaries_folder_on_storage_page', async ({ page }) => {
  const ipc = await openSettings(page, { answer: { settings_set: null, [DIALOG]: 'D:\\tools\\bins' } });
  await showPage(page, 'Storage');
  const folder = row(page, 'binaries_root');
  await expect(folder.getByRole('textbox', { name: 'Binaries folder' })).toHaveValue('');
  await expect(folder.locator('[data-folder-state]')).toHaveText('not set');
  await folder.getByRole('button', { name: 'Browse…' }).click();
  await expect.poll(() => callsOf(ipc, 'settings_set').length).toBe(1);
  expect(callsOf(ipc, 'settings_set')[0]?.args).toEqual({
    scope: 'user',
    key: 'binaries_root',
    value: 'D:\\tools\\bins',
  });
});

// AC: CE-39.4
test('generators_listed_with_status', async ({ page }) => {
  await openSettings(page);
  await showPage(page, 'Generators');
  const maps = row(page, 'maps');
  await expect(maps).toContainText('builtin · produces map');
  await expect(maps.locator('[data-status]')).toHaveText('built in');
  await expect(maps.locator('[data-layer]')).toHaveText('default');
  await expect(maps.getByRole('button')).toHaveCount(0);
});

// AC: CE-39.4
test('a_generator_that_cannot_run_says_why', async ({ page }) => {
  const view = recorded('settings_view');
  const generators = view.pages.find((p) => p.id === 'generators');
  generators?.rows.push({
    kind: 'generator',
    id: 'tiles',
    adapter: 'process',
    produces: ['tileset'],
    layer: 'project',
    status: { kind: 'command_not_found', detail: 'tilegen' },
    detail: null,
  });
  await openSettings(page, { answer: { settings_view: view } });
  await showPage(page, 'Generators');
  await expect(row(page, 'tiles').locator('[data-status]')).toHaveText('command not found: tilegen');
  await expect(row(page, 'tiles').locator('[data-layer]')).toHaveText('project');
});

// AC: CE-39.1
test('refused_write_shows_reason', async ({ page }) => {
  // The backend refuses the theme in the project layer (a recording of its answer); the view is
  // changed to allow both layers, so the screen sends the write to the scope shown.
  const view = recorded('settings_view');
  rowOf(view, 'appearance.theme')['layers'] = 'both';
  const ipc = await openSettings(page, {
    use: ['settings_set-not-allowed'],
    answer: { settings_view: view },
  });
  await showPage(page, 'Appearance');
  await page.getByRole('group', { name: 'Showing' }).getByRole('button', { name: 'Project' }).click();
  const theme = row(page, 'appearance.theme');
  await theme.getByRole('button', { name: 'Grid Noir' }).click();
  await expect(theme.getByRole('alert')).toHaveText('`appearance.theme` cannot be set in the Project layer');
  // The old value stays.
  await expect(theme.getByRole('button', { name: 'Grid Light' })).toHaveAttribute('aria-pressed', 'true');
  await expect(theme.getByRole('button', { name: 'Grid Noir' })).toHaveAttribute('aria-pressed', 'false');
  expect(callsOf(ipc, 'settings_set')[0]?.args).toEqual({
    scope: 'project',
    key: 'appearance.theme',
    value: 'grid-noir',
  });
});

// AC: CE-39.1
test('a_refused_text_restores_the_saved_value', async ({ page }) => {
  const view = recorded('settings_view');
  rowOf(view, 'llm.endpoint')['value'] = 'http://saved';
  await openSettings(page, {
    answer: { settings_view: view },
    fail: { settings_set: { kind: 'setting', message: 'the user file is read-only' } },
  });
  await showPage(page, 'LLM endpoint');
  const field = page.getByRole('textbox', { name: 'Endpoint URL' });
  await field.fill('http://typed');
  await field.press('Enter');
  await expect(row(page, 'llm.endpoint').getByRole('alert')).toHaveText('the user file is read-only');
  await expect(field).toHaveValue('http://saved');
});

// AC: CE-39.1
test('modified_filter', async ({ page }) => {
  await openSettings(page);
  await showPage(page, 'Validation rules');
  const rows = page.locator('[data-window="settings-page"] [data-row]');
  expect(await rows.count()).toBeGreaterThan(10);
  const search = page.getByRole('textbox', { name: 'Search settings' });
  await search.fill('@modified');
  await expect(rows).toHaveCount(1);
  await expect(rows.first()).toHaveAttribute('data-row', 'lore/requires');
  await search.fill('reveal');
  await expect(rows.first()).toHaveAttribute('data-row', 'lore/reveal-order');
  await search.fill('');
  expect(await rows.count()).toBeGreaterThan(10);
});

// AC: CE-39.1
test('search_matches_label_key_and_help', async ({ page }) => {
  await openSettings(page);
  await showPage(page, 'Appearance');
  const search = page.getByRole('textbox', { name: 'Search settings' });
  await search.fill('operating system');
  await expect(row(page, 'appearance.theme')).toBeVisible();
  await search.fill('appearance.theme');
  await expect(row(page, 'appearance.theme')).toBeVisible();
  await search.fill('nothing like this');
  await expect(row(page, 'appearance.theme')).toHaveCount(0);
});

// AC: CE-39.1
test('the_raw_panel_follows_the_scope_shown', async ({ page }) => {
  await openSettings(page);
  const files = page.locator('[data-window="settings-files"]');
  await expect(files.locator('[data-file-text]')).toContainText('theme = "grid-light"');
  await page.getByRole('group', { name: 'Showing' }).getByRole('button', { name: 'Project' }).click();
  await expect(files.locator('[data-file-text]')).toContainText('"lore/requires" = "warning"');
  await expect(files.locator('[data-file-path]')).toContainText('in git');
});

// AC: CE-39.1
test('open_settings_file_opens_the_file_of_the_scope_shown', async ({ page }) => {
  const ipc = await openSettings(page, { answer: { settings_open_file: null } });
  await page.getByRole('group', { name: 'Showing' }).getByRole('button', { name: 'Project' }).click();
  await page.getByRole('button', { name: 'Open settings.toml' }).click();
  await expect.poll(() => callsOf(ipc, 'settings_open_file').length).toBe(1);
  expect(callsOf(ipc, 'settings_open_file')[0]?.args).toEqual({ scope: 'project' });
});

// AC: CE-39.1
test('a_broken_user_file_disables_the_user_scope_controls', async ({ page }) => {
  const view = recorded('settings_view');
  view['user_problem'] = 'expected a newline at line 2';
  await openSettings(page, { answer: { settings_view: view } });
  await expect(page.getByText('The user settings file is not used: expected a newline at line 2')).toBeVisible();
  await showPage(page, 'Appearance');
  await expect(row(page, 'appearance.theme').getByRole('button', { name: 'Grid Noir' })).toBeDisabled();
});

// AC: CE-39.1
test('without_a_project_start_opens_settings_in_the_user_scope', async ({ page }) => {
  await replay(page, {
    os: 'windows',
    use: ['project_last-none', 'start_view', 'settings_view-no-project'],
  });
  await page.goto('/');
  const nav = page.getByRole('navigation', { name: 'Start sections' });
  const item = nav.getByRole('button', { name: 'Settings' });
  await expect(item).toBeEnabled();
  await expect(item).not.toHaveAttribute('title', /.+/);
  await item.click();
  await expect(tree(page)).toBeVisible();
  await expect(page.getByRole('group', { name: 'Showing' }).getByRole('button', { name: 'Project' })).toBeDisabled();
  await showPage(page, 'Appearance');
  await expect(row(page, 'appearance.theme')).toBeVisible();
  await expect(page.locator('.tu-statusbar')).toContainText('1 changed from default · saved on change');
  await expect(page.locator('[data-window="settings-files"] [data-file-path]')).toContainText('settings.toml');
  await nav.getByRole('button', { name: 'Projects' }).click();
  await expect(tree(page)).toHaveCount(0);
});

// AC: CE-39.1
test('the_settings_command_opens_settings_in_both_places', async ({ page }) => {
  await replay(page, {
    os: 'windows',
    use: ['project_last-none', 'start_view', 'settings_view-no-project'],
  });
  await page.goto('/');
  await expect(page.getByRole('button', { name: /^Open folder…/ })).toBeVisible();
  await page.keyboard.press('Control+,');
  await expect(tree(page)).toBeVisible();
});

// AC: CE-39.1
test('the_settings_command_opens_the_preset_with_a_project', async ({ page }) => {
  await replay(page, { os: 'windows', use: ['project_last', 'codex_tree-where', 'settings_view'] });
  await page.goto('/');
  await expect(page.locator('.tu-titlebar')).toContainText('synthetic-codex');
  await page.keyboard.press('Control+,');
  await expect(page.locator('.tu-titlebar')).toContainText('layout · Settings');
  await expect(tree(page)).toBeVisible();
});

// AC: CE-39.4
test('the_folder_says_whether_it_exists', async ({ page }) => {
  const view = recorded('settings_view');
  const folder = rowOf(view, 'binaries_root');
  folder['value'] = 'D:/tools/bins';
  folder['folder'] = 'exists';
  await openSettings(page, { answer: { settings_view: view } });
  await showPage(page, 'Storage');
  await expect(row(page, 'binaries_root').locator('[data-folder-state]')).toHaveText('exists');
});

// AC: CE-39.4
test('clearing_the_binaries_folder_resets_it', async ({ page }) => {
  const view = recorded('settings_view');
  const folder = rowOf(view, 'binaries_root');
  folder['value'] = 'D:/tools/bins';
  folder['layer'] = 'user';
  folder['changed'] = true;
  folder['folder'] = 'exists';
  const ipc = await openSettings(page, {
    answer: { settings_view: view, settings_set: null, settings_reset: null },
  });
  await showPage(page, 'Storage');
  const field = row(page, 'binaries_root').getByRole('textbox', { name: 'Binaries folder' });
  await field.fill('');
  await field.press('Enter');
  await expect.poll(() => callsOf(ipc, 'settings_reset').length).toBe(1);
  expect(callsOf(ipc, 'settings_reset')[0]?.args).toEqual({ scope: 'user', key: 'binaries_root' });
  expect(callsOf(ipc, 'settings_set')).toHaveLength(0);
});

// AC: CE-39.1
test('a_blank_text_resets_the_setting', async ({ page }) => {
  const view = recorded('settings_view');
  const endpoint = rowOf(view, 'llm.endpoint');
  endpoint['value'] = 'http://localhost:1234/v1';
  endpoint['layer'] = 'user';
  endpoint['changed'] = true;
  const ipc = await openSettings(page, {
    answer: { settings_view: view, settings_set: null, settings_reset: null },
  });
  await showPage(page, 'LLM endpoint');
  const field = page.getByRole('textbox', { name: 'Endpoint URL' });
  await field.fill('   ');
  await field.press('Enter');
  await expect.poll(() => callsOf(ipc, 'settings_reset').length).toBe(1);
  expect(callsOf(ipc, 'settings_reset')[0]?.args).toEqual({ scope: 'user', key: 'llm.endpoint' });
  expect(callsOf(ipc, 'settings_set')).toHaveLength(0);
});

// AC: CE-39.1
test('a_value_equal_to_its_default_offers_reset_without_the_changed_mark', async ({ page }) => {
  const view = recorded('settings_view');
  const theme = rowOf(view, 'appearance.theme');
  theme['layer'] = 'user';
  theme['changed'] = false;
  await openSettings(page, { answer: { settings_view: view } });
  await showPage(page, 'Appearance');
  const themeRow = row(page, 'appearance.theme');
  await expect(themeRow.getByRole('button', { name: 'reset' })).toBeVisible();
  await expect(themeRow).not.toContainText('changed');
});

// AC: CE-39.4
test('a_missing_folder_says_so', async ({ page }) => {
  const view = recorded('settings_view');
  const folder = rowOf(view, 'binaries_root');
  folder['value'] = 'D:/gone';
  folder['folder'] = 'missing';
  await openSettings(page, { answer: { settings_view: view } });
  await showPage(page, 'Storage');
  await expect(row(page, 'binaries_root').locator('[data-folder-state]')).toHaveText('missing');
});

// AC: CE-39.2
test('rule_reset_restores_default', async ({ page }) => {
  const ipc = await openSettings(page, { use: ['settings_rule_reset'] });
  await showPage(page, 'Validation rules');
  const rule = row(page, 'lore/requires');
  await expect(rule).toContainText('changed ·');
  await expect(row(page, 'lore/reveal-order')).not.toContainText('changed ·');
  const view = recorded('settings_view');
  Object.assign(rowOf(view, 'lore/requires'), { layer: 'default', severity: 'error' });
  ipc.answer('settings_view', view);
  await rule.getByRole('button', { name: 'reset' }).click();
  await expect(rule.locator('[data-layer]')).toHaveText('default');
  await expect(rule).not.toContainText('changed ·');
  expect(callsOf(ipc, 'settings_rule_reset').map((c) => c.args)).toEqual([{ rule: 'lore/requires' }]);
});

// AC: CE-39.1
test('user_only_setting_writes_user_while_project_shows', async ({ page }) => {
  const ipc = await openSettings(page, { use: ['settings_set'] });
  await showPage(page, 'Appearance');
  await page.getByRole('group', { name: 'Showing' }).getByRole('button', { name: 'Project' }).click();
  await row(page, 'appearance.theme').getByRole('button', { name: 'Grid Noir' }).click();
  await expect.poll(() => callsOf(ipc, 'settings_set').length).toBe(1);
  expect(callsOf(ipc, 'settings_set')[0]?.args).toEqual({
    scope: 'user',
    key: 'appearance.theme',
    value: 'grid-noir',
  });
  await expect(row(page, 'appearance.theme').getByRole('alert')).toHaveCount(0);
});

// AC: CE-39.1
test('enter_then_blur_saves_once', async ({ page }) => {
  const view = recorded('settings_view');
  rowOf(view, 'llm.endpoint')['value'] = 'http://typed';
  const ipc = await openSettings(page, { answer: { settings_set: null } });
  await showPage(page, 'LLM endpoint');
  ipc.answer('settings_view', view);
  const field = page.getByRole('textbox', { name: 'Endpoint URL' });
  await field.fill('http://typed');
  // Enter and the blur that follows it arrive in the same turn, while the first save is in flight.
  await field.evaluate((input) => {
    input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    (input as HTMLInputElement).blur();
  });
  await expect(field).toHaveValue('http://typed');
  await page.waitForTimeout(200);
  expect(callsOf(ipc, 'settings_set')).toHaveLength(1);
});
