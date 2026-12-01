// The Start screen (P14 §5.8-§5.10, screen 09): the pinned and recent projects, the New project
// panel, adopting a folder, and the commands it adds. Calls without a recording (pin, unpin,
// remove, clear) answer `null` through `answer`; the lists the tests need are built here from the
// recorded shape.

import { expect, test, type Locator, type Page } from '@playwright/test';

import { loadRecordings, replay, type Os, type Replay } from './support/replay';

/** The folder dialog's command. */
const DIALOG = 'plugin:dialog|open';

/** A row of Start's lists, as `start_view` answers it. */
interface Row {
  path: string;
  name: string;
  kind: string | null;
  records: number;
  opened_at: number;
  state: 'openable' | 'missing' | 'needs_engine';
}

const row = (name: string, extra: Partial<Row> = {}): Row => ({
  path: `D:\\dev\\${name}`,
  name,
  kind: 'content',
  records: 12,
  opened_at: 1700000000,
  state: 'openable',
  ...extra,
});

/** A `start_view` answer with these rows. */
function view(pinned: Row[], recent: Row[]): unknown {
  const recorded = loadRecordings().find((r) => r.name === 'start_view')?.value as
    | { machine: unknown; parts: unknown }
    | undefined;
  return { pinned, recent, machine: recorded?.machine, parts: recorded?.parts };
}

/** A manifest text for the previews of forms the recording does not cover. */
const MANIFEST = '[project]\nname = "Fresh"\n';

const NO_REPLY = { project_pin: null, project_unpin: null, recent_remove: null, recent_clear: null };

/** What the page does once a project opens: the first call after `project_open` reads the tree. */
const OPENED = ['codex_tree-who'];

interface Options {
  os?: Os;
  use?: string[];
  answer?: Record<string, unknown>;
}

/** Starts the app with no project, so Start shows. */
async function start(page: Page, options: Options = {}): Promise<Replay> {
  const ipc = await replay(page, {
    os: options.os ?? 'windows',
    use: ['project_last-none', 'start_view', ...OPENED, ...(options.use ?? [])],
    answer: { ...NO_REPLY, ...options.answer },
  });
  await page.goto('/');
  await expect(page.getByRole('button', { name: /^Open folder…/ })).toBeVisible();
  return ipc;
}

const rowOf = (page: Page, name: string): Locator =>
  page.locator('[data-project-row]').filter({ hasText: name });

const panel = (page: Page): Locator => page.getByRole('region', { name: 'New project' });

/** The calls of `cmd`, in order. */
const callsOf = (ipc: Replay, cmd: string): Replay['calls'] => ipc.calls.filter((c) => c.cmd === cmd);

// AC: CE-38.1
test('pinned_recent_and_missing_rows', async ({ page }) => {
  const missing = row('lore-test', { path: 'E:\\old\\lore-test', state: 'missing' });
  await start(page, {
    answer: { start_view: view([row('tower-of-theos')], [row('tot-sandbox'), missing]) },
  });
  const pinned = page.locator('[data-section="pinned"]');
  const recent = page.locator('[data-section="recent"]');
  await expect(pinned).toContainText('tower-of-theos');
  await expect(recent).toContainText('tot-sandbox');
  const lost = rowOf(page, 'lore-test');
  await expect(lost).toContainText('FOLDER MISSING');
  await expect(lost).toContainText('E:\\old\\lore-test');
  await expect(lost.getByRole('button', { name: /^Remove/ })).toBeVisible();
  await expect(lost.getByRole('button', { name: /^Open/ })).toHaveCount(0);
  const good = rowOf(page, 'tot-sandbox');
  await expect(good).toContainText('12 records');
  await expect(good.getByRole('button', { name: /^Open/ })).toBeVisible();
  await expect(good).not.toContainText('FOLDER MISSING');
});

