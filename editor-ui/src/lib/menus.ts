// The menus (P51 §5.4): one view of the command table and the keymap, beside the palette. The model
// names commands by id only; `resolve` reads each label, key, enabled state and phase from
// `commands.ts` and `keymap.ts`, so a menu never types one of them. The in-window menu bar draws
// the resolved menus; the native macOS menu is built from the same result (`toMenuModel`).

import { commands } from './commands';
import type { MenuItemView, MenuModel, ProjectView, TreeTab } from './ipc/bindings';
import {
  acceleratorOf,
  keyLabel,
  pressesAccelerator,
  type CommandId,
  type KeyPress,
  type Os,
} from './keymap';
import { activeEntry, railOrder } from './rail';

/** An entry of a menu: a command, a separator, a small heading, or a submenu. */
export type MenuEntry =
  | { kind: 'command'; id: CommandId }
  | { kind: 'separator' }
  | { kind: 'group'; label: string }
  | { kind: 'submenu'; label: string; items: MenuEntry[] };

/** A menu of the bar. `accessKey` is the letter of `label` that Alt opens it with. */
export interface Menu {
  id: string;
  label: string;
  accessKey: string;
  items: MenuEntry[];
}

const command = (id: CommandId): MenuEntry => ({ kind: 'command', id });
const separator: MenuEntry = { kind: 'separator' };

/** The rail slots a Layout row can have: `rail.1` … `rail.9`, each shown for the rail's entry. */
const LAYOUT: MenuEntry[] = ([1, 2, 3, 4, 5, 6, 7, 8, 9] as const).map((slot) =>
  command(`rail.${slot}`),
);

/** The menus, in the bar's order (spec §5.4). A command is in at most one of them. */
export const menus: ReadonlyArray<Menu> = [
  {
    id: 'file',
    label: 'File',
    accessKey: 'F',
    items: [
      command('project.open'),
      command('project.reload'),
      command('file.save'),
      separator,
      command('tab.close'),
      separator,
      command('app.quit'),
    ],
  },
  {
    id: 'edit',
    label: 'Edit',
    accessKey: 'E',
    items: [
      command('edit.undo'),
      command('edit.redo'),
      separator,
      command('edit.cut'),
      command('edit.copy'),
      command('edit.paste'),
    ],
  },
  {
    id: 'view',
    label: 'View',
    accessKey: 'V',
    items: [
      command('palette.open'),
      separator,
      { kind: 'submenu', label: 'Layout', items: LAYOUT },
      separator,
      { kind: 'group', label: 'Codex tree' },
      command('tree.where'),
      command('tree.who'),
      command('tree.lore'),
      command('tree.things'),
    ],
  },
  {
    id: 'go',
    label: 'Go',
    accessKey: 'G',
    items: [command('record.find'), command('tab.next'), command('tab.previous')],
  },
  { id: 'help', label: 'Help', accessKey: 'H', items: [command('help.about')] },
];

/** What `resolve` reads of the app besides the command table: the open project and the tree tab. */
export interface MenuProject {
  /** The open project, whose rail the Layout submenu lists, or `null`. */
  view: ProjectView | null;
  /** The id of the active rail entry. */
  active: string;
  /** The active tree tab of the Codex. */
  tree: TreeTab;
}

/** A command row, ready to draw or to hand to the native menu. */
export interface ResolvedCommand {
  kind: 'command';
  id: CommandId;
  label: string;
  /** The glyph of the row's gutter: a rail entry's, ▸ for the current tree tab, else `''`. */
  glyph: string;
  /** The first keys of the command as `os` writes them, or `''`. */
  keys: string;
  /** The same keys as a Tauri accelerator (`CmdOrCtrl+Q`), or `null` without keys. */
  accelerator: string | null;
  /** Whether the command can run now. */
  enabled: boolean;
  /** The phase that builds it, while it is not built. */
  phase?: string;
  /** A radio row (a layout, a tree tab): whether it is the current one. Absent on other rows. */
  checked?: boolean;
}

/** An entry as `resolve` gives it. */
export type ResolvedEntry =
  | ResolvedCommand
  | { kind: 'separator' }
  | { kind: 'group'; label: string }
  | { kind: 'submenu'; label: string; enabled: boolean; items: ResolvedEntry[] };

/** A menu as `resolve` gives it. */
export interface ResolvedMenu {
  id: string;
  label: string;
  accessKey: string;
  items: ResolvedEntry[];
}

/** The tree tab each tree command shows. */
const TREE_OF: Partial<Record<CommandId, TreeTab>> = {
  'tree.where': 'where',
  'tree.who': 'who',
  'tree.lore': 'lore',
  'tree.things': 'things',
};

/** The slot of a `rail.N` command, or `undefined` for another command. */
function slotOf(id: CommandId): number | undefined {
  return id.startsWith('rail.') ? Number(id.slice('rail.'.length)) : undefined;
}

