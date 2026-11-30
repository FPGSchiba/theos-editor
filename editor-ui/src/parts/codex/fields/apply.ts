// A side-panel field edit (spec §5.6): Rust's span patcher (`record_patch` on the buffer text,
// P02's `Record::patch` with the kind's `Order`) gives the new text, which lands in the editor as
// one transaction that passes the front-matter guard and that undo takes back like typing. The
// file is not written: Ctrl+S saves body and front matter together.

import { commands, type PatchOpView } from '../../../lib/ipc/bindings';
import { call, failureText } from '../../../lib/ipc/client';
import { replaceDocument, type DocumentView } from '../editor/session.svelte';

/** What `patchBuffer` needs of a session. */
export interface PatchTarget {
  /** The record's file, project-relative. */
  path: string;
  /** The session's editor; `null` once the session is closed. */
  view: DocumentView | null;
}

/** The message when the editor is gone. */
const CLOSED = 'The editor is closed.';

/** The message when the text changed while Rust patched it. */
const MOVED = 'The text changed while the field was written. Try again.';

/**
 * Applies `ops` to the buffer of `session`: one undoable transaction annotated `passGuard`.
 * Returns `null` when it applied, else the message to show under the row (a `Patch` failure
 * names the field and why); the buffer then stays as it was.
 */
export async function patchBuffer(session: PatchTarget, ops: PatchOpView[]): Promise<string | null> {
  const view = session.view;
  if (view === null) {
    return CLOSED;
  }
  const doc = view.state.doc;
  let next: string;
  try {
    next = await call(commands.recordPatch(session.path, doc.toString(), ops));
  } catch (failure) {
    return failureText(failure);
  }
  if (session.view !== view) {
    return CLOSED;
  }
  if (!view.state.doc.eq(doc)) {
    return MOVED;
  }
  replaceDocument(view, next, { history: true });
  return null;
}
