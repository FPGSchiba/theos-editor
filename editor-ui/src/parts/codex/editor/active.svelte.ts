// The mode of the active record tab (spec §5.2, §5.13): what the toolbar's Read / Write / Source
// shows and sets, and what `mode.write` (Mod+E) and `mode.source` (Mod+Shift+E) do. Mod+E toggles
// Read and Write, and goes to Write from Source; Mod+Shift+E toggles Source and Write. `link.open`
// (Mod+Enter) opens the target of the link at the caret in Write and Source mode.

import { failureText } from '../../../lib/ipc/client';
import type { DraftLink } from '../../../lib/ipc/bindings';
import { clearError, pages } from '../pages.svelte';
import { activeKey, codexTabs, openRecord, type RecordTab } from '../tabs.svelte';
import { recheckIfStale } from './draft.svelte';
import { linkAt } from './links';
import { modeOf, openSession, sessionOf, setMode, type Mode } from './session.svelte';

/** The active record tab, or `undefined`. */
function activeTab(): RecordTab | undefined {
  return codexTabs.records[codexTabs.active];
}

/** The mode of the active record tab; Read without one. */
export function activeMode(): Mode {
  return modeOf(activeKey());
}

/** Whether the active record tab can be edited: it exists and has a file. */
export function canEdit(): boolean {
  return (activeTab()?.path ?? null) !== null;
}

/**
 * Shows the active record tab in `mode`. Leaving Read the first time opens the tab's session
 * (`record_open`); a failure is shown like a failure to open the record, and the tab stays in Read.
 */
export async function chooseMode(mode: Mode): Promise<void> {
  const tab = activeTab();
  if (tab === undefined) {
    return;
  }
  if (mode === 'read') {
    setMode(tab.key, mode);
    return;
  }
  try {
    await openSession(tab);
  } catch (failure) {
    if (codexTabs.records.includes(tab)) {
      pages.error = { key: tab.key, cause: 'edit', text: `${tab.id} could not be opened for editing: ${failureText(failure)}` };
    }
    return;
  }
  clearError(tab.key, 'edit');
  setMode(tab.key, mode);
}

/**
 * Opens the editing session of the active record tab, also in Read mode (ruling R34), so its draft
 * exists and the side panel's front matter is editable in every mode (spec §5.6). The view stays
 * unmounted until Write or Source shows it. A failure leaves the panel read-only; leaving Read
 * tries again and shows the failure. A session marked by a recheck while its tab was in the
 * background asks its draft again now (ruling R51).
 */
export function openActiveSession(): void {
  const tab = activeTab();
  if (tab === undefined || tab.path === null) {
    return;
  }
  openSession(tab)
    .then(() => {
      clearError(tab.key, 'edit');
      recheckIfStale(tab.key);
    })
    .catch(() => undefined);
}

/** The mode `toggle` leads to from `current`. */
export function toggled(current: Mode, toggle: 'write' | 'source'): Mode {
  if (toggle === 'write') {
    return current === 'write' ? 'read' : 'write';
  }
  return current === 'source' ? 'write' : 'source';
}

/** Runs the toggle `toggle` (`mode.write` or `mode.source`) on the active record tab. */
export function toggleMode(toggle: 'write' | 'source'): void {
  void chooseMode(toggled(activeMode(), toggle));
}

/** The link at the caret of the active tab's editor in Write or Source mode, or `null`. */
function linkAtCaret(): DraftLink | null {
  const key = activeKey();
  const view = key === null || modeOf(key) === 'read' ? null : (sessionOf(key)?.view ?? null);
  return view === null ? null : linkAt(view.state, view.state.selection.main.head);
}

/** Whether the caret is on a link that names a record. */
export function canOpenLink(): boolean {
  return (linkAtCaret()?.target ?? null) !== null;
}

/** Opens the target of the link at the caret, if it names a record. */
export function openLinkAtCaret(): void {
  const target = linkAtCaret()?.target ?? null;
  if (target !== null) {
    void openRecord(target);
  }
}
