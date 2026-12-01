// The menu bar's keyboard model (P51 §5.4, WAI-ARIA menubar): a pure state machine, so the keys are
// tested without a DOM; the page tests (e2e/chrome.spec.ts) drive the real component.

import { expect, test } from 'vitest';

import type { ProjectView, RailEntry } from '../src/lib/ipc/bindings';
import type { CommandId, KeyPress } from '../src/lib/keymap';
import { createAltTracker, decide } from '../src/lib/menubar-keys';
import {
  clickMenu,
  clickRow,
  focusBar,
  hoverMenu,
  hoverRow,
  IDLE,
  openMenu,
  press,
  type BarState,
} from '../src/lib/menubar-model';
import { menus, resolve, type MenuProject } from '../src/lib/menus';
import { project as app } from '../src/lib/state/project.svelte';

const RAIL: RailEntry[] = [
  { id: 'codex', label: 'Codex', glyph: '◈', order: 1, phase: null },
  { id: 'graph', label: 'Graph', glyph: '⋈', order: 2, phase: 'P15' },
];
const project: MenuProject = {
  view: { name: 'synthetic', rail: RAIL } as unknown as ProjectView,
  active: 'codex',
  tree: 'where',
};
// Open Project is enabled once no project is being opened.
app.opening = false;
app.view = project.view;
const resolved = resolve(menus, 'windows', project);
const ACCESS = menus.map((menu) => menu.accessKey);

const FILE = 0;
const VIEW = 2;

/** Presses `keys` one after the other from `state`; the last outcome. */
function run(state: BarState, ...keys: string[]) {
  let outcome = { state, handled: false } as ReturnType<typeof press>;
  for (const key of keys) {
    outcome = press(resolved, outcome.state, key);
  }
  return outcome;
}

/** A key press with no modifier but those named. */
function keyPress(key: string, mods: Partial<KeyPress> = {}): KeyPress {
  return { key, code: `Key${key.toUpperCase()}`, ctrlKey: false, metaKey: false, shiftKey: false, altKey: false, ...mods };
}

// AC: CE-84.2
test('Alt pressed and released alone focuses File, without opening it', () => {
  const alt = createAltTracker();
  alt.down({ key: 'Alt' });
  expect(alt.up({ key: 'Alt' })).toBe(true);
  const state = focusBar();
  expect(state).toMatchObject({ active: true, keys: true, top: FILE, open: false, row: null });
});

// AC: CE-84.2
test('F10 focuses the menu bar', () => {
  expect(decide(keyPress('F10'), 'windows', ACCESS)).toEqual({ kind: 'focus' });
  expect(decide(keyPress('F10', { shiftKey: true }), 'windows', ACCESS)).toBeNull();
});

// AC: CE-84.2
test('the window losing the focus (Alt+Tab) cancels an Alt in progress', () => {
  const alt = createAltTracker();
  alt.down({ key: 'Alt' });
  alt.cancel();
  expect(alt.up({ key: 'Alt' })).toBe(false);
});

// AC: CE-84.2
test('on macos F10 and Alt+letter reach no bar, but a keymap command still runs', () => {
  expect(decide(keyPress('F10'), 'macos', ACCESS)).toBeNull();
  expect(decide(keyPress('f', { altKey: true }), 'macos', ACCESS)).toBeNull();
  expect(decide(keyPress('f', { altKey: true }), 'macos', ACCESS, () => 'tab.close')).toEqual({
    kind: 'command',
    id: 'tab.close',
  });
  expect(decide(keyPress('F10'), 'linux', ACCESS)).toEqual({ kind: 'focus' });
});

// AC: CE-84.2
test('Alt used with another key is not Alt alone', () => {
  const alt = createAltTracker();
  alt.down({ key: 'Alt' });
  alt.down({ key: 'x' });
  expect(alt.up({ key: 'Alt' })).toBe(false);
  // A held Alt repeats keydown; it is still one press.
  alt.down({ key: 'Alt' });
  alt.down({ key: 'Alt', repeat: true });
  expect(alt.up({ key: 'Alt' })).toBe(true);
  // A key up with no key down before it is nothing.
  expect(alt.up({ key: 'Alt' })).toBe(false);
});

// AC: CE-84.2
test('Left and Right move between menus and wrap', () => {
  const bar = focusBar();
  expect(run(bar, 'ArrowRight').state.top).toBe(1);
  expect(run(bar, 'ArrowRight', 'ArrowRight', 'ArrowRight', 'ArrowRight').state.top).toBe(4);
  expect(run(bar, 'ArrowRight', 'ArrowRight', 'ArrowRight', 'ArrowRight', 'ArrowRight').state.top).toBe(0);
  expect(run(bar, 'ArrowLeft').state.top).toBe(menus.length - 1);
});

