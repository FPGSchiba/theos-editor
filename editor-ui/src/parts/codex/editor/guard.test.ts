// The front-matter guard (spec §5.2): a change inside the front matter is dropped, a change that
// crosses into it starts at the body, and an annotated change (a panel patch, a reload) passes.

import { EditorState, type ChangeSpec } from '@codemirror/state';
import { expect, test } from 'vitest';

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