// AC: CE-38.1
test('a_row_opens_removes_and_the_list_clears', async ({ page }) => {
  const missing = row('lore-test', { path: 'E:\\old\\lore-test', state: 'missing' });
  const ipc = await start(page, {
    answer: { start_view: view([], [row('tot-sandbox'), missing]) },
  });
  ipc.answer('start_view', view([], [row('tot-sandbox')]));
  await rowOf(page, 'lore-test').getByRole('button', { name: /^Remove/ }).click();
  expect(callsOf(ipc, 'recent_remove')).toEqual([
    { cmd: 'recent_remove', args: { path: 'E:\\old\\lore-test' } },
  ]);
  await expect(rowOf(page, 'lore-test')).toHaveCount(0);

  ipc.answer('start_view', view([], []));
  await page.locator('[data-section="recent"]').getByRole('button', { name: 'clear' }).click();
  expect(callsOf(ipc, 'recent_clear')).toHaveLength(1);
  await expect(page.locator('[data-project-row]')).toHaveCount(0);

  await expect(page.getByText('Drop a folder here to open it.')).toBeVisible();
});

// AC: CE-38.1
test('opening_a_row_opens_the_project', async ({ page }) => {
  const ipc = await start(page, { use: ['project_open'] });
  await rowOf(page, 'synthetic-codex').getByRole('button', { name: /^Open/ }).click();
  expect(callsOf(ipc, 'project_open')).toEqual([{ cmd: 'project_open', args: { path: '<project>' } }]);
  await expect(page.locator('.tu-titlebar')).toContainText('synthetic-codex');
});

// AC: CE-38.1
test('a_refused_project_shows_its_message_on_start', async ({ page }) => {
  await start(page, { use: ['project_open-needs-engine'] });
  await rowOf(page, 'synthetic-codex').getByRole('button', { name: /^Open/ }).click();
  await expect(page.getByRole('alert')).toContainText('needs the engine extension to open');
  await expect(page.getByRole('button', { name: /^Open folder…/ })).toBeVisible();
});

// AC: CE-38.1
test('refused_open_refreshes_the_list', async ({ page }) => {
  const ipc = await start(page, { use: ['project_open-needs-engine'] });
  await rowOf(page, 'synthetic-codex').getByRole('button', { name: /^Open/ }).click();
  await expect(page.getByRole('alert')).toContainText('needs the engine extension to open');
  // The backend put the folder on the recent list before it refused: Start reads the lists after
  // the refused open.
  await expect
    .poll(() => {
      const names = ipc.calls.map((c) => c.cmd);
      return names.lastIndexOf('start_view') > names.indexOf('project_open');
    })
    .toBe(true);
});

// AC: CE-38.1
test('pin_and_unpin', async ({ page }) => {
  const tot = row('tot-sandbox');
  const ipc = await start(page, { answer: { start_view: view([], [tot]) } });
  ipc.answer('start_view', view([tot], []));
  await rowOf(page, 'tot-sandbox').getByRole('button', { name: /^Pin/ }).click();
  expect(callsOf(ipc, 'project_pin')).toEqual([{ cmd: 'project_pin', args: { path: tot.path } }]);
  await expect(page.locator('[data-section="pinned"]')).toContainText('tot-sandbox');

  ipc.answer('start_view', view([], [tot]));
  await rowOf(page, 'tot-sandbox').getByRole('button', { name: /^Unpin/ }).click();
  expect(callsOf(ipc, 'project_unpin')).toEqual([{ cmd: 'project_unpin', args: { path: tot.path } }]);
  await expect(page.locator('[data-section="recent"]')).toContainText('tot-sandbox');
  await expect(page.locator('[data-section="pinned"]')).toHaveCount(0);
});

