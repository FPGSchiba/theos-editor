// The native macOS menu (P51 §5.4): the model the UI sends is the resolved macOS menus, it is sent
// again when a project opens, the keys the native menu shows are skipped by the shell's key
// listener (so a command runs once) and Cmd+W stays with the webview.

import { afterEach, beforeEach, expect, test, vi } from 'vitest';

const ipc = vi.hoisted(() => ({
  sent: [] as unknown[],
  click: null as ((id: string) => void) | null,
}));

vi.mock('../src/lib/ipc/bindings', () => ({
  commands: {
    menuSet: (model: unknown) => {
      ipc.sent.push(model);
      return Promise.resolve({ status: 'ok', data: null });
    },
  },
}));

vi.mock('../src/lib/ipc/menu', () => ({
  onMenuCommand: (handler: (id: string) => void) => {
    ipc.click = handler;
    return Promise.resolve(() => {
      ipc.click = null;
    });
  },
}));

const { match } = await import('../src/lib/keymap');
const { decide } = await import('../src/lib/menubar-keys');
const { menus, resolve } = await import('../src/lib/menus');
const { nativeOwns, toMenuModel } = await import('../src/lib/native-menu');
const { about } = await import('../src/lib/state/about.svelte');
const { app } = await import('../src/lib/state/app.svelte');
const { nativeModel, runNativeCommand, startNativeMenu, syncNativeMenu } = await import(
  '../src/lib/state/native-menu.svelte'
);
const { codexTabs } = await import('../src/parts/codex/tabs.svelte');
const { palette } = await import('../src/lib/state/palette.svelte');
const { project } = await import('../src/lib/state/project.svelte');
import type { MenuItemView, MenuModel, ProjectView, RailEntry } from '../src/lib/ipc/bindings';
import type { KeyPress } from '../src/lib/keymap';

const RAIL: RailEntry[] = [
  { id: 'codex', label: 'Codex', glyph: '◈', order: 1, phase: null },
  { id: 'graph', label: 'Graph', glyph: '⋈', order: 2, phase: 'P15' },
];
const viewOf = (rail: RailEntry[]): ProjectView => ({ name: 'synthetic', rail }) as unknown as ProjectView;

/** A key press with the given modifiers. */
function press(key: string, mods: Partial<KeyPress> = {}): KeyPress {
  return { key, code: '', ctrlKey: false, metaKey: false, shiftKey: false, altKey: false, ...mods };
}

/** Every command row of `items`, submenus included. */
function rows(items: readonly MenuItemView[]): Extract<MenuItemView, { kind: 'command' }>[] {
  return items.flatMap((item) => {
    if (item.kind === 'command') {
      return [item];
    }
    return item.kind === 'submenu' ? rows(item.items) : [];
  });
}

const allRows = (model: MenuModel) => model.menus.flatMap((menu) => rows(menu.items));

let stop: (() => void) | null = null;

beforeEach(() => {
  ipc.sent.length = 0;
  app.os = 'macos';
  project.view = null;
  project.active = 'codex';
  project.opening = false;
  palette.open = false;
  about.open = false;
});

afterEach(() => {
  stop?.();
  stop = null;
});

// AC: CE-84.2
test('the model sent is the resolved macOS menus, sent at start', async () => {
  project.view = viewOf(RAIL);
  stop = startNativeMenu();
  await syncNativeMenu();
  const expected = toMenuModel(
    resolve(menus, 'macos', { view: project.view, active: project.active, tree: 'where' }),
  );
  expect(ipc.sent).toEqual([expected]);
  expect(nativeModel()).toEqual(expected);
});

// AC: CE-84.2
test('it is sent again when a project opens, with the new rail in the Layout submenu', async () => {
  stop = startNativeMenu();
  await syncNativeMenu();
  expect(ipc.sent).toHaveLength(1);
  const layoutOf = (model: unknown) =>
    (model as MenuModel).menus
      .find((menu) => menu.id === 'view')
      ?.items.find((item) => item.kind === 'submenu');
  expect(layoutOf(ipc.sent[0])).toMatchObject({ label: 'Layout', items: [] });
  project.view = viewOf(RAIL);
  await syncNativeMenu();
  expect(ipc.sent).toHaveLength(2);
  expect(rows((layoutOf(ipc.sent[1]) as Extract<MenuItemView, { kind: 'submenu' }>).items).map((r) => r.label)).toEqual([
    'Codex',
    'Graph',
  ]);
  // A change the model does not show sends nothing.
  project.active = 'graph';
  await syncNativeMenu();
  expect(ipc.sent).toHaveLength(2);
});

