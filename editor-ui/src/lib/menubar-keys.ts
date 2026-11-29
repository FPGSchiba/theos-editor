// The keys that reach the menu bar from outside it (P51 §5.4): Alt pressed and released alone, F10
// and Alt with an access letter, decided apart from the bar's own keys (menubar-model.ts). A
// command of the keymap always wins, so an Alt chord the keymap owns never focuses the bar.

import { match, type CommandId, type KeyPress, type Os } from './keymap';

/**
 * Tracks Alt pressed and released alone. Any other key pressed in between (Alt+F, Alt+a command's
 * key) makes it a chord, and a chord is not "Alt alone", so it never focuses the bar.
 */
export interface AltTracker {
  /** Call on every key down. */
  down: (event: Pick<KeyboardEvent, 'key'> & { repeat?: boolean }) => void;
  /** Call on every key up; `true` when it ends an Alt that was pressed alone. */
  up: (event: Pick<KeyboardEvent, 'key'>) => boolean;
  /** Forget the Alt in progress (a pointer press made it Alt+click). */
  cancel: () => void;
}

/** A new tracker. */
export function createAltTracker(): AltTracker {
  let armed = false;
  return {
    down: (event) => {
      if (event.key !== 'Alt') {
        armed = false;
      } else if (event.repeat !== true) {
        armed = true;
      }
    },
    up: (event) => {
      if (event.key !== 'Alt') {
        return false;
      }
      const alone = armed;
      armed = false;
      return alone;
    },
    cancel: () => {
      armed = false;
    },
  };
}

/** What the shell does with a key press. */
export type BarAction =
  | { kind: 'command'; id: CommandId }
  | { kind: 'focus' }
  | { kind: 'open'; menu: number };

/**
 * What a key press asks of the shell, on Windows and Linux: a command of the keymap first (it
 * owns its keys, an Alt chord too), then F10 (focus the bar), then Alt with an access letter (open
 * that menu); `null` for anything else, which goes to the page.
 */
export function decide(
  event: KeyPress,
  os: Os,
  accessKeys: readonly string[],
  matchKey: (press: KeyPress, os: Os) => CommandId | null = match,
): BarAction | null {
  const id = matchKey(event, os);
  if (id !== null) {
    return { kind: 'command', id };
  }
  // macOS has the system menu bar; there is no in-window bar for Alt or F10 to reach.
  if (os === 'macos') {
    return null;
  }
  const plain = !event.ctrlKey && !event.metaKey && !event.shiftKey;
  if (event.key === 'F10' && plain && !event.altKey) {
    return { kind: 'focus' };
  }
  if (event.altKey && plain && event.key.length === 1) {
    const menu = accessKeys.findIndex((key) => key.toLowerCase() === event.key.toLowerCase());
    return menu === -1 ? null : { kind: 'open', menu };
  }
  return null;
}