/** The row of the command `id`, or `null` for a rail slot the open project has no entry for. */
function resolveCommand(id: CommandId, os: Os, project: MenuProject): ResolvedCommand | null {
  const entry = commands[id];
  const base = {
    kind: 'command' as const,
    id,
    keys: keyLabel(id, os),
    accelerator: acceleratorOf(id),
  };
  const slot = slotOf(id);
  if (slot !== undefined) {
    const view = project.view;
    const rail = view === null ? undefined : railOrder(view.rail)[slot - 1];
    if (view === null || rail === undefined) {
      return null;
    }
    // The rail entry names the row; whether it can run, and its phase hint, are the command's.
    return {
      ...base,
      label: rail.label,
      glyph: rail.glyph,
      enabled: entry.enabled(),
      ...(entry.phase === undefined ? {} : { phase: entry.phase }),
      checked: activeEntry(view.rail, project.active)?.id === rail.id,
    };
  }
  const tab = TREE_OF[id];
  const row: ResolvedCommand = {
    ...base,
    label: entry.menuLabel ?? entry.label,
    glyph: '',
    enabled: entry.enabled(),
    ...(entry.phase === undefined ? {} : { phase: entry.phase }),
  };
  if (tab !== undefined) {
    const current = project.tree === tab;
    return { ...row, glyph: current ? '▸' : '', checked: current };
  }
  return row;
}

/** `items` resolved; rail slots without an entry are left out. */
function resolveItems(items: readonly MenuEntry[], os: Os, project: MenuProject): ResolvedEntry[] {
  return items.flatMap((item): ResolvedEntry[] => {
    switch (item.kind) {
      case 'command': {
        const row = resolveCommand(item.id, os, project);
        return row === null ? [] : [row];
      }
      case 'submenu': {
        const rows = resolveItems(item.items, os, project);
        return [{ kind: 'submenu', label: item.label, enabled: rows.length > 0, items: rows }];
      }
      default:
        return [item];
    }
  });
}

/**
 * The menus for `os` and the open `project`: each command's label, keys (as text and as a Tauri
 * accelerator), enabled state and phase from the command table and the keymap, and the Layout
 * submenu from the project's rail. Read inside a `$derived` it follows the app's state.
 */
export function resolve(
  table: ReadonlyArray<Menu>,
  os: Os,
  project: MenuProject,
): ResolvedMenu[] {
  return table.map((menu) => ({
    id: menu.id,
    label: menu.label,
    accessKey: menu.accessKey,
    items: resolveItems(menu.items, os, project),
  }));
}

/**
 * The commands the native menu shows without a key: Cmd+W stays with the webview and closes the
 * tab, where a native item on it would close the window (P11's ruling, spec §5.4).
 */
const NO_NATIVE_KEYS: ReadonlySet<CommandId> = new Set<CommandId>(['tab.close']);

/** `entries` as the native menu's items; a group heading has no native row and is left out. */
function toItemViews(entries: readonly ResolvedEntry[]): MenuItemView[] {
  return entries.flatMap((entry): MenuItemView[] => {
    switch (entry.kind) {
      case 'command':
        return [
          {
            kind: 'command',
            id: entry.id,
            label: entry.label,
            accelerator: NO_NATIVE_KEYS.has(entry.id) ? null : entry.accelerator,
            // Only a command whose phase is not built is disabled natively; the state that changes
            // while the app runs is not mirrored, the command checks it when it runs (spec §5.4).
            enabled: entry.phase === undefined || entry.enabled,
          },
        ];
      case 'separator':
        return [{ kind: 'separator' }];
      case 'submenu':
        return [{ kind: 'submenu', label: entry.label, items: toItemViews(entry.items) }];
      case 'group':
        return [];
    }
  });
}

/** The resolved menus as the model `menu_set` takes, for the native macOS menu. */
export function toMenuModel(resolved: readonly ResolvedMenu[]): MenuModel {
  return {
    menus: resolved.map((menu) => ({
      id: menu.id,
      label: menu.label,
      items: toItemViews(menu.items),
    })),
  };
}

/** The accelerators of the commands among `items`, submenus included. */
function acceleratorsOf(items: readonly MenuItemView[]): string[] {
  return items.flatMap((item) => {
    if (item.kind === 'command') {
      return item.accelerator === null ? [] : [item.accelerator];
    }
    return item.kind === 'submenu' ? acceleratorsOf(item.items) : [];
  });
}

/**
 * Whether the native menu owns the key `press` on `os`: it is an accelerator the model shows.
 * The shell's key listener skips such a key, so a command never runs twice.
 */
export function nativeOwns(model: MenuModel, press: KeyPress, os: Os): boolean {
  return model.menus
    .flatMap((menu) => acceleratorsOf(menu.items))
    .some((accelerator) => pressesAccelerator(press, accelerator, os));
}
