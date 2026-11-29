// The in-window menu bar's state (P51 §5.4): the model's `BarState`, shared by the shell's key
// listener (Alt, F10, Alt+letter) and `MenuBar.svelte`. The element that had the focus before the
// bar took it gets it back when the bar is left by Esc or by running a command.

import { IDLE, type BarState } from '../menubar-model';

/** The menu bar's state. */
export const bar = $state<BarState>({ ...IDLE });

/** The element that had the focus when the bar took it. */
let returnTo: HTMLElement | null = null;

/** Takes `next` as the bar's state; the first time, remembers where the focus was (`from`). */
export function enterBar(next: BarState, from: EventTarget | null = document.activeElement): void {
  if (!bar.active) {
    returnTo = from instanceof HTMLElement && !from.closest('.tu-menubar') ? from : null;
  }
  Object.assign(bar, next);
}

/** Leaves the bar; with `restore`, gives the focus back to where it was. */
export function leaveBar(restore: boolean): void {
  Object.assign(bar, IDLE);
  if (restore) {
    returnTo?.focus();
  }
  returnTo = null;
}
