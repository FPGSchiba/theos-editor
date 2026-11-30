// A record changed on disk (spec §5.8, §5.9, CE-34.2): the cases the page tests cannot time. A
// change that arrives while the tab's own save is in flight is compared with the base that save
// gives back, so it changes nothing; a merge whose buffer changed while `record_merge` ran is not
// applied; Keep mine takes the disk's base and keeps the buffer.

import { history, undoDepth } from '@codemirror/commands';
import { EditorState, type TransactionSpec } from '@codemirror/state';
import { beforeEach, expect, test, vi } from 'vitest';

import { notice } from '../../../lib/state/notice.svelte';
import { compareOffer, finishCompare, keepMine, mergeOffer, onRecordChanged } from './external';
import { dropOffer, moveOffer, offerOf } from './offers.svelte';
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
    wasCrlf: false,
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

// AC: CE-34.2
test('a_deleted_tab_restored_at_its_own_base_is_no_longer_deleted', async () => {
  const s = session(MINE);
  s.deleted = true;
  ipc.answers.record_open = opened(OPENED, 'base-0');
  await onRecordChanged(s);
  expect(s.deleted).toBe(false);
  expect(notice.text).toBe('synthetic/a.md is back on disk; save to write your version over it.');
  expect([s.base, s.dirty]).toEqual(['base-0', true]);
  ipc.answers.record_save = ok({ base: 'base-1', findings: [], introduced: [] });
  expect(await saveSession(s)).toBe('saved');
});

const SECOND ='Synthetic body.\nSynthetic second line on disk.\n';

// AC: CE-34.2
test('done_settles_with_the_version_the_compare_view_showed', async () => {
  const s = session(MINE);
  ipc.answers.record_open = opened(THEIRS, 'base-2');
  await onRecordChanged(s);
  compareOffer(s);
  // The file changes again while the view is open: the view still shows THEIRS.
  ipc.answers.record_open = opened(SECOND, 'base-3');
  await onRecordChanged(s);
  expect(offerOf(s.key)?.compare?.theirs).toBe(THEIRS);

  finishCompare(s, MINE);
  expect([s.base, s.mergeBase]).toEqual(['base-2', THEIRS]);
  // The newer version comes back as an offer: nothing on disk is overwritten unseen.
  expect(offerOf(s.key)?.theirs.base).toBe('base-3');
  expect(offerOf(s.key)?.compare).toBeNull();
});

// AC: CE-34.2
test('a_change_while_the_bar_shows_updates_theirs_and_the_bar_stays', async () => {
  const s = session(MINE);
  ipc.answers.record_open = opened(THEIRS, 'base-2');
  await onRecordChanged(s);
  ipc.answers.record_open = opened(SECOND, 'base-3');
  await onRecordChanged(s);
  expect(offerOf(s.key)?.theirs.text).toBe(SECOND);

  ipc.answers.record_merge = ok({ kind: 'clean', text: `${MINE}Synthetic second line on disk.\n` });
  await mergeOffer(s);
  expect(ipc.calls.find((c) => c.cmd === 'record_merge')?.args).toEqual([OPENED, MINE, SECOND]);
  expect(s.base).toBe('base-3');
});

test('the_disk_back_at_the_own_base_drops_the_offer', async () => {
  const s = session(MINE);
  ipc.answers.record_open = opened(THEIRS, 'base-2');
  await onRecordChanged(s);
  ipc.answers.record_open = opened(OPENED, 'base-0');
  await onRecordChanged(s);
  expect(offerOf(s.key)).toBeUndefined();
  expect(s.view.state.doc.toString()).toBe(MINE);
});

test('a_save_during_the_read_reads_the_file_again', async () => {
  const s = session(MINE);
  ipc.answers.record_open = opened(OPENED, 'base-0');
  // While the first read runs, a save writes MINE with the base base-1.
  ipc.during = (): void => {
    s.base = 'base-1';
    s.clean = MINE;
    s.mergeBase = MINE;
    s.dirty = false;
    ipc.answers.record_open = opened(MINE, 'base-1');
  };
  await onRecordChanged(s);
  expect(ipc.calls.filter((c) => c.cmd === 'record_open')).toHaveLength(2);
  // The old text read first is not "reloaded" over the saved one.
  expect(s.view.state.doc.toString()).toBe(MINE);
  expect(s.base).toBe('base-1');
});

test('a_clean_tab_whose_file_comes_back_says_only_that', async () => {
  const s = session(THEIRS);
  s.deleted = true;
  ipc.answers.record_open = opened(THEIRS, 'base-3');
  await onRecordChanged(s);
  expect(s.dirty).toBe(false);
  expect(notice.text).toBe('synthetic/a.md is back on disk.');
});

test('an_offer_moves_with_its_tab', async () => {
  const s = session(MINE);
  ipc.answers.record_open = opened(THEIRS, 'base-2');
  await onRecordChanged(s);
  moveOffer('synthetic/a.md', 'synthetic/b.md');
  expect(offerOf('synthetic/a.md')).toBeUndefined();
  expect(offerOf('synthetic/b.md')?.theirs.base).toBe('base-2');
  dropOffer('synthetic/b.md');
});

// AC: CE-34.2
test('done_refuses_when_the_buffer_changed_while_comparing', async () => {
  const s = session(MINE);
  ipc.answers.record_open = opened(THEIRS, 'base-2');
  await onRecordChanged(s);
  compareOffer(s);
  // The side panel edits the buffer while the compare view is open.
  const edited = 'Synthetic body, mine, edited in the panel.\n';
  s.view.dispatch({ changes: { from: 0, to: s.view.state.doc.length, insert: edited } });

  finishCompare(s, MINE);
  expect(s.view.state.doc.toString()).toBe(edited);
  expect(s.base).toBe('base-0');
  expect(notice.text).toBe('The text changed; compare again.');
  // Back to the bar: the offer stays, its compare view closed.
  expect(offerOf(s.key)?.theirs.base).toBe('base-2');
  expect(offerOf(s.key)?.compare).toBeNull();
});

// AC: CE-34.2
test('a_clean_reload_drops_a_stale_offer', async () => {
  const s = session(MINE);
  ipc.answers.record_open = opened(THEIRS, 'base-2');
  await onRecordChanged(s);
  expect(offerOf(s.key)).toBeDefined();
  // The changes are undone: the tab is clean again while the offer is still up.
  s.view.dispatch({ changes: { from: 0, to: s.view.state.doc.length, insert: OPENED } });
  s.dirty = false;
  ipc.answers.record_open = opened(SECOND, 'base-3');
  await onRecordChanged(s);
  expect(s.view.state.doc.toString()).toBe(SECOND);
  expect(offerOf(s.key)).toBeUndefined();
});
