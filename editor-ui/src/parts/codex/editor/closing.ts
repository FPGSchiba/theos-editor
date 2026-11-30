// Closing with unsaved changes (spec §5.7): a dirty tab asks "Save F-04 before closing?" with
// Save, Don't save and Cancel in the app's own dialog before it closes, and the window asks the
// same for every dirty record before it closes (Tauri's close-requested event). Save closes only
// what saved; a save that does not go through keeps the tab, or the window, open.

import { ask } from '../../../lib/state/dialog.svelte';
import { activeKey, closeRecordTab, codexTabs, type RecordTab } from '../tabs.svelte';
import { isSaved, saveSession } from './save';
import { sessionOf, type Session } from './session.svelte';

const SAVE = 'Save';
const DISCARD = "Don't save";
const CANCEL = 'Cancel';
const CHOICES = [SAVE, DISCARD, CANCEL] as const;

/** The open record tabs with unsaved changes, with their sessions. */
function dirtyTabs(): { tab: RecordTab; session: Session }[] {
  return codexTabs.records.flatMap((tab) => {
    const session = sessionOf(tab.key);
    return session?.dirty === true ? [{ tab, session }] : [];
  });
}

/** Saves every session of `dirty`; whether all of them saved. */
async function saveAll(dirty: readonly { session: Session }[]): Promise<boolean> {
  for (const { session } of dirty) {
    if (!isSaved(await saveSession(session))) {
      return false;
    }
  }
  return true;
}

/** Closes the active record tab, asking first when it has unsaved changes. */
export async function closeActiveAsking(): Promise<void> {
  const key = activeKey();
  const tab = codexTabs.records.find((t) => t.key === key);
  if (tab === undefined) {
    return;
  }
  const session = sessionOf(tab.key);
  if (session?.dirty === true) {
    const choice = await ask(
      `Save ${tab.id} before closing?`,
      'Its unsaved changes are lost if you close it without saving.',
      CHOICES,
    );
    if (choice === CANCEL || (choice === SAVE && !isSaved(await saveSession(session)))) {
      return;
    }
  }
  closeRecordTab(tab.key);
}

/**
 * Whether the window may close: yes without unsaved changes; else the dialog asks, listing every
 * dirty record, and Save saves them all first.
 */
export async function mayCloseWindow(): Promise<boolean> {
  const dirty = dirtyTabs();
  const first = dirty[0];
  if (first === undefined) {
    return true;
  }
  const title =
    dirty.length === 1
      ? `Save ${first.tab.id} before closing?`
      : `Save ${dirty.length} records before closing?`;
  const names = dirty.map(({ tab }) => tab.id).join(', ');
  const choice = await ask(title, `Unsaved changes: ${names}.`, CHOICES);
  if (choice === CANCEL) {
    return false;
  }
  return choice === DISCARD || (await saveAll(dirty));
}
