// The undo handover (spec §5.7, CE-34.3): while the editor's history has entries, Mod+Z is the
// editor's undo; once it is empty (after a save or an open) it is P06's command undo through
// `record_undo`, whose text replaces the document outside the history. A save empties the history.

import { history, undoDepth } from '@codemirror/commands';
import { EditorState, type TransactionSpec } from '@codemirror/state';
import { beforeEach, expect, test, vi } from 'vitest';

import { pageOf, pages } from '../pages.svelte';
import { reloadAfterWrite, reloadPage } from '../reload';
import { closeRecordTab, codexTabs } from '../tabs.svelte';
import { redoOrCommand, undoOrCommand } from './handover';
import { saveSession } from './save';
import type { EditTarget } from './session.svelte';
import { historySlot, resetHistory } from './setup';

const ipc = vi.hoisted(() => ({
  calls: [] as { cmd: string; args: unknown[] }[],
  answers: {} as Record<string, unknown>,
  /** When set, the next call of a command waits for this promise before it answers. */
  hold: null as Promise<void> | null,
}));

vi.mock('../../../lib/ipc/bindings', () => {
  const answer = (cmd: string) =>
    (...args: unknown[]) => {
      ipc.calls.push({ cmd, args });
      const raw = ipc.answers[cmd];
      // An answer may be a function of the call's arguments.
      const value = typeof raw === 'function' ? (raw as (...a: unknown[]) => unknown)(...args) : raw;
      const hold = ipc.hold;
      ipc.hold = null;
      return hold === null ? Promise.resolve(value) : hold.then(() => value);
    };
  return {
    commands: {
      recordSave: answer('record_save'),
      recordUndo: answer('record_undo'),
      recordRedo: answer('record_redo'),
      recordView: answer('record_view'),
    },
  };
});

// Synthetic text, not canon.
const OPENED = 'Synthetic body.\n';
const TYPED = 'Synthetic body, typed.\n';
const BEFORE_SAVE = 'Synthetic body before the save.\n';

/** A `record_save` answer: saved with the base `base`, no findings. */
function savedAs(base: string): unknown {
  return { status: 'ok', data: { base, findings: [], introduced: [] } };
}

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
    wasCrlf: false,
  };
}

/** Types `insert` before the body's full stop, as one history entry. */
function type(s: ReturnType<typeof session>, insert: string): void {
  const doc = s.view.state.doc;
  s.view.dispatch({ changes: { from: doc.toString().indexOf('.'), insert }, userEvent: 'input.type' });
  s.dirty = s.view.state.doc.toString() !== s.clean;
}