// AC: CE-84.2
test('Down, Enter and Space open the focused menu on its first row', () => {
  for (const key of ['ArrowDown', 'Enter', ' ']) {
    const { state } = run(focusBar(), key);
    expect(state, key).toMatchObject({ open: true, top: FILE, row: 0, sub: null });
  }
});

// AC: CE-84.2
test('Up and Down move inside a menu, over separators, and wrap', () => {
  const open = run(focusBar(), 'ArrowDown').state;
  expect(open.row).toBe(0);
  // File: Open project…, New project…, Reload project, Close project, Save, ─, Close tab,
  // Settings…, ─, Quit
  expect(run(open, 'ArrowDown').state.row).toBe(1);
  expect(run(open, 'ArrowDown', 'ArrowDown', 'ArrowDown', 'ArrowDown').state.row).toBe(4);
  expect(run(open, 'ArrowDown', 'ArrowDown', 'ArrowDown', 'ArrowDown', 'ArrowDown').state.row).toBe(6);
  expect(run(open, 'ArrowUp').state.row).toBe(9);
  const toQuit = Array<string>(7).fill('ArrowDown');
  expect(run(open, ...toQuit).state.row).toBe(9);
  expect(run(open, ...toQuit, 'ArrowDown').state.row).toBe(0);
});

// AC: CE-84.2
test('Left and Right inside an open menu switch to the neighbour menu, still open', () => {
  const open = run(focusBar(), 'ArrowDown').state;
  expect(run(open, 'ArrowRight').state).toMatchObject({ top: 1, open: true, row: 0 });
  expect(run(open, 'ArrowLeft').state).toMatchObject({ top: menus.length - 1, open: true });
});

// AC: CE-84.2
test('Right opens a submenu and Left closes it', () => {
  const view = openMenu(resolved, focusBar(), VIEW);
  // View: Command palette, ─, Layout ▸, ─, Codex tree, Where, Who, Lore, Things
  const layout = run(view, 'ArrowDown').state;
  expect(layout.row).toBe(2);
  const sub = run(layout, 'ArrowRight').state;
  expect(sub).toMatchObject({ top: VIEW, open: true, row: 2, sub: 0 });
  expect(run(sub, 'ArrowDown').state.sub).toBe(1);
  expect(run(sub, 'ArrowRight').state.sub).toBe(0);
  const closed = run(sub, 'ArrowLeft').state;
  expect(closed).toMatchObject({ top: VIEW, open: true, row: 2, sub: null });
  // Enter and Space open a submenu too; Esc closes only the submenu.
  expect(run(layout, 'Enter').state.sub).toBe(0);
  expect(run(sub, 'Escape')).toMatchObject({ state: { open: true, row: 2, sub: null }, restore: false });
});

// AC: CE-84.2
test('a letter in an open menu jumps to the row whose label starts with it', () => {
  const open = run(focusBar(), 'ArrowDown').state;
  expect(run(open, 'q').state.row).toBe(9);
  expect(run(open, 'Q').state.row).toBe(9);
  expect(run(open, 'c').state.row).toBe(3);
  expect(run(open, 'r').state.row).toBe(2);
  expect(run(open, 'x').state.row).toBe(0);
});

// AC: CE-84.2
test('a letter on the focused bar opens the menu with that access letter', () => {
  expect(run(focusBar(), 'v').state).toMatchObject({ top: VIEW, open: true, row: 0 });
  expect(run(focusBar(), 'h').state).toMatchObject({ top: 4, open: true });
  expect(run(focusBar(), 'z').state).toMatchObject({ top: FILE, open: false });
});

// AC: CE-84.2
test('Esc closes the menu and gives the focus back; on the bar it leaves it', () => {
  const open = run(focusBar(), 'ArrowDown').state;
  expect(run(open, 'Escape')).toMatchObject({ state: IDLE, restore: true });
  expect(run(focusBar(), 'Escape')).toMatchObject({ state: IDLE, restore: true });
});

// AC: CE-84.2
test('Alt with an access letter opens that menu directly', () => {
  expect(decide(keyPress('f', { altKey: true }), 'windows', ACCESS)).toEqual({ kind: 'open', menu: 0 });
  expect(decide(keyPress('V', { altKey: true }), 'windows', ACCESS)).toEqual({ kind: 'open', menu: 2 });
  expect(decide(keyPress('z', { altKey: true }), 'windows', ACCESS)).toBeNull();
  expect(openMenu(resolved, IDLE, 0)).toMatchObject({ active: true, keys: true, top: FILE, open: true, row: 0 });
});

