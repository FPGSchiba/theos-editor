// The native menu's click (P51 §5.4): Rust sends `menu://command` with the id of the command
// clicked. The capability allows listening to events, nothing else of the event plugin.

import { listen } from '@tauri-apps/api/event';

/** The event Rust sends for a click on a command's native menu item. */
export const MENU_COMMAND = 'menu://command';

/**
 * Calls `handler` with the command id of each click on the native menu; resolves to the unlisten
 * function, and rejects when the event cannot be listened to.
 */
export async function onMenuCommand(handler: (id: string) => void): Promise<() => void> {
  return await listen<{ id: string }>(MENU_COMMAND, (event) => handler(event.payload.id));
}