// AC: CE-38.1
test('search_and_the_kind_filter_narrow_the_list', async ({ page }) => {
  await start(page, {
    answer: {
      start_view: view(
        [],
        [
          row('tot-sandbox'),
          row('hollowbrook', { kind: 'game', state: 'needs_engine' }),
          row('magic', { kind: 'tool', state: 'needs_engine' }),
        ],
      ),
    },
  });
  const rows = page.locator('[data-project-row]');
  await expect(rows).toHaveCount(3);
  const kinds = page.getByRole('group', { name: 'Project kind' });
  await kinds.getByRole('button', { name: 'Game' }).click();
  await expect(rows).toHaveCount(1);
  await expect(rows).toContainText('hollowbrook');
  await kinds.getByRole('button', { name: 'All' }).click();
  await page.getByRole('textbox', { name: 'Find project' }).fill('dev\\mag');
  await expect(rows).toHaveCount(1);
  await expect(rows).toContainText('magic');
});

// AC: CE-38.4
test('game_kind_shown_and_disabled', async ({ page }) => {
  await start(page, {
    answer: {
      start_view: view([], [row('hollowbrook', { kind: 'game', state: 'needs_engine' })]),
    },
  });
  const game = rowOf(page, 'hollowbrook');
  await expect(game).toContainText('GAME');
  await expect(game).toContainText('needs the engine extension to open');
  await expect(game.getByRole('button', { name: /^Open/ })).toHaveCount(0);
  await expect(game.getByRole('button', { name: /Get engine extension/ })).toBeDisabled();

  await page.getByRole('button', { name: 'New project', exact: true }).click();
  const radio = panel(page).getByRole('radio', { name: /Game project/ });
  await expect(radio).toBeVisible();
  await expect(radio).toHaveAttribute('aria-disabled', 'true');
  await expect(radio).toContainText('later');
  await expect(radio).toContainText(/needs the engine extension/i);
  await radio.click({ force: true });
  await expect(panel(page).getByRole('radio', { name: /Content project/ })).toHaveAttribute(
    'aria-checked',
    'true',
  );
});

// AC: CE-38.2
test('new_content_project_creates_and_opens', async ({ page }) => {
  const ipc = await start(page, { use: ['project_manifest', 'project_create'] });
  await page.getByRole('button', { name: 'New project', exact: true }).click();
  const form = panel(page);
  await expect(form.getByRole('radio', { name: /Content project/ })).toHaveAttribute('aria-checked', 'true');
  // The always-on parts are checked and cannot change.
  await expect(form.getByRole('checkbox', { name: 'Code', exact: true })).toBeDisabled();
  await expect(form.getByRole('checkbox', { name: 'Code', exact: true })).toBeChecked();
  for (const part of ['Codex', 'Atlas', 'Graph', 'Scripts', 'Concepts', 'Review', 'Changes', 'MCP server']) {
    await form.getByRole('checkbox', { name: new RegExp(`^${part}`) }).uncheck();
  }
  await form.getByRole('switch', { name: /Git/ }).click();
  await form.getByRole('textbox', { name: 'Location' }).fill('<project>');
  await form.getByRole('textbox', { name: 'Project name' }).fill('Fresh');
  // The preview is the exact text project_manifest answers, debounced.
  const manifest = loadRecordings().find((r) => r.name === 'project_manifest')?.value as string;
  await expect(form.getByLabel('Writes theos.toml')).toHaveText(manifest);
  expect(callsOf(ipc, 'project_manifest')).toHaveLength(1);

  await form.getByRole('button', { name: 'Create project' }).click();
  await expect(page.locator('.tu-titlebar')).toContainText('Fresh');
  expect(callsOf(ipc, 'project_create')).toEqual([
    {
      cmd: 'project_create',
      args: {
        location: '<project>',
        spec: { name: 'Fresh', kind: 'content', parts: ['maps'], start: 'skeleton', git: false, remote: null },
      },
    },
  ]);
  await expect(page.getByRole('navigation', { name: 'Layout presets' })).toBeVisible();
});

/** The answers of a create that opens the recorded project and says the hook was not installed. */
function unhooked(): Record<string, unknown> {
  const opened = loadRecordings().find((r) => r.name === 'project_open')?.value;
  return { project_create: { project: opened, hook_installed: false }, project_manifest: MANIFEST };
}

