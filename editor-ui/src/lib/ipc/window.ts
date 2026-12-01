// The window's own controls (P51 §5.3), through `@tauri-apps/api/window`. The capability allows
// minimize, toggle-maximize, close, is-maximized, destroy (which ends a close the page let go on,
// P12 §5.7) and listening to the window's events.

import { TauriEvent } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';

/**
 * The DOM id of the maximize button. `crates/theos-editor/src/snap.rs` (`BUTTON_ID`) names the
 * same id for the Windows snap-layout plugin; a test keeps the two equal.
 */
export const MAXIMIZE_BUTTON_ID = 'window-maximize';

/** The events `tauri-plugin-snap-layout` sends while the pointer is over its overlay. */
const SNAP_ENTER = 'tauri-snap://snap/mouseenter';
const SNAP_LEAVE = 'tauri-snap://snap/mouseleave';

/** Minimizes the window. */
export function minimize(): Promise<void> {
  return getCurrentWindow().minimize();
}

/** Maximizes the window, or restores it when it is maximized. */
export function toggleMaximize(): Promise<void> {
  return getCurrentWindow().toggleMaximize();
}

/** Closes the window. */
export function close(): Promise<void> {
  return getCurrentWindow().close();
}

/** Whether the window is maximized. */
export function isMaximized(): Promise<boolean> {
  return getCurrentWindow().isMaximized();
}

/**
 * Calls `callback` with the new state each time the window is resized (maximizing resizes it);
 * resolves to the unlisten function.
 */
export async function onMaximizedChange(
  callback: (maximized: boolean) => void,
): Promise<() => void> {
  return await getCurrentWindow().listen(TauriEvent.WINDOW_RESIZED, () => {
    void isMaximized().then(callback, () => undefined);
  });
}

/**
 * Calls `callback(true)` when the pointer enters the snap-layout overlay over the maximize button
 * and `callback(false)` when it leaves it (on Windows 11 the overlay takes the pointer, so the
 * button's `:hover` never fires); resolves to the unlisten function.
 */
export async function onSnapHover(callback: (hovered: boolean) => void): Promise<() => void> {
  const win = getCurrentWindow();
  const enter = await win.listen(SNAP_ENTER, () => callback(true));
  const leave = await win.listen(SNAP_LEAVE, () => callback(false));
  return () => {
    enter();
    leave();
  };
}

/**
 * Asks `mayClose` each time the window is asked to close (the close button, Quit, the OS): the
 * window closes when it resolves to `true` and stays open when it resolves to `false` or fails.
 * Resolves to the unlisten function.
 */
export async function onCloseRequested(mayClose: () => Promise<boolean>): Promise<() => void> {
  return await getCurrentWindow().onCloseRequested(async (event) => {
    const close = await mayClose().catch(() => false);
    if (!close) {
      event.preventDefault();
    }
  });
}
