// The native macOS menu (P51 §5.4): the resolved menus (`menus.ts`) as the model `menu_set` takes,
// and the keys the native menu owns, which the shell's key listener leaves alone.

import type { MenuItemView, MenuModel } from './ipc/bindings';
import { pressesAccelerator, type CommandId, type KeyPress, type Os } from './keymap';
import type { ResolvedEntry, ResolvedMenu } from './menus';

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
