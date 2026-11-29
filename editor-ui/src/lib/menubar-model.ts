// The menu bar's keyboard model (P51 §5.4, WAI-ARIA menubar pattern), as pure functions: a state, a
// key and the resolved menus give the next state. `MenuBar.svelte` only draws the state and feeds
// it the keys, so the model is tested without a DOM.
//
// The state is: whether the bar owns the focus (`active`), whether the keyboard drives it (`keys`,
// which underlines the access letters), the focused menu (`top`), whether it is open (`open`), the
// highlighted row of the open menu (`row`) and, when a submenu is open, its highlighted row (`sub`).

import { match, type CommandId, type KeyPress, type Os } from './keymap';
import type { ResolvedEntry, ResolvedMenu } from './menus';

/** The state of the menu bar. */
export interface BarState {
  active: boolean;
  keys: boolean;
  top: number;
  open: boolean;
  row: number | null;
  sub: number | null;
}

/** The bar when it has nothing: not focused, nothing open. */
export const IDLE: BarState = { active: false, keys: false, top: 0, open: false, row: null, sub: null };

/** What a key press did. */
export interface Outcome {
  state: BarState;
  /** Whether the press was the bar's: the page then stops it from doing anything else. */
  handled: boolean;
  /** The command to run, when an enabled row was chosen. */
  run?: CommandId;
  /** Whether the focus goes back to where it was before the bar took it. */
  restore?: boolean;
}

/** Whether a row can be highlighted: commands and submenus can, separators and headings not. */
function selectable(entry: ResolvedEntry | undefined): boolean {
  return entry !== undefined && entry.kind !== 'separator' && entry.kind !== 'group';
}

/** The indices of the rows of `items` that can be highlighted. */
function rowsOf(items: readonly ResolvedEntry[]): number[] {
  return items.flatMap((entry, index) => (selectable(entry) ? [index] : []));
}

/** The text a row starts with, lower case, for jumping to it by letter. */
function labelOf(entry: ResolvedEntry | undefined): string {
  return entry === undefined || entry.kind === 'separator' ? '' : entry.label.toLowerCase();
}

/** The row after (`step` 1) or before (`step` -1) `from` in `rows`, wrapping; `null` starts at an end. */
function move(rows: readonly number[], from: number | null, step: 1 | -1): number | null {
  if (rows.length === 0) {
    return null;
  }
  const at = from === null ? -1 : rows.indexOf(from);
  if (at === -1) {
    return (step === 1 ? rows[0] : rows[rows.length - 1]) ?? null;
  }
  return rows[(at + step + rows.length) % rows.length] ?? null;
}

/** The next row after `from` whose label starts with `letter`, wrapping round to `from` itself. */
function jump(items: readonly ResolvedEntry[], from: number | null, letter: string): number | null {
  const rows = rowsOf(items);
  const start = from === null ? -1 : rows.indexOf(from);
  for (let offset = 1; offset <= rows.length; offset++) {
    const index = rows[(start + offset + rows.length) % rows.length];
    if (index !== undefined && labelOf(items[index]).startsWith(letter.toLowerCase())) {
      return index;
    }
  }
  return null;
}

/** The submenu's rows when the highlighted row of the open menu is a submenu. */
function submenuItems(menus: readonly ResolvedMenu[], state: BarState): readonly ResolvedEntry[] | null {
  const entry = state.row === null ? undefined : menus[state.top]?.items[state.row];
  return entry?.kind === 'submenu' ? entry.items : null;
}

/** The bar focused by the keyboard (Alt or F10): the first menu, closed. */
export function focusBar(): BarState {
  return { ...IDLE, active: true, keys: true };
}

/**
 * Menu `index` open. From the keyboard (`keys`) its first row is highlighted; from the pointer no
 * row is.
 */
export function openMenu(
  menus: readonly ResolvedMenu[],
  state: BarState,
  index: number,
  keys = true,
): BarState {
  const first = rowsOf(menus[index]?.items ?? [])[0] ?? null;
  return {
    active: true,
    keys: keys || state.keys,
    top: index,
    open: true,
    row: keys ? first : null,
    sub: null,
  };
}

/** A click on the label of menu `index`: opens it, or closes it when it is the open one. */
export function clickMenu(menus: readonly ResolvedMenu[], state: BarState, index: number): BarState {
  if (state.open && state.top === index) {
    return { ...state, active: true, open: false, row: null, sub: null };
  }
  return { ...openMenu(menus, state, index, false), keys: false };
}

/** The pointer over the label of menu `index`: switches to it while a menu is open. */
export function hoverMenu(menus: readonly ResolvedMenu[], state: BarState, index: number): BarState {
  if (!state.open || state.top === index) {
    return state;
  }
  return openMenu(menus, state, index, false);
}

/** The bar after a command was chosen or Esc left it: nothing open, focus back. */
function leave(run?: CommandId): Outcome {
  return { state: IDLE, handled: true, restore: true, ...(run === undefined ? {} : { run }) };
}

/** Whether `key` is one printable character (a letter, for jumping). */
function isLetter(key: string): boolean {
  return key.length === 1 && key !== ' ';
}

/** A press on the bar while no menu is open. */
function pressBar(menus: readonly ResolvedMenu[], state: BarState, key: string): Outcome {
  const count = menus.length;
  switch (key) {
    case 'ArrowRight':
      return { state: { ...state, top: (state.top + 1) % count }, handled: true };
    case 'ArrowLeft':
      return { state: { ...state, top: (state.top - 1 + count) % count }, handled: true };
    case 'Home':
      return { state: { ...state, top: 0 }, handled: true };
    case 'End':
      return { state: { ...state, top: count - 1 }, handled: true };
    case 'ArrowDown':
    case 'Enter':
    case ' ':
      return { state: openMenu(menus, state, state.top), handled: true };
    case 'Escape':
      return leave();
    case 'Tab':
      return { state: IDLE, handled: false };
    default: {
      const index = isLetter(key)
        ? menus.findIndex((menu) => menu.accessKey.toLowerCase() === key.toLowerCase())
        : -1;
      return index === -1
        ? { state, handled: false }
        : { state: openMenu(menus, state, index), handled: true };
    }
  }
}

