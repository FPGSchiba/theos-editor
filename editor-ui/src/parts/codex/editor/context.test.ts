// The draft the editor holds (spec §5.5): ranges follow later typing, and an answer older than the
// one applied is dropped.

import { EditorState, type ChangeSet } from '@codemirror/state';
import { expect, test } from 'vitest';

import type { DraftView } from '../../../lib/ipc/bindings';
import { DraftTracker, draftField, mapDraft, mapRange, setDraft } from './context';

// Synthetic text, not canon.
const TEXT = 'A line with [[nowhere]] in it.';
const LINK = { from: 12, to: 23 };

/** A draft with one finding on `range`. */
function draft(range: { from: number; to: number } | null): DraftView {
  return {
    links: [],
    findings: [{ rule: 'link/dangling', severity: 'error', message: 'names no record', range }],
    fields: [],
    missing: [],
    blocks: [],
    callouts: [],
    design_notes: [],
    beats: [],
    front: null,
  };
}

/** A state of `TEXT` holding `draft(LINK)`. */
function held(): EditorState {
  const start = EditorState.create({ doc: TEXT, extensions: draftField });
  return start.update({ effects: setDraft.of({ draft: draft(LINK), at: start.doc }) }).state;
}

test('maps_ranges_through_later_typing', () => {
  const state = held();
  const typed = state.update({ changes: { from: 0, insert: 'Well. ' } }).state;
  expect(typed.field(draftField)?.findings[0]?.range).toEqual({ from: 18, to: 29 });
  // Typing at either end of the range stays outside it.
  const ends = state.update({
    changes: [
      { from: 12, insert: '>' },
      { from: 23, insert: '<' },
    ],
  }).state;
  expect(ends.field(draftField)?.findings[0]?.range).toEqual({ from: 13, to: 24 });
  // Deleting the range gives null; the finding stays.
  const deleted = state.update({ changes: { from: 10, to: 25 } }).state;
  expect(deleted.field(draftField)?.findings[0]?.range).toBeNull();
  const changes = state.update({ changes: { from: 12, to: 23 } }).changes;
  expect(mapRange(LINK, changes)).toBeNull();
  expect(mapRange({ from: 0, to: 5 }, changes)).toEqual({ from: 0, to: 5 });
});

test('a_draft_for_another_document_is_not_taken', () => {
  const state = held();
  const other = EditorState.create({ doc: 'x' }).doc;
  const next = state.update({ effects: setDraft.of({ draft: draft(null), at: other }) }).state;
  expect(next.field(draftField)?.findings[0]?.range).toEqual(LINK);
});

test('drops_an_answer_older_than_the_applied_one', () => {
  const tracker = new DraftTracker();
  const first = tracker.begin(TEXT.length);
  const second = tracker.begin(TEXT.length);
  const typed = EditorState.create({ doc: TEXT }).update({ changes: { from: 0, insert: 'ab' } });
  tracker.note(typed.changes);
  // The newer call answers first: its changes are the typing since it began.
  const since = tracker.accept(second);
  expect(since?.newLength).toBe(TEXT.length + 2);
  expect(tracker.accept(first)).toBeNull();
  // A call that failed is forgotten and cannot be applied later.
  const third = tracker.begin(TEXT.length + 2);
  tracker.drop(third);
  expect(tracker.accept(third)).toBeNull();
});

/** A draft of `TEXT` with a link and a finding on `LINK`. */
function withLink(): DraftView {
  const base = draft(LINK);
  return {
    ...base,
    links: [
      { range: LINK, id: 'nowhere', fragment: null, shown: null, slot: 'any', target: null },
    ],
  };
}

test('a_late_answer_lands_on_the_current_words', () => {
  const tracker = new DraftTracker();
  const seq = tracker.begin(TEXT.length);
  // Typing while the call is in flight: text before the link, then more before it.
  let state = EditorState.create({ doc: TEXT });
  for (const changes of [{ from: 0, insert: 'Well. ' }, { from: 3, insert: 'xx' }]) {
    const tr = state.update({ changes });
    tracker.note(tr.changes);
    state = tr.state;
  }
  const since = tracker.accept(seq);
  expect(since).not.toBeNull();
  const mapped = mapDraft(withLink(), since as ChangeSet);
  const words = (range: { from: number; to: number } | null): string | undefined =>
    range === null ? undefined : state.doc.sliceString(range.from, range.to);
  expect(words(mapped.links[0]?.range ?? null)).toBe('[[nowhere]]');
  expect(words(mapped.findings[0]?.range ?? null)).toBe('[[nowhere]]');
});

test('a_late_answer_for_deleted_words_has_no_range', () => {
  const tracker = new DraftTracker();
  const seq = tracker.begin(TEXT.length);
  const tr = EditorState.create({ doc: TEXT }).update({ changes: { from: 10, to: 25 } });
  tracker.note(tr.changes);
  const mapped = mapDraft(withLink(), tracker.accept(seq) as ChangeSet);
  expect(mapped.findings[0]?.range).toBeNull();
  expect(mapped.links).toHaveLength(0);
});
