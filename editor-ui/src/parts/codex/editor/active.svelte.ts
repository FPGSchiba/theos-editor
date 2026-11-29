// The mode of the active record tab (spec §5.2, §5.13): what the toolbar's Read / Write / Source
// shows and sets, and what `mode.write` (Mod+E) and `mode.source` (Mod+Shift+E) do. Mod+E toggles
// Read and Write, and goes to Write from Source; Mod+Shift+E toggles Source and Write.

import { failureText } from '../../../lib/ipc/client';
import { pages } from '../pages.svelte';
import { activeKey, codexTabs, type RecordTab } from '../tabs.svelte';
import { modeOf, openSession, setMode, type Mode } from './session.svelte';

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
      pages.error = `${tab.id} could not be opened for editing: ${failureText(failure)}`;
    }
    return;
  }
  setMode(tab.key, mode);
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
