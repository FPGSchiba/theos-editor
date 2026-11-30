// The app's keymap inside CodeMirror (spec §5.2): every row of the one keymap (keymap.ts) on the
// OS becomes a CodeMirror binding with the OS's Mod written out (Ctrl, or Meta on macOS), because
// CodeMirror's own `Mod` follows the browser, while the app's OS comes from `app_info`. The
// bindings sit at the highest precedence, so where a CodeMirror default and the app share keys,
// the app wins. A press the caller handles goes no further: the shell's window listener would run
// the command a second time. A held key (`repeat`) runs nothing, as in the shell's listener.

import { Prec, type Extension } from '@codemirror/state';
import { EditorView, keymap, type KeyBinding } from '@codemirror/view';

import { keymapFor, type CommandId, type Os } from '../../../lib/keymap';

/** The CodeMirror name of a modifier of the keymap on `os`. */
function modifier(part: string, os: Os): string {
  if (part === 'Mod') {
    return os === 'macos' ? 'Meta' : 'Ctrl';
  }
  return part;
}

/** `keys` (`Mod+Shift+P`) in CodeMirror's notation for `os` (`Ctrl-Shift-p`). */
export function codemirrorKey(keys: string, os: Os): string {
  const parts = keys.split('+');
  const key = parts.pop() ?? '';
  const name = key.length === 1 ? key.toLowerCase() : key;
  return [...parts.map((part) => modifier(part, os)), name].join('-');
}

/**
 * The app's keys for `os` in the editor. A press runs `run(id)`; when it answers `true` the key is
 * handled (its default is prevented and it stops here), when `false` it goes on to CodeMirror's
 * defaults and the page (a key the native macOS menu owns).
 */
export function appKeys(os: Os, run: (id: CommandId) => boolean): Extension {
  let held = false;
  const bindings: KeyBinding[] = keymapFor(os).flatMap(({ command, keys }) =>
    keys.map(
      (combo): KeyBinding => ({
        key: codemirrorKey(combo, os),
        run: () => held || run(command),
        stopPropagation: true,
      }),
    ),
  );
  return [
    EditorView.domEventObservers({
      keydown: (event) => {
        held = event.repeat;
      },
    }),
    Prec.highest(keymap.of(bindings)),
  ];
}
