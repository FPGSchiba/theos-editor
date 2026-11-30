// The undo handover (spec §5.7, CE-34.3): while the editor's history has entries, Mod+Z is the
// editor's undo; once it is empty (after a save or an open) it is P06's command undo through
// `record_undo`, whose text replaces the document outside the history. A save empties the history.

import { history, undoDepth } from '@codemirror/commands';
import { EditorState, type TransactionSpec } from '@codemirror/state';
import { beforeEach, expect, test, vi } from 'vitest';

import { redoOrCommand, undoOrCommand } from './handover';
import { saveSession } from './save';
import type { EditTarget } from './session.svelte';
import { historySlot } from './setup';

const ipc = vi.hoisted(() => ({
  calls: [] as { cmd: string; args: unknown[] }[],
  answers: {} as Record<string, unknown>,
}));

vi.mock('../../../lib/ipc/bindings', () => {
  const answer = (cmd: string) =>
    (...args: unknown[]) => {
      ipc.calls.push({ cmd, args });
      return Promise.resolve(ipc.answers[cmd]);
    };
  return {
    commands: {
      recordSave: answer('record_save'),
      recordUndo: answer('record_undo'),
      recordRedo: answer('record_redo'),
    },
  };
});

// Synthetic text, not canon.
const OPENED = 'Synthetic body.\n';
const TYPED = 'Synthetic body, typed.\n';
const BEFORE_SAVE = 'Synthetic body before the save.\n';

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

/** A session of `text` on a fake view. */
function session(text: string): EditTarget & { view: ReturnType<typeof fakeView> } {
  return {
    key: 'world/x.md',
    path: 'world/x.md',
    view: fakeView(text),
    base: 'base-opened',
    clean: text,
    dirty: false,
    deleted: false,
    mergeBase: text,
  };
}

/** Types `insert` before the body's full stop, as one history entry. */
function type(s: ReturnType<typeof session>, insert: string): void {
  const doc = s.view.state.doc;
  s.view.dispatch({ changes: { from: doc.toString().indexOf('.'), insert }, userEvent: 'input.type' });
  s.dirty = s.view.state.doc.toString() !== s.clean;
}

beforeEach(() => {
  ipc.calls.length = 0;
  ipc.answers = {};
});

// AC: CE-34.3
test('uses_editor_undo_while_history_has_entries', async () => {
  const s = session(OPENED);
  type(s, ', typed');
  expect(s.view.state.doc.toString()).toBe(TYPED);
  await undoOrCommand(s);
  expect(s.view.state.doc.toString()).toBe(OPENED);
  await redoOrCommand(s);
  expect(s.view.state.doc.toString()).toBe(TYPED);
  expect(ipc.calls).toEqual([]);
});

// AC: CE-34.3
test('uses_record_undo_when_history_is_empty', async () => {
  const s = session(OPENED);
  ipc.answers.record_undo = {
    status: 'ok',
    data: { label: 'write world/x.md', text: BEFORE_SAVE, base: 'base-before' },
  };
  await undoOrCommand(s);
  expect(ipc.calls).toEqual([{ cmd: 'record_undo', args: ['world/x.md'] }]);
  expect(s.view.state.doc.toString()).toBe(BEFORE_SAVE);
  // The command undo is kept out of the history, and the tab is clean against its new base.
  expect(undoDepth(s.view.state)).toBe(0);
  expect(s).toMatchObject({ base: 'base-before', clean: BEFORE_SAVE, mergeBase: BEFORE_SAVE, dirty: false });

  ipc.answers.record_redo = {
    status: 'ok',
    data: { label: 'write world/x.md', text: OPENED, base: 'base-opened' },
  };
  await redoOrCommand(s);
  expect(ipc.calls.at(-1)).toEqual({ cmd: 'record_redo', args: ['world/x.md'] });
  expect(s.view.state.doc.toString()).toBe(OPENED);
  expect(s).toMatchObject({ base: 'base-opened', clean: OPENED, dirty: false });
});

test('a_refused_command_undo_changes_nothing', async () => {
  const s = session(OPENED);
  ipc.answers.record_undo = {
    status: 'error',
    error: { kind: 'nothing_to_undo', message: 'Nothing to undo for world/x.md.', findings: null },
  };
  await undoOrCommand(s);
  expect(s.view.state.doc.toString()).toBe(OPENED);
  expect(s.base).toBe('base-opened');
});

// AC: CE-34.3
test('history_is_empty_after_save', async () => {
  const s = session(OPENED);
  type(s, ', typed');
  expect(undoDepth(s.view.state)).toBe(1);
  ipc.answers.record_save = { status: 'ok', data: { base: 'base-saved', findings: [], introduced: [] } };
  expect(await saveSession(s)).toBe('saved');
  expect(ipc.calls).toEqual([{ cmd: 'record_save', args: ['world/x.md', 'base-opened', TYPED] }]);
  expect(undoDepth(s.view.state)).toBe(0);
  expect(s).toMatchObject({ base: 'base-saved', clean: TYPED, mergeBase: TYPED, dirty: false });

  // So the next Mod+Z is the command undo.
  ipc.answers.record_undo = {
    status: 'ok',
    data: { label: 'write world/x.md', text: OPENED, base: 'base-opened' },
  };
  await undoOrCommand(s);
  expect(ipc.calls.at(-1)?.cmd).toBe('record_undo');
  expect(s.view.state.doc.toString()).toBe(OPENED);
});

test('an_unchanged_buffer_saves_nothing', async () => {
  const s = session(OPENED);
  expect(await saveSession(s)).toBe('unchanged');
  expect(ipc.calls).toEqual([]);
});

test('a_rejected_save_keeps_the_buffer_and_its_history', async () => {
  const s = session(OPENED);
  type(s, ', typed');
  ipc.answers.record_save = {
    status: 'error',
    error: { kind: 'rejected', message: 'Not saved.', findings: [] },
  };
  expect(await saveSession(s)).toBe('rejected');
  expect(s).toMatchObject({ base: 'base-opened', clean: OPENED, dirty: true });
  expect(undoDepth(s.view.state)).toBe(1);
});

test('a_deleted_file_is_not_saved', async () => {
  const s = session(OPENED);
  type(s, ', typed');
  s.deleted = true;
  expect(await saveSession(s)).toBe('deleted');
  expect(ipc.calls).toEqual([]);
});
