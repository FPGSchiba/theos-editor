// The editing sessions of the record tabs (spec §5.2): one CodeMirror view per open record tab,
// made when the tab first leaves Read mode and kept while the tab is open, so text, selection,
// scroll and history survive switching tabs and modes. A session also keeps the tab's base (what a
// save hands back), its clean text (the text of that base), its mode and whether it is dirty.

import { isolateHistory } from '@codemirror/commands';
import { diff } from '@codemirror/merge';
import { Transaction, type EditorState, type TransactionSpec } from '@codemirror/state';
import { EditorView } from '@codemirror/view';

import { call } from '../../../lib/ipc/client';
import { commands } from '../../../lib/ipc/bindings';
import { codexTabs, type RecordTab } from '../tabs.svelte';
import { moveDraft, startDrafts } from './draft.svelte';
import { passGuard } from './guard';
import { dropOffer, moveOffer } from './offers.svelte';
import { switchMode, type Mode } from './modes';
import { editorState } from './setup';

export type { Mode } from './modes';

/** The editing session of one record tab. */
export interface Session {
  /** The tab's key (`recordKey`). */
  key: string;
  /** The record's file, project-relative. */
  path: string;
  /** The tab's editor; `null` once the session is closed. */
  view: EditorView | null;
  /** The base of the text on disk that a save hands back. */
  base: string;
  /** The text of `base`: the document is dirty when it differs from this. */
  clean: string;
  /** The tab's mode. */
  mode: Mode;
  /** Whether the document differs from `clean`. */
  dirty: boolean;
  /** Whether the file was removed on disk while the tab was dirty (spec §5.8). */
  deleted: boolean;
  /** The text at the last open, save or merge: the base of a three-way merge (spec §5.9). */
  mergeBase: string;
  /** Whether the file on disk has CRLF line ends, which the next save writes as LF (spec §5.11). */
  wasCrlf: boolean;
}

/**
 * What saving and the undo handover need of a session (a `Session` is one): its file, base and
 * texts, and an editor that has a state and a dispatch.
 */
export type EditTarget = Omit<Session, 'view' | 'mode'> & { view: DocumentView | null };

/** What `replaceDocument` needs of an editor: its state and a dispatch (an `EditorView` has both). */
export interface DocumentView {
  /** The current state. */
  readonly state: EditorState;
  /** Applies a transaction. */
  dispatch(spec: TransactionSpec): void;
}

/** The sessions by tab key. */
const sessions = $state<Record<string, Session>>({});

/** The functions that stop each session's draft client, by tab key. */
const stops: Record<string, () => void> = {};

/** The sessions still loading, by tab key, so two calls for one tab open one session. */
const opening: Record<string, Promise<Session>> = {};

/** The session of the tab `key`, if it has one. */
export function sessionOf(key: string): Session | undefined {
  return sessions[key];
}

/** The mode of the tab `key`: its session's, else Read. */
export function modeOf(key: string | null): Mode {
  return key === null ? 'read' : (sessions[key]?.mode ?? 'read');
}

/** Whether the tab `key` is still open. */
function isOpen(key: string): boolean {
  return codexTabs.records.some((tab) => tab.key === key);
}

/** Opens the session of `tab`: reads its file with `record_open` and makes its editor. */
async function load(tab: RecordTab, path: string): Promise<Session> {
  const opened = await call(commands.recordOpen(path));
  if (!isOpen(tab.key)) {
    throw new Error(`${tab.id} was closed while it opened`);
  }
  let view: EditorView | null = null;
  /** The session once made: the editor reads its file from it, which follows a move. */
  const made: { session?: Session } = {};
  const state = editorState({
    get path() {
      return made.session?.path ?? path;
    },
    text: opened.text,
    front: opened.front,
    mode: 'read',
    view: () => view,
    changed: (next) => {
      const session = sessions[tab.key];
      if (session !== undefined) {
        session.dirty = next.doc.length !== session.clean.length || next.doc.toString() !== session.clean;
      }
    },
  });
  view = new EditorView({ state });
  sessions[tab.key] = {
    key: tab.key,
    path,
    view,
    base: opened.base,
    clean: opened.text,
    mode: 'read',
    dirty: false,
    deleted: false,
    mergeBase: opened.text,
    wasCrlf: opened.was_crlf,
  };
  const session = sessions[tab.key] as Session;
  made.session = session;
  stops[tab.key] = startDrafts(session);
  return session;
}

/**
 * The session of `tab`, opened with `record_open` when it has none. Rejects when the tab has no
 * file, when `record_open` fails, or when the tab closed meanwhile.
 */
export async function openSession(tab: RecordTab): Promise<Session> {
  const known = sessions[tab.key];
  if (known !== undefined) {
    return known;
  }
  const pending = opening[tab.key];
  if (pending !== undefined) {
    return pending;
  }
  if (tab.path === null) {
    throw new Error(`${tab.id} has no file to edit`);
  }
  const loading = load(tab, tab.path);
  opening[tab.key] = loading;
  try {
    return await loading;
  } finally {
    delete opening[tab.key];
  }
}

/** Sets the mode of the tab `key`; nothing for a tab without a session. */
export function setMode(key: string, mode: Mode): void {
  const session = sessions[key];
  if (session === undefined) {
    return;
  }
  session.mode = mode;
  if (session.view !== null) {
    switchMode(session.view, mode);
  }
}

/**
 * Replaces the document of `view` with `text` in one transaction made of the smallest changes
 * (`@codemirror/merge`'s `diff`), so the selection and the scroll stay where the text did not
 * change. It passes the front-matter guard; `history` says whether undo can take it back, and a
 * change undo takes back is its own step, never joined with typing next to it.
 */
export function replaceDocument(
  view: DocumentView,
  text: string,
  opts: { history: boolean },
): void {
  const old = view.state.doc.toString();
  const changes = diff(old, text).map((change) => ({
    from: change.fromA,
    to: change.toA,
    insert: text.slice(change.fromB, change.toB),
  }));
  view.dispatch({
    changes,
    annotations: [
      passGuard.of(true),
      Transaction.addToHistory.of(opts.history),
      ...(opts.history ? [isolateHistory.of('full')] : []),
    ],
  });
}

/** Closes the session of the tab `key`, whose tab closed: its editor is destroyed. */
export function closeSession(key: string): void {
  const session = sessions[key];
  if (session === undefined) {
    return;
  }
  stops[key]?.();
  delete stops[key];
  session.view?.destroy();
  session.view = null;
  delete sessions[key];
  dropOffer(key);
}

/**
 * Moves the session of the tab `from` to the tab's new key and file `to` (its file moved on disk):
 * the buffer, its history, its newest draft and its merge offer stay, and its drafts check the new
 * file. The save and the reaction to a change in flight move with `moveSave` and `moveReaction`.
 */
export function rekeySession(from: string, to: string): void {
  const session = sessions[from];
  if (session === undefined || from === to) {
    return;
  }
  // The draft moves first: stopping the old draft client forgets what is under the old key.
  moveDraft(from, to);
  stops[from]?.();
  delete stops[from];
  delete sessions[from];
  session.key = to;
  session.path = to;
  sessions[to] = session;
  stops[to] = startDrafts(session);
  moveOffer(from, to);
}

/** Closes every session: another project opened. */
export function closeAllSessions(): void {
  for (const key of Object.keys(sessions)) {
    closeSession(key);
  }
}