beforeEach(() => {
  codexTabs.records = [];
  codexTabs.active = -1;
  pages.byKey = {};
  pages.error = null;
  ipc.calls.length = 0;
  ipc.answers = {};
  ipc.hold = null;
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
  ipc.answers.record_save = savedAs('base-saved');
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

// AC: CE-34.3
test('a_command_redo_never_replaces_unsaved_changes', async () => {
  const s = session(OPENED);
  ipc.answers.record_save = savedAs('base-saved');
  type(s, ', typed');
  expect(await saveSession(s)).toBe('saved');
  // Typed after the save: the editor has nothing to redo, and P06's redo would overwrite this.
  type(s, ' more');
  const typed = s.view.state.doc.toString();
  await redoOrCommand(s);
  expect(s.view.state.doc.toString()).toBe(typed);
  expect(ipc.calls.map((call) => call.cmd)).toEqual(['record_save']);
});

// AC: CE-34.3
test('a_command_undo_never_replaces_unsaved_changes', async () => {
  const s = session(OPENED);
  type(s, ', typed');
  // A dirty buffer with an empty history (as after a merge that kept mine).
  resetHistory(s.view);
  await undoOrCommand(s);
  expect(s.view.state.doc.toString()).toBe(TYPED);
  expect(ipc.calls).toEqual([]);
});

test('a_save_asked_for_during_a_save_waits_and_sends_the_new_base', async () => {
  const s = session(OPENED);
  type(s, ', typed');
  let release = (): void => undefined;
  ipc.hold = new Promise((resolve) => {
    release = resolve;
  });
  ipc.answers.record_save = savedAs('base-1');
  const first = saveSession(s);
  // Typing and a second save while the first is in flight.
  type(s, ' more');
  const more = s.view.state.doc.toString();
  const second = saveSession(s);
  // A third save of the same text finds nothing left to save.
  const third = saveSession(s);
  expect(ipc.calls).toHaveLength(1);
  ipc.answers.record_save = savedAs('base-2');
  release();
  expect(await first).toBe('saved');
  expect(await second).toBe('saved');
  expect(await third).toBe('unchanged');
  expect(ipc.calls).toEqual([
    { cmd: 'record_save', args: ['world/x.md', 'base-opened', TYPED] },
    { cmd: 'record_save', args: ['world/x.md', 'base-1', more] },
  ]);
  expect(s).toMatchObject({ base: 'base-2', clean: more, dirty: false });
});

/** A `record_view` answer for the file `path` (world/x.md) titled `title` (synthetic, not canon). */
function pageTitled(title: string, id = 'x', path = 'world/x.md'): unknown {
  return {
    status: 'ok',
    data: {
      header: {
        record: { id, kind: 'floor', locked: [], never: false, path, status: null, title },
      },
      body: [],
      lore: [],
      pictures: [],
      front_matter: [],
      links_in: [],
      used_by: [],
      findings: [],
    },
  };
}

// AC: CE-34.3
test('a_save_and_a_command_undo_reload_the_tabs_page', async () => {
  codexTabs.records = [{ key: 'world/x.md', id: 'x', path: 'world/x.md', title: 'Old', kind: 'floor' }];
  codexTabs.active = 0;
  const s = session(OPENED);
  type(s, ', typed');
  ipc.answers.record_save = savedAs('base-saved');
  ipc.answers.record_view = pageTitled('Saved title');
  expect(await saveSession(s)).toBe('saved');
  // P06 indexed the write itself, so no sync lists the file: the save loads the page again.
  expect(ipc.calls.map((call) => call.cmd)).toEqual(['record_save', 'record_view']);
  expect(pageOf('world/x.md')?.header.record.title).toBe('Saved title');
  expect(codexTabs.records[0]?.title).toBe('Saved title');

  ipc.answers.record_undo = {
    status: 'ok',
    data: { label: 'write world/x.md', text: OPENED, base: 'base-opened' },
  };
  ipc.answers.record_view = pageTitled('Undone title');
  await undoOrCommand(s);
  expect(ipc.calls.map((call) => call.cmd).slice(-2)).toEqual(['record_undo', 'record_view']);
  expect(pageOf('world/x.md')?.header.record.title).toBe('Undone title');
  expect(codexTabs.records[0]?.title).toBe('Undone title');

  ipc.answers.record_redo = {
    status: 'ok',
    data: { label: 'write world/x.md', text: TYPED, base: 'base-saved' },
  };
  ipc.answers.record_view = pageTitled('Redone title');
  await redoOrCommand(s);
  expect(codexTabs.records[0]?.title).toBe('Redone title');
});

// AC: CE-34.3
test('a_save_and_a_command_step_reload_the_other_open_tabs_pages_without_waiting', async () => {
  codexTabs.records = [
    { key: 'world/x.md', id: 'x', path: 'world/x.md', title: 'Old', kind: 'floor' },
    { key: 'world/y.md', id: 'y', path: 'world/y.md', title: 'Old y', kind: 'floor' },
  ];
  codexTabs.active = 0;
  const s = session(OPENED);
  type(s, ', typed');
  ipc.answers.record_save = savedAs('base-saved');
  // A write to x may change the links into y, which P06 reindexes; no sync lists y. y's page
  // answers only when released: the save does not wait for it.
  let release = (): void => undefined;
  const held = new Promise<void>((resolve) => {
    release = resolve;
  });
  ipc.answers.record_view = (id: string, path: string): unknown =>
    id === 'y' ? held.then(() => pageTitled('Saved y', id, path)) : pageTitled(`Saved ${id}`, id, path);
  expect(await saveSession(s)).toBe('saved');
  const viewed = (): unknown[] =>
    ipc.calls.filter((call) => call.cmd === 'record_view').map((call) => call.args[1]);
  expect(viewed()).toEqual(['world/x.md', 'world/y.md']);
  expect(pageOf('world/x.md')?.header.record.title).toBe('Saved x');
  expect(codexTabs.records[1]?.title).toBe('Old y');
  release();
  await vi.waitFor(() => {
    expect(pageOf('world/y.md')?.header.record.title).toBe('Saved y');
  });

  // A failed reload of another tab is reported as the sync's reload reports it.
  ipc.calls = [];
  ipc.answers.record_undo = {
    status: 'ok',
    data: { label: 'write world/x.md', text: OPENED, base: 'base-opened' },
  };
  ipc.answers.record_view = (id: string, path: string): unknown =>
    id === 'y'
      ? { status: 'error', error: { kind: 'index', message: 'synthetic failure', findings: null } }
      : pageTitled(`Undone ${id}`, id, path);
  await undoOrCommand(s);
  expect(viewed()).toEqual(['world/x.md', 'world/y.md']);
  expect(codexTabs.records[0]?.title).toBe('Undone x');
  await vi.waitFor(() => {
    expect(pages.error?.text).toContain('y could not be reloaded');
  });
});

// AC: CE-34.2
test('another_tabs_successful_reload_keeps_a_failed_tabs_error', async () => {
  codexTabs.records = [
    { key: 'world/x.md', id: 'x', path: 'world/x.md', title: 'Old', kind: 'floor' },
    { key: 'world/y.md', id: 'y', path: 'world/y.md', title: 'Old y', kind: 'floor' },
    { key: 'world/w.md', id: 'w', path: 'world/w.md', title: 'Old w', kind: 'floor' },
  ];
  codexTabs.active = 0;
  // y fails at once; w answers only when released, after y's failure is shown.
  let release = (): void => undefined;
  const held = new Promise<void>((resolve) => {
    release = resolve;
  });
  ipc.answers.record_view = (id: string, path: string): unknown => {
    if (id === 'y') {
      return { status: 'error', error: { kind: 'index', message: 'synthetic failure', findings: null } };
    }
    return id === 'w' ? held.then(() => pageTitled('Saved w', id, path)) : pageTitled(`Saved ${id}`, id, path);
  };
  await reloadAfterWrite('world/x.md');
  await vi.waitFor(() => {
    expect(pages.error?.text).toContain('y could not be reloaded');
  });
  release();
  await vi.waitFor(() => {
    expect(pageOf('world/w.md')?.header.record.title).toBe('Saved w');
  });
  expect(pages.error?.text).toContain('y could not be reloaded');
  // y's own successful reload clears it.
  ipc.answers.record_view = (id: string, path: string): unknown => pageTitled(`Again ${id}`, id, path);
  await reloadPage('world/y.md');
  expect(pages.error).toBeNull();
});

// AC: CE-34.2
test('a_reload_failing_after_its_tab_closed_leaves_no_error', async () => {
  codexTabs.records = [
    { key: 'world/x.md', id: 'x', path: 'world/x.md', title: 'Old', kind: 'floor' },
    { key: 'world/y.md', id: 'y', path: 'world/y.md', title: 'Old y', kind: 'floor' },
  ];
  codexTabs.active = 0;
  let release = (): void => undefined;
  ipc.hold = new Promise<void>((resolve) => {
    release = resolve;
  });
  ipc.answers.record_view = { status: 'error', error: { kind: 'index', message: 'synthetic failure', findings: null } };
  const reloading = reloadPage('world/y.md');
  closeRecordTab('world/y.md');
  release();
  await reloading;
  expect(pages.error).toBeNull();
});
