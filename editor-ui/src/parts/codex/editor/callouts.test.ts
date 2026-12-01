// Callout lines (spec §5.3, CE-35.3): a note and a design callout take the remark's look, a voice
// block the in-world look, a `Design note:` paragraph the design look (also inside a voice block),
// and a head line is a widget only off the caret.

import { EditorState } from '@codemirror/state';
import { EditorView, type DecorationSet } from '@codemirror/view';
import { expect, test } from 'vitest';

import type { Callout, DraftView } from '../../../lib/ipc/bindings';
import { callouts } from './callouts';
import { draftField, setDraft } from './context';

// Synthetic text, not canon.
const TEXT = [
  'Prose.', // 0..6
  '> [!note] N-1 · open', // 7..27
  '> A synthetic note.', // 28..47
  '', // 48
  '> [!voice] [[mother-ilse]]', // 49..75
  '> Synthetic words.', // 76..94
  '> Design note: inside the voice.', // 95..127
].join('\n');

const NOTE: Callout = {
  name: 'note',
  range: { from: 7, to: 47 },
  head: { from: 7, to: 27 },
  voice: null,
  state: 'open',
};
const VOICE: Callout = {
  name: 'voice',
  range: { from: 49, to: 127 },
  head: { from: 49, to: 75 },
  voice: {
    speaker: { id: 'mother-ilse', fragment: null, shown: null, target: null },
    beliefs: [],
    tier: null,
  },
  state: null,
};

/** A draft with the two callouts and the design note of `TEXT`. */
function draft(): DraftView {
  return {
    links: [],
    findings: [],
    fields: [],
    missing: [],
    blocks: [],
    callouts: [NOTE, VOICE],
    design_notes: [{ from: 97, to: 127 }],
    beats: [],
    front: null,
  };
}

/** A state of `TEXT` with the caret at `at`, holding `draft()`. */
function stateAt(at: number): EditorState {
  const start = EditorState.create({
    doc: TEXT,
    selection: { anchor: at },
    extensions: [draftField, callouts()],
  });
  return start.update({ effects: setDraft.of({ draft: draft(), at: start.doc }) }).state;
}

/** The decoration sets of `state`. */
function sets(state: EditorState): DecorationSet[] {
  return state.facet(EditorView.decorations).filter((s): s is DecorationSet => typeof s !== 'function');
}

/** The line classes of the line `number` (1-based). */
function lineClass(state: EditorState, number: number): string {
  const from = state.doc.line(number).from;
  const classes: string[] = [];
  for (const set of sets(state)) {
    set.between(from, from, (start, _to, value) => {
      const spec = value.spec as { class?: string; widget?: unknown };
      if (start === from && spec.widget === undefined && spec.class !== undefined) {
        classes.push(spec.class);
      }
    });
  }
  return classes.join(' ');
}

/** The ranges replaced by a widget in `state`. */
function widgets(state: EditorState): Array<{ from: number; to: number }> {
  const found: Array<{ from: number; to: number }> = [];
  for (const set of sets(state)) {
    set.between(0, state.doc.length, (from, to, value) => {
      if ((value.spec as { widget?: unknown }).widget !== undefined) {
        found.push({ from, to });
      }
    });
  }
  return found;
}

// AC: CE-35.3
test('note_voice_and_design_note_lines_have_their_own_look', () => {
  const state = stateAt(0);
  expect(lineClass(state, 1)).toBe('');
  expect(lineClass(state, 2)).toContain('cm-theos-note');
  expect(lineClass(state, 3)).toContain('cm-theos-note');
  expect(lineClass(state, 5)).toContain('cm-theos-voice');
  expect(lineClass(state, 6)).toContain('cm-theos-voice');
  expect(lineClass(state, 7)).toContain('cm-theos-designnote');
  expect(lineClass(state, 7)).not.toContain('cm-theos-voice');
  expect(widgets(state)).toEqual([NOTE.head, VOICE.head]);
});

test('a_head_line_under_the_caret_is_raw', () => {
  expect(widgets(stateAt(60))).toEqual([NOTE.head]);
  expect(widgets(stateAt(30))).toEqual([NOTE.head, VOICE.head]);
  expect(widgets(stateAt(10))).toEqual([VOICE.head]);
});