// AC: CE-38.2
test('no_hook_notice_without_git', async ({ page }) => {
  // The recording says the hook was not installed, but a project without git has none to install.
  await start(page, { answer: unhooked() });
  await page.getByRole('button', { name: 'New project', exact: true }).click();
  const form = panel(page);
  await form.getByRole('switch', { name: /Git/ }).click();
  await form.getByRole('textbox', { name: 'Location' }).fill('<project>');
  await form.getByRole('textbox', { name: 'Project name' }).fill('Fresh');
  await form.getByRole('button', { name: 'Create project' }).click();
  await expect(page.locator('.tu-titlebar')).toContainText('synthetic-codex');
  await expect(page.locator('.tu-statusbar')).not.toContainText('pre-commit hook');
});

// AC: CE-38.2
test('a_git_project_without_the_hook_says_how_to_install_it', async ({ page }) => {
  await start(page, { answer: unhooked() });
  await page.getByRole('button', { name: 'New project', exact: true }).click();
  const form = panel(page);
  await form.getByRole('textbox', { name: 'Location' }).fill('<project>');
  await form.getByRole('textbox', { name: 'Project name' }).fill('Fresh');
  await form.getByRole('button', { name: 'Create project' }).click();
  await expect(page.locator('.tu-statusbar')).toContainText('pre-commit hook was not installed');
  await expect(page.locator('.tu-statusbar')).toContainText('theos hook install');
});

// AC: CE-38.2
test('a_created_project_opens_on_the_codex', async ({ page }) => {
  const opened = loadRecordings().find((r) => r.name === 'project_open')?.value;
  const ipc = await start(page, {
    answer: { project_create: { project: opened, hook_installed: true }, project_manifest: MANIFEST },
  });
  await page.getByRole('button', { name: 'New project', exact: true }).click();
  const form = panel(page);
  await form.getByRole('textbox', { name: 'Location' }).fill('<project>');
  await form.getByRole('textbox', { name: 'Project name' }).fill('Fresh');
  await form.getByRole('button', { name: 'Create project' }).click();
  await expect(page.locator('[data-window="codex-tree"]')).toBeVisible();
  await expect(page.locator('.tu-statusbar')).not.toContainText('pre-commit hook');
  expect(callsOf(ipc, 'project_create')).toHaveLength(1);
});

// AC: CE-38.2
test('a_refused_form_shows_the_reason_in_the_panel', async ({ page }) => {
  const fail = { project_create: { kind: 'new_project', message: '`<project>` is not empty' } };
  await replay(page, {
    os: 'windows',
    use: ['project_last-none', 'start_view'],
    answer: { ...NO_REPLY, project_manifest: MANIFEST },
    fail,
  });
  await page.goto('/');
  await page.getByRole('button', { name: 'New project', exact: true }).click();
  const form = panel(page);
  await form.getByRole('textbox', { name: 'Location' }).fill('<project>');
  await form.getByRole('textbox', { name: 'Project name' }).fill('Fresh');
  await form.getByRole('button', { name: 'Create project' }).click();
  await expect(form.getByRole('alert')).toHaveText('`<project>` is not empty');
  await expect(page.getByRole('button', { name: /^Open folder…/ })).toBeVisible();
});

// AC: CE-38.3
test('adopt_existing_folder', async ({ page }) => {
  const ipc = await start(page, {
    answer: { [DIALOG]: '<project>/plain', project_manifest: MANIFEST },
    use: ['project_adopt'],
  });
  await page.getByRole('button', { name: 'New project', exact: true }).click();
  const form = panel(page);
  await form.getByRole('radio', { name: /From an existing folder/ }).click();
  await form.getByRole('button', { name: 'Browse' }).click();
  await expect(form.getByRole('textbox', { name: 'Location' })).toHaveValue('<project>/plain');
  // The name starts as the folder's name.
  const name = form.getByRole('textbox', { name: 'Project name' });
  await expect(name).toHaveValue('plain');
  await name.fill('Plain');
  for (const part of ['Codex', 'Atlas', 'Graph', 'Scripts', 'Concepts', 'Maps', 'Review', 'Changes', 'MCP server']) {
    await form.getByRole('checkbox', { name: new RegExp(`^${part}`) }).uncheck();
  }
  await form.getByRole('button', { name: 'Adopt folder' }).click();
  await expect(page.locator('.tu-titlebar')).toContainText('Plain');
  expect(callsOf(ipc, 'project_adopt')).toEqual([
    { cmd: 'project_adopt', args: { folder: '<project>/plain', name: 'Plain', parts: [] } },
  ]);
  expect(callsOf(ipc, 'project_create')).toHaveLength(0);
});

