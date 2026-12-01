// A folder dropped on the window (P14 §5.8), through the webview's drag-and-drop event. The
// capability allows listening to events; the webview reports the OS's paths, which the page never
// sees as files.

import { getCurrentWebview } from '@tauri-apps/api/webview';

/** What the window tells of a drag: it enters, hovers, leaves, or drops `paths` (OS paths). */
export type DropEvent =
  | { type: 'enter' | 'over' | 'leave' }
  | { type: 'drop'; paths: readonly string[] };

/**
 * Calls `handler` for each drag over the window; resolves to the unlisten function, and rejects
 * when the webview cannot be listened to.
 */
export async function onFolderDrop(handler: (event: DropEvent) => void): Promise<() => void> {
  return await getCurrentWebview().onDragDropEvent((event) => {
    const payload = event.payload;
    handler(payload.type === 'drop' ? { type: 'drop', paths: payload.paths } : { type: payload.type });
  });
}
