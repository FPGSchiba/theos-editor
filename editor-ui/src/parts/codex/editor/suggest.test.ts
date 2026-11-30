// The `[[` query (spec §5.4): the field tracks the text typed after `[[` up to the caret, closes
// when the caret leaves it or Escape asks, and a pick inserts the id with its closing brackets.

import { EditorState, type TransactionSpec } from '@codemirror/state';
import { expect, test } from 'vitest';

import { closeSuggest, pickInto, suggestField, suggestOf } from './suggest';

// Synthetic text, not canon.

/** A state with `text` and the caret at `caret`, holding only the suggest field. */
function stateOf(text: string, caret: number): EditorState {
  return EditorState.create({ doc: text, selection: { anchor: caret }, extensions: [suggestField] });
}

/** `state` after typing `insert` at its caret, as the keyboard does. */
function typed(state: EditorState, insert: string): EditorState {
  const at = state.selection.main.head;
  return state.update({
    changes: { from: at, insert },
    selection: { anchor: at + insert.length },
    userEvent: 'input.type',
  }).state;
}

/** A view stand-in: the state and a `dispatch` that applies the transaction. */
function viewOf(state: EditorState): { state: EditorState; dispatch: (spec: TransactionSpec) => void } {
  const view = {
    state,
    dispatch(spec: TransactionSpec) {
      view.state = view.state.update(spec).state;
    },
  };
  return view;
}

// AC: CE-35.1
test('tracks_the_query_after_double_bracket', () => {
  let state = stateOf('at:: ', 5);
  expect(suggestOf(state)).toBeNull();
  state = typed(state, '[[');
  expect(suggestOf(state)).toEqual({ from: 7, query: '' });
  state = typed(state, 'f0');
  expect(suggestOf(state)).toEqual({ from: 7, query: 'f0' });
  // A closed link, a pipe or a line break ends the query.
  expect(suggestOf(typed(state, ']]'))).toBeNull();
  expect(suggestOf(typed(state, '|'))).toBeNull();
  expect(suggestOf(typed(state, '\n'))).toBeNull();
  // One bracket is no link.
  expect(suggestOf(typed(stateOf('', 0), '['))).toBeNull();
});

test('closes_on_escape_and_on_leaving', () => {
  const open = typed(typed(stateOf('', 0), '[['), 'f0');
  expect(suggestOf(open)).not.toBeNull();
  // Escape.
  expect(suggestOf(open.update({ effects: closeSuggest.of(null) }).state)).toBeNull();
  // The caret leaves the query.
  expect(suggestOf(open.update({ selection: { anchor: 0 } }).state)).toBeNull();
  // The caret moves inside the query: still open.
  expect(suggestOf(open.update({ selection: { anchor: 3 } }).state)).toEqual({ from: 2, query: 'f' });
  // Text changed by anything but typing (undo, a reload) closes it.
  expect(suggestOf(open.update({ changes: { from: 0, insert: 'x' } }).state)).toBeNull();
});

test('pick_inserts_id_and_brackets', () => {
  const view = viewOf(typed(typed(stateOf('at:: ', 5), '[['), 'f0'));
  pickInto(view, 'f04-choir-hall');
  expect(view.state.doc.toString()).toBe('at:: [[f04-choir-hall]]');
  expect(view.state.selection.main.head).toBe(23);
  expect(suggestOf(view.state)).toBeNull();

  // A closing `]]` or a pipe behind the caret is kept: only the id goes in.
  for (const after of [']] more', '|shown]]']) {
    const made = viewOf(typed(typed(stateOf(after, 0), '[['), 'f0'));
    pickInto(made, 'f04');
    expect(made.state.doc.toString()).toBe(`[[f04${after}`);
    expect(suggestOf(made.state)).toBeNull();
  }
});
