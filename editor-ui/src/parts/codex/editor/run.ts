// What an app key pressed in the editor does (spec §5.2, §5.7): runs the command, unless the native
// macOS menu shows that key; then the key is left alone and not prevented, so it reaches the menu
// (P51's lesson). The clipboard keys are left alone too: the webview's own cut, copy and paste act
// on the editor. The native Edit menu's Undo and Redo, and the webview's own, reach the editor as
// `historyUndo` and `historyRedo` input events, which run the handover like Mod+Z. Only the
// editor's component imports this: the command table imports the sessions, so they cannot import
// it back.

import { Prec, type Extension } from '@codemirror/state';
import { EditorView } from '@codemirror/view';

import { commands, runCommand } from '../../../lib/commands';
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
  if (commands[id].editorKeys === 'native') {
    return false;
  }
  const model = currentNativeModel();
  if (model !== null && model.menus.some((menu) => nativeKey(menu.items, id))) {
    return false;
  }
  runCommand(id);
  return true;
}

/** The command of each history input event. */
const HISTORY_INPUT: Readonly<Record<string, CommandId>> = {
  historyUndo: 'edit.undo',
  historyRedo: 'edit.redo',
};

/**
 * Undo and redo that arrive as input events (the native macOS Edit menu's `undo:` and `redo:`, a
 * context menu's Undo) run the handover, ahead of the history's own handler, which knows only the
 * editor's history.
 */
export const historyInput: Extension = Prec.highest(
  EditorView.domEventHandlers({
    beforeinput: (event) => {
      const id = HISTORY_INPUT[event.inputType];
      if (id === undefined) {
        return false;
      }
      event.preventDefault();
      runCommand(id);
      return true;
    },
  }),
);