// AC: CE-38.3
test('a_dropped_folder_opens_its_first_path', async ({ page }) => {
  const ipc = await start(page, { use: ['project_open'] });
  await expect(page.locator('[data-drop-zone]')).toBeVisible();
  await ipc.emit('tauri://drag-drop', { paths: ['<project>', 'D:\\other'], position: { x: 1, y: 1 } });
  await expect(page.locator('.tu-titlebar')).toContainText('synthetic-codex');
  expect(callsOf(ipc, 'project_open')).toEqual([{ cmd: 'project_open', args: { path: '<project>' } }]);
});

test('ctrl_shift_n_opens_the_panel', async ({ page }) => {
  await start(page);
  await expect(panel(page)).toHaveCount(0);
  await page.keyboard.press('Control+Shift+N');
  await expect(panel(page)).toBeVisible();
  await panel(page).getByRole('button', { name: 'Cancel' }).click();
  await expect(panel(page)).toHaveCount(0);
});

test('open_folder_shows_its_key_and_macos_writes_it_with_the_command_key', async ({ page }) => {
  await start(page, { os: 'macos' });
  await expect(page.getByRole('button', { name: /^Open folder…/ })).toContainText('⌘O');
});

test('file_menu_lists_the_new_items', async ({ page }) => {
  await start(page);
  await page.getByRole('menubar', { name: 'Main menu' }).getByRole('menuitem', { name: 'File' }).click();
  const file = page.getByRole('menu', { name: 'File' });
  await expect(file.getByRole('menuitem')).toHaveText([
    'Open project…Ctrl+O',
    'New project…Ctrl+Shift+N',
    'Reload projectCtrl+R',
    'Close project',
    'Savearrives with P12Ctrl+S',
    'Close tabCtrl+W',
    'Settings…Ctrl+,',
    'QuitCtrl+Q',
  ]);
  await file.getByRole('menuitem', { name: /^New project/ }).click();
  await expect(panel(page)).toBeVisible();
});

// AC: CE-38.1
test('close_project_returns_to_start', async ({ page }) => {
  const ipc = await replay(page, {
    os: 'windows',
    use: ['project_last', 'codex_tree-who', 'start_view', 'project_close'],
    answer: NO_REPLY,
  });
  await page.goto('/');
  await expect(page.locator('.tu-titlebar')).toContainText('synthetic-codex');
  await page.getByRole('menubar', { name: 'Main menu' }).getByRole('menuitem', { name: 'File' }).click();
  await page.getByRole('menu', { name: 'File' }).getByRole('menuitem', { name: 'Close project' }).click();
  await expect(page.getByRole('button', { name: /^Open folder…/ })).toBeVisible();
  expect(callsOf(ipc, 'project_close')).toHaveLength(1);
  await expect(page.getByRole('navigation', { name: 'Layout presets' })).toBeHidden();
});

test('the_machine_card_names_what_the_machine_has', async ({ page }) => {
  await start(page);
  const machine = page.locator('[data-machine]');
  await expect(machine).toContainText('git 2.50.0');
  await expect(machine).toContainText('ComfyUI · not configured');
  await expect(machine).toContainText('LLM harness · not set up');
  await expect(machine).toContainText('engine extension · not installed');
});

test('clone_extensions_and_learn_are_disabled_and_say_later', async ({ page }) => {
  await start(page);
  for (const name of ['Clone from git…', 'Extensions', 'Learn']) {
    const button = page.getByRole('button', { name: new RegExp(`^${name}`) });
    await expect(button).toBeDisabled();
    await expect(button).toContainText('later');
  }
});

