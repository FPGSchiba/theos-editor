// The app's keymap inside CodeMirror (spec §5.2): every row of keymap.ts that reaches the editor
// runs the app's command, with the OS's Mod, and wins over CodeMirror's defaults.

import { EditorState } from '@codemirror/state';
import { runScopeHandlers, type EditorView } from '@codemirror/view';
import { expect, test } from 'vitest';

import { keymapFor, type CommandId, type Os } from '../../../lib/keymap';
import { appKeys } from './appkeys';

const OSES: readonly Os[] = ['windows', 'macos', 'linux'];

/** The text a US layout types for a shifted digit, as a browser reports it in `key`. */
const SHIFTED: Readonly<Record<string, string>> = { '1': '!', '2': '@', '3': '#', '4': '$', '5': '%', '6': '^', '7': '&', '8': '*', '9': '(' };
/** The `keyCode` of the named keys and punctuation the keymap uses. */
const CODES: Readonly<Record<string, number>> = { Tab: 9, Enter: 13, ',': 188, '.': 190, '/': 191 };

/** A key-down as a browser reports `keys` (`Mod+Shift+P`) on `os`. */
function keydown(keys: string, os: Os): KeyboardEvent {
  const parts = keys.split('+');
  const name = parts.pop() ?? '';
  const held = new Set(parts.map((p) => (p === 'Mod' ? (os === 'macos' ? 'Meta' : 'Ctrl') : p)));
  const shift = held.has('Shift');
  let key = name;
  let keyCode = CODES[name];
  if (/^[A-Za-z]$/.test(name)) {
    key = shift ? name.toUpperCase() : name.toLowerCase();
    keyCode = name.toUpperCase().charCodeAt(0);
  } else if (/^\d$/.test(name)) {
    key = shift ? (SHIFTED[name] ?? name) : name;
    keyCode = 48 + Number(name);
  }
  if (keyCode === undefined) {
    throw new Error(`the test does not know how a browser reports the key \`${name}\`; add it`);
  }
  return {
    key,
    keyCode,
    ctrlKey: held.has('Ctrl'),
    metaKey: held.has('Meta'),
    shiftKey: shift,
    altKey: held.has('Alt'),
    repeat: false,
    stopPropagation: () => undefined,
    preventDefault: () => undefined,
  } as unknown as KeyboardEvent;
}

/** Presses `keys` in an editor with the app's keys for `os`; the commands run, and whether it was handled. */
function press(keys: string, os: Os, answer = true): { ran: CommandId[]; handled: boolean } {
  const ran: CommandId[] = [];
  const state = EditorState.create({
    extensions: appKeys(os, (id) => {
      ran.push(id);
      return answer;
    }),
  });
  const handled = runScopeHandlers({ state } as EditorView, keydown(keys, os), 'editor');
  return { ran, handled };
}

test('Mod+S on windows runs file.save and returns true', () => {
  expect(press('Mod+S', 'windows')).toEqual({ ran: ['file.save'], handled: true });
});

test('Ctrl+S on macos does not run file.save', () => {
  expect(press('Ctrl+S', 'macos')).toEqual({ ran: [], handled: false });
  expect(press('Mod+S', 'macos')).toEqual({ ran: ['file.save'], handled: true });
});

test('a command the caller leaves alone falls through', () => {
  expect(press('Mod+S', 'windows', false)).toEqual({ ran: ['file.save'], handled: false });
});

test('every keymap row that reaches the editor resolves to its command', () => {
  for (const os of OSES) {
    for (const { command, keys } of keymapFor(os)) {
      for (const combo of keys) {
        expect(press(combo, os).ran, `${combo} on ${os}`).toEqual([command]);
      }
    }
  }
});

test('Mod+Y redoes in the editor on windows and linux, not on macos', () => {
  expect(press('Mod+Y', 'windows').ran).toEqual(['edit.redo']);
  expect(press('Mod+Y', 'linux').ran).toEqual(['edit.redo']);
  expect(press('Mod+Y', 'macos')).toEqual({ ran: [], handled: false });
  expect(press('Mod+Shift+Z', 'macos').ran).toEqual(['edit.redo']);
});