// AC: CE-84.2
test('another OS sends nothing', async () => {
  app.os = 'windows';
  stop = startNativeMenu();
  await syncNativeMenu();
  expect(ipc.sent).toEqual([]);
});

// AC: CE-84.2
test('the model keeps the command table: labels, keys, group headings out, Close tab without a key', () => {
  project.view = viewOf(RAIL);
  const model = nativeModel();
  const byId = new Map(allRows(model).map((row) => [row.id, row]));
  expect(byId.get('project.open')).toMatchObject({ label: 'Open project…', accelerator: 'CmdOrCtrl+O' });
  expect(byId.get('app.quit')).toMatchObject({ accelerator: 'CmdOrCtrl+Q', enabled: true });
  expect(byId.get('tab.close')).toMatchObject({ accelerator: null, enabled: true });
  expect(byId.get('rail.2')).toMatchObject({ label: 'Graph', enabled: true });
  expect(byId.get('file.save')?.enabled, 'a built command checks its state as it runs').toBe(true);
  expect(byId.get('edit.undo')).toMatchObject({ accelerator: 'CmdOrCtrl+Z', enabled: true });
  // A command whose phase is not built is disabled natively.
  const phased = toMenuModel([
    {
      id: 'help',
      label: 'Help',
      accessKey: 'H',
      items: [
        {
          kind: 'command',
          id: 'help.about',
          label: 'About',
          glyph: '',
          keys: '',
          accelerator: null,
          enabled: false,
          phase: 'P99',
        },
      ],
    },
  ]);
  expect(allRows(phased)[0]?.enabled, 'a phase not built is disabled').toBe(false);
  expect(byId.get('tab.next')?.enabled, 'what changes while running is not mirrored').toBe(true);
  const view = model.menus.find((menu) => menu.id === 'view');
  expect(JSON.stringify(view)).not.toContain('Codex tree');
});

// AC: CE-84.2
test('a key the native menu shows is skipped by the shell, so its command runs once', () => {
  project.view = viewOf(RAIL);
  const model = nativeModel();
  const cmdO = press('o', { metaKey: true });
  expect(match(cmdO, 'macos')).toBe('project.open');
  expect(nativeOwns(model, cmdO, 'macos')).toBe(true);
  expect(nativeOwns(model, press('q', { metaKey: true }), 'macos')).toBe(true);
  expect(nativeOwns(model, press('Tab', { ctrlKey: true }), 'macos')).toBe(true);
  // The second key of a command is not shown natively, so the shell still runs it.
  const cmdShiftP = press('P', { metaKey: true, shiftKey: true });
  expect(match(cmdShiftP, 'macos')).toBe('palette.open');
  expect(nativeOwns(model, cmdShiftP, 'macos')).toBe(false);
});

// AC: CE-84.2
test('Cmd+W is not the native menus: the shell runs Close tab', () => {
  const model = nativeModel();
  const cmdW = press('w', { metaKey: true });
  expect(nativeOwns(model, cmdW, 'macos')).toBe(false);
  expect(decide(cmdW, 'macos', [])).toEqual({ kind: 'command', id: 'tab.close' });
});

// AC: CE-84.2
test('a click runs its command; the palette and About are modal', () => {
  vi.stubGlobal('document', { activeElement: null });
  vi.stubGlobal('HTMLElement', class {});
  project.view = viewOf(RAIL);
  stop = startNativeMenu();
  expect(ipc.click).not.toBeNull();
  ipc.click?.('palette.open');
  expect(palette.open).toBe(true);
  codexTabs.tree = 'where';
  runNativeCommand('tree.who');
  expect(codexTabs.tree, 'a modal palette runs only its own command').toBe('where');
  ipc.click?.('palette.open');
  expect(palette.open).toBe(false);
  ipc.click?.('tree.who');
  expect(codexTabs.tree).toBe('who');
  about.open = true;
  codexTabs.tree = 'where';
  runNativeCommand('tree.who');
  expect(codexTabs.tree, 'About is modal too').toBe('where');
  runNativeCommand('not.a.command');
  vi.unstubAllGlobals();
});
