// The menus are one view of the command table and the keymap (P51 §5.4): every entry is a command,
// its label, keys and phase come from commands.ts and keymap.ts, and a command is in one menu.

import { expect, test } from 'vitest';

import { commands } from '../src/lib/commands';
import type { ProjectView, RailEntry } from '../src/lib/ipc/bindings';
import { acceleratorOf, keyLabel, keymap, keysOf, type CommandId, type Os } from '../src/lib/keymap';
import {
  menus,
  resolve,
  type MenuEntry,
  type MenuProject,
  type ResolvedCommand,
  type ResolvedEntry,
} from '../src/lib/menus';
import { project as app } from '../src/lib/state/project.svelte';

const OSES: readonly Os[] = ['windows', 'macos', 'linux'];

const RAIL: RailEntry[] = [
  { id: 'codex', label: 'Codex', glyph: '◈', order: 1, phase: null },
  { id: 'graph', label: 'Graph', glyph: '⋈', order: 2, phase: 'P15' },
  { id: 'settings', label: 'Settings', glyph: '⚙', order: 3, phase: 'P14' },
];

/** A project that has just the rail the menus read. */
function projectWith(rail: RailEntry[], active = 'codex'): MenuProject {
  const view = { name: 'synthetic', rail } as unknown as ProjectView;
  return { view, active, tree: 'who' };
}

// The rail commands read the open project from the app's state, as the menus' enabled state does.
app.view = projectWith(RAIL).view;

const NO_PROJECT: MenuProject = { view: null, active: 'codex', tree: 'where' };

/** Every command entry of the table, submenus included. */
function commandIds(items: readonly MenuEntry[]): CommandId[] {
  return items.flatMap((entry) => {
    if (entry.kind === 'command') {
      return [entry.id];
    }
    return entry.kind === 'submenu' ? commandIds(entry.items) : [];
  });
}

/** Every resolved command entry, submenus included. */
function resolvedCommands(items: readonly ResolvedEntry[]): ResolvedCommand[] {
  return items.flatMap((entry) => {
    if (entry.kind === 'command') {
      return [entry];
    }
    return entry.kind === 'submenu' ? resolvedCommands(entry.items) : [];
  });
}

const allIds = menus.flatMap((menu) => commandIds(menu.items));

// AC: CE-84.2
test('every command entry is a key of commands', () => {
  for (const id of allIds) {
    expect(commands[id], id).toBeDefined();
  }
});

// AC: CE-84.2
test('no command appears twice across the menus', () => {
  expect(new Set(allIds).size).toBe(allIds.length);
});

// AC: CE-84.2
test('the menus are File, Edit, View, Go and Help, each with its own access letter', () => {
  expect(menus.map((menu) => menu.label)).toEqual(['File', 'Edit', 'View', 'Go', 'Help']);
  const letters = menus.map((menu) => menu.accessKey.toLowerCase());
  expect(new Set(letters).size).toBe(menus.length);
  for (const menu of menus) {
    expect(menu.label.toLowerCase()).toContain(menu.accessKey.toLowerCase());
  }
});

// AC: CE-84.2
test('every key shown comes from the keymap', () => {
  for (const os of OSES) {
    for (const menu of resolve(menus, os, projectWith(RAIL))) {
      for (const entry of resolvedCommands(menu.items)) {
        expect(entry.keys, `${os} ${entry.id}`).toBe(keyLabel(entry.id, os));
        if (keysOf(entry.id).length === 0) {
          expect(entry.accelerator, entry.id).toBeNull();
        }
      }
    }
  }
});

