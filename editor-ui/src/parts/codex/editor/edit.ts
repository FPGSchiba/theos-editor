// The edit commands on the active record tab (spec §5.7, §5.13): Save, Undo and Redo (the
// handover), and Cut, Copy and Paste from the menus and the palette. Their keys reach these only from the
// editor: Mod+Z and Mod+Shift+Z through the editor's app keys, and the clipboard keys not at all,
// because the webview's own cut, copy and paste already act on the focused editor (CodeMirror
// handles their clipboard events) and on every text field.

import { activeKey } from '../tabs.svelte';
import { saveOrOffer } from './external';
import { redoOrCommand, undoOrCommand } from './handover';
import { sessionOf, type Session } from './session.svelte';

/** The session of the active record tab, if it has one. */
export function activeSession(): Session | undefined {
  const key = activeKey();
  return key === null ? undefined : sessionOf(key);
}

/** Whether the active record tab has unsaved changes. */
export function activeDirty(): boolean {
  return activeSession()?.dirty === true;
}

/** Whether Save can run: the active tab is dirty and its file was not deleted (spec ruling 18). */
export function canSave(): boolean {
  const session = activeSession();
  return session !== undefined && session.dirty && !session.deleted;
}

/** Saves the active record tab; a stale save offers the merge (spec §5.9). */
export function saveActive(): void {
  const session = activeSession();
  if (session !== undefined) {
    void saveOrOffer(session);
  }
}

/** Whether Undo and Redo can run: the active tab has an editor (in any mode). */
export function canUndo(): boolean {
  return (activeSession()?.view ?? null) !== null;
}

/** Undo on the active record tab: the editor's while its history has entries, else P06's. */
export function undoActive(): void {
  const session = activeSession();
  if (session !== undefined) {
    void undoOrCommand(session);
  }
}

/** Redo on the active record tab: the editor's while its history has entries, else P06's. */
export function redoActive(): void {
  const session = activeSession();
  if (session !== undefined) {
    void redoOrCommand(session);
  }
}

/** Whether Cut, Copy and Paste can run: the active tab shows its editor (Write or Source). */
export function canClip(): boolean {
  const session = activeSession();
  return session !== undefined && session.view !== null && session.mode !== 'read';
}

/** The selected text of the active editor, ranges joined by line breaks, and the editor. */
function selection(): { session: Session; text: string } | null {
  const session = activeSession();
  const view = session?.view ?? null;
  if (session === undefined || view === null) {
    return null;
  }
  const { state } = view;
  const text = state.selection.ranges
    .map((r) => state.sliceDoc(r.from, r.to))
    .join(state.lineBreak);
  return { session, text };
}

/** Copies the selection of the active editor to the clipboard. */
export function copyActive(): void {
  const selected = selection();
  if (selected !== null && selected.text !== '') {
    void navigator.clipboard.writeText(selected.text).catch(() => undefined);
    selected.session.view?.focus();
  }
}

/** Cuts the selection of the active editor: copies it, then deletes it (the guard still holds). */
export function cutActive(): void {
  const selected = selection();
  const view = selected?.session.view ?? null;
  if (selected === null || view === null || selected.text === '') {
    return;
  }
  void navigator.clipboard.writeText(selected.text).then(
    () => {
      view.dispatch(view.state.replaceSelection(''), { userEvent: 'delete.cut' });
      view.focus();
    },
    () => undefined,
  );
}

/** Pastes the clipboard's text over the selection of the active editor. */
export function pasteActive(): void {
  const view = activeSession()?.view ?? null;
  if (view === null) {
    return;
  }
  void navigator.clipboard.readText().then(
    (text) => {
      view.dispatch(view.state.replaceSelection(text), { userEvent: 'input.paste' });
      view.focus();
    },
    () => undefined,
  );
}
