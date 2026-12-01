// The `[[` query (spec §5.4): the field tracks the text typed after `[[` up to the caret, closes
// when the caret leaves it or Escape asks, and a pick inserts the id with its closing brackets.
// The plugin draws the popover in CodeMirror's measure phase, never inside an update, and a failed
// ask for an older query never keeps a newer answer off the screen.

import { EditorState, type TransactionSpec } from '@codemirror/state';
import type { EditorView, ViewUpdate } from '@codemirror/view';
import { afterEach, beforeEach, expect, test, vi } from 'vitest';

import type { PopoverProps } from '../popover.svelte';
import {
  Latest,
  SUGGEST_DELAY_MS,
  SuggestPlugin,
  closeSuggest,
  isFresh,
  pickInto,
  suggestField,
  suggestOf,
} from './suggest';

/** The answers `record_suggest` gives, in order; an `Error` is a failed call. */
const ipc = vi.hoisted(() => ({ answers: [] as unknown[], asked: [] as string[] }));

vi.mock('../../../lib/ipc/bindings', () => ({
  commands: {
    recordSuggest: (_path: string, _text: string, _offset: number, query: string) => {
      ipc.asked.push(query);
      const answer = ipc.answers.shift();
      return answer instanceof Error
        ? Promise.resolve({ status: 'error', error: { kind: 'index', message: answer.message } })
        : Promise.resolve({ status: 'ok', data: answer });
    },
  },
}));

/** The popovers on screen: what each shows, newest last. */
const drawn = vi.hoisted(() => ({ shown: [] as PopoverProps[][], open: 0 }));

// The popover mounts on a DOM, which unit tests have not: a stand-in records what it shows.
vi.mock('../popover.svelte', () => ({
  showPopover: (props: PopoverProps) => {
    const history = [props];
    drawn.shown.push(history);
    drawn.open += 1;
    return {
      set: (next: PopoverProps) => void history.push(next),
      unmount: () => void (drawn.open -= 1),
    };
  },
}));

beforeEach(() => {
  vi.useFakeTimers();
  vi.stubGlobal('window', { innerWidth: 1200 });
  ipc.answers = [];
  ipc.asked = [];
  drawn.shown = [];
  drawn.open = 0;
});

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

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

test('a_hash_ends_the_query_and_a_fragment_is_kept_on_a_pick', () => {
  const state = typed(typed(stateOf('', 0), '[['), 'f0');
  expect(suggestOf(typed(state, '#'))).toBeNull();
  const made = viewOf(typed(typed(stateOf('#part]]', 0), '[['), 'f0'));
  pickInto(made, 'f04');
  expect(made.state.doc.toString()).toBe('[[f04#part]]');
});

test('an_answer_is_fresh_only_for_the_query_it_was_asked_for', () => {
  const open = typed(typed(stateOf('', 0), '[['), 'f0');
  const asked = suggestOf(open);
  expect(asked).not.toBeNull();
  const shown = { query: 'f0', from: 2 };
  expect(isFresh(shown, asked)).toBe(true);
  // The query grew, or a new `[[` elsewhere: the old answer is not for it.
  expect(isFresh(shown, suggestOf(typed(open, '4')))).toBe(false);
  expect(isFresh(shown, { query: 'f0', from: 9 })).toBe(false);
  expect(isFresh(shown, null)).toBe(false);
});

test('only_the_newest_answer_counts', () => {
  const asks = new Latest();
  const older = asks.next();
  const newer = asks.next();
  // The older ask answers after the newer one was made: dropped.
  expect(asks.isCurrent(older)).toBe(false);
  expect(asks.isCurrent(newer)).toBe(true);
  asks.stop();
  expect(asks.isCurrent(newer)).toBe(false);
});

/** A synthetic hit (not canon). */
function hit(id: string): unknown {
  return { id, kind: 'floor', locked: [], never: false, path: `world/${id}.md`, status: null, title: id };
}

/** A measure request, as `EditorView.requestMeasure` takes it. */
interface MeasureRequest<T> {
  read: (view: EditorView) => T;
  write?: (measure: T, view: EditorView) => void;
  key?: unknown;
}