test('start_view_failure_is_shown', async ({ page }) => {
  await replay(page, {
    os: 'windows',
    use: ['project_last-none'],
    fail: { start_view: { kind: 'io', message: 'the state file is unreadable' } },
  });
  await page.goto('/');
  await expect(page.getByRole('alert')).toContainText('the state file is unreadable');
});

// AC: CE-38.2
test('the_parts_boxes_come_from_start_view', async ({ page }) => {
  const parts = [
    { id: 'codex', label: 'Codex', always: false },
    { id: 'zeta', label: 'Zeta part', always: false },
    { id: 'core', label: 'Core part', always: true },
  ];
  await start(page, { answer: { start_view: { ...(view([], []) as object), parts } } });
  await page.getByRole('button', { name: 'New project', exact: true }).click();
  const boxes = panel(page).getByRole('checkbox');
  await expect(boxes).toHaveCount(3);
  await expect(panel(page).getByRole('checkbox', { name: 'Zeta part' })).toBeChecked();
  await expect(panel(page).getByRole('checkbox', { name: 'Core part' })).toBeDisabled();
});

test('settings_is_enabled_on_start_and_opens_the_user_scope', async ({ page }) => {
  await start(page, { use: ['settings_view-no-project'] });
  const settings = page.getByRole('navigation', { name: 'Start sections' }).getByRole('button', { name: 'Settings' });
  await expect(settings).toBeEnabled();
  await settings.click();
  await expect(page.getByRole('navigation', { name: 'Settings pages' })).toBeVisible();
});

test('an_opened_project_leaves_the_panel_closed_for_the_next_start', async ({ page }) => {
  await start(page, { answer: { [DIALOG]: '<project>' }, use: ['project_open', 'project_close'] });
  await page.keyboard.press('Control+Shift+N');
  await expect(panel(page)).toBeVisible();
  await page.keyboard.press('Control+O');
  await expect(page.locator('.tu-titlebar')).toContainText('synthetic-codex');
  await page.getByRole('menubar', { name: 'Main menu' }).getByRole('menuitem', { name: 'File' }).click();
  await page.getByRole('menu', { name: 'File' }).getByRole('menuitem', { name: 'Close project' }).click();
  await expect(page.getByRole('button', { name: /^Open folder…/ })).toBeVisible();
  await expect(panel(page)).toHaveCount(0);
});

test('a_failed_close_keeps_the_project_and_the_panel_closed', async ({ page }) => {
  await replay(page, {
    os: 'windows',
    use: ['project_last', 'codex_tree-who', 'start_view'],
    answer: NO_REPLY,
    fail: { project_close: { kind: 'io', message: 'the state file is locked' } },
  });
  await page.goto('/');
  await expect(page.locator('.tu-titlebar')).toContainText('synthetic-codex');
  await page.keyboard.press('Control+Shift+N');
  await expect(page.getByRole('alert')).toContainText('the state file is locked');
  await expect(page.locator('.tu-titlebar')).toContainText('synthetic-codex');
  await expect(panel(page)).toHaveCount(0);
});

// AC: CE-38.3
test('switching_back_to_content_clears_a_name_taken_from_the_folder', async ({ page }) => {
  await start(page, { answer: { [DIALOG]: '<project>/plain', project_manifest: MANIFEST } });
  await page.getByRole('button', { name: 'New project', exact: true }).click();
  const form = panel(page);
  await form.getByRole('radio', { name: /From an existing folder/ }).click();
  await form.getByRole('button', { name: 'Browse' }).click();
  const name = form.getByRole('textbox', { name: 'Project name' });
  await expect(name).toHaveValue('plain');
  await form.getByRole('radio', { name: /Content project/ }).click();
  await expect(name).toHaveValue('');
  await name.fill('Mine');
  await form.getByRole('radio', { name: /From an existing folder/ }).click();
  await expect(name).toHaveValue('Mine');
});
