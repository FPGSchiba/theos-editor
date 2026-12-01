// The undo handover (spec §5.7, CE-34.3): Mod+Z, Edit ▸ Undo and the palette's Undo take back
// the editor's own changes while its history has entries (`undoDepth > 0`). Once it is empty,
// right after a save or an open, they ask P06 for the command undo (`record_undo`): the text and
// base it answers replace the document in one transaction kept out of the history, and the history
// starts afresh, and the open tabs' pages and drafts load again (P06 indexed the step; no sync lists it). Redo is the same with `redoDepth` and `record_redo`. An undo that leaves the file
// absent closes the tab. The command step needs a clean buffer: over unsaved changes it would
// replace them, so it asks for a save first and changes nothing.

import { redo, redoDepth, undo, undoDepth } from '@codemirror/commands';

import { commands, type UndoneView } from '../../../lib/ipc/bindings';
import { call, failureText } from '../../../lib/ipc/client';
import { say } from '../../../lib/state/notice.svelte';
import { reloadAfterWrite } from '../reload';
import { closeRecordTab } from '../tabs.svelte';
import { replaceDocument, type EditTarget } from './session.svelte';
import { resetHistory } from './setup';

/** The two directions of the handover. */
interface Direction {
  /** The entries of the editor's history in this direction. */
  depth: typeof undoDepth;
  /** The editor's own step. */
  step: typeof undo;
  /** P06's command step on the record at `path`. */
  command: (path: string) => ReturnType<typeof commands.recordUndo>;
  /** The status bar's verb. */
  verb: string;
  /** The command's name. */
  name: string;
}

const UNDO: Direction = {
  depth: undoDepth,
  step: undo,
  command: (path) => commands.recordUndo(path),
  verb: 'Undid',
  name: 'Undo',
};

const REDO: Direction = {
  depth: redoDepth,
  step: redo,
  command: (path) => commands.recordRedo(path),
  verb: 'Redid',
  name: 'Redo',
};

/** Undoes in the editor while its history has entries, else asks P06 for the command undo. */
export function undoOrCommand(s: EditTarget): Promise<void> {
  return hand(s, UNDO);
}

/** Redoes in the editor while its history has entries, else asks P06 for the command redo. */
export function redoOrCommand(s: EditTarget): Promise<void> {
  return hand(s, REDO);
}

/** One step of the handover in `direction`. */
async function hand(s: EditTarget, direction: Direction): Promise<void> {
  const view = s.view;
  if (view === null) {
    return;
  }
  if (direction.depth(view.state) > 0) {
    direction.step(view);
    return;
  }
  if (s.dirty) {
    say(`${direction.name} of a command needs the record saved: save or undo your changes first.`);
    return;
  }
  let done: UndoneView;
  try {
    done = await call(direction.command(s.path));
  } catch (failure) {
    // P06 refused (`NothingToUndo`, `Changed`): nothing changed, and the bar says why.
    say(failureText(failure));
    return;
  }
  if (s.view !== view) {
    return;
  }
  if (done.text === null || done.base === null) {
    closeRecordTab(s.key);
    say(`${direction.verb}: ${done.label}. The file is gone, so its tab closed.`);
    return;
  }
  // The disk now holds `done.text`, so the tab takes it even if keys were typed meanwhile.
  s.base = done.base;
  s.clean = done.text;
  s.mergeBase = done.text;
  replaceDocument(view, done.text, { history: false });
  resetHistory(view);
  s.dirty = false;
  say(`${direction.verb}: ${done.label}`);
  await reloadAfterWrite(s.key);
}
