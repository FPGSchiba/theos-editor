// `patchBuffer` (spec §5.6): Rust's patched text lands in the buffer as one transaction that
// passes the front-matter guard and that one undo takes back; a refused patch leaves the buffer
// as it was and gives the message to show under the row.

import { history, undo } from '@codemirror/commands';
import { EditorState, type TransactionSpec, type Transaction } from '@codemirror/state';
import { beforeEach, expect, test, vi } from 'vitest';

import type { PatchOpView } from '../../../lib/ipc/bindings';
import { frontField, frontOf, setFront } from '../editor/front';
import { frontGuard, passGuard } from '../editor/guard';
import { patchBuffer } from './apply';

const ipc = vi.hoisted(() => ({
  answer: null as null | { status: 'ok'; data: string } | { status: 'error'; error: unknown },
  calls: [] as { path: string; text: string; ops: unknown }[],
  before: (): void => undefined,
}));

vi.mock('../../../lib/ipc/bindings', () => ({
  commands: {
    recordPatch: (path: string, text: string, ops: unknown) => {
      ipc.calls.push({ path, text, ops });
      ipc.before();
      return Promise.resolve(ipc.answer);
    },
  },
}));

// Synthetic text, not canon.
const TEXT = '---\nid: x\nstatus: draft\n---\nBody.\n';
const PATCHED = '---\nid: x\nstatus: canon\n---\nBody.\n';
const OPS: PatchOpView[] = [{ op: 'set', key: 'status', value: { type: 'text', value: 'canon' } }];

/** A view without a DOM: a state and a dispatch that keeps the transactions. */
interface FakeView {
  state: EditorState;
  dispatch: (spec: TransactionSpec) => void;
  done: Transaction[];
}

/** A fake view of `TEXT` whose front matter is 0..29, with history and the guard. */
function fakeView(): FakeView {
  const view: FakeView = {
    state: EditorState.create({ doc: '' }),
    done: [],
    dispatch(spec: TransactionSpec): void {
      const tr = view.state.update(spec);
      view.done.push(tr);
      view.state = tr.state;
    },
  };
  view.state = EditorState.create({
    doc: TEXT,
    extensions: [history(), frontField, frontGuard(() => frontOf(view.state))],
  });
  view.dispatch({ effects: setFront.of({ range: { from: 0, to: 29 }, fields: 2 }) });
  view.done.length = 0;
  return view;
}

beforeEach(() => {
  ipc.calls.length = 0;
  ipc.before = () => undefined;
});

// AC: CE-34.3
test('a_patch_is_one_undoable_change_that_passes_the_guard', async () => {
  const view = fakeView();
  ipc.answer = { status: 'ok', data: PATCHED };
  expect(await patchBuffer({ path: 'world/x.md', view }, OPS)).toBeNull();
  expect(ipc.calls).toEqual([{ path: 'world/x.md', text: TEXT, ops: OPS }]);
  expect(view.state.doc.toString()).toBe(PATCHED);
  expect(view.done).toHaveLength(1);
  expect(view.done[0]?.annotation(passGuard)).toBe(true);
  expect(undo(view)).toBe(true);
  expect(view.state.doc.toString()).toBe(TEXT);
});

test('a_refused_patch_leaves_the_buffer_and_gives_the_message', async () => {
  const view = fakeView();
  ipc.answer = { status: 'error', error: { kind: 'patch', message: 'status: cannot write', findings: null } };
  expect(await patchBuffer({ path: 'world/x.md', view }, OPS)).toBe('status: cannot write');
  expect(view.state.doc.toString()).toBe(TEXT);
  expect(view.done).toHaveLength(0);
});

test('a_patch_of_text_that_changed_meanwhile_is_not_applied', async () => {
  const view = fakeView();
  ipc.answer = { status: 'ok', data: PATCHED };
  ipc.before = () => view.dispatch({ changes: { from: TEXT.length, insert: 'More.' } });
  const message = await patchBuffer({ path: 'world/x.md', view }, OPS);
  expect(message).toBe('The text changed while the field was written. Try again.');
  expect(view.state.doc.toString()).toBe(`${TEXT}More.`);
});

test('a_closed_editor_takes_no_patch', async () => {
  expect(await patchBuffer({ path: 'world/x.md', view: null }, OPS)).toBe('The editor is closed.');
  expect(ipc.calls).toHaveLength(0);
});
