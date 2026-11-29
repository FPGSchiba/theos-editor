// Link chips (spec §4.1, §5.3): a link shows as a chip off the caret and raw while a selection
// touches it; only a shown chip is an atomic range, so the caret never sticks behind one.

import { EditorSelection, EditorState, type Range as CmRange } from '@codemirror/state';
import { Decoration, EditorView, type DecorationSet } from '@codemirror/view';
import { expect, test } from 'vitest';

import type { DraftView } from '../../../lib/ipc/bindings';
import { draftField, setDraft } from './context';
import { linkAt, linkChips } from './links';

// Synthetic text, not canon.
const TEXT = 'See [[C-031|the murmur]] and [[nowhere]] here.';
const C031 = { from: 4, to: 24 };
const NOWHERE = { from: 29, to: 40 };

/** A draft with the two links of `TEXT`; the second names no record. */
function draft(): DraftView {
  return {
    links: [
      {
        range: C031,
        id: 'C-031',
        fragment: null,
        shown: 'the murmur',
        slot: 'a mention',
        target: {
          id: 'C-031',
          path: 'lore/clues/C-031.md',
          kind: 'clue',
          title: 'A spirit murmurs',
          status: 'draft',
          never: false,
          locked: [],
        },
      },
      { range: NOWHERE, id: 'nowhere', fragment: null, shown: null, slot: 'a mention', target: null },
    ],
    findings: [],
    fields: [],
    missing: [],
    blocks: [],
    callouts: [],
    design_notes: [],
    beats: [],
    front: null,
  };
}

/** A state of `TEXT` with the caret at `at`, holding `draft()`. */
function stateAt(at: number | EditorSelection): EditorState {
  const start = EditorState.create({
    doc: TEXT,
    selection: typeof at === 'number' ? { anchor: at } : at,
    extensions: [draftField, linkChips(() => undefined)],
  });
  return start.update({ effects: setDraft.of({ draft: draft(), at: start.doc }) }).state;
}

/** Every replace decoration of `state`'s decoration sets. */
function replaced(state: EditorState): Array<{ from: number; to: number }> {
  const found: Array<{ from: number; to: number }> = [];
  for (const source of state.facet(EditorView.decorations)) {
    if (typeof source === 'function') {
      continue;
    }
    const set: DecorationSet = source;
    set.between(0, state.doc.length, (from, to, value) => {
      if ((value.spec as { widget?: unknown }).widget !== undefined && from < to) {
        found.push({ from, to });
      }
    });
  }
  return found;
}

/** Whether a replace decoration covers `range`. */
function covered(state: EditorState, range: { from: number; to: number }): boolean {
  return replaced(state).some((r) => r.from <= range.from && r.to >= range.to);
}

// AC: CE-35.2
test('chips_turn_raw_when_the_selection_touches_them', () => {
  // The caret inside the first link: it shows raw, the other one is a chip.
  const inside = stateAt(10);
  expect(covered(inside, C031)).toBe(false);
  expect(covered(inside, NOWHERE)).toBe(true);
  // The caret elsewhere: both are chips.
  const elsewhere = stateAt(0);
  expect(covered(elsewhere, C031)).toBe(true);
  expect(covered(elsewhere, NOWHERE)).toBe(true);
  // At either end the link is touched, so the caret is never held behind a chip.
  expect(covered(stateAt(C031.from), C031)).toBe(false);
  expect(covered(stateAt(C031.to), C031)).toBe(false);
  // A selection across the second link shows it raw.
  expect(covered(stateAt(EditorSelection.create([EditorSelection.range(26, 45)])), NOWHERE)).toBe(
    false,
  );
});

test('only_shown_chips_are_atomic', () => {
  // Unit tests run in Node, without a DOM: the atomic ranges read only the view's state.
  const view = { state: stateAt(10) } as EditorView;
  const atomic: Array<CmRange<Decoration>> = [];
  for (const source of view.state.facet(EditorView.atomicRanges)) {
    source(view).between(0, TEXT.length, (from, to, value) => {
      atomic.push(value.range(from, to));
    });
  }
  expect(atomic.map((r) => [r.from, r.to])).toEqual([[NOWHERE.from, NOWHERE.to]]);
});

test('the_link_at_a_position_includes_its_ends', () => {
  expect(linkAt(stateAt(0), C031.from)?.id).toBe('C-031');
  expect(linkAt(stateAt(0), C031.to)?.id).toBe('C-031');
  expect(linkAt(stateAt(0), 26)).toBeNull();
  expect(linkAt(stateAt(0), NOWHERE.from + 3)?.id).toBe('nowhere');
});

// AC: CE-35.2
test('utf16_ranges_from_rust_put_the_chip_on_the_link', () => {
  // Rust sends UTF-16 offsets (P02's `text::utf16`), which are JavaScript string indices: `ä` is
  // one unit, the emoji two (a surrogate pair). Synthetic text, not canon.
  const text = 'ä😀 see [[C-031]] here';
  const from = text.indexOf('[[C-031]]');
  expect(from).toBe(8);
  const range = { from, to: from + '[[C-031]]'.length };
  const start = EditorState.create({
    doc: text,
    selection: { anchor: 0 },
    extensions: [draftField, linkChips(() => undefined)],
  });
  const link = { ...draft().links[0]!, range, shown: null };
  const state = start.update({
    effects: setDraft.of({ draft: { ...draft(), links: [link] }, at: start.doc }),
  }).state;
  const chips = replaced(state);
  expect(chips).toEqual([range]);
  const [chip] = chips;
  expect(state.doc.sliceString(chip!.from, chip!.to)).toBe('[[C-031]]');
  expect(state.doc.sliceString(0, chip!.from)).toBe('ä😀 see ');
  expect(state.doc.sliceString(chip!.to)).toBe(' here');
});