// AC: CE-84.2
test('a command whose phase is not built is disabled and names its phase', () => {
  // P12 built the last menu command that waited for its phase; a stand-in keeps the rule tested.
  const built = commands['help.about'];
  commands['help.about'] = {
    label: 'About',
    run: () => undefined,
    enabled: () => false,
    phase: 'P99',
  };
  try {
    const resolved = resolve(menus, 'windows', projectWith(RAIL)).flatMap((menu) =>
      resolvedCommands(menu.items),
    );
    // A rail entry's phase is a hint: the placeholder opens from every path.
    const fixed = resolved.filter((entry) => !entry.id.startsWith('rail.'));
    const phased = fixed.filter((entry) => commands[entry.id].phase !== undefined);
    expect(phased.map((entry) => entry.id)).toEqual(['help.about']);
    for (const entry of phased) {
      expect(entry.enabled, entry.id).toBe(false);
      expect(entry.phase, entry.id).toBe(commands[entry.id].phase);
    }
    for (const entry of fixed.filter((e) => e.phase !== undefined)) {
      expect(entry.enabled, entry.id).toBe(false);
    }
  } finally {
    commands['help.about'] = built;
  }
});

// AC: CE-84.2
test('Edit holds the five edit commands with their keys, disabled without a record', () => {
  const edit = resolve(menus, 'windows', NO_PROJECT).find((menu) => menu.id === 'edit');
  const entries = resolvedCommands(edit?.items ?? []);
  expect(entries.map((entry) => [entry.id, entry.keys])).toEqual([
    ['edit.undo', 'Ctrl+Z'],
    ['edit.redo', 'Ctrl+Shift+Z'],
    ['edit.cut', 'Ctrl+X'],
    ['edit.copy', 'Ctrl+C'],
    ['edit.paste', 'Ctrl+V'],
  ]);
  for (const entry of entries) {
    expect(entry.enabled, entry.id).toBe(false);
    expect(entry.phase, entry.id).toBeUndefined();
    expect(entry.accelerator, entry.id).toBe(acceleratorOf(entry.id));
  }
});

// AC: CE-84.2
test('Help is only About', () => {
  const help = menus.find((menu) => menu.id === 'help');
  expect(commandIds(help?.items ?? [])).toEqual(['help.about']);
  expect(help?.items).toHaveLength(1);
});

// AC: CE-84.2
test('no keymap entry is Alt plus an access letter', () => {
  const letters = new Set(menus.map((menu) => menu.accessKey.toLowerCase()));
  for (const { command, keys } of keymap) {
    for (const combo of keys) {
      const parts = combo.split('+');
      const key = (parts.pop() ?? '').toLowerCase();
      expect(parts.includes('Alt') && letters.has(key), `${command} ${combo}`).toBe(false);
    }
  }
});

// AC: CE-84.2
test('Quit is Ctrl+Q on windows and ⌘Q on macos, and its accelerator is CmdOrCtrl+Q', () => {
  const quit = (os: Os): ResolvedCommand | undefined => {
    const file = resolve(menus, os, NO_PROJECT).find((menu) => menu.id === 'file');
    return resolvedCommands(file?.items ?? []).find((entry) => entry.id === 'app.quit');
  };
  expect(quit('windows')?.keys).toBe('Ctrl+Q');
  expect(quit('linux')?.keys).toBe('Ctrl+Q');
  expect(quit('macos')?.keys).toBe('⌘Q');
  expect(quit('windows')?.accelerator).toBe('CmdOrCtrl+Q');
  expect(quit('macos')?.accelerator).toBe('CmdOrCtrl+Q');
  expect(quit('windows')?.enabled).toBe(true);
  expect(quit('windows')?.label).toBe(commands['app.quit'].label);
});

// AC: CE-84.2
test('the Layout submenu is the rail, as radio items with the active one checked', () => {
  const view = resolve(menus, 'windows', projectWith(RAIL, 'graph')).find(
    (menu) => menu.id === 'view',
  );
  const layout = view?.items.find((entry) => entry.kind === 'submenu');
  expect(layout?.kind === 'submenu' ? layout.label : '').toBe('Layout');
  const rows = layout?.kind === 'submenu' ? resolvedCommands(layout.items) : [];
  expect(rows.map((row) => [row.id, row.label, row.glyph, row.checked])).toEqual([
    ['rail.1', 'Codex', '◈', false],
    ['rail.2', 'Graph', '⋈', true],
    ['rail.3', 'Settings', '⚙', false],
  ]);
  expect(rows.map((row) => row.keys)).toEqual(['Ctrl+1', 'Ctrl+2', 'Ctrl+3']);
  // A preset that is not built names its phase but opens, like the rail button and its keys.
  expect(rows.map((row) => [row.enabled, row.phase])).toEqual([
    [true, undefined],
    [true, 'P15'],
    [true, 'P14'],
  ]);
});

