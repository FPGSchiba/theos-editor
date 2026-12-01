// A saved setting (P14 §5.7): after every successful write the backend sends the Tauri event
// `settings-changed` with the new view, to every window. The capability allows listening to
// events, nothing else of the event plugin.

import { listen } from '@tauri-apps/api/event';

import type { SettingsView } from './bindings';

/** The event the backend sends after each write. */
export const SETTINGS_CHANGED = 'settings-changed';

/**
 * Calls `handler` with the view of each `settings-changed`; resolves to the unlisten function, and
 * rejects when the event cannot be listened to.
 */
export async function onSettingsChanged(handler: (view: SettingsView) => void): Promise<() => void> {
  return await listen<SettingsView>(SETTINGS_CHANGED, (event) => handler(event.payload));
}
