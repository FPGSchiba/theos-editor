// A record changed on disk (spec §5.8, §5.9, CE-34.2): the cases the page tests cannot time. A
// change that arrives while the tab's own save is in flight is compared with the base that save
// gives back, so it changes nothing; a merge whose buffer changed while `record_merge` ran is not
// applied; Keep mine takes the disk's base and keeps the buffer.

import { history, undoDepth } from '@codemirror/commands';
import { EditorState, type TransactionSpec } from '@codemirror/state';
import { beforeEach, expect, test, vi } from 'vitest';

import { keepMine, mergeOffer, onRecordChanged } from './external';
import { dropOffer, offerOf } from './offers.svelte';
import { saveSession } from './save';
import type { EditTarget } from './session.svelte';
import { historySlot } from './setup';

const ipc = vi.hoisted(() => ({
  calls: [] as { cmd: string; args: unknown[] }[],
  answers: {} as Record<string, unknown>,
  /** When set, the next call of a command waits for this promise before it answers. */
  hold: null as Promise<void> | null,
  /** Called while a held call waits, so a test can act in that window. */
  during: null as (() => void) | null,
}));

vi.mock('../../../lib/ipc/bindings', () => {
  const answer =
    (cmd: string) =>
    (...args: unknown[]) => {
      ipc.calls.push({ cmd, args });
      const value = ipc.answers[cmd];
      const hold = ipc.hold;
      ipc.hold = null;
      const during = ipc.during;
      ipc.during = null;
      during?.();
      return hold === null ? Promise.resolve(value) : hold.then(() => value);
    };
  return {
    commands: {
      recordSave: answer('record_save'),
      recordOpen: answer('record_open'),
      recordMerge: answer('record_merge'),
    },
  };
});

// Synthetic text, not canon.
const OPENED = 'Synthetic body.\n';
const MINE = 'Synthetic body, mine.\n';
const THEIRS = 'Synthetic body.\nSynthetic line on disk.\n';

/** An answer of the typed commands' wire shape. */
const ok = (data: unknown): unknown => ({ status: 'ok', data });

/** A view without a DOM: a state with the editor's history compartment, and a dispatch. */
function fakeView(text: string): { state: EditorState; dispatch: (spec: TransactionSpec) => void } {
  const view = {
    state: EditorState.create({ doc: text, extensions: [historySlot.of(history())] }),
    dispatch(spec: TransactionSpec): void {
      view.state = view.state.update(spec).state;
    },
  };
  return view;
}

/** A session opened on `OPENED` and typed into until it holds `text`. */
function session(text: string): EditTarget & { view: ReturnType<typeof fakeView> } {
  const view = fakeView(OPENED);
  view.dispatch({ changes: { from: 0, to: OPENED.length, insert: text } });
  return {
    key: 'synthetic/a.md',
    path: 'synthetic/a.md',
    view,
    base: 'base-0',
    clean: OPENED,
    dirty: text !== OPENED,
    deleted: false,
    mergeBase: OPENED,
  };
}

const opened = (text: string, base: string): unknown =>
  ok({ text, base, was_crlf: false, front: null });

beforeEach(() => {
  ipc.calls = [];
  ipc.answers = {};
  ipc.hold = null;
  ipc.during = null;
  dropOffer('synthetic/a.md');
});

// AC: CE-34.2
test('a_change_during_the_own_save_waits_for_its_base', async () => {
  const s = session(MINE);
  let release = (): void => undefined;
  ipc.hold = new Promise<void>((resolve) => {
    release = resolve;
  });
  ipc.answers.record_save = ok({ base: 'base-1', findings: [], introduced: [] });
  ipc.answers.record_open = opened(MINE, 'base-1');
  const saving = saveSession(s);
  const reacting = onRecordChanged(s);
  release();
  await Promise.all([saving, reacting]);

  expect(s.base).toBe('base-1');
  expect(offerOf(s.key)).toBeUndefined();
  expect(s.view.state.doc.toString()).toBe(MINE);
  expect(s.dirty).toBe(false);
});

// AC: CE-34.2
test('a_clean_tab_reloads_outside_the_history', async () => {
  const s = session(OPENED);
  ipc.answers.record_open = opened(THEIRS, 'base-2');
  await onRecordChanged(s);
  expect(s.view.state.doc.toString()).toBe(THEIRS);
  expect(undoDepth(s.view.state)).toBe(0);
  expect([s.base, s.clean, s.mergeBase]).toEqual(['base-2', THEIRS, THEIRS]);
});

test('a_merge_is_dropped_when_the_buffer_changed_meanwhile', async () => {
  const s = session(MINE);
  ipc.answers.record_open = opened(THEIRS, 'base-2');
  await onRecordChanged(s);
  expect(offerOf(s.key)?.theirs.base).toBe('base-2');

  ipc.answers.record_merge = ok({ kind: 'clean', text: `${MINE}Synthetic line on disk.\n` });
  ipc.during = (): void => {
    s.view.dispatch({ changes: { from: 0, insert: 'x' } });
  };
  await mergeOffer(s);
  expect(s.view.state.doc.toString()).toBe(`x${MINE}`);
  expect(offerOf(s.key)).toBeDefined();
  expect(s.base).toBe('base-0');
});

test('keep_mine_takes_the_disk_base_and_keeps_the_buffer', async () => {
  const s = session(MINE);
  ipc.answers.record_open = opened(THEIRS, 'base-2');
  await onRecordChanged(s);
  keepMine(s);
  expect(offerOf(s.key)).toBeUndefined();
  expect(s.view.state.doc.toString()).toBe(MINE);
  expect([s.base, s.clean, s.mergeBase, s.dirty]).toEqual(['base-2', THEIRS, THEIRS, true]);
});

test('a_deleted_tab_whose_file_comes_back_takes_its_base', async () => {
  const s = session(MINE);
  s.deleted = true;
  ipc.answers.record_open = opened(THEIRS, 'base-3');
  await onRecordChanged(s);
  expect(s.deleted).toBe(false);
  expect(offerOf(s.key)).toBeUndefined();
  expect([s.base, s.clean, s.dirty]).toEqual(['base-3', THEIRS, true]);
  expect(s.view.state.doc.toString()).toBe(MINE);
});
