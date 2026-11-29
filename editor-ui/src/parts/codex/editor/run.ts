// What an app key pressed in the editor does (spec §5.2, §5.7): runs the command, unless the native
// macOS menu shows that key; then the key is left alone and not prevented, so it reaches the menu
// (P51's lesson). Only the editor's component imports this: the command table imports the
// sessions, so they cannot import the command table back.

import { runCommand } from '../../../lib/commands';
import type { MenuItemView } from '../../../lib/ipc/bindings';
import type { CommandId } from '../../../lib/keymap';
import { currentNativeModel } from '../../../lib/state/native-menu.svelte';

/** Whether the native macOS menu shows a key for the command `id` among `items`. */
function nativeKey(items: readonly MenuItemView[], id: CommandId): boolean {
  return items.some((item) =>
    item.kind === 'command'
      ? item.id === id && item.accelerator !== null
      : item.kind === 'submenu' && nativeKey(item.items, id),
  );
}

/**
 * Runs the command of an app key pressed in the editor. A key the native macOS menu owns is left
 * alone and not prevented, so it reaches the menu (P51's lesson).
 */
export function runFromEditor(id: CommandId): boolean {
  const model = currentNativeModel();
  if (model !== null && model.menus.some((menu) => nativeKey(menu.items, id))) {
    return false;
  }
  runCommand(id);
  return true;
}
