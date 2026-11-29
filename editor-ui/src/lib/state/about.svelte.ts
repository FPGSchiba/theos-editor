// The About popover (P51 §5.4): open or closed. `help.about` opens it; its own keys close it. The
// element that had the focus before it opened gets the focus back when it closes.

import { tick } from 'svelte';

/** Whether the About popover is open. */
export const about = $state<{ open: boolean }>({ open: false });

/** The element that had the focus when the popover opened. */
let returnTo: HTMLElement | null = null;

/** Opens the popover, remembering where the focus was. */
export function openAbout(): void {
  if (about.open) {
    return;
  }
  returnTo = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  about.open = true;
}

/** Closes the popover and gives the focus back to where it was. */
export async function closeAbout(): Promise<void> {
  if (!about.open) {
    return;
  }
  about.open = false;
  await tick();
  returnTo?.focus();
  returnTo = null;
}
