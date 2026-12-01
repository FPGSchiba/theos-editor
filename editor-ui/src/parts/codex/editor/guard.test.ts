// The front-matter guard (spec §5.2): a change inside the front matter is dropped, a change that
// crosses into it starts at the body, and an annotated change (a panel patch, a reload) passes.

import {
  Annotation,
  EditorSelection,
  EditorState,
  type ChangeSpec,
  type TransactionSpec,
} from '@codemirror/state';
import { history, redo, undo } from '@codemirror/commands';
import { expect, test } from 'vitest';

import { frontField, frontOf } from './front';
import { frontGuard, passGuard } from './guard';

// Synthetic text, not canon: the front matter is `---` to `---` (0..30), the body starts at 31.
const FRONT = '---\nid: x\ntitle: Synthetic\n---';
const TEXT = `${FRONT}\nBody text.\n`;
const BODY = FRONT.length + 1;

/** A state of `TEXT` whose front matter is 0..30. */
function state(): EditorState {
  return EditorState.create({ doc: TEXT, extensions: frontGuard(() => ({ from: 0, to: FRONT.length })) });
}

/** The text after `changes`, made as the author would. */
function after(changes: ChangeSpec, pass = false): string {
  const start = state();
  return start.update({ changes, annotations: pass ? passGuard.of(true) : [] }).state.doc.toString();
}

test('the fixture front matter is 0..30', () => {
  expect(FRONT.length).toBe(30);
});

// AC: CE-34.1
test('drops_a_change_inside_the_front', () => {
  expect(after({ from: 5, to: 7, insert: 'zz' })).toBe(TEXT);
  expect(after({ from: 12, insert: 'typed' })).toBe(TEXT);
  // Backspace at the body start would take the closing fence's line break.
  expect(after({ from: BODY - 1, to: BODY })).toBe(TEXT);
});

// AC: CE-34.1
test('moves_a_crossing_change_to_the_body_start', () => {
  expect(after({ from: 0, to: TEXT.length, insert: 'x' })).toBe(`${FRONT}\nx`);
  expect(after({ from: 20, to: BODY + 4, insert: 'y' })).toBe(`${FRONT}\ny text.\n`);
});

// AC: CE-34.1
test('lets_an_insert_at_0_through_to_the_body_start', () => {
  expect(after({ from: 0, insert: 'Q' })).toBe(`${FRONT}\nQBody text.\n`);
});

// AC: CE-34.1
test('passes_annotated_transactions', () => {
  expect(after({ from: 5, to: 7, insert: 'zz' }, true)).toBe(`---\nizz x\ntitle: Synthetic\n---\nBody text.\n`);
});

// AC: CE-34.1
test('keeps_the_body_free_and_lets_a_text_without_front_through', () => {
  expect(after({ from: BODY, insert: 'Q' })).toBe(`${FRONT}\nQBody text.\n`);
  const bare = EditorState.create({ doc: 'no front', extensions: frontGuard(() => null) });
  expect(bare.update({ changes: { from: 0, insert: 'x' } }).state.doc.toString()).toBe('xno front');
});

// AC: CE-34.1
test('gives_a_front_that_ends_the_file_its_own_line', () => {
  const ended = EditorState.create({ doc: FRONT, extensions: frontGuard(() => ({ from: 0, to: FRONT.length })) });
  expect(ended.update({ changes: { from: FRONT.length, insert: 'x' } }).state.doc.toString()).toBe(`${FRONT}\nx`);
});

/** A record that is only front matter, with the real front field, typed into as the editor would. */
function onlyFront(): { state: () => EditorState; type: (spec: TransactionSpec) => void } {
  let current = EditorState.create({
    doc: FRONT,
    extensions: [
      frontField.init(() => ({ range: { from: 0, to: FRONT.length }, fields: null })),
      frontGuard(() => frontOf(current)),
    ],
  });
  return {
    state: () => current,
    type: (spec) => {
      current = current.update(spec).state;
    },
  };
}

// AC: CE-34.1
test('typing_behind_a_front_that_ends_the_file_stays_body', () => {
  const editor = onlyFront();
  const end = (): number => editor.state().doc.length;
  editor.type({ changes: { from: end(), insert: 'x' }, userEvent: 'input.type' });
  editor.type({ changes: { from: end(), insert: 'y' }, userEvent: 'input.type' });
  expect(editor.state().doc.toString()).toBe(`${FRONT}
xy`);
  expect(frontOf(editor.state())).toEqual({ from: 0, to: FRONT.length });
  editor.type({ changes: { from: end() - 1, to: end() }, userEvent: 'delete.backward' });
  expect(editor.state().doc.toString()).toBe(`${FRONT}
x`);
  expect(frontOf(editor.state())).toEqual({ from: 0, to: FRONT.length });
});

// AC: CE-34.1
test('several_cursors_keep_their_places_and_only_those_inside_move', () => {
  const multi = EditorState.create({
    doc: TEXT,
    extensions: [
      EditorState.allowMultipleSelections.of(true),
      frontGuard(() => ({ from: 0, to: FRONT.length })),
    ],
  });
  const start = multi.update({
    selection: EditorSelection.create([EditorSelection.cursor(5), EditorSelection.cursor(BODY + 4)], 1),
  }).state;
  const typed = start.update(start.replaceSelection('Z'), { userEvent: 'input.type' }).state;
  // The typing inside the front matter is dropped and its caret goes to the body's start.
  expect(typed.doc.toString()).toBe(`${FRONT}
BodyZ text.
`);
  expect(typed.selection.ranges.map((r) => [r.anchor, r.head])).toEqual([
    [BODY, BODY],
    [BODY + 5, BODY + 5],
  ]);
  expect(typed.selection.mainIndex).toBe(1);
});

// AC: CE-34.1
test('a_moved_change_keeps_its_annotations', () => {
  const mark = Annotation.define<string>();
  const tr = state().update({
    changes: { from: 0, to: TEXT.length, insert: 'x' },
    annotations: mark.of('kept'),
    userEvent: 'input.paste',
  });
  expect(tr.state.doc.toString()).toBe(`${FRONT}
x`);
  expect(tr.annotation(mark)).toBe('kept');
  expect(tr.isUserEvent('input.paste')).toBe(true);
});

// AC: CE-34.3
test('undo_and_redo_take_back_and_replay_a_panel_patch', () => {
  let current = EditorState.create({
    doc: TEXT,
    extensions: [history(), frontGuard(() => ({ from: 0, to: FRONT.length }))],
  });
  const view = {
    get state(): EditorState {
      return current;
    },
    dispatch: (spec: TransactionSpec): void => {
      current = current.update(spec).state;
    },
  };
  const patched = TEXT.replace('Synthetic', 'Patched');
  view.dispatch({ changes: { from: 17, to: 26, insert: 'Patched' }, annotations: passGuard.of(true) });
  expect(current.doc.toString()).toBe(patched);
  expect(undo(view)).toBe(true);
  expect(current.doc.toString()).toBe(TEXT);
  expect(redo(view)).toBe(true);
  expect(current.doc.toString()).toBe(patched);
});