/**
 * A view stand-in for the plugin: reading the layout during an update throws, as CodeMirror's
 * `readMeasured` does, and measure requests wait for `measure()`, as CodeMirror's frame does.
 */
class FakeView {
  state: EditorState;
  updating = false;
  readonly dom = { isConnected: true };
  readonly hasFocus = true;
  readonly composing = false;
  private requests = new Map<unknown, MeasureRequest<unknown>>();

  constructor(state: EditorState) {
    this.state = state;
  }

  coordsAtPos(pos: number): { left: number; bottom: number } {
    if (this.updating) {
      throw new Error("Reading the editor layout isn't allowed during an update");
    }
    return { left: pos * 8, bottom: 20 };
  }

  requestMeasure<T>(request: MeasureRequest<T>): void {
    this.requests.set(request.key ?? request, request as MeasureRequest<unknown>);
  }

  /** Runs the measure phase: every read, then every write. */
  measure(): void {
    const requests = [...this.requests.values()];
    this.requests.clear();
    const read = requests.map((request) => request.read(this as unknown as EditorView));
    requests.forEach((request, index) => request.write?.(read[index], this as unknown as EditorView));
  }

  focus(): void {}
}

/** Moves `view` to `state` and runs the plugin's update inside it, as CodeMirror does. */
function update(view: FakeView, plugin: SuggestPlugin, state: EditorState): void {
  const startState = view.state;
  view.state = state;
  view.updating = true;
  try {
    plugin.update({ state, startState } as ViewUpdate);
  } finally {
    view.updating = false;
  }
}

/** The ids the newest popover shows now. */
function shownIds(): string[] {
  const history = drawn.shown.at(-1);
  return history?.at(-1)?.hits.map((h) => h.id) ?? [];
}

// AC: CE-35.1
test('an_update_that_keeps_the_query_does_not_read_the_layout', async () => {
  const view = new FakeView(stateOf('A synthetic line ', 17));
  const plugin = new SuggestPlugin(view as unknown as EditorView, { path: 'world/x.md' });
  ipc.answers = [{ slot: 'a mention', kinds: [], hits: [hit('f04'), hit('f05')] }];
  update(view, plugin, typed(typed(view.state, '[['), 'f0'));
  await vi.advanceTimersByTimeAsync(SUGGEST_DELAY_MS);
  view.measure();
  expect(drawn.open).toBe(1);
  expect(shownIds()).toEqual(['f04', 'f05']);

  // A draft's answer or a focus change arrives while the popover shows: the query stays, and the
  // plugin redraws in the measure phase instead of reading the layout inside the update (which
  // throws, and CodeMirror then turns the plugin off).
  update(view, plugin, view.state.update({ effects: [] }).state);
  view.measure();
  expect(drawn.shown).toHaveLength(1);
  expect(drawn.open).toBe(1);
  plugin.move(1);
  view.measure();
  // The arrow keys move the highlight in the same popover.
  expect(drawn.shown).toHaveLength(1);
  expect(drawn.shown[0]?.at(-1)?.selected).toBe(1);
});

// AC: CE-35.1
test('a_failed_ask_for_an_older_query_does_not_keep_the_newer_answer_off_screen', async () => {
  const view = new FakeView(stateOf('A synthetic line ', 17));
  const plugin = new SuggestPlugin(view as unknown as EditorView, { path: 'world/x.md' });
  ipc.answers = [new Error('not recorded'), { slot: 'a mention', kinds: [], hits: [hit('f04'), hit('f05')] }];
  update(view, plugin, typed(typed(view.state, '[['), 'f'));
  await vi.advanceTimersByTimeAsync(SUGGEST_DELAY_MS);
  view.measure();
  expect(drawn.open).toBe(0);

  update(view, plugin, typed(view.state, '0'));
  await vi.advanceTimersByTimeAsync(SUGGEST_DELAY_MS);
  view.measure();
  expect(ipc.asked).toEqual(['f', 'f0']);
  expect(drawn.open).toBe(1);
  expect(shownIds()).toEqual(['f04', 'f05']);
});