// AC: CE-84.2
test('every row takes enabled and phase from the command table', () => {
  for (const os of OSES) {
    for (const menu of resolve(menus, os, projectWith(RAIL))) {
      const items = menu.items.flatMap((entry) => (entry.kind === 'submenu' ? entry.items : [entry]));
      for (const row of resolvedCommands(items)) {
        expect(row.enabled, `${os} ${row.id}`).toBe(commands[row.id].enabled());
        expect(row.phase, `${os} ${row.id}`).toBe(commands[row.id].phase);
      }
    }
  }
});

// AC: CE-84.2
test('every accelerator is one Tauri accepts, with no Mod left', () => {
  // muda 0.20 (accelerator/mod.rs): modifiers CmdOrCtrl, Ctrl, Alt, Shift; keys A-Z, 0-9, Tab,
  // Enter.
  const MODIFIERS = new Set(['CmdOrCtrl', 'Ctrl', 'Alt', 'Shift']);
  // `,` is Code::Comma in muda's accelerator parser (accelerator/mod.rs: "COMMA" | ",").
  const KEY = /^([A-Z]|[0-9]|Tab|Enter|,)$/;
  for (const { command } of keymap) {
    const written = acceleratorOf(command);
    expect(written, command).not.toBeNull();
    const parts = (written ?? '').split('+');
    const key = parts.pop() ?? '';
    expect(written, command).not.toContain('Mod');
    expect(KEY.test(key), `${command} key ${key}`).toBe(true);
    for (const part of parts) {
      expect(MODIFIERS.has(part), `${command} modifier ${part}`).toBe(true);
    }
  }
});

// AC: CE-84.2
test('the Codex tree tabs are radio items and the active tab is current', () => {
  const view = resolve(menus, 'windows', projectWith(RAIL)).find((menu) => menu.id === 'view');
  const tabs = resolvedCommands(view?.items ?? []).filter((row) => row.id.startsWith('tree.'));
  expect(tabs.map((row) => [row.id, row.checked, row.glyph])).toEqual([
    ['tree.where', false, ''],
    ['tree.who', true, '▸'],
    ['tree.lore', false, ''],
    ['tree.things', false, ''],
  ]);
});

// AC: CE-84.2
test('without a project the Layout submenu is empty and disabled', () => {
  const view = resolve(menus, 'windows', NO_PROJECT).find((menu) => menu.id === 'view');
  const layout = view?.items.find((entry) => entry.kind === 'submenu');
  expect(layout?.kind === 'submenu' ? [layout.enabled, layout.items.length] : null).toEqual([
    false,
    0,
  ]);
});

// AC: CE-38.2
test('New project, Close project and Settings are commands in the File menu, each once', () => {
  const file = menus.find((menu) => menu.id === 'file');
  const inFile = commandIds(file?.items ?? []);
  for (const id of ['project.new', 'project.close', 'settings.open'] as const) {
    expect(commands[id], id).toBeDefined();
    expect(inFile.filter((found) => found === id), id).toHaveLength(1);
    expect(allIds.filter((found) => found === id), id).toHaveLength(1);
  }
  // New project follows Open; Close project follows Reload; Settings is the last row before Quit.
  expect(inFile.indexOf('project.new')).toBe(inFile.indexOf('project.open') + 1);
  expect(inFile.indexOf('project.close')).toBe(inFile.indexOf('project.reload') + 1);
  expect(inFile.indexOf('settings.open')).toBe(inFile.indexOf('app.quit') - 1);
  expect(keyLabel('project.new', 'windows')).toBe('Ctrl+Shift+N');
  expect(keyLabel('project.new', 'macos')).toBe('⇧⌘N');
  expect(keyLabel('settings.open', 'windows')).toBe('Ctrl+,');
  expect(keyLabel('settings.open', 'macos')).toBe('⌘,');
  expect(keysOf('project.close')).toEqual([]);
});
