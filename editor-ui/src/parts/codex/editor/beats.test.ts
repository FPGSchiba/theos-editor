// Beat rows (spec §5.3): an attribute line is a row off the caret and raw on it, and the field
// rescans only what changed: a caret moving outside the beat lines keeps the set, and an edit
// elsewhere maps it without building a widget anew.

import { EditorState, type TransactionSpec } from '@codemirror/state';
import { EditorView, type DecorationSet } from '@codemirror/view';
import { beforeEach, expect, test, vi } from 'vitest';

import type { DraftView } from '../../../lib/ipc/bindings';
import { beats } from './beats';
import { draftField, setDraft } from './context';
import * as mount from './mount';

vi.mock('./mount', { spy: true });

// Synthetic text, not canon.
const TEXT = [
  'Prose before.', // 0..13
  '## Beat 1', // 14..23
  'at:: [[f04-choir-hall]]', // 24..47
  'when:: T1', // 48..57
  '', // 58
  'Prose after.', // 59..71
].join('\n');

const AT = { from: 24, to: 47 };
const WHEN = { from: 48, to: 57 };

/** A draft with the one beat of `TEXT`. */
function draft(): DraftView {
  return {
    links: [],
    findings: [],
    fields: [],
    missing: [],
    blocks: [],
    callouts: [],
    design_notes: [],
    beats: [
      {
        heading: { from: 14, to: 23 },
        lines: [
          { range: AT, key: 'at', value: [{ type: 'text', text: 'The Choir-Hall' }] },
          { range: WHEN, key: 'when', value: [{ type: 'text', text: 'T1' }] },
        ],
      },
    ],
    front: null,
  };
}

/** A state of `TEXT` with the caret at `at`, holding `draft()`. */
function stateAt(at: number): EditorState {
  const start = EditorState.create({
    doc: TEXT,
    selection: { anchor: at },
    extensions: [draftField, beats(() => undefined)],
  });
  return start.update({ effects: setDraft.of({ draft: draft(), at: start.doc }) }).state;
}

/** The beat field's decoration set in `state`. */
function rowSet(state: EditorState): DecorationSet {
  const found = state
    .facet(EditorView.decorations)
    .map((source) => (typeof source === 'function' ? null : source))
    .find((source) => source !== null);
  if (found === undefined || found === null) {
    throw new Error('no decoration set');
  }
  return found;
}

/** The ranges of the rows in `state`. */
function rows(state: EditorState): Array<{ from: number; to: number }> {
  const found: Array<{ from: number; to: number }> = [];
  rowSet(state).between(0, state.doc.length, (from, to) => {
    found.push({ from, to });
  });
  return found;
}

/** `state` after the transaction `spec`. */
const after = (state: EditorState, spec: TransactionSpec): EditorState => state.update(spec).state;

beforeEach(() => {
  vi.mocked(mount.mountSvelte).mockClear();
});

// AC: CE-35.3
test('a_beat_line_is_a_row_off_the_caret_and_raw_on_it', () => {
  expect(rows(stateAt(0))).toEqual([AT, WHEN]);
  expect(rows(stateAt(30))).toEqual([WHEN]);
  expect(rows(stateAt(50))).toEqual([AT]);
});

test('a_caret_moving_outside_the_beat_lines_keeps_the_set', () => {
  const state = stateAt(0);
  const moved = after(state, { selection: { anchor: 65 } });
  expect(rowSet(moved)).toBe(rowSet(state));
  const onRow = after(moved, { selection: { anchor: 30 } });
  expect(rowSet(onRow)).not.toBe(rowSet(moved));
});

test('an_edit_elsewhere_maps_the_rows_without_mounting_anew', () => {
  const state = stateAt(65);
  const built = vi.mocked(mount.mountSvelte).mock.calls.length;
  expect(built).toBeGreaterThan(0);
  const edited = after(state, { changes: { from: 0, insert: 'More ' }, selection: { anchor: 70 } });
  expect(vi.mocked(mount.mountSvelte).mock.calls.length).toBe(built);
  expect(rows(edited)).toEqual([
    { from: AT.from + 5, to: AT.to + 5 },
    { from: WHEN.from + 5, to: WHEN.to + 5 },
  ]);
});