// AC: CE-84.2
test('Alt with a key the keymap owns runs that command and does not focus the menu bar', () => {
  const owned = (id: CommandId) => (press: KeyPress) => (press.altKey && press.key === 'w' ? id : null);
  const chord = keyPress('w', { altKey: true });
  // The command wins over the access letters, even over Alt+F.
  expect(decide(chord, 'windows', ACCESS, owned('tab.close'))).toEqual({ kind: 'command', id: 'tab.close' });
  expect(decide(keyPress('f', { altKey: true }), 'windows', ACCESS, () => 'record.find')).toEqual({
    kind: 'command',
    id: 'record.find',
  });
  // And the Alt that started the chord is not an Alt pressed alone.
  const alt = createAltTracker();
  alt.down({ key: 'Alt' });
  alt.down(chord);
  expect(alt.up({ key: 'Alt' })).toBe(false);
});

// AC: CE-84.2
test('a disabled item stays focusable and does nothing', () => {
  const open = run(focusBar(), 'ArrowDown', 'ArrowDown', 'ArrowDown', 'ArrowDown', 'ArrowDown').state;
  expect(open.row).toBe(4); // Save: disabled while no record has unsaved changes
  for (const key of ['Enter', ' ']) {
    const outcome = press(resolved, open, key);
    expect(outcome.run, key).toBeUndefined();
    expect(outcome.state, key).toEqual(open);
  }
  // A letter reaches it, too.
  expect(run(run(focusBar(), 'ArrowDown').state, 's').state.row).toBe(4);
});

// AC: CE-84.2
test('Enter on an enabled item runs its command and leaves the bar', () => {
  const open = run(focusBar(), 'ArrowDown').state;
  expect(press(resolved, open, 'Enter')).toMatchObject({ run: 'project.open', state: IDLE, restore: true });
  const sub = run(openMenu(resolved, focusBar(), VIEW), 'ArrowDown', 'ArrowRight').state;
  expect(press(resolved, sub, 'Enter')).toMatchObject({ run: 'rail.1', state: IDLE });
});

// AC: CE-84.2
test('a click opens a menu and a second click closes it; hovering another label switches', () => {
  const opened = clickMenu(resolved, IDLE, 1);
  expect(opened).toMatchObject({ active: true, keys: false, top: 1, open: true });
  expect(clickMenu(resolved, opened, 1)).toMatchObject({ top: 1, open: false, active: true });
  expect(hoverMenu(resolved, opened, 3)).toMatchObject({ top: 3, open: true });
  // Hovering with no menu open does not open one.
  expect(hoverMenu(resolved, IDLE, 3)).toEqual(IDLE);
});

// AC: CE-84.2
test('a click on a row runs an enabled command and does nothing on a disabled one', () => {
  const open = openMenu(resolved, focusBar(), FILE);
  expect(clickRow(resolved, open, 0)).toMatchObject({ run: 'project.open', state: IDLE, restore: true });
  const save = clickRow(resolved, open, 4);
  expect(save.run).toBeUndefined();
  expect(save.state.open).toBe(true);
  // A click on a submenu row opens the submenu; a click in it runs its row.
  const view = openMenu(resolved, focusBar(), VIEW);
  const layout = clickRow(resolved, view, 2);
  expect(layout.state).toMatchObject({ row: 2, sub: 0 });
  expect(clickRow(resolved, layout.state, 2, 0)).toMatchObject({ run: 'rail.1', state: IDLE });
  // A preset that is not built opens too: its phase is a hint.
  expect(clickRow(resolved, layout.state, 2, 1)).toMatchObject({ run: 'rail.2', state: IDLE });
});

// AC: CE-84.2
test('the pointer over a submenu row opens it, and over another row closes it', () => {
  const view = openMenu(resolved, focusBar(), VIEW);
  const over = hoverRow(resolved, view, 2);
  expect(over).toMatchObject({ row: 2, sub: 0 });
  expect(hoverRow(resolved, over, 2, 1)).toMatchObject({ row: 2, sub: 1 });
  expect(hoverRow(resolved, over, 2).sub).toBe(0);
  expect(hoverRow(resolved, over, 5)).toMatchObject({ row: 5, sub: null });
  // A separator is no row.
  expect(hoverRow(resolved, over, 1)).toEqual(over);
});