/** Runs the row `index` of `items`: a command that is enabled, else nothing. */
function choose(items: readonly ResolvedEntry[], index: number | null, state: BarState): Outcome {
  const entry = index === null ? undefined : items[index];
  if (entry?.kind === 'command' && entry.enabled) {
    return leave(entry.id);
  }
  return { state, handled: true };
}

/** A click on row `row` of the open menu, or on row `sub` of its open submenu. */
export function clickRow(
  menus: readonly ResolvedMenu[],
  state: BarState,
  row: number,
  sub?: number,
): Outcome {
  const items = menus[state.top]?.items ?? [];
  const entry = items[row];
  if (sub !== undefined && entry?.kind === 'submenu') {
    return choose(entry.items, sub, { ...state, row, sub });
  }
  if (entry?.kind === 'submenu') {
    return { state: { ...state, row, sub: rowsOf(entry.items)[0] ?? null }, handled: true };
  }
  return choose(items, row, { ...state, row, sub: null });
}

/**
 * The pointer over row `row` of the open menu (a submenu row opens its submenu, any other closes
 * it), or over row `sub` of its open submenu.
 */
export function hoverRow(
  menus: readonly ResolvedMenu[],
  state: BarState,
  row: number,
  sub?: number,
): BarState {
  const entry = menus[state.top]?.items[row];
  if (!selectable(entry)) {
    return state;
  }
  if (sub !== undefined) {
    return { ...state, row, sub };
  }
  if (entry?.kind !== 'submenu') {
    return { ...state, row, sub: null };
  }
  const kept = state.row === row && state.sub !== null;
  return { ...state, row, sub: kept ? state.sub : (rowsOf(entry.items)[0] ?? null) };
}

/** A press in an open submenu. */
function pressSub(items: readonly ResolvedEntry[], state: BarState, key: string): Outcome {
  switch (key) {
    case 'ArrowDown':
    case 'ArrowUp':
      return {
        state: { ...state, sub: move(rowsOf(items), state.sub, key === 'ArrowDown' ? 1 : -1) },
        handled: true,
      };
    case 'ArrowLeft':
    case 'Escape':
      return { state: { ...state, sub: null }, handled: true, restore: false };
    case 'ArrowRight':
      return { state, handled: true };
    case 'Enter':
    case ' ':
      return choose(items, state.sub, state);
    case 'Home':
    case 'End': {
      const rows = rowsOf(items);
      return { state: { ...state, sub: (key === 'Home' ? rows[0] : rows[rows.length - 1]) ?? null }, handled: true };
    }
    case 'Tab':
      return { state: IDLE, handled: false };
    default: {
      const found = isLetter(key) ? jump(items, state.sub, key) : null;
      return found === null ? { state, handled: false } : { state: { ...state, sub: found }, handled: true };
    }
  }
}

/** A press in an open menu. */
function pressMenu(menus: readonly ResolvedMenu[], state: BarState, key: string): Outcome {
  const items = menus[state.top]?.items ?? [];
  const count = menus.length;
  const sub = submenuItems(menus, state);
  const openSub = (): Outcome => ({
    state: { ...state, sub: rowsOf(sub ?? [])[0] ?? null },
    handled: true,
  });
  switch (key) {
    case 'ArrowDown':
    case 'ArrowUp':
      return { state: { ...state, row: move(rowsOf(items), state.row, key === 'ArrowDown' ? 1 : -1) }, handled: true };
    case 'Home':
    case 'End': {
      const rows = rowsOf(items);
      return { state: { ...state, row: (key === 'Home' ? rows[0] : rows[rows.length - 1]) ?? null }, handled: true };
    }
    case 'ArrowRight':
      return sub !== null
        ? openSub()
        : { state: openMenu(menus, state, (state.top + 1) % count), handled: true };
    case 'ArrowLeft':
      return { state: openMenu(menus, state, (state.top - 1 + count) % count), handled: true };
    case 'Enter':
    case ' ':
      return sub !== null ? openSub() : choose(items, state.row, state);
    case 'Escape':
      return leave();
    case 'Tab':
      return { state: IDLE, handled: false };
    default: {
      const found = isLetter(key) ? jump(items, state.row, key) : null;
      return found === null ? { state, handled: false } : { state: { ...state, row: found }, handled: true };
    }
  }
}

/**
 * A press of `key` (a `KeyboardEvent.key` with no Ctrl, Alt or Meta held) while the bar owns the
 * focus. A bar that is not `active` handles nothing.
 */
export function press(menus: readonly ResolvedMenu[], state: BarState, key: string): Outcome {
  if (!state.active || menus.length === 0) {
    return { state, handled: false };
  }
  if (!state.open) {
    return pressBar(menus, state, key);
  }
  const sub = submenuItems(menus, state);
  return state.sub !== null && sub !== null ? pressSub(sub, state, key) : pressMenu(menus, state, key);
}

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
  const plain = !event.ctrlKey && !event.metaKey && !event.shiftKey;
  if (event.key === 'F10' && plain && !event.altKey) {
    return { kind: 'focus' };
  }
  if (event.altKey && plain && isLetter(event.key)) {
    const menu = accessKeys.findIndex((key) => key.toLowerCase() === event.key.toLowerCase());
    return menu === -1 ? null : { kind: 'open', menu };
  }
  return null;
}
